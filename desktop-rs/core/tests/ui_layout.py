"""Read native Windows smoke captures without altering the image files."""
from pathlib import Path

from PIL import Image


def close(pixel, expected):
    return all(abs(a-b) <= 3 for a, b in zip(pixel, expected))


root = Path('captures')
for mode in ('standard', 'demo', 'alternate', 'compact'):
    files = list((root / mode).glob('*.png'))
    assert len(files) == 8, mode
    sizes = {Image.open(p).size for p in files}
    assert len(sizes) == 1, sizes
    width, height = sizes.pop()
    if mode == 'compact':
        assert (width, height) == (680, 470), (width, height)
    else:
        assert width >= 960 and height >= 660, (width, height)
    print(mode, len(files), width, height)

# The device fixture has four volume levels. Measure the colored portion of
# each rail, allowing for thumb diameter, text anti-aliasing and small offsets.
with Image.open(root / 'demo' / 'Audio.png') as shot:
    w, h = shot.size
    pixels = shot.load()
    bars = []
    for y in range(175, h-60):
        length = sum(close(pixels[x, y], (110, 198, 255)) for x in range(224, w-160))
        if length > 100:
            if not bars or y - bars[-1][0] > 24:
                bars.append([y, length])
            else:
                bars[-1][1] = max(length, bars[-1][1])
    print('Measured active slider spans in pixels', bars)
    assert len(bars) == 3, bars
    for (_, span), level in zip(bars, (0.68, 0.42, 0.75)):
        assert abs(span/(w-390)-level) < 0.09, (span, level)

for mode in ('standard', 'demo'):
    with Image.open(root / mode / 'Overview.png') as shot:
        w, h = shot.size
        pixels = shot.load()
        def bottom(x):
            # First gap below this card, never the media card below the row.
            assert close(pixels[x, 220], (26, 34, 48))
            return next(y for y in range(220, h-120) if close(pixels[x, y], (16, 22, 32)))
        left, right = bottom(218), bottom(w-36)
        print(mode, 'mixer and clock bottom', left, right)
        assert abs(left-right) < 5, (left, right)
        assert 450 < left < 495
        for y in (120, 240, 510):
            assert close(pixels[w-18, y], (16, 22, 32)), (mode, 'right margin', y)
