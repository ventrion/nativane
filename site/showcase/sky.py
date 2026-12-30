# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "pillow"]
# ///
"""Draws all earthquakes of `tremor` as points of light, for the top of the
front page: target/site-showcase/web/quakes.webp.

    uv run site/showcase/sky.py"""

import gzip
import pathlib

import numpy
from PIL import Image, ImageFilter

here = pathlib.Path(__file__).parent
WIDTH, HEIGHT = 2400, 1200
CENTRE = 155
NIGHT = numpy.array([9, 14, 21], float)
COLOURS = {"shallow": (255, 158, 58), "middle": (255, 84, 54), "deep": (214, 78, 160)}

light = numpy.zeros((HEIGHT, WIDTH, 3))
layers = {name: numpy.zeros((HEIGHT, WIDTH)) for name in COLOURS}
with gzip.open(here / "src/bin/tremor/quakes.txt.gz", "rt") as lines:
    for line in lines:
        _, magnitude, depth, latitude, longitude, _ = line.split("|", 5)
        x = int((float(longitude) - CENTRE + 540) % 360 / 360 * WIDTH) % WIDTH
        y = min(HEIGHT - 1, int((90 - float(latitude)) / 180 * HEIGHT))
        name = "shallow" if int(depth) < 70 else "middle" if int(depth) < 300 else "deep"
        layers[name][y, x] += 10 ** (0.55 * (float(magnitude) - 5))
for name, layer in layers.items():
    sharp = numpy.clip(layer / 2.2, 0, 1) ** 0.6
    glow = sum(
        numpy.asarray(Image.fromarray((numpy.clip(layer / 6, 0, 1) * 255).astype("uint8")).filter(
            ImageFilter.GaussianBlur(radius)), float) / 255 * strength
        for radius, strength in ((2, 0.9), (9, 1.5), (34, 1.6)))
    light += (sharp * 0.85 + glow)[..., None] * numpy.array(COLOURS[name], float)
picture = NIGHT + 255 * (1 - numpy.exp(-light / 230))
out = here.parent.parent / "target/site-showcase/web/quakes.webp"
Image.fromarray(numpy.clip(picture, 0, 255).astype("uint8")).crop((0, 130, WIDTH, 1080)).save(out, quality=62, method=6)
print(out.stat().st_size // 1000, "KB")
