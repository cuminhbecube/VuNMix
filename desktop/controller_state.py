"""Hardware-message handling and session-state push logic for VuNMix."""

from __future__ import annotations

import logging
import threading
from typing import Optional

from app_icon import app_icon_rgb565
from protocol import (
    protocol_sessions,
    Command,
    DisplayMode,
    MediaControlData,
    MeterData,
    ModeStates,
    SessionData,
    SessionIndex,
    SessionInfo,
    VolumeData,
    SESSION_COMMANDS,
    VOLUME_COMMANDS,
)


log = logging.getLogger(__name__)


class HardwareStateMixin:
    """Translate protocol messages into Windows audio state and vice versa."""

    def _begin_selection_transition(self):
        """Mark mode/current-session state as temporarily inconsistent."""
        with self._state_lock:
            self._selection_transitioning = True
            self._selection_epoch += 1

    def _end_selection_transition(self):
        with self._state_lock:
            self._selection_epoch += 1
            self._selection_transitioning = False

    def _on_hw_message(self, cmd: Command, payload: bytes):
        """Process a message received from hardware."""
        if cmd in (Command.UI_THEME, Command.UI_THEME_EXT):
            if len(payload) != (7 if cmd == Command.UI_THEME_EXT else 6):
                return
            if getattr(self, "theme_sync", None) is not None:
                self.theme_sync.handle_response(payload, self.serial.connection_generation)
        elif cmd == Command.SESSION_INFO:
            info = SessionInfo.unpack(payload)
            log.debug("HW→PC SESSION_INFO: mode=%s, current=%s", info.mode, info.current)
            self._handle_session_info_from_hw(info)

        elif cmd in SESSION_COMMANDS:
            idx = int(cmd) - int(Command.CURRENT_SESSION)
            session = SessionData.unpack(payload)
            log.debug("HW→PC %s: name=%s", cmd.name, session.name)
            with self._state_lock:
                self._sessions[idx] = session
                if idx == SessionIndex.INDEX_CURRENT:
                    self._selection_epoch += 1

        elif cmd in VOLUME_COMMANDS:
            idx = int(cmd) - int(Command.VOLUME_CURR_CHANGE)
            vol = VolumeData.unpack(payload)
            log.debug(
                "HW→PC %s: id=%s vol=%s muted=%s",
                cmd.name,
                vol.id,
                vol.volume,
                vol.is_muted,
            )
            # A VolumeData frame is an intent for one concrete protocol
            # session. Never overwrite the cached identity before validating
            # it: a delayed frame from another display mode must not be
            # reinterpreted as a master/input-device volume command.
            if self._apply_volume_to_windows(idx, vol):
                with self._state_lock:
                    self._sessions[idx].data = vol

        elif cmd == Command.MODE_STATES:
            self._mode_states = ModeStates.unpack(payload)
            log.debug("HW→PC MODE_STATES: %s", self._mode_states.states)
        elif cmd == Command.METER_LEVEL:
            self._meter_data = MeterData.unpack(payload)
        elif cmd == Command.MEDIA_CONTROL:
            ctrl = MediaControlData.unpack(payload)
            log.debug("HW→PC MEDIA_CONTROL: action=%s", ctrl.action)
            self.media_service.execute_control(ctrl.action)

    def _handle_session_info_from_hw(self, info: SessionInfo):
        """Hardware changed mode or navigated — send appropriate sessions."""
        self._begin_selection_transition()
        try:
            with self._state_lock:
                mode_changed = info.mode != self._session_info.mode

            # Device Health is rendered fully on firmware from local counters.
            # Do not echo mode state from the serial callback during transition.
            if info.mode == DisplayMode.MODE_HEALTH:
                info.current = 0
                with self._state_lock:
                    self._session_info = info
                return

            if mode_changed:
                items = protocol_sessions(self.audio, info.mode)
                info.current = self._preferred_index(info.mode, items, info.current)
                self.serial.send_session_info(info)

            with self._state_lock:
                self._session_info = info
            self._push_sessions_for_mode(info.mode, info.current)
        finally:
            self._end_selection_transition()

    def _resolve_volume_target(
        self,
        session_idx: int,
        vol: VolumeData,
    ):
        """Resolve a hardware volume intent only when its session ID is current.

        Protocol v1 already carries a non-zero, globally unique 7-bit session
        ID in VolumeData. Mode transitions can race queued USB frames, so the
        numeric CURRENT slot alone is not a safe Windows-audio target.
        """
        with self._state_lock:
            if self._selection_transitioning:
                log.debug("Dropped volume frame during selection transition")
                return None
            epoch = self._selection_epoch
            mode = self._session_info.mode
            if session_idx == SessionIndex.INDEX_CURRENT:
                expected = self._sessions[SessionIndex.INDEX_CURRENT]
            elif session_idx == SessionIndex.INDEX_ALTERNATE:
                if mode != DisplayMode.MODE_GAME:
                    return None
                expected = self._sessions[SessionIndex.INDEX_ALTERNATE]
            else:
                return None
            expected_id = int(expected.data.id)
            expected_name = expected.name

        if mode == DisplayMode.MODE_HEALTH:
            return None

        if not expected_name or expected_id <= 0 or int(vol.id) != expected_id:
            log.warning(
                "Dropped stale volume frame: mode=%s slot=%s frame_id=%s expected_id=%s expected=%s",
                mode,
                session_idx,
                vol.id,
                expected_id,
                expected_name or "<none>",
            )
            return None

        items = protocol_sessions(self.audio, mode)
        expected_snapshot = SessionData(
            name=expected_name,
            data=VolumeData(id=expected_id),
        )
        win_idx = self._find_audio_item_index(items, expected_snapshot)
        if win_idx is None or not (0 <= win_idx < len(items)):
            log.warning(
                "Dropped volume frame for missing audio target: mode=%s id=%s name=%s",
                mode,
                vol.id,
                expected_name,
            )
            return None

        target_snapshot = items[win_idx].to_session_data()
        if (
            int(target_snapshot.data.id) != int(vol.id)
            or target_snapshot.name != expected_name
        ):
            log.warning(
                "Dropped volume frame after target changed: mode=%s id=%s cached=%s current=%s",
                mode,
                vol.id,
                expected_name,
                target_snapshot.name,
            )
            return None

        # Revalidate after Windows enumeration. The mode/session could have
        # changed while the COM/audio lookup was in progress.
        with self._state_lock:
            current = self._sessions[session_idx]
            if (
                self._selection_transitioning
                or self._selection_epoch != epoch
                or self._session_info.mode != mode
                or int(current.data.id) != expected_id
                or current.name != expected_name
            ):
                log.warning(
                    "Dropped volume frame because selection changed during resolve"
                )
                return None

        return mode, items, win_idx

    def _apply_volume_to_windows(self, session_idx: int, vol: VolumeData) -> bool:
        """Apply a validated volume change from the hardware knob to Windows."""
        resolved = self._resolve_volume_target(session_idx, vol)
        if resolved is None:
            return False

        mode, items, win_idx = resolved
        if self.audio.set_volume(
            mode, win_idx, vol.volume, vol.is_muted, expected_item=items[win_idx]
        ) is False:
            return False
        log.info(
            "Applied vol=%s%% muted=%s to %s",
            vol.volume,
            vol.is_muted,
            items[win_idx].name,
        )

        if vol.is_default and not items[win_idx].is_default:
            self.audio.set_default_device(mode, win_idx, expected_item=items[win_idx])
            self._handle_session_info_from_hw(self._session_info)

        return True

    def _find_audio_item_index(self, items, session: SessionData) -> Optional[int]:
        """Find the Windows audio item represented by a firmware snapshot."""
        target_id = session.data.id
        target_name = session.name
        for i, item in enumerate(items):
            item_session = item.to_session_data()
            if item_session.data.id == target_id and item_session.name == target_name:
                return i
        for i, item in enumerate(items):
            if item.to_session_data().data.id == target_id:
                return i
        return None

    @staticmethod
    def _preferred_index(mode: int, items, fallback: int = 0) -> int:
        """Choose the Windows default endpoint, or a safe existing index."""
        if not items:
            return 0

        if mode in (DisplayMode.MODE_OUTPUT, DisplayMode.MODE_INPUT):
            default_idx = next(
                (idx for idx, item in enumerate(items) if item.is_default),
                None,
            )
            if default_idx is not None:
                return default_idx

        return max(0, min(int(fallback), len(items) - 1))

    def _push_full_state(self, mode: int) -> bool:
        """Send complete state for a display mode to hardware.

        Return False when any required protocol frame could not be written.
        Handshake/resume callers use this to avoid exposing Connected after a
        partial initial-state transfer.
        """
        self._begin_selection_transition()
        try:
            n_output = self.audio.get_session_count(DisplayMode.MODE_OUTPUT)
            n_input = self.audio.get_session_count(DisplayMode.MODE_INPUT)
            n_app = self.audio.get_session_count(DisplayMode.MODE_APPLICATION)
            if mode == DisplayMode.MODE_HEALTH:
                with self._state_lock:
                    self._session_info = SessionInfo(
                        mode=mode,
                        current=0,
                        sessions=[max(n_output, 1), max(n_input, 1), max(n_app, 1)],
                    )
                    self._mode_states = ModeStates(states=[0, 1, 1, 0, 0, 0])
                return bool(
                    self.serial.send_session_info(self._session_info)
                    and self.serial.send_mode_states(self._mode_states)
                )

            items = protocol_sessions(self.audio, mode)
            current_idx = self._preferred_index(mode, items)

            with self._state_lock:
                self._session_info = SessionInfo(
                    mode=mode,
                    current=current_idx,
                    sessions=[max(n_output, 1), max(n_input, 1), max(n_app, 1)],
                )
                self._mode_states = ModeStates(states=[0, 1, 1, 0, 0, 0])

            if not self.serial.send_session_info(self._session_info):
                return False
            if not self.serial.send_mode_states(self._mode_states):
                return False
            return self._push_sessions_for_mode(mode, current_idx)
        finally:
            self._end_selection_transition()

    def _push_updated_state(self) -> bool:
        """Re-push state after a refresh, preserving current item if possible."""
        self._begin_selection_transition()
        try:
            with self._state_lock:
                mode = self._session_info.mode
            if mode == DisplayMode.MODE_HEALTH:
                n_output = self.audio.get_session_count(DisplayMode.MODE_OUTPUT)
                n_input = self.audio.get_session_count(DisplayMode.MODE_INPUT)
                n_app = self.audio.get_session_count(DisplayMode.MODE_APPLICATION)
                with self._state_lock:
                    self._session_info.current = 0
                    self._session_info.sessions = [
                        max(n_output, 1),
                        max(n_input, 1),
                        max(n_app, 1),
                    ]
                return bool(
                    self.serial.send_session_info(self._session_info)
                    and self.serial.send_mode_states(self._mode_states)
                )

            items = protocol_sessions(self.audio, mode)
            n_output = self.audio.get_session_count(DisplayMode.MODE_OUTPUT)
            n_input = self.audio.get_session_count(DisplayMode.MODE_INPUT)
            n_app = self.audio.get_session_count(DisplayMode.MODE_APPLICATION)

            with self._state_lock:
                current_idx = self._session_info.current
                selected_snapshot = self._sessions[SessionIndex.INDEX_CURRENT]
            matched_idx = (
                self._find_audio_item_index(items, selected_snapshot)
                if selected_snapshot.name
                else None
            )
            if matched_idx is not None:
                current_idx = matched_idx
            elif items and current_idx >= len(items):
                current_idx = len(items) - 1
            elif not items:
                current_idx = 0

            with self._state_lock:
                self._session_info.sessions = [
                    max(n_output, 1),
                    max(n_input, 1),
                    max(n_app, 1),
                ]
                self._session_info.current = current_idx

            if not self.serial.send_session_info(self._session_info):
                return False
            if not self.serial.send_mode_states(self._mode_states):
                return False
            return self._push_sessions_for_mode(mode, current_idx)
        finally:
            self._end_selection_transition()

    def _push_sessions_for_mode(self, mode: int, current_idx: int) -> bool:
        """Send current/previous/next sessions for a mode."""
        if mode == DisplayMode.MODE_HEALTH:
            return True

        items = protocol_sessions(self.audio, mode)
        if not items:
            empty = SessionData(name="No sessions")
            with self._state_lock:
                self._sessions[SessionIndex.INDEX_CURRENT] = empty
            return bool(self.serial.send_session(Command.CURRENT_SESSION, empty))

        count = len(items)
        current_idx %= count

        cur = items[current_idx].to_session_data()
        with self._state_lock:
            self._sessions[SessionIndex.INDEX_CURRENT] = cur
        if not self.serial.send_session(Command.CURRENT_SESSION, cur):
            return False
        self._send_app_icon_if_needed(mode, items[current_idx])

        if count > 1:
            prev_idx = (current_idx - 1) % count
            prev = items[prev_idx].to_session_data()
            with self._state_lock:
                self._sessions[SessionIndex.INDEX_PREVIOUS] = prev
            if not self.serial.send_session(Command.PREVIOUS_SESSION, prev):
                return False
            self._send_app_icon_if_needed(mode, items[prev_idx])

            next_idx = (current_idx + 1) % count
            nxt = items[next_idx].to_session_data()
            with self._state_lock:
                self._sessions[SessionIndex.INDEX_NEXT] = nxt
            if not self.serial.send_session(Command.NEXT_SESSION, nxt):
                return False
            self._send_app_icon_if_needed(mode, items[next_idx])

        return True

    def _remember_sent_icon(self, app_id):
        order = getattr(self, "_sent_icon_order", None)
        if order is None:
            order = self._sent_icon_order = []
        if not self._sent_icon_ids:
            order.clear()
        if app_id in self._sent_icon_ids:
            return
        self._sent_icon_ids.add(app_id)
        order.append(app_id)
        if len(order) > 8:
            evicted = order.pop(0)
            self._sent_icon_ids.discard(evicted)
            if evicted == getattr(self, "_last_artwork_target", 0):
                self._last_artwork_key = ""

    def _clear_sent_icons(self):
        self._sent_icon_ids.clear()
        getattr(self, "_sent_icon_order", []).clear()
        if hasattr(self, "_last_artwork_key"):
            self._last_artwork_key = ""

    def _send_cached_icon(self, app_id, data, *, only_if_missing=False):
        lock = getattr(self, "_icon_cache_lock", None)
        if lock is None:
            lock = self._icon_cache_lock = threading.RLock()
        # Include bookkeeping in the serialized wire transaction, so artwork
        # and normal icon senders cannot disagree about FIFO insertion order.
        with lock:
            if only_if_missing and app_id in self._sent_icon_ids:
                return True
            if not self.serial.send_app_icon(app_id, data):
                return False
            self._remember_sent_icon(app_id)
            return True

    def _send_app_icon_if_needed(self, mode: int, item):
        if mode not in (DisplayMode.MODE_APPLICATION, DisplayMode.MODE_GAME):
            return
        if item.id <= 0 or item.id in self._sent_icon_ids:
            return
        try:
            data = app_icon_rgb565(item.name, getattr(item, "_process_path", ""))
            self._send_cached_icon(item.id, data, only_if_missing=True)
        except Exception:
            log.debug("Failed to send app icon for %s", item.name, exc_info=True)
