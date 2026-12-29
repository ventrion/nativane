#!/usr/bin/env python3
"""Draws the portraits of the example `contacts`: a head and shoulders, nobody
in particular, on three colours. Needs only Python. Run it by hand after a change."""

import struct
import zlib
from pathlib import Path

SIZE = 96
FIGURE = (245, 245, 240)


def is_figure(x: float, y: float) -> bool:
    head = (x - 48) ** 2 + (y - 36) ** 2 <= 19**2
    shoulders = ((x - 48) / 34) ** 2 + ((y - 96) / 36) ** 2 <= 1
    return head or shoulders


def portrait(colour: tuple[int, int, int]) -> bytes:
    rows = bytearray()
    for y in range(SIZE):
        rows.append(0)  # no filter
        for x in range(SIZE):
            # Four samples of each pixel, so that the edges are smooth.
            covered = sum(is_figure(x + dx, y + dy) for dx in (0.25, 0.75) for dy in (0.25, 0.75))
            rows += bytes((a * (4 - covered) + b * covered) // 4 for a, b in zip(colour, FIGURE))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
        + chunk(b"IEND", b"")
    )


for name, colour in [("blue", (52, 101, 164)), ("green", (58, 125, 68)), ("plum", (128, 72, 120))]:
    (Path(__file__).parent / f"{name}.png").write_bytes(portrait(colour))
