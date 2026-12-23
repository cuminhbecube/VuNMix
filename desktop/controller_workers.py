"""Periodic audio/state synchronization workers for VuNMix."""

from __future__ import annotations

import logging
import math
import time

from datetime import datetime

from resource_monitor import ProcessResourceTracker

import comtypes

from protocol import (
    protocol_sessions,
    Command,
    DisplayMode,
    MeterData,
    SessionData,
    SessionIndex,
    VolumeData,
)


log = logging.getLogger(__name__)


class SyncWorkersMixin:
    """Background workers that keep Windows audio and hardware state aligned."""

    @staticmethod
    def _worker_wait(stop, seconds):
        if stop is not None:
            return stop.wait(seconds)
        time.sleep(seconds)
        return False

    def _sync_volume_index_once(self, session_idx, command, *, stop=None) -> bool:
        """Sync a selected channel by immutable ID and selection epoch.

        Both Game Mixer channels are independent Windows sessions. A periodic
        refresh must not write stale volume data after a mode/session change.
        """
        with self._state_lock:
            if self._selection_transitioning or (stop is not None and stop.is_set()):
                return False
            mode = self._session_info.mode
            if mode in (DisplayMode.MODE_SPLASH, DisplayMode.MODE_HEALTH):
                return False
            if session_idx == SessionIndex.INDEX_ALTERNATE and mode != DisplayMode.MODE_GAME:
                return False
            epoch = self._selection_epoch
            selected = self._sessions[session_idx]
            expected_id = int(selected.data.id)
            expected_name = selected.name

        if expected_id <= 0 or not expected_name:
            return False

        items = protocol_sessions(self.audio, mode)
        expected = SessionData(
            name=expected_name,
            data=VolumeData(id=expected_id),
        )
        read_idx = self._find_audio_item_index(items, expected)
        if read_idx is None:
            return False

        vol = self.audio.read_current_volume(mode, read_idx, expected_item=items[read_idx])
        if vol is None or int(vol.id) != expected_id:
            log.debug(
                "Skipped periodic volume sync after identity mismatch: mode=%s index=%s expected=%s got=%s",
                mode, session_idx, expected_id, getattr(vol, "id", None),
            )
            return False

        with self._state_lock:
            current = self._sessions[session_idx]
            if (
                self._selection_transitioning
                or (stop is not None and stop.is_set())
                or self._selection_epoch != epoch
                or self._session_info.mode != mode
                or int(current.data.id) != expected_id
                or current.name != expected_name
            ):
                log.debug("Skipped periodic volume sync across selection transition")
                return False

            if vol.volume == current.data.volume and vol.is_muted == current.data.is_muted:
                return False

            # Hold the state lock until transmission is committed, so SerialRead
            # cannot replace a selected channel between verification and send.
            if not self.serial.send_volume(command, vol):
                return False
            self._sessions[session_idx].data = vol
            return True

    def _sync_current_volume_once(self, stop=None) -> bool:
        """Sync current and (only in Game Mixer) alternate Windows channels."""
        current_changed = self._sync_volume_index_once(
            SessionIndex.INDEX_CURRENT, Command.VOLUME_CURR_CHANGE, stop=stop,
        )
        # Do not short-circuit if the current channel changed: both channels
        # may have been adjusted independently on the PC since the last tick.
        alternate_changed = self._sync_volume_index_once(
            SessionIndex.INDEX_ALTERNATE, Command.VOLUME_ALT_CHANGE, stop=stop,
        )
        return current_changed or alternate_changed

    def _heartbeat_loop(self, stop=None):
        """Keep transport liveness independent from WASAPI/audio work.

        Audio enumeration can occasionally stall inside Windows COM. Heartbeat
        must keep running anyway, otherwise firmware resets host state after
        five seconds and the desktop appears connected while the device has
        already fallen back to standby.
        """
        last_heartbeat = time.monotonic()
        pending_since = 0.0
        response_floor = 0.0

        while self._running and (stop is None or not stop.is_set()):
            if self._worker_wait(stop, 0.1):
                break

            if (
                not self._device_connected
                or self._is_sleeping
            ):
                pending_since = 0.0
                response_floor = 0.0
                last_heartbeat = time.monotonic()
                continue

            now = time.monotonic()
            last_ack = getattr(self.serial, "last_ok_response", 0.0)

            if pending_since:
                if last_ack > response_floor:
                    pending_since = 0.0
                    response_floor = 0.0
                elif now - pending_since >= 6.0:
                    log.warning(
                        "VuNMix protocol heartbeat timed out after %.1fs; reconnecting",
                        now - pending_since,
                    )
                    pending_since = 0.0
                    response_floor = 0.0
                    self.serial.disconnect()
                    continue

            if not pending_since and now - last_heartbeat >= 2.0:
                response_floor = last_ack
                if not self.serial.send_command(Command.OK):
                    log.warning("VuNMix heartbeat write failed; reconnecting")
                    response_floor = 0.0
                    self.serial.disconnect()
                    last_heartbeat = now
                    continue
                pending_since = now
                last_heartbeat = now

    def _sync_loop(self, stop=None):
        """Keep 0.2s transport ticks, but sharply limit native WASAPI calls.

        Preserve the v0.4.22 worker stop event and generation isolation, while
        keeping a COM apartment alive until the worker exits. Short-lived
        CoInitialize/CoUninitialize around every poll can collect pycaw COM
        proxies at unsafe times. All scans are independent of the fast tick.
        """
        interval = max(0.05, self.config.update_interval_ms / 1000.0)
        last_full_refresh = time.monotonic()
        last_time_sync = time.monotonic()
        last_telemetry_sync = time.monotonic()
        last_device_check = last_full_refresh
        last_volume_sync = last_full_refresh
        last_memory_report = last_full_refresh
        resource_tracker = ProcessResourceTracker()

        comtypes.CoInitialize()
        try:
            while self._running and (stop is None or not stop.is_set()):
                if self._worker_wait(stop, interval):
                    break
                now = time.monotonic()

                # Emit a bounded time-series for user-reported 1.8GB RSS growth.
                # This is independent of USB connection/sleep state.
                if now - last_memory_report >= 300.0:
                    try:
                        sample = resource_tracker.capture(now)
                        log.info("%s", resource_tracker.format(sample))
                        if resource_tracker.suspected_growth():
                            log.warning(
                                "Sustained VuNMix memory growth detected; "
                                "collect log/handle count for profiling"
                            )
                    except Exception as exc:
                        log.debug("Process memory measurement failed: %s", exc)
                    last_memory_report = now

                if (
                    not self._device_connected
                    or self._is_sleeping
                    or getattr(self, "_resume_recovering", False)
                ):
                    continue

                if now - last_time_sync >= 30.0:
                    dt = datetime.now()
                    self.serial.send_time_sync(dt.hour, dt.minute, dt.second)
                    last_time_sync = now

                if now - last_telemetry_sync >= 1.0:
                    try:
                        stats = self.system_monitor.get_pc_stats()
                        self.serial.send_pc_stats(stats)
                        media = self.media_service.get_current_media_info()
                        self.serial.send_media_info(media)
                    except Exception as exc:
                        log.warning("Failed to push telemetry: %s", exc)
                    last_telemetry_sync = now

                with self._state_lock:
                    current_mode = self._session_info.mode
                if current_mode in (
                    DisplayMode.MODE_SPLASH,
                    DisplayMode.MODE_HEALTH,
                ):
                    continue

                if now - last_full_refresh >= 10.0:
                    try:
                        def get_sig():
                            signature = []
                            for mode in (
                                DisplayMode.MODE_OUTPUT,
                                DisplayMode.MODE_INPUT,
                                DisplayMode.MODE_APPLICATION,
                            ):
                                signature.extend(
                                    (item.id, item.name, item.is_default)
                                    for item in protocol_sessions(self.audio, mode)
                                )
                            return signature

                        old_sig = get_sig()
                        self.audio.refresh()
                        if (stop is None or not stop.is_set()) and old_sig != get_sig():
                            log.info(
                                "Audio devices/apps changed in background. Pushing updated state."
                            )
                            self._push_updated_state()
                    except Exception as exc:
                        log.warning("Full audio refresh failed; keeping sync alive: %s", exc)
                    last_full_refresh = now
                    last_device_check = now
                    continue

                try:
                    if now - last_device_check >= 2.0:
                        last_device_check = now
                        if self.audio.check_system_changes():
                            log.info("System audio changes detected. Refreshing...")
                            self.audio.refresh()
                            if stop is None or not stop.is_set():
                                self._push_updated_state()
                            last_full_refresh = now
                            continue

                    if (stop is None or not stop.is_set()) and now - last_volume_sync >= 0.75:
                        last_volume_sync = now
                        self._sync_current_volume_once(stop)
                except Exception as exc:
                    log.debug("Sync error: %s", exc)
        finally:
            comtypes.CoUninitialize()

    @staticmethod
    def _peak_to_level(peak: float) -> int:
        """Map WASAPI peak to a calmer VU scale with useful headroom.

        The previous linear dB mapping put ordinary program audio around
        80-95%, so both the TFT meter and RGB bar lived near the end stop.
        Keep the same -60 dB..0 dB input window, then apply a square curve:
        typical peaks stay in the middle while true 0 dB peaks can still
        reach 100%.
        """
        if peak <= 0.001:
            return 0
        db = 20.0 * math.log10(min(1.0, peak))
        normalized = max(0.0, min(1.0, (db + 60.0) / 60.0))
        return max(0, min(100, round((normalized ** 2.0) * 100.0)))

    @staticmethod
    def _smooth_meter_level(shown: int, target: int) -> int:
        """Limit meter attack/release so short peaks do not flash full-scale."""
        shown = max(0, min(100, int(shown)))
        target = max(0, min(100, int(target)))
        if target > shown:
            return min(target, shown + 18)
        return max(target, shown - 5)

    def _meter_loop(self, stop=None):
        """Send smoothed live peak levels without blocking volume sync."""
        current_meter = None
        alternate_meter = None
        selection_key = None
        shown_current = 0
        shown_alternate = 0
        last_sent = (-1, -1)
        next_retry = 0.0

        comtypes.CoInitialize()
        try:
            while self._running and (stop is None or not stop.is_set()):
                if self._worker_wait(stop, 1.0 / 15.0):
                    break

                if (
                    not self._device_connected
                    or self._is_sleeping
                    or getattr(self, "_resume_recovering", False)
                    or self._session_info.mode
                    in (DisplayMode.MODE_SPLASH, DisplayMode.MODE_HEALTH)
                ):
                    self.audio.close_peak_meter(current_meter)
                    self.audio.close_peak_meter(alternate_meter)
                    current_meter = None
                    alternate_meter = None
                    if last_sent != (0, 0) and self.serial.is_connected:
                        self.serial.send_meter(MeterData())
                    last_sent = (0, 0)
                    shown_current = 0
                    shown_alternate = 0
                    selection_key = None
                    continue

                mode = self._session_info.mode
                current_idx = self._session_info.current
                items = protocol_sessions(self.audio, mode)
                alternate_idx = None
                if mode == DisplayMode.MODE_GAME:
                    alternate_idx = self._find_audio_item_index(
                        items,
                        self._sessions[SessionIndex.INDEX_ALTERNATE],
                    )

                current_item = items[current_idx] if 0 <= current_idx < len(items) else None
                alternate_item = items[alternate_idx] if alternate_idx is not None else None
                def identity(item):
                    return (getattr(item, "_device_id", ""), getattr(item, "_session_identifier", ""),
                            getattr(item, "id", None), getattr(item, "name", None))
                key = (mode, current_idx, alternate_idx, identity(current_item), identity(alternate_item))
                now = time.monotonic()
                if key != selection_key or (
                    current_meter is None and now >= next_retry
                ):
                    self.audio.close_peak_meter(current_meter)
                    self.audio.close_peak_meter(alternate_meter)
                    current_meter = None
                    alternate_meter = None
                    selection_key = key
                    next_retry = now + 1.0
                    try:
                        current_meter = self.audio.create_peak_meter(mode, current_idx, expected_item=current_item) if current_item is not None else None
                    except Exception:
                        current_meter = None
                    try:
                        alternate_meter = (
                            self.audio.create_peak_meter(mode, alternate_idx, expected_item=alternate_item)
                            if alternate_idx is not None
                            else None
                        )
                    except Exception:
                        alternate_meter = None

                try:
                    if mode == DisplayMode.MODE_GAME:
                        target_current = self._peak_to_level(
                            self.audio.read_peak_meter(current_meter)
                        )
                        target_alternate = self._peak_to_level(
                            self.audio.read_peak_meter(alternate_meter)
                        )
                    else:
                        peak_l, peak_r = self.audio.read_stereo_peak_meter(current_meter)
                        target_current = self._peak_to_level(peak_l)
                        target_alternate = self._peak_to_level(peak_r)
                except Exception:
                    self.audio.close_peak_meter(current_meter)
                    self.audio.close_peak_meter(alternate_meter)
                    current_meter = None
                    alternate_meter = None
                    next_retry = now + 1.0
                    target_current = 0
                    target_alternate = 0

                shown_current = self._smooth_meter_level(
                    shown_current,
                    target_current,
                )
                shown_alternate = self._smooth_meter_level(
                    shown_alternate,
                    target_alternate,
                )
                levels = (shown_current, shown_alternate)
                if (stop is None or not stop.is_set()) and levels != last_sent:
                    self.serial.send_meter(MeterData(*levels))
                    last_sent = levels
        finally:
            self.audio.close_peak_meter(current_meter)
            self.audio.close_peak_meter(alternate_meter)
            comtypes.CoUninitialize()
