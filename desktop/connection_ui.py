"""Connection-aware GUI wrappers for VuNMix.

Kept separate from the legacy gui.py while the desktop UI is still monolithic.
Issue #10 will eventually fold this back into the refactored views.
"""

import logging

from build_info import APP_VERSION
from gui import SettingsDialog, TrayApp, create_tray_icon
import fluent_theme as style
from media_service import (
    MEDIA_ACTION_NEXT,
    MEDIA_ACTION_PLAY_PAUSE,
    MEDIA_ACTION_PREVIOUS,
)


log = logging.getLogger(__name__)


class ConnectionSettingsDialog(SettingsDialog):
    """Show discovery/reconnect state instead of a binary Connect label."""

    def _update_status_loop(self):
        if not self._window or not self._window.winfo_exists():
            return

        connected = bool(self.controller._device_connected)
        serial_service = self.controller.serial

        firmware_busy = bool(
            self.controller.firmware_updating or self._firmware_release_loading
        )

        if firmware_busy:
            text = "FW Update..."
        elif connected:
            text = "Disconnect"
        else:
            status = (getattr(serial_service, "status", "") or "").lower()
            if "protocol mismatch" in status:
                text = "P mismatch"
            elif serial_service.is_connected or "verifying" in status:
                text = "Verify..."
            elif "connecting" in status:
                text = "Connecting"
            elif "search" in status or "waiting" in status:
                text = "Searching"
            else:
                text = "Connect"

        self.btn_toggle_conn.configure(
            text=text,
            fg_color=style.INPUT,
            hover_color=style.CARD_HOVER,
            text_color=style.MUTED if firmware_busy else style.TEXT if connected else style.ACCENT,
            state="disabled" if self.controller.firmware_updating else "normal",
        )

        active_port = getattr(serial_service, "port", "")
        if (connected and getattr(self, "_com_selection_pending", False)
                and active_port == self.config.com_port == self._com_var.get()):
            self._com_selection_pending = False
        if (active_port and hasattr(self, "_com_var")
                and not getattr(self, "_com_selection_pending", False)):
            self._com_var.set(active_port)

        if hasattr(self, "btn_firmware"):
            firmware_ready = (
                self.controller.can_update_firmware
                and not self._firmware_release_loading
            )
            state = "normal" if firmware_ready else "disabled"
            self.btn_firmware.configure(state=state)
            if hasattr(self, "btn_firmware_versions"):
                self.btn_firmware_versions.configure(state=state)

            if (
                not self.controller.firmware_updating
                and not self._firmware_release_loading
                and hasattr(self, "_firmware_status_var")
                and (
                    self._firmware_status_var.get() == "Ready"
                    or self._firmware_status_var.get().startswith("FW ")
                )
            ):
                current_fw = getattr(self.controller, "firmware_version", "unknown")
                self._firmware_status_var.set(
                    f"FW {current_fw} · PC {APP_VERSION}"
                )

        self._refresh_control_center()
        self._window.after(500, self._update_status_loop)


