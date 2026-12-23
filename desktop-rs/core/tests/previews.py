"""Compare native clock samples before UI scaling against v0.5.3."""
import sys
from pathlib import Path
from PIL import Image, ImageChops, ImageStat
sys.path.insert(0,str(Path(__file__).resolve().parents[3]/'desktop'))
from clock_preview import _render_native

files=list(Path("previews").glob("*.png"))
assert len(files)==64
for path in files:
    original=_render_native(*map(int,path.stem.split("-")))
    with Image.open(path) as actual:
        diff=ImageChops.difference(original,actual)
        mean=sum(ImageStat.Stat(diff).mean)/3
        print(path.name,round(mean,3))
        assert mean<8, path
