# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow"]
# ///
"""Puts the plates on paper of one colour and one size.

    uv run plates.py <directory with 00.jpg, 02.jpg ...>

Writes src/bin/fieldbook/plates/*.jpg and src/bin/fieldbook/plates.rs."""

import pathlib
import sys

from PIL import Image, ImageChops, ImageOps

PAPER = (246, 239, 225)
SIZE = (1034, 660)
ROOM = 0.88

here = pathlib.Path(__file__).parent / "src/bin/fieldbook"
source = pathlib.Path(sys.argv[1])
keys = [line.split("|")[0].strip() for line in (here / "birds.txt").read_text().splitlines() if line[:1] != "#"]
(here / "plates").mkdir(exist_ok=True)
for key in keys:
    files = sorted(source.glob(f"{key}.*"))
    if not files:
        print("no picture of", key)
        continue
    picture = Image.open(files[0])
    if picture.mode != "RGB":
        picture = picture.convert("RGBA")
        white = Image.new("RGBA", picture.size, "white")
        picture = Image.alpha_composite(white, picture).convert("RGB")
    # What is nearly white is the paper of the scan.
    picture = picture.point([min(255, round(value * 255 / 250)) for value in range(256)] * 3)
    box = ImageOps.invert(picture.convert("L")).point(lambda value: 255 * (value > 24)).getbbox()
    picture = picture.crop(box)
    scale = min(SIZE[0] * ROOM / picture.width, SIZE[1] * ROOM / picture.height)
    picture = picture.resize((round(picture.width * scale), round(picture.height * scale)), Image.LANCZOS)
    sheet = Image.new("RGB", SIZE, "white")
    sheet.paste(picture, ((SIZE[0] - picture.width) // 2, (SIZE[1] - picture.height) // 2))
    sheet = ImageChops.multiply(sheet, Image.new("RGB", SIZE, PAPER))
    sheet.save(here / f"plates/{key}.jpg", quality=84, optimize=True, progressive=False)

lines = [
    "//! The plates, written by `plates.py`.",
    "",
    "/// The picture of the bird with this key; none if there is no such bird.",
    "pub fn plate(key: &str) -> &'static [u8] {",
    "    match key {",
    *(f'        "{key}" => include_bytes!("plates/{key}.jpg"),' for key in keys),
    "        _ => &[],",
    "    }",
    "}",
    "",
]
(here / "plates.rs").write_text("\n".join(lines))
