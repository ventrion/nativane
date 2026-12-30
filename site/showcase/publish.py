# /// script
# requires-python = ">=3.11"
# dependencies = ["av", "pillow"]
# ///
"""Makes the files that the pages load of the pictures of the showcase.

    uv run site/showcase/publish.py <directory>...

Each directory has a showcase.<platform>.json with its pictures. They go into
target/site-showcase/web as WebP in two sizes, with one showcase.json, and the
recordings as films. sky.py, which this runs last, draws the top of the page."""

import json
import pathlib
import shutil
import subprocess
import sys
from fractions import Fraction

import av
from PIL import Image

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
            name = entry["file"].removesuffix(".png")
            # For a screen with one pixel for a point.
            small = 1160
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
        # What was sent to the application, and when, for the page to show it.
        steps = json.loads(script.read_text()).get("steps", [])
        target.with_suffix(".json").write_text(json.dumps(steps))
        print(target.name, target.stat().st_size // 1000, "KB")


(out / "showcase.json").write_text(json.dumps(pictures, indent=1))
print(len(pictures), "pictures")
subprocess.run(["uv", "run", "--quiet", str(here / "sky.py")], check=True)
