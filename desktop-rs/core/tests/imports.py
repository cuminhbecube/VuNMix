"""Test import using isolated per-case directories and the release portable EXE."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[3]
sys.path.insert(0,str(root/"desktop"))
from config import AppConfig
from audio_profile_service import AudioProfileService
from audio_automation_service import AudioAutomationService
if os.environ.get("RUNNER_ENVIRONMENT")!="github-hosted":
    raise SystemExit("Requires hosted Windows")
exe=root/"desktop-rs"/"bundle"/"VuNMix.exe"
cases = {
    "standard": ("config", '{"com_port":"COM7","settings":{"clock_style":15}}'),
    "bad-range": ("config",'{"update_interval_ms":4}'),
    "bad-config":("config", '{"com_port":'),
    "partial-rules": ("audio_automation", '{"routing_rules":[]}'),
    "bad-rules": ("audio_automation", '{'),
    "bad-profiles": ("profiles", '{'),
    "old-profiles":("profiles", '{"version":1,"auto_switch_enabled":true,"hardware_mode_switch_enabled":true,"profiles":{}}'),
    "valid-rules":("audio_automation",'{"routing_rules":[],"ducking_rules":[]}'),
}
for label,(name,text) in cases.items():
    with tempfile.TemporaryDirectory() as td:
        data=Path(td)/"VuNMix"
        data.mkdir()
        path=data/f"{name}.json"
        path.write_text(text)
        if name=="config":
            p=AppConfig.load(str(path))
            print("CHECK",label,"python interval",p.update_interval_ms)
        elif name=="profiles":
            p=AudioProfileService(None,str(path))
            print("CHECK",label,"python auto",p.auto_switch_enabled)
        else:
            p=AudioAutomationService(None,str(path))
        # Give Rust the very same original bytes in an isolated tree.
        path.write_text(text)
        r=subprocess.run([str(exe),"--smoke-test"],cwd=td,timeout=60,
                         env=dict(os.environ,LOCALAPPDATA=td))
        print("CASE",label,"Python=opened","RustExit",r.returncode,"originalIntact",path.read_text()==text)
        if r.returncode:
            print("CAUSE",(data/"rust-preview"/"vunmix.log").read_text().splitlines()[-1])
        elif label=="old-profiles":
            print("CHECK",label,"Rust auto",json.loads((data/"rust-preview"/path.name).read_text())["auto_switch_enabled"])
        assert r.returncode==0, label
        if label=="old-profiles":
            new=json.loads((data/"rust-preview"/path.name).read_text())
            assert not new["auto_switch_enabled"] and not new["hardware_mode_switch_enabled"]
        if label=="bad-range":
            assert json.loads((data/"rust-preview"/path.name).read_text())["update_interval_ms"]==50
        if label in ("bad-config","bad-rules","bad-profiles"):
            assert any(p.read_text()==text for p in (data/"rust-preview"/"backups").glob("*"))
        assert path.read_text()==text
