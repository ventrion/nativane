"""Writes the licences of what is compiled into the shared library: the crates, and the
standard library of Rust with what of others it brings along.

    python3 scripts/release/licences.py <file> <target>...
    python3 scripts/release/licences.py --of acme-gauge --manifest-path Cargo.toml \
        --package acme-gauge --features "c-abi widget" <file> <target>...
    python3 scripts/release/licences.py --intro "The programs ... contain these works." \
        --package nativane --features "web inspect" <file> wasm32-unknown-unknown
    python3 scripts/release/licences.py --check <package>...

The second is for the library of an extension, the third for what is not a shared library, as
the programs in the pages of the website (scripts/site-programs.sh). The last looks into packages, and fails if one
has a library in it and no such file that names the standard library of Rust.

The library goes to others in an archive and in the wheels, and the licences ask that their
texts go with it. A crate whose package has no text gets that of MIT, which all of these offer;
for any other it is an error.

What is of the standard library comes from the toolchain that builds the library, and needs its
component `rust-src`: the crates that `cargo tree` finds for the platforms in its sources and
their lock file, with the texts beside them, and the copyrights that
share/doc/rust/COPYRIGHT-library.html names. Nothing of it is written here by hand.
"""

import argparse
import html
import json
import os
import re
import subprocess
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path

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


# The licences that the standard library names for its own files. Each is compatible with
# Apache-2.0. Another one is to be looked at before anything is given away.
OF_THE_STANDARD_LIBRARY = {"Apache-2.0", "MIT", "Unicode-3.0", "BSD-2-Clause"}


def sysroot() -> Path:
    """The toolchain that builds the library. The shell scripts name theirs: `uv run` puts the
    directory of its Python in front of PATH, where another Rust can be, as that of Homebrew."""
    named = os.environ.get("NATIVANE_SYSROOT")
    if named:
        return Path(named)
    found = subprocess.run(
        ["rustc", "--print", "sysroot"], check=True, stdout=subprocess.PIPE, encoding="utf-8"
    )
    return Path(found.stdout.strip())


def run(program: str, *arguments: str, **environment: str) -> str:
    """Runs `cargo` or `rustc` of that toolchain."""
    root = sysroot()
    suffix = ".exe" if os.name == "nt" else ""
    path = root / "bin" / f"{program}{suffix}"
    compiler = root / "bin" / f"rustc{suffix}"
    if compiler.is_file():
        environment["RUSTC"] = str(compiler)
    # The names of the authors are in UTF-8, whatever Windows would take them for.
    return subprocess.run(
        [str(path) if path.is_file() else program, *arguments],
        check=True,
        stdout=subprocess.PIPE,
        encoding="utf-8",
        env={**os.environ, **environment},
    ).stdout


def linked_into(targets: list[str], *where: str, **environment: str) -> set[tuple[str, str]]:
    """The crates that are linked for these targets, each with its version as `v1.0.0`."""
    linked = set()
    for target in targets:
        # What is linked: no build scripts, macros or tests.
        tree = run(
            "cargo", "tree", "--locked", *where, "--target", target,
            "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}",
            **environment,
        )  # fmt: skip
        linked |= {tuple(line.split()[:2]) for line in tree.splitlines() if line}
    return linked


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace").strip()


def texts_in(directory: Path) -> list[str]:
    return [
        read(path)
        for path in sorted(directory.iterdir())
        if TEXTS.match(path.name) and path.is_file()
    ]


def entry(name: str, licence: str, source: str, texts: list[str]) -> str:
    return "\n".join(
        ["=" * 78, f"{name} ({licence})", source, "=" * 78, "", "\n\n".join(texts), ""]
    )


def crate(package: dict, directory: Path) -> str:
    """The part of a crate, of which `package` says what Cargo.toml does."""
    name, licence = package["name"], package.get("license")
    if not licence:
        sys.exit(f"{name} names no licence")
    texts = texts_in(directory)
    if not texts:
        if "MIT" not in re.split(r"[ /()]+", licence):
            sys.exit(f"{name} has no text of its licence, {licence}")
        authors = ", ".join(package.get("authors", [])) or f"the authors of {name}"
        texts.append(f"Copyright (c) {authors}\n\n{MIT}".strip())
    source = package.get("repository") or f"https://crates.io/crates/{name}"
    return entry(f"{name} {package['version']}", licence, source, texts)