class ConnectionTrayApp(TrayApp):
    """Tray app with profiles, routing, media, diagnostics and OBS controls."""

    def _create_settings_dialog(self):
        return ConnectionSettingsDialog(
            self.config,
            self.controller,
            on_save=self._on_settings_saved,
            on_close=self._on_settings_closed,
            on_check_app_update=self._request_app_update_check,
            on_install_app_update=self._start_app_update_install,
        )

    def run(self):
        import pystray
        from pystray import Menu, MenuItem

        is_conn = bool(self.controller._device_connected)
        icon_image = create_tray_icon(is_conn)
        status_text = (
            f"VuNMix {APP_VERSION} - "
            f"{'Connected' if is_conn else 'Disconnected'}"
        )

        def make_profile_action(profile_name):
            def apply(icon, item):
                apply_fn = getattr(self.controller, "apply_profile", None)
                if apply_fn:
                    apply_fn(profile_name, source="tray")
                else:
                    self.controller.preset_service.apply_preset(profile_name)
                if self._icon is not None:
                    self._icon.update_menu()
            return apply

        profile_items = [
            MenuItem(name, make_profile_action(name))
            for name in self.controller.preset_service.get_preset_names()
        ]
        profile_items.extend([
            Menu.SEPARATOR,
            MenuItem(
                lambda item: (
                    f"Active: {getattr(self.controller, 'active_profile', '') or 'none'}"
                ),
                None,
                enabled=False,
            ),
            MenuItem(
                "Automatic switching",
                self._on_toggle_auto_profiles,
                checked=lambda item: bool(
                    getattr(self.controller, "auto_profile_switching", False)
                ),
                enabled=lambda item: hasattr(self.controller, "toggle_auto_profile_switching"),
            ),
            MenuItem(
                "Next profile",
                self._on_cycle_profile,
                enabled=lambda item: hasattr(self.controller, "cycle_profile"),
            ),
        ])

        automation_menu = Menu(
            MenuItem(
                lambda item: self._routing_status_label(),
                None,
                enabled=False,
            ),
            MenuItem(
                "Application routing",
                self._on_toggle_routing,
                checked=lambda item: bool(getattr(self.controller, "routing_enabled", False)),
                enabled=lambda item: bool(getattr(self.controller, "routing_supported", False)),
            ),
            Menu.SEPARATOR,
            MenuItem(
                lambda item: self._ducking_status_label(),
                None,
                enabled=False,
            ),
            MenuItem(
                "Audio ducking",
                self._on_toggle_ducking,
                checked=lambda item: bool(getattr(self.controller, "ducking_enabled", False)),
                enabled=lambda item: hasattr(self.controller, "toggle_ducking"),
            ),
            Menu.SEPARATOR,
            MenuItem(
                "Open automation rules",
                self._on_open_audio_automation,
                enabled=lambda item: hasattr(self.controller, "open_audio_automation_config"),
            ),
        )

        media_menu = Menu(
            MenuItem(lambda item: self._media_track_label(), None, enabled=False),
            MenuItem(lambda item: self._media_timeline_label(), None, enabled=False),
            Menu.SEPARATOR,
            MenuItem("Previous", self._on_media_previous),
            MenuItem(
                lambda item: (
                    "Pause" if self.controller.media_service.cached_snapshot().info.is_playing
                    else "Play"
                ),
                self._on_media_play_pause,
            ),
            MenuItem("Next", self._on_media_next),
            Menu.SEPARATOR,
            MenuItem(lambda item: self._media_artwork_label(), None, enabled=False),
        )

        obs = self.controller.obs_service
        obs_menu = Menu(
            MenuItem(
                lambda item: (
                    f"OBS: {obs.current_scene or 'Connected'}"
                    if obs.is_connected
                    else "OBS: Disconnected"
                ),
                None,
                enabled=False,
            ),
            Menu.SEPARATOR,
            MenuItem(
                lambda item: "Stop streaming" if obs.is_streaming else "Start streaming",
                self._on_obs_toggle_stream,
                enabled=lambda item: obs.is_connected,
            ),
            MenuItem(
                lambda item: "Stop recording" if obs.is_recording else "Start recording",
                self._on_obs_toggle_record,
                enabled=lambda item: obs.is_connected,
            ),
            Menu.SEPARATOR,
            MenuItem(
                lambda item: (
                    "Unmute Mic"
                    if obs.input_mutes.get(obs.mic_input, False)
                    else "Mute Mic"
                ),
                self._on_obs_toggle_mic,
                enabled=lambda item: obs.is_connected,
            ),
            MenuItem(
                lambda item: (
                    "Unmute Desktop"
                    if obs.input_mutes.get(obs.desktop_input, False)
                    else "Mute Desktop"
                ),
                self._on_obs_toggle_desktop,
                enabled=lambda item: obs.is_connected,
            ),
            Menu.SEPARATOR,
            MenuItem(
                "Next scene",
                self._on_obs_next_scene,
                enabled=lambda item: obs.is_connected and len(obs.scenes) > 1,
            ),
            MenuItem(
                lambda item: self._obs_stats_label(),
                None,
                enabled=False,
            ),
        )

        menu = Menu(
            MenuItem(f"VuNMix {APP_VERSION}", None, enabled=False),
            Menu.SEPARATOR,
            MenuItem(
                lambda item: (
                    "Status: Connected"
                    if self.controller._device_connected
                    else f"Status: {self.controller.serial.status}"
                ),
                None,
                enabled=False,
            ),
            Menu.SEPARATOR,
            MenuItem("🎵 Audio Profiles", Menu(*profile_items)),
            MenuItem("🎚 Audio Automation", automation_menu),
            MenuItem("⏯ Media", media_menu),
            MenuItem("🎥 OBS Studio", obs_menu),
            Menu.SEPARATOR,
            MenuItem("Settings", self._on_settings, default=True),
            MenuItem("Check app update", self._on_check_app_update),
            MenuItem("Reconnect", self._on_reconnect),
            Menu.SEPARATOR,
            MenuItem("Copy diagnostics", self._on_copy_diagnostics),
            MenuItem("Open log folder", self._on_open_log_folder),
            Menu.SEPARATOR,
            MenuItem("Exit", self._on_exit),
        )

        dialog = self._ensure_settings_dialog()
        dialog.initialize()

        self._icon = pystray.Icon("VuNMix", icon_image, status_text, menu)
        self.controller.on_connection_changed = self._on_connection_status
        obs.set_state_callback(lambda state: self._on_obs_state_changed())

        if self.controller._device_connected:
            self._on_connection_status(True)
            self._on_device_ready()

        self._icon.run_detached()
        self._start_app_update_watcher()
        dialog.run_loop()

    def _routing_status_label(self):
        status = getattr(self.controller, "routing_status", None)
        return status() if status else "Routing unavailable"

    def _ducking_status_label(self):
        status = getattr(self.controller, "ducking_status", None)
        return status() if status else "Ducking unavailable"

    def _on_toggle_routing(self, icon, item):
        try:
            self.controller.toggle_routing()
            if self._icon is not None:
                self._icon.update_menu()
        except Exception:
            log.exception("Failed to toggle application routing")

    def _on_toggle_ducking(self, icon, item):
        try:
            self.controller.toggle_ducking()
            if self._icon is not None:
                self._icon.update_menu()
        except Exception:
            log.exception("Failed to toggle audio ducking")

    def _on_open_audio_automation(self, icon, item):
        try:
            self.controller.open_audio_automation_config()
        except Exception:
            log.exception("Failed to open audio automation rules")

    @staticmethod
    def _format_time(seconds: int) -> str:
        seconds = max(0, int(seconds or 0))
        minutes, seconds = divmod(seconds, 60)
        hours, minutes = divmod(minutes, 60)
        if hours:
            return f"{hours}:{minutes:02d}:{seconds:02d}"
        return f"{minutes}:{seconds:02d}"

    def _media_track_label(self):
        snapshot = self.controller.media_service.cached_snapshot()
        info = snapshot.info
        if not info.title and not info.artist:
            return "Now playing: unavailable"
        if info.artist and info.title:
            return f"{info.artist} — {info.title}"
        return info.title or info.artist

    def _media_timeline_label(self):
        info = self.controller.media_service.cached_snapshot().info
        if not info.duration_sec:
            return "Timeline: --:--"
        state = "▶" if info.is_playing else "⏸"
        return (
            f"{state} {self._format_time(info.position_sec)} / "
            f"{self._format_time(info.duration_sec)}"
        )

    def _media_artwork_label(self):
        status = getattr(self.controller, "media_artwork_status", None)
        return status() if status else "artwork: disabled"

    def _run_media_action(self, label, action):
        def worker():
            try:
                handled = self.controller.media_service.execute_control(action)
                if handled:
                    self.controller.media_service.get_current_snapshot(force=True)
                    log.info("Media action completed: %s", label)
                else:
                    log.warning("Media action was not handled: %s", label)
            except Exception:
                log.exception("Media action failed: %s", label)
            finally:
                self._dispatch_ui(self._safe_update_menu)

        import threading

        threading.Thread(
            target=worker,
            daemon=True,
            name=f"MediaTray-{label}",
        ).start()

    def _on_media_previous(self, icon, item):
        self._run_media_action("previous", MEDIA_ACTION_PREVIOUS)

    def _on_media_play_pause(self, icon, item):
        self._run_media_action("play-pause", MEDIA_ACTION_PLAY_PAUSE)

    def _on_media_next(self, icon, item):
        self._run_media_action("next", MEDIA_ACTION_NEXT)

    def _on_toggle_auto_profiles(self, icon, item):
        try:
            self.controller.toggle_auto_profile_switching()
            if self._icon is not None:
                self._icon.update_menu()
        except Exception:
            log.exception("Failed to toggle automatic profile switching")

    def _on_cycle_profile(self, icon, item):
        try:
            self.controller.cycle_profile(source="tray")
            if self._icon is not None:
                self._icon.update_menu()
        except Exception:
            log.exception("Failed to cycle audio profile")

    def _safe_update_menu(self):
        if self._icon is not None:
            try:
                self._icon.update_menu()
            except Exception as exc:
                log.debug("Failed to refresh tray menu: %s", exc)

    def _on_connection_status(self, connected: bool):
        log.info(
            "Tray connection state changed: %s",
            "connected" if connected else "disconnected",
        )

        def apply():
            if self._icon is not None:
                try:
                    self._icon.icon = create_tray_icon(connected)
                    self._icon.title = (
                        f"VuNMix {APP_VERSION} - "
                        f"{'Connected' if connected else 'Disconnected'}"
                    )
                    self._icon.update_menu()
                except Exception as exc:
                    log.warning("Failed to update tray icon state: %s", exc)

        self._dispatch_ui(apply)

    def _on_obs_state_changed(self):
        self._dispatch_ui(self._safe_update_menu)

    def _obs_stats_label(self):
        obs = self.controller.obs_service
        if not obs.is_connected:
            return "Stream stats: unavailable"
        if not obs.is_streaming:
            return "Stream stats: idle"
        timecode = obs.stream_timecode or "running"
        if obs.total_frames:
            return f"{timecode} · dropped {obs.dropped_frames}/{obs.total_frames}"
        return timecode

    def _run_obs_action(self, label, action):
        def worker():
            try:
                action()
                log.info("OBS action completed: %s", label)
            except Exception:
                log.exception("OBS action failed: %s", label)
            finally:
                self._dispatch_ui(self._safe_update_menu)

        import threading

        threading.Thread(
            target=worker,
            daemon=True,
            name=f"ObsTray-{label}",
        ).start()

    def _on_obs_toggle_stream(self, icon, item):
        self._run_obs_action("toggle-stream", self.controller.obs_service.toggle_streaming)

    def _on_obs_toggle_record(self, icon, item):
        self._run_obs_action("toggle-record", self.controller.obs_service.toggle_recording)

    def _on_obs_toggle_mic(self, icon, item):
        obs = self.controller.obs_service
        self._run_obs_action("toggle-mic", lambda: obs.toggle_input_mute(obs.mic_input))

    def _on_obs_toggle_desktop(self, icon, item):
        obs = self.controller.obs_service
        self._run_obs_action(
            "toggle-desktop",
            lambda: obs.toggle_input_mute(obs.desktop_input),
        )

    def _on_obs_next_scene(self, icon, item):
        obs = self.controller.obs_service
        scenes = list(obs.scenes)
        if len(scenes) < 2:
            return
        try:
            current_index = scenes.index(obs.current_scene)
        except ValueError:
            current_index = -1
        next_scene = scenes[(current_index + 1) % len(scenes)]
        self._run_obs_action("next-scene", lambda: obs.switch_scene(next_scene))

    def _on_copy_diagnostics(self, icon, item):
        try:
            import win32clipboard

            report = self.controller.diagnostic_report()
            win32clipboard.OpenClipboard()
            try:
                win32clipboard.EmptyClipboard()
                win32clipboard.SetClipboardText(report, win32clipboard.CF_UNICODETEXT)
            finally:
                win32clipboard.CloseClipboard()
            log.info("Diagnostic report copied to clipboard")
        except Exception:
            log.exception("Failed to copy diagnostic report")

    def _on_open_log_folder(self, icon, item):
        try:
            self.controller.open_log_folder()
        except Exception:
            log.exception("Failed to open VuNMix log folder")

    def _on_settings(self, icon, item):
        if self._settings_open:
            return
        self._settings_open = True
        self._ensure_settings_dialog().show()
