"""Reference vectors from the unmodified v0.5.3 Python codec, used only by QA."""
from pathlib import Path
import sys
import json

root = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(root / "desktop"))
from protocol import (Command, DeviceSettings, VolumeData, MediaInfoData,
                      SessionData, AppIconChunk, encode_frame)

def vectors():
    samples = []
    for style in range(16):
        settings = DeviceSettings.from_config(dict(clock_style=style, led_brightness=style * 17))
        samples.append([int(Command.SETTINGS), list(settings.pack())])
    samples.extend([
        [5, list(SessionData("Trình phát âm thanh Tiếng Việt", VolumeData(89, True, 88, True)).pack())],
        [19, list(AppIconChunk(3, 8, bytes(range(32))).pack())],
        [21, list(MediaInfoData(1, 52, 96, "Bài hát rất dài – Ánh sáng giữa thành phố", "Hà Nội").pack())]
    ])
    return dict(frames=[list(encode_frame(i, bytes(range((i * 17) % 65)))) for i in range(1,26)], samples=samples)

dest=Path(__file__).with_name("wire.json")
if "--check" in sys.argv:
    assert json.loads(dest.read_text()) == vectors()
else:
    dest.write_text(json.dumps(vectors()) + "\n")
