#!/usr/bin/env python3
"""Makes the pictures of the tests, with Pillow. Run it by hand after a change.

quarters.png  40 x 20: red, green, blue and nothing at all, one in each quarter
bar.png       60 x 3: red, so that it stays low where it gets wide
quarters.jpg  32 x 16: red, green, blue and white

Files that are unusual, and that every platform has to show:

deep.png      as quarters.png, with 16 bits a channel
cmyk.jpg      as quarters.jpg, in the colours of a printer
edited.jpg    as quarters.jpg, stored on its side, so that it is shown 16 x 32: with
              a damaged field before the orientation, and fill bytes before each marker
"""

import io
import struct
import zlib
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


def chunk(name: bytes, content: bytes) -> bytes:
    check = zlib.crc32(name + content)
    return struct.pack(">I", len(content)) + name + content + struct.pack(">I", check)


# Pillow writes no colours with 16 bits.
rows = [
    b"\0" + b"".join(struct.pack(">4H", *(part * 257 for part in color)) * 20 for color in half)
    for half in ([OPAQUE[0], OPAQUE[1]], [OPAQUE[2], (0, 0, 0, 0)])
    for _ in range(10)
]
(HERE / "deep.png").write_bytes(
    b"\x89PNG\r\n\x1a\n"
    + chunk(b"IHDR", struct.pack(">IIBBBBB", 40, 20, 16, 6, 0, 0, 0))
    + chunk(b"IDAT", zlib.compress(b"".join(rows), 9))
    + chunk(b"IEND", b"")
)

inks = [(0, 255, 255, 0), (255, 0, 255, 127), (255, 255, 0, 0), (0, 0, 0, 0)]
cmyk = io.BytesIO()
quarters("CMYK", 32, 16, inks).save(cmyk, "JPEG", quality=95, subsampling=0, optimize=True)
(HERE / "cmyk.jpg").write_bytes(cmyk.getvalue())


def edited(file: bytes) -> bytes:
    """With EXIF data, and with fill bytes before each marker up to the pixels."""
    fields = [
        # The maker of the camera: 144 letters that lie behind the end.
        struct.pack(">HHII", 0x010F, 2, 144, 0xFF00),
        struct.pack(">HHIHH", 0x0112, 3, 1, 6, 0),
    ]
    count = struct.pack(">H", len(fields))
    exif = b"Exif\0\0MM\0*\0\0\0\x08" + count + b"".join(fields) + bytes(4)
    result, rest = file[:2], b"\xff\xe1" + struct.pack(">H", len(exif) + 2) + exif + file[2:]
    while rest[1] != 0xDA:
        end = 2 + struct.unpack(">H", rest[2:4])[0]
        result, rest = result + b"\xff\xff" + rest[:end], rest[end:]
    return result + rest


(HERE / "edited.jpg").write_bytes(edited(jpeg.getvalue()))
Image.new("RGB", (48, 24), (0, 90, 180)).save(
    HERE.parents[1] / "nativane/tests/logo.png", optimize=True
)
