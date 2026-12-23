"""Load native LVGL appearance frames without redrawing device typography."""
from functools import lru_cache

from PIL import Image

from app_branding import resource_path
from protocol import DeviceTheme

THEME_PREVIEW_SIZE = (320, 240)
THEME_ASSET_NAMES = (
    "classic", "windows_dark", "studio", "paper", "orbit", "pixel", "blocks", "terminal",
    "focus", "fader", "cassette", "dot_grid", "duo", "scope", "dial", "queue",
)


@lru_cache(maxsize=8)
def _native_frame(theme_id: int):
    theme_id = int(DeviceTheme(theme_id))
    filename = f"assets/device_themes/{THEME_ASSET_NAMES[theme_id]}.png"
    with Image.open(resource_path(filename)) as image:
        if image.size != THEME_PREVIEW_SIZE or image.mode != "RGB":
            raise ValueError(f"Invalid native device preview: {filename}")
        image.load()
        return image.copy()


THEME_SCENES = ("Output", "Input", "App", "Game", "Health", "Select", "Offline")


def load_theme_preview(theme_id: int, scene="Output") -> Image.Image:
    """Return an independent 320×240 RGB sample; never a live device capture."""
    theme_id = int(DeviceTheme(theme_id))
    index = THEME_SCENES.index(scene)
    if not index:
        return _native_frame(theme_id).copy()
    filename = f"assets/device_themes/{THEME_ASSET_NAMES[theme_id]}_scenes.png"
    with Image.open(resource_path(filename)) as sheet:
        if sheet.size != (320, 240 * (len(THEME_SCENES) - 1)) or sheet.mode != "RGB":
            raise ValueError(f"Invalid native device scenes: {filename}")
        return sheet.crop((0, (index - 1) * 240, 320, index * 240))
