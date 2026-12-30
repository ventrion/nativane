# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow"]
# ///
"""Packs the earthquake catalogue and the map for `tremor`.

    uv run quakes.py <directory>

The directory has q*.csv, from https://earthquake.usgs.gov/fdsnws/event/1/
(`format=csv`, `minmagnitude=5`, from 1973 on, at most 20,000 at a time), and
land.json, the file ne_110m_land.geojson of Natural Earth. Both are in the
public domain."""

import csv
import gzip
import json
import pathlib
import sys

from PIL import Image, ImageChops, ImageDraw

source = pathlib.Path(sys.argv[1])
here = pathlib.Path(__file__).parent / "src/bin/tremor"
# Letters that the catalogue has lost, where the name is known.
LOST = {"?hara": "Ōhara", "?funato": "Ōfunato", "?arai": "Ōarai", "Ashk?sham": "Ashkāsham",
        "furukawach?": "furukawachō"}
rows = []
for file in source.glob("q*.csv"):
    with file.open(newline="") as lines:
        for row in csv.DictReader(lines):
            if row["type"] != "earthquake" or not row["place"]:
                continue
            time = "".join(c for c in row["time"][:16] if c.isdigit())
            place = " ".join(row["place"].split())
            for wrong, right in LOST.items():
                place = place.replace(wrong, right)
            depth = round(float(row["depth"] or 0))
            rows.append((time, f"{float(row['mag']):.1f}", max(depth, 0),
                         f"{float(row['latitude']):.2f}", f"{float(row['longitude']):.2f}", place))
rows.sort()
text = "".join("|".join(map(str, row)) + "\n" for row in rows)
(here / "quakes.txt.gz").write_bytes(gzip.compress(text.encode(), 9, mtime=0))

# Twice the size of the map in the window, drawn large and made smaller.
WIDTH, HEIGHT, FINER = 1440, 720, 3
land = Image.new("L", (WIDTH * FINER, HEIGHT * FINER))
draw = ImageDraw.Draw(land)
for feature in json.loads((source / "land.json").read_text())["features"]:
    shape = feature["geometry"]
    polygons = shape["coordinates"] if shape["type"] == "MultiPolygon" else [shape["coordinates"]]
    for rings in polygons:
        for index, ring in enumerate(rings):
            points = [((x + 180) / 360 * WIDTH * FINER, (90 - y) / 180 * HEIGHT * FINER) for x, y in ring]
            draw.polygon(points, fill=0 if index else 255)
land = land.resize((WIDTH, HEIGHT), Image.LANCZOS)
# The Pacific is in the middle, so that the ring around it is whole: CENTRE in
# map.rs.
land = ImageChops.offset(land, round(-155 / 360 * WIDTH), 0)
land.quantize(16).convert("L").save(here / "land.png", optimize=True)
print(len(rows), "earthquakes")
