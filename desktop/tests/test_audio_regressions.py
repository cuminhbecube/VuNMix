"""Regression coverage for delayed UI actions, ambiguous sessions and wire limits."""
import sys
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from audio_service import AudioItem, AudioService, AudioUtilities
from fluent_audio import AudioActionDispatcher, AudioIntent
from protocol import DisplayMode as Mode, protocol_sessions


class AudioRegressions(unittest.TestCase):
    def test_delayed_slider_does_not_unmute(self):
        audio = AudioService()
        endpoint = Mock()
        audio._endpoint_volume = lambda _: endpoint
        queue = AudioActionDispatcher(audio)
        self.addCleanup(queue.close)
        for mode, attr in ((Mode.MODE_OUTPUT, "_output_devices"), (Mode.MODE_INPUT, "_input_devices")):
            endpoint.reset_mock()
            item = AudioItem(1, "Endpoint", 40, False, _device_id="endpoint")
            setattr(audio, attr, [item])
            queue.submit(AudioIntent("mute", mode, 0, item, muted=True))
            queue.submit(AudioIntent("level", mode, 0, item, volume=72))
            queue._queue.join()
            endpoint.SetMute.assert_called_once_with(True, None)
            endpoint.SetMasterVolumeLevelScalar.assert_called_once_with(0.72, None)
            self.assertEqual((item.volume, item.is_muted), (72, True))

    def test_app_mute_and_level_can_arrive_in_either_order(self):
        audio = AudioService()
        item = AudioItem(1, "Player", 40, False, _process_id=81, _session_identifier="player-1")
        audio._app_sessions = [item]
        native = Mock(InstanceIdentifier="player-1")
        mode = Mode.MODE_APPLICATION
        with patch.object(AudioUtilities, "GetAllSessions", return_value=[native]):
            for muted_first in (True, False):
                queue = AudioActionDispatcher(audio)
                self.addCleanup(queue.close)
                native.reset_mock()
                mute = AudioIntent("mute", mode, 0, item, muted=True)
                level = AudioIntent("level", mode, 0, item, volume=72)
                for intent in ((mute, level) if muted_first else (level, mute)):
                    queue.submit(intent)
                queue._queue.join()
                native.SimpleAudioVolume.SetMasterVolume.assert_called_once_with(0.72, None)
                native.SimpleAudioVolume.SetMute.assert_called_once_with(True, None)
                self.assertEqual((item.volume, item.is_muted), (72, True))

    def test_no_fallback_writes_on_ambiguous_pid(self):
        audio = AudioService()
        process = SimpleNamespace(name=lambda: "Player.exe", exe=lambda: "C:/Player.exe")
        sessions = [SimpleNamespace(Process=process, ProcessId=111, SimpleAudioVolume=Mock())
                    for _ in range(2)]
        for session, level in zip(sessions, (0.20, 0.65)):
            session.SimpleAudioVolume.GetMasterVolume.return_value = level
            session.SimpleAudioVolume.GetMute.return_value = False
        with patch.object(AudioUtilities, "GetAllSessions", return_value=sessions):
            audio._refresh_app_sessions()
            mode = Mode.MODE_APPLICATION
            items = audio.get_sessions_for_mode(mode)
            self.assertEqual(len(items), 2)
            self.assertFalse(audio.set_volume(mode, 1, 37, False, expected_item=items[1]))
            self.assertFalse(audio.set_mute(mode, 1, True, expected_item=items[1]))
            self.assertIsNone(audio.read_current_volume(mode, 1, expected_item=items[1]))
            self.assertIsNone(audio.create_peak_meter(mode, 1, expected_item=items[1]))
            self.assertEqual(protocol_sessions(audio, mode), [])
            for session in sessions:
                session.SimpleAudioVolume.SetMasterVolume.assert_not_called()
                session.SimpleAudioVolume.SetMute.assert_not_called()

    def test_protocol_id_capacity(self):
        audio = AudioService()
        for count in (126, 127, 128, 127, 128):
            items = [AudioItem(0, str(i), 50, False, _session_identifier=str(i)) for i in range(count)]
            audio._assign_protocol_ids(items, lambda item: item._session_identifier)
            audio._app_sessions = items
            for mode in (Mode.MODE_APPLICATION, Mode.MODE_GAME):
                ids = [item.id for item in protocol_sessions(audio, mode)]
                self.assertEqual(len(items), count)
                self.assertEqual(len(ids), min(count, 127))
                self.assertEqual(len(ids), len(set(ids)))
                self.assertTrue(all(1 <= key <= 127 for key in ids))
                self.assertEqual(audio.get_session_count(mode), len(ids))
