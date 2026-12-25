"""Validate real WGPU window captures, including the chosen palette on startup."""
from pathlib import Path

from PIL import Image

root = Path("screens")
for page in ("Overview", "Audio", "Clock", "Device", "Updates", "Settings",
             "Settings-Light", "Settings-Contrast"):
    with Image.open(root / f"{page}.png") as im:
        rgb = im.convert("RGB")
        assert rgb.width >= 680 and rgb.height >= 470
        colors = rgb.getcolors(maxcolors=rgb.width * rgb.height)
        assert len(colors) > 100, page
        expected = {"Settings-Light": (241, 244, 248), "Settings-Contrast": (0, 0, 0)}.get(
            page, (16, 22, 32))
        background = sum(n for n, c in colors if all(abs(a-b) <= 2 for a, b in zip(c, expected)))
        coverage = background / (rgb.width * rgb.height)
        print(page, rgb.size, "palette coverage", round(coverage, 3))
        assert coverage > 0.025, page
