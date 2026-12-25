"""Feed the released Python updater a snapshot of the two public records."""
import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from copy import deepcopy

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "desktop"))
from app_updater import AppUpdater, LATEST_RELEASE_API
from firmware_release import FirmwareReleaseClient
from audio_profile_service import AudioProfileService
from audio_automation_service import AudioAutomationService
from protocol import DisplayMode

pre, stable = json.loads(Path(__file__).with_name("releases.json").read_text())
client = AppUpdater("0.5.3")
def replay(data):
    def response(url):
        assert url == LATEST_RELEASE_API
        return json.dumps(data).encode()
    client._request = response
    return client.check_latest()
assert replay(stable) is None
print("PY latest", stable["tag_name"], "no candidate")
for tag, preview, expected in [
    ("desktop-v0.6.0", True, False), ("desktop-v0.6.0", False, False),
    ("v0.6.0", True, False), ("v0.6.0", False, True),
]:
    record = deepcopy(pre)
    for asset in record["assets"]:
        asset["browser_download_url"] = asset["browser_download_url"].replace(pre["tag_name"], tag)
    record.update(prerelease=preview, tag_name=tag)
    found = replay(record)
    print("PY candidate", tag, "preview", preview, "accepted", bool(found))
    assert bool(found) == expected
    if found:
        assert FirmwareReleaseClient().release_to_info(record) is None
        print("PY installer flags", AppUpdater.installer_command(Path(found.installer_name))[1:])
assert FirmwareReleaseClient().release_to_info(stable).version == "0.5.3"
class Audio:
    def __init__(self):
        self.writes = []
        self.apps = [SimpleNamespace(volume=50, is_muted=False, name="DiscordCanary", _process_id=453)]
        self.outputs = [SimpleNamespace(volume=50, is_muted=False, name="Speakers", _device_id="device1", is_default=True)]
    def get_sessions_for_mode(self, mode):
        return {DisplayMode.MODE_APPLICATION: self.apps,DisplayMode.MODE_OUTPUT:self.outputs}.get(mode, [])
    def set_volume(self, mode, index, volume, muted, expected_item):
        self.writes.append((int(mode),index,volume,muted))
        return True
with TemporaryDirectory() as d:
    audio = Audio()
    doc = Path(d, "profiles.json")
    doc.write_text(json.dumps({"version":1,"auto_switch_enabled":True,"hardware_mode_switch_enabled":True,"profiles":{
        "chat":{"triggers":{"running_apps":["discord"],"hardware_modes":[4]}, "apps":{"discord":36}, "output":{"volume":90}}
    }}))
    p = AudioProfileService(audio, str(doc))
    assert p.match_context(running_apps=["discord.exe"]) is None
    assert p.profile_for_hardware_mode(4) is None
    assert p.apply_profile("chat")
    assert any(row[2]==36 for row in audio.writes)
    print("PY v1 switches",p.auto_switch_enabled,p.hardware_mode_switch_enabled,"manual writes",audio.writes)
    rules = Path(d, "audio_automation.json")
    rules.write_text(json.dumps({"routing_rules":[{"app_pattern":"Discord","device_pattern":"Speakers"}]}))
    service = AudioAutomationService(audio,str(rules))
    events=[]
    route = SimpleNamespace(set_process_output=lambda *a: events.append(("set",*a)), clear_process_output=lambda pid: events.append(("clear",pid)))
    service.apply_routing_rules(route)
    service.set_routing_enabled(False)
    service.apply_routing_rules(route)
    assert [x[0] for x in events] == ["set","clear"]
    print("PY route cycle",events)