def notices_in(directory: Path) -> list[str]:
    """The comments that name a copyright, each once. libm has the terms of what it has taken
    from others only in such comments."""
    found = {}
    for path in sorted(directory.rglob("*.rs")):
        for comment in re.findall(
            r"/\*.*?\*/|(?:^[ \t]*//[^\n]*\n)+", read(path), re.DOTALL | re.MULTILINE
        ):
            if re.search(r"copyright (\(c\)|©|[0-9])", comment, re.IGNORECASE):
                found.setdefault(" ".join(comment.split()), comment.strip())
    return list(found.values())


def own_files(documentation: Path, release: str) -> str:
    """The part of the files of the standard library itself."""
    page = read(documentation / "COPYRIGHT-library.html")
    in_tree = page.partition('id="in-tree-files"')[2].partition('id="out-of-tree-dependencies"')[0]
    notices, licences = [], {"Apache-2.0", "MIT"}
    for part in in_tree.split("File/Directory:</b>")[1:]:
        name = re.search(r"<code>(.*?)</code>", part, re.DOTALL)
        licence = re.search(r"License:</b>(.*?)</p>", part, re.DOTALL)
        if not name or not licence:
            sys.exit(f"{documentation}/COPYRIGHT-library.html is not laid out as it was")
        licence = html.unescape(licence[1]).strip()
        licences |= set(re.split(r"[ ()]+", licence)) - {"", "AND", "OR"}
        notices.append(f"{html.unescape(name[1])}: {licence}")
        notices += [
            f"    Copyright {html.unescape(holder).strip()}"
            for holder in re.findall(r"Copyright:</b>(.*?)</p>", part, re.DOTALL)
        ]
    if not notices:
        sys.exit(f"{documentation}/COPYRIGHT-library.html is not laid out as it was")
    if new := licences - OF_THE_STANDARD_LIBRARY:
        sys.exit(f"the standard library of Rust has files under {', '.join(sorted(new))}")
    texts = ["\n".join(notices)]
    for licence in sorted(licences):
        if licence == "MIT":
            # The file of the toolchain is the form without a name.
            texts.append(f"Copyright (c) The Rust Project Developers\n\n{MIT}".strip())
        else:
            texts.append(read(documentation / "licenses" / f"{licence}.txt"))
    return entry(
        f"Rust standard library {release}", "MIT OR Apache-2.0",
        "https://github.com/rust-lang/rust", texts,
    )  # fmt: skip


def standard_library(targets: list[str]) -> dict[tuple[str, str], str]:
    """The parts of the standard library, by name and version."""
    toolchain = sysroot()
    source = toolchain / "lib" / "rustlib" / "src" / "rust" / "library"
    documentation = toolchain / "share" / "doc" / "rust"
    for needed in (source / "Cargo.lock", documentation / "COPYRIGHT-library.html"):
        if not needed.is_file():
            sys.exit(
                f"{needed} is not there, which the licences of the standard library come from: "
                "rustup component add rust-src"
            )
    release = run("rustc", "--version").split()[1]
    parts = {("", ""): own_files(documentation, release)}

    # What is in the sources with texts of its own, whether Cargo knows it as a crate or not.
    holders = {}
    for path in sorted(source.rglob("*")):
        directory = path.parent
        if not TEXTS.match(path.name) or not path.is_file() or "vendor" in path.parts:
            continue
        # A crate of a workspace has what the directory of the workspace has.
        if "crates" not in directory.parts or not any(up in holders for up in directory.parents):
            holders[directory] = texts_in(directory)
    for directory, texts in holders.items():
        package = {}
        # A workspace says of itself neither name nor licence, which compiler-builtins has in
        # the crate of its name.
        for manifest in (directory / "Cargo.toml", directory / directory.name / "Cargo.toml"):
            if not package and manifest.is_file():
                package = tomllib.loads(read(manifest)).get("package", {})
        name = package.get("name", directory.name)
        licence = package.get("license", "MIT OR Apache-2.0")
        if directory.name == "libm":
            texts = [*texts, *notices_in(directory / "src")]
        version = package.get("version", "")
        parts[name, version] = entry(
            f"{name} {version}".strip(), licence,
            package.get("repository", "https://github.com/rust-lang/rust"), texts,
        )  # fmt: skip

    # The crates of others, which are beside the sources.
    locked = tomllib.loads(read(source / "Cargo.lock"))["package"]
    registry = {(one["name"], f"v{one['version']}") for one in locked if "source" in one}
    linked = linked_into(
        targets, "--offline", "--manifest-path", str(source / "std" / "Cargo.toml"),
        "--features", "backtrace,panic-unwind",
        "--config", 'source.crates-io.replace-with="rust-src"',
        "--config", f"source.rust-src.directory={json.dumps(str(source / 'vendor'))}",
        # The sources use what only this allows.
        RUSTC_BOOTSTRAP="1",
    )  # fmt: skip
    for name, version in sorted(linked & registry):
        directory = source / "vendor" / f"{name}-{version[1:]}"
        package = tomllib.loads(read(directory / "Cargo.toml"))["package"]
        parts[name, package["version"]] = crate(package, directory)
    return parts


