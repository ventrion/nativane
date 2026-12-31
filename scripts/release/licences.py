"""Writes the licences of the crates that are compiled into the shared library.

    python3 scripts/release/licences.py <file> <target>...
    python3 scripts/release/licences.py --of acme-gauge --manifest-path Cargo.toml \
        --package acme-gauge --features "c-abi widget" <file> <target>...

The second is for the library of an extension. The library goes to others in an archive and in the wheels, and the licences ask that
their texts go with it. A crate whose package has no text gets that of MIT, which all of
these offer; for any other it is an error.
"""

import argparse
import json
import os
import re
import subprocess
import sys

MIT = """\
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""
TEXTS = re.compile(r"(licen[cs]e|copying|notice|unlicense)", re.IGNORECASE)


def cargo(*arguments: str) -> str:
    # The names of the authors are in UTF-8, whatever Windows would take them for.
    return subprocess.run(
        ["cargo", *arguments], check=True, stdout=subprocess.PIPE, encoding="utf-8"
    ).stdout


def main(arguments: argparse.Namespace) -> None:
    file, targets = arguments.file, arguments.targets
    where = ["--manifest-path", arguments.manifest_path] if arguments.manifest_path else []
    features = []
    if arguments.features is not None:
        features = ["--no-default-features", "--features", arguments.features]
    linked = set()
    for target in targets:
        # What is linked: no build scripts, macros or tests.
        tree = cargo(
            "tree", "--locked", *where, *features, "-p", arguments.package, "--target", target,
            "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}",
        )  # fmt: skip
        linked |= {tuple(line.split()[:2]) for line in tree.splitlines() if line}
    metadata = cargo("metadata", "--locked", *where, "--format-version", "1")
    packages = json.loads(metadata)["packages"]
    parts = [
        f"The shared library of {arguments.of} contains these works of others, each under the\n"
        "licence that follows its name.\n"
    ]
    for package in sorted(packages, key=lambda package: (package["name"], package["version"])):
        # Those of Nativane itself have no source.
        if not package["source"] or (package["name"], f"v{package['version']}") not in linked:
            continue
        directory = os.path.dirname(package["manifest_path"])
        licence = package["license"]
        if not licence:
            sys.exit(f"{package['name']} names no licence")
        texts = []
        for name in sorted(os.listdir(directory)):
            path = os.path.join(directory, name)
            if TEXTS.match(name) and os.path.isfile(path):
                with open(path, encoding="utf-8", errors="replace") as text:
                    texts.append(text.read().strip())
        if not texts:
            if "MIT" not in re.split(r"[ /()]+", licence):
                sys.exit(f"{package['name']} has no text of its licence, {licence}")
            authors = ", ".join(package["authors"]) or f"the authors of {package['name']}"
            texts.append(f"Copyright (c) {authors}\n\n{MIT}".strip())
        head = f"{package['name']} {package['version']} ({licence})"
        source = package["repository"] or f"https://crates.io/crates/{package['name']}"
        parts.append("\n".join(["=" * 78, head, source, "=" * 78, "", "\n\n".join(texts), ""]))
    with open(file, "w", encoding="utf-8", newline="\n") as out:
        out.write("\n".join(parts))
    print(f"{file}: {len(parts) - 1} crates")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(usage=__doc__)
    parser.add_argument("--of", default="Nativane")
    parser.add_argument("--package", default="nativane-ffi")
    parser.add_argument("--manifest-path")
    parser.add_argument("--features")
    parser.add_argument("file")
    parser.add_argument("targets", nargs="+")
    main(parser.parse_args())
