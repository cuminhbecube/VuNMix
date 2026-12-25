"""Exercise the original 0.5.3 update client against staged files or the public feed."""
from pathlib import Path
import hashlib
import os
import io
import json
import sys
import tempfile
from unittest.mock import patch

root = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(root / "desktop"))
import app_updater
from firmware_release import FirmwareReleaseClient

dist = root / "desktop-rs" / "dist"
tag = "v0.6.2"
name = "VuNMix-Windows-Setup-0.6.2.exe"
live = "--live" in sys.argv
client = app_updater.AppUpdater("0.5.3", timeout=70)
if not live:
    feed = dict(tag_name=tag, prerelease=False, draft=False, assets=[
        dict(name=p.name, browser_download_url=app_updater.RELEASE_DOWNLOAD_PREFIX+tag+"/"+p.name)
        for p in dist.iterdir()
    ])
    (dist.parent / "candidate.json").write_text(json.dumps([feed]))
    def get(url):
        if url == app_updater.LATEST_RELEASE_API:
            return json.dumps(feed).encode()
        return (dist / url.split("/")[-1]).read_bytes()
    client._request = get
else:
    feed = json.loads(client._request(app_updater.LATEST_RELEASE_API))
    assert not feed["draft"] and not feed["prerelease"]
    assert any(info.version == "0.5.3" for info in FirmwareReleaseClient().list_releases())

assert feed["tag_name"] == tag
assert sorted(a["name"] for a in feed["assets"]) == [
    "SHA256SUMS.txt", "VuNMix-Windows-Portable-0.6.2.zip", name]
for old in ("0.5.0", "0.5.1", "0.5.2", "0.5.3"):
    assert app_updater.AppUpdater(old).release_to_update(feed).installer_name == name
assert app_updater.AppUpdater("0.6.2").release_to_update(feed) is None
assert FirmwareReleaseClient().release_to_info(feed) is None
offer = client.check_latest()
assert offer and offer.tag == tag and offer.installer_name == name
with tempfile.TemporaryDirectory() as td:
    app_updater.UPDATE_DIR = Path(td)
    expected = client._expected_installer_hash(offer)
    if live:
        downloaded = client._download_installer(offer, expected)
    else:
        body = io.BytesIO((dist / name).read_bytes())
        body.headers = {}
        with patch("urllib.request.urlopen", return_value=body):
            downloaded = client._download_installer(offer, expected)
        assert downloaded.read_bytes() == (dist/name).read_bytes()
        (dist.parent / "legacy-flags.json").write_text(json.dumps(
            client.installer_command(downloaded)[1:-1]))
    assert hashlib.sha256(downloaded.read_bytes()).hexdigest() == expected
    if live:
        assert expected == os.environ["EXPECTED_SETUP"]
    print("Python 0.5.3 ->", offer.tag, "live" if live else "staged", expected, downloaded.stat().st_size)
