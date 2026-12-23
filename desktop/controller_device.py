"""Device lifecycle/handshake behavior shared by the desktop controller."""

from __future__ import annotations

import logging
import threading
import time
from datetime import datetime

import comtypes

from app_updater import version_tuple
from protocol import Command, DisplayMode, PROTOCOL_VERSION, SessionInfo


log = logging.getLogger(__name__)


class DeviceLifecycleMixin:
    """Power transitions, serial verification and initial-state handshake."""

    def _send_theme_request(self, request, generation):
        if self._firmware_updating or not self._device_connected:
            return False
        return self.serial.send_theme_request(request, expected_generation=generation)

    def _start_theme_sync(self):
        if getattr(self, "theme_sync", None) is not None:
            self.theme_sync.start()

    def _stop_theme_sync(self):
        if getattr(self, "theme_sync", None) is not None:
            self.theme_sync.stop()

    def _notify_connection_changed(self, connected: bool):
        callback = self.on_connection_changed
        if callback is None:
            return
        try:
            callback(connected)
        except Exception:
            # UI/tray observers are not part of transport health. A transient
            # UI exception must never turn a valid protocol handshake into a
            # device disconnect or kill SerialRead during teardown.
            log.exception(
                "Connection-state callback failed: %s",
                "connected" if connected else "disconnected",
            )

    def _on_pc_sleep(self):
        log.info("PC entering sleep mode. Suspending VuNMix device.")
        self._is_sleeping = True
        self.serial.send_command(Command.SLEEP)

    def _on_pc_resume(self):
        log.info("PC resuming from sleep. Waking VuNMix device.")
        self._is_sleeping = False
        # Best-effort immediate wake for systems whose USB CDC link survived
        # suspend. The serialized recovery worker retries after re-enumeration.
        self.serial.send_command(Command.OK)

        with self._connection_lock:
            current = getattr(self, "_resume_recovery_thread", None)
            if current is not None and current.is_alive():
                return
            self._resume_recovering = True

            def recover_once():
                try:
                    self._recover_after_resume()
                finally:
                    with self._connection_lock:
                        self._resume_recovering = False

            worker = threading.Thread(
                target=recover_once,
                daemon=True,
                name="ResumeSync",
            )
            self._resume_recovery_thread = worker
            worker.start()

    def _recover_after_resume(self) -> bool:
        """Restore transport promptly; audio state resync stays asynchronous."""
        deadline = time.monotonic() + 12.0
        while self._running and not self._is_sleeping and time.monotonic() < deadline:
            if not self.is_connected:
                time.sleep(0.25)
                continue

            if not self.serial.send_command(Command.OK):
                time.sleep(0.25)
                continue
            if not self.serial.send_settings(self.config.device_settings):
                time.sleep(0.25)
                continue

            now = datetime.now()
            self.serial.send_time_sync(now.hour, now.minute, now.second)
            if getattr(self, "theme_sync", None) is not None:
                self.theme_sync.retry()

            with self._connection_lock:
                token = self._handshake_token
            self._schedule_initial_state_sync(token)
            return True

        if self._running and not self._is_sleeping:
            log.warning("VuNMix resume recovery timed out waiting for device")
        return False

    def _on_device_connected(self):
        """Called when the COM port opens; protocol identity is not verified yet."""
        log.info("Serial port opened, verifying VuNMix firmware...")
        with self._connection_lock:
            self._device_connected = False
            self._update_only_connected = False
            self._handshake_token += 1
            token = self._handshake_token
        time.sleep(0.2)
        if not self.serial.send_test():
            return

        def handshake_watchdog():
            with self._connection_lock:
                timed_out = (
                    token == self._handshake_token
                    and not self._device_connected
                    and (
                        not self._update_only_connected
                        or self._handshake_in_progress
                    )
                )
            if timed_out:
                log.warning("VuNMix handshake timed out; reconnecting")
                self.serial.disconnect()

        with self._connection_lock:
            previous = getattr(self, "_handshake_watchdog_timer", None)
            if previous is not None:
                previous.cancel()
            timer = threading.Timer(10.0, handshake_watchdog)
            timer.daemon = True
            timer.name = "HandshakeWatchdog"
            self._handshake_watchdog_timer = timer
            timer.start()

    def _schedule_initial_state_sync(self, token: int):
        """Sync Windows audio state without holding connection readiness hostage.

        TEST already proved a real round trip. Windows WASAPI enumeration can
        occasionally stall for several seconds (or indefinitely on a broken
        endpoint). Keeping that work outside the handshake prevents Connected
        -> Waiting flaps and leaves the protocol heartbeat responsive.
        """
        with self._connection_lock:
            if (
                token != self._handshake_token
                or not self._device_connected
                or not self.serial.is_connected
            ):
                return
            current = getattr(self, "_initial_sync_thread", None)
            self._initial_sync_token = token
            if current is not None and current.is_alive():
                return

            def sync_once():
                comtypes.CoInitialize()
                try:
                    self.audio.refresh()
                    # One blocked enumeration serves the latest connection.
                    with self._connection_lock:
                        current_link = (
                            self._initial_sync_token == self._handshake_token
                            and self._device_connected and self.serial.is_connected
                        )
                    if current_link:
                        if not self._push_full_state(DisplayMode.MODE_OUTPUT):
                            log.warning("Initial audio state transfer incomplete")
                except Exception:
                    log.exception("Initial audio state sync failed")
                finally:
                    comtypes.CoUninitialize()
                    with self._connection_lock:
                        self._initial_sync_token = 0
                        self._initial_sync_thread = None

            worker = threading.Thread(target=sync_once, daemon=True, name="DeviceInitialSync")
            self._initial_sync_thread = worker
            worker.start()

    def _complete_handshake(self, token: int):
        def link_is_current() -> bool:
            with self._connection_lock:
                return (
                    token == self._handshake_token
                    and self.serial.is_connected
                )

        def clear_if_current() -> bool:
            with self._connection_lock:
                if token != self._handshake_token:
                    return False
                self._handshake_in_progress = False
                return True

        if not link_is_current():
            clear_if_current()
            return

        try:
            # A valid TEST response is the end-to-end identity proof. Keep the
            # remaining handshake limited to short serial writes; never block
            # connection readiness on Windows audio/COM enumeration.
            if not self._is_sleeping:
                if not self.serial.send_command(Command.OK):
                    raise ConnectionError("Failed to send wake command")
                time.sleep(0.02)
                if not link_is_current():
                    return

            if not self.serial.send_settings(self.config.device_settings):
                raise ConnectionError("Failed to send settings during handshake")
            time.sleep(0.05)
            if not link_is_current():
                return

            now = datetime.now()
            if not self.serial.send_time_sync(now.hour, now.minute, now.second):
                raise ConnectionError("Failed to send time sync during handshake")
            time.sleep(0.02)
            if not link_is_current():
                return

            with self._connection_lock:
                if token != self._handshake_token or not self.serial.is_connected:
                    if token == self._handshake_token:
                        self._handshake_in_progress = False
                    return
                self._device_connected = True
                self._update_only_connected = True
                self._handshake_in_progress = False
                watchdog = getattr(self, "_handshake_watchdog_timer", None)
                self._handshake_watchdog_timer = None
                if watchdog is not None:
                    watchdog.cancel()

            self._notify_connection_changed(True)
            if getattr(self, "theme_sync", None) is not None:
                self.theme_sync.connected(
                    self.serial.connection_generation,
                    extended=getattr(self.serial, "extended_themes_supported", False),
                )
            self._schedule_initial_state_sync(token)

            if self.on_device_ready:
                try:
                    self.on_device_ready()
                except Exception:
                    log.exception("Device-ready callback failed")
        except Exception:
            log.exception("Failed to initialize device after handshake")
            if clear_if_current():
                self.serial.disconnect()

    def _on_device_disconnected(self):
        """Called when serial port closes."""
        log.info("Device disconnected")
        with self._connection_lock:
            self._handshake_token += 1
            self._device_connected = False
            self._update_only_connected = False
            self._handshake_in_progress = False
            watchdog = getattr(self, "_handshake_watchdog_timer", None)
            self._handshake_watchdog_timer = None
            if watchdog is not None:
                watchdog.cancel()
            self._session_info = SessionInfo()
        # Avoid connection-lock -> icon-lock inversion during a failed write.
        lock = getattr(self, "_icon_cache_lock", None)
        if lock is not None:
            with lock:
                self._clear_sent_icons()
        else:
            self._sent_icon_ids.clear()
        self._notify_connection_changed(False)
        if getattr(self, "theme_sync", None) is not None:
            self.theme_sync.disconnected()

    def _on_version(self, version: str):
        firmware_version, separator, protocol_value = version.rpartition(";P=")
        if not separator:
            log.error("Rejecting firmware without protocol version: %s", version)
            with self._connection_lock:
                self._update_only_connected = True
            return
        try:
            firmware_protocol = int(protocol_value)
        except ValueError:
            log.error("Rejecting firmware with invalid protocol version: %s", version)
            with self._connection_lock:
                self._update_only_connected = True
            return
        if firmware_protocol != PROTOCOL_VERSION:
            log.error(
                "Protocol mismatch: desktop=%d firmware=%d (%s)",
                PROTOCOL_VERSION,
                firmware_protocol,
                firmware_version,
            )
            with self._connection_lock:
                self._update_only_connected = True
            return
        parsed_version = version_tuple(firmware_version)
        self.serial.led_preview_supported = bool(parsed_version and parsed_version >= (0, 5, 1))
        self.serial.extended_themes_supported = self.serial.led_preview_supported
        self.serial.extended_clock_styles_supported = (
            parsed_version is not None and parsed_version >= (0, 4, 21)
        )
        log.info(
            "Firmware version: %s (protocol %d)",
            firmware_version,
            firmware_protocol,
        )
        with self._connection_lock:
            if self._device_connected or getattr(self, "_handshake_in_progress", False):
                return
            self._update_only_connected = True
            self._handshake_in_progress = True
            token = self._handshake_token
        threading.Thread(
            target=self._complete_handshake,
            args=(token,),
            daemon=True,
            name="DeviceHandshake",
        ).start()