# What a package has in it that the standard library is compiled into.
BINARIES = re.compile(r"\.(so(\.[0-9]+)*|dylib|dll|node)$")
# What every list has, whatever the platform.
EVERYWHERE = ("Rust standard library [0-9]", "compiler_builtins ", "libm ", "hashbrown ")


def members(package: str) -> dict:
    """The files of an archive, a wheel or a package of npm or NuGet, each with what reads it."""
    if zipfile.is_zipfile(package):
        archive = zipfile.ZipFile(package)
        return {name: lambda name=name: archive.read(name) for name in archive.namelist()}
    archive = tarfile.open(package)
    return {
        one.name: lambda one=one: archive.extractfile(one).read()
        for one in archive.getmembers()
        if one.isfile()
    }


def check(packages: list[str]) -> None:
    checked = 0
    for package in packages:
        files = members(package)
        if not any(BINARIES.search(name) for name in files):
            continue
        lists = [name for name in files if name.split("/")[-1] == "THIRD-PARTY.txt"]
        if not lists:
            sys.exit(f"{package} has a library and no THIRD-PARTY.txt")
        for name in lists:
            text = files[name]().decode("utf-8")
            for head in EVERYWHERE:
                if not re.search(f"^{head}", text, re.MULTILINE):
                    sys.exit(f"{package}: {name} has no part for {head.split(' [')[0].strip()}")
        checked += 1
    if not checked:
        sys.exit("no package with a library was looked at")
    print(f"{checked} packages name the standard library of Rust")


def main(arguments: argparse.Namespace) -> None:
    if arguments.check:
        return check(arguments.rest)
    if len(arguments.rest) < 2:
        sys.exit(__doc__)
    file, *targets = arguments.rest
    where = ["--manifest-path", arguments.manifest_path] if arguments.manifest_path else []
    features = []
    if arguments.features is not None:
        features = ["--no-default-features", "--features", arguments.features]
    linked = linked_into(targets, *where, *features, "-p", arguments.package)
    metadata = run("cargo", "metadata", "--locked", *where, "--format-version", "1")
    parts = {}
    for package in json.loads(metadata)["packages"]:
        # Those of Nativane itself have no source.
        if not package["source"] or (package["name"], f"v{package['version']}") not in linked:
            continue
        # Cargo says null where Cargo.toml says nothing.
        package = {key: value for key, value in package.items() if value is not None}
        parts[package["name"], package["version"]] = crate(
            package, Path(package["manifest_path"]).parent
        )
    # Once, where the library takes a crate in the version that the standard library has.
    parts = {**standard_library(targets), **parts}
    header = f"{arguments.intro}\n" if arguments.intro else (
        f"The shared library of {arguments.of} contains these works of others, each under the\n"
        "licence that follows its name.\n"
    )
    with open(file, "w", encoding="utf-8", newline="\n") as out:
        out.write("\n".join([header, *(parts[key] for key in sorted(parts))]))
    print(f"{file}: {len(parts)} works")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(usage=__doc__)
    parser.add_argument("--of", default="Nativane")
    parser.add_argument("--package", default="nativane-ffi")
    parser.add_argument("--manifest-path")
    parser.add_argument("--features")
    parser.add_argument("--intro", help="the first lines of the file, for what is no library")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("rest", nargs="+", help="<file> <target>..., or the packages")
    main(parser.parse_args())
