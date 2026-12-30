# /// script
# requires-python = ">=3.11"
# dependencies = ["av", "numpy", "pillow", "scipy"]
# ///
"""Makes the files that the pages load of the pictures of the showcase.

    uv run site/showcase/publish.py <directory>...

Each directory has a showcase.<platform>.json with its pictures. They go into
target/site-showcase/web as WebP in two sizes, with one showcase.json; the birds
that stand in the page are cut out of their plates in birds/."""

import json
import pathlib
import shutil
import sys
from fractions import Fraction

import av
import numpy
from PIL import Image, ImageDraw, ImageFilter
from scipy import ndimage

here = pathlib.Path(__file__).parent
out = here.parent.parent / "target/site-showcase/web"

# Of the last time nothing is left.
shutil.rmtree(out, ignore_errors=True)
pictures = []
for directory in map(pathlib.Path, sys.argv[1:]):
    for index in sorted(directory.glob("showcase.*.json")):
        for entry in json.loads(index.read_text())["pictures"]:
            picture = Image.open(directory / entry["file"]).convert("RGBA")
            if entry["platform"] == "win32":
                # The line that Windows draws around a window, with what is behind.
                picture = picture.crop((0, 2, picture.width, picture.height))
            if entry["platform"] == "appkit" and entry["scene"] == "dialog":
                # Its corners show the window behind it.
                corner = ImageDraw.Draw(mask := Image.new("L", picture.size, 0))
                corner.rounded_rectangle((1, 1, picture.width - 2, picture.height - 2), 62, fill=255)
                picture.putalpha(mask)
            name = entry["file"].removesuffix(".png")
            # A window for one pixel in a point, a dialog for the third of a page.
            small = 1160 if picture.width > 1160 else 400
            for ending, width in {"": picture.width, "-small": small}.items():
                height = round(picture.height * width / picture.width)
                sized = picture.resize((width, height), Image.LANCZOS)
                file = out / f"{name}{ending}.webp"
                file.parent.mkdir(parents=True, exist_ok=True)
                sized.save(file, quality=86, method=5)
            points = round(entry["width"] / entry["scale"]), round(entry["height"] / entry["scale"])
            pictures.append({key: entry[key] for key in ("program", "scene", "platform", "scheme", "alt")}
                            | {"file": name, "width": points[0], "height": points[1], "pixels": picture.width, "small": small})


def film(source: pathlib.Path, target: pathlib.Path) -> None:
    """The recording as H.264, with each picture at the time when it came."""
    script = json.loads((source / "film.json").read_text())
    with av.open(str(target), "w", options={"movflags": "faststart"}) as output:
        stream = output.add_stream("libx264", rate=30, options={"crf": "21", "preset": "slow", "tune": "stillimage"})
        size = 1680, 1020
        stream.codec_context.width, stream.codec_context.height = size
        stream.codec_context.pix_fmt = "yuv420p"
        stream.time_base = stream.codec_context.time_base = Fraction(1, 1000)
        frames = script["frames"]
        # The last one again at the end, so that it stays until then.
        shown = [(entry["file"], entry["ms"]) for entry in frames] + [(frames[-1]["file"], script["end"])]
        for name, time in shown:
            picture = Image.open(source / name).convert("RGB").resize(size, Image.LANCZOS)
            frame = av.VideoFrame.from_image(picture)
            frame.pts, frame.time_base = time, Fraction(1, 1000)
            output.mux(stream.encode(frame))
        output.mux(stream.encode())


for directory in map(pathlib.Path, sys.argv[1:]):
    for script in directory.glob("*/*/*/film.json"):
        source = script.parent
        target = out / source.relative_to(directory).with_suffix(".mp4")
        target.parent.mkdir(parents=True, exist_ok=True)
        film(source, target)
        print(target.name, target.stat().st_size // 1000, "KB")


def cut_out(source: pathlib.Path, height: int) -> Image.Image:
    """The bird without its paper and without the signature beside it."""
    picture = Image.open(source).convert("RGB")
    sheet = Image.new("RGB", (picture.width + 20, picture.height + 20), "white")
    sheet.paste(picture, (10, 10))
    values = numpy.asarray(sheet).astype(int)
    darkest = values.min(axis=2)
    paper, _ = ndimage.label(darkest > 236)
    is_paper = paper == paper[0, 0]
    # Between twigs and feet the paper is enclosed. It is pure white there, and
    # white feathers are not.
    enclosed, count = ndimage.label((darkest > 247) & ~is_paper)
    for index, size in enumerate(ndimage.sum_labels(enclosed > 0, enclosed, range(1, count + 1)), 1):
        if size > 40:
            is_paper |= ndimage.binary_dilation(enclosed == index, iterations=2) & (darkest > 225)
    parts, count = ndimage.label(~is_paper, structure=numpy.ones((3, 3)))
    sizes = ndimage.sum_labels(~is_paper, parts, range(1, count + 1))
    is_bird = numpy.isin(parts, 1 + numpy.flatnonzero(sizes > sizes.max() / 50))
    alpha = Image.fromarray((is_bird * 255).astype("uint8"))
    alpha = alpha.filter(ImageFilter.MinFilter(3)).filter(ImageFilter.GaussianBlur(0.8))
    sheet.putalpha(alpha)
    sheet = sheet.crop(alpha.getbbox())
    return sheet.resize((round(sheet.width * height / sheet.height), height), Image.LANCZOS)


for source in sorted((here / "birds").glob("*.jpg")):
    bird = cut_out(source, 640)
    (out / "birds").mkdir(parents=True, exist_ok=True)
    bird.save(out / f"birds/{source.stem}.webp", quality=84, method=6)
(out / "showcase.json").write_text(json.dumps(pictures, indent=1))
print(len(pictures), "pictures")
