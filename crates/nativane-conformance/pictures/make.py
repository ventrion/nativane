#!/usr/bin/env python3
"""Makes the pictures of the tests, with Pillow. Run it by hand after a change.

quarters.png  40 x 20: red, green, blue and nothing at all, one in each quarter
bar.png       60 x 3: red, so that it stays low where it gets wide
quarters.jpg  32 x 16: red, green, blue and white
"""

import io
from pathlib import Path

from PIL import Image

HERE = Path(__file__).parent


def quarters(mode: str, width: int, height: int, colors: list[tuple[int, ...]]) -> Image.Image:
    picture = Image.new(mode, (width, height))
    half = (width // 2, height // 2)
    for index, color in enumerate(colors):
        at = (index % 2 * half[0], index // 2 * half[1])
        picture.paste(Image.new(mode, half, color), at)
    return picture


RED, GREEN, BLUE = (255, 0, 0), (0, 128, 0), (0, 0, 255)
OPAQUE = [(*color, 255) for color in (RED, GREEN, BLUE)]
quarters("RGBA", 40, 20, [*OPAQUE, (0, 0, 0, 0)]).save(HERE / "quarters.png", optimize=True)
Image.new("RGB", (60, 3), RED).save(HERE / "bar.png", optimize=True)
jpeg = io.BytesIO()
# Without subsampling and in whole blocks of 8, so the colours keep to their quarters.
quarters("RGB", 32, 16, [RED, GREEN, BLUE, (255, 255, 255)]).save(
    jpeg, "JPEG", quality=95, subsampling=0, optimize=True
)
(HERE / "quarters.jpg").write_bytes(jpeg.getvalue())
Image.new("RGB", (48, 24), (0, 90, 180)).save(
    HERE.parents[1] / "nativane/tests/logo.png", optimize=True
)
