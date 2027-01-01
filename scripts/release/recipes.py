"""Brings the recipes for vcpkg and Conan, and the commands of docs/install-cpp.md, to a release
that is published: the version, and the checksum of each archive.

    python3 scripts/release/recipes.py 0.3.0               takes the archives of the release
    python3 scripts/release/recipes.py 0.3.0 --from <dir>  takes those in a directory

Then `cargo xtask gen`. docs/releasing.md has when.
"""

import hashlib
import json
import pathlib
import re
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
PORT = ROOT / "packaging/vcpkg/ports/nativane"
FETCH = ROOT / "docs/reference/apps/cpp-install/CMakeLists.txt"
# Where the commands of the page name the version.
COMMANDS = [
    "docs/reference/apps/cpp-install/conanfile.txt",
    "scripts/cpp-install-steps.sh",
    "scripts/windows/cpp-install.ps1",
]
ARCHIVES = {
    "linux-x86_64": "tar.gz",
    "linux-aarch64": "tar.gz",
    "macos-universal": "tar.gz",
    "windows-x86_64": "zip",
}


def download(version, name):
    url = f"https://github.com/ventrion/nativane/releases/download/v{version}/{name}"
    with urllib.request.urlopen(url) as response:
        return response.read()


def main():
    if len(sys.argv) not in (2, 4) or (len(sys.argv) == 4 and sys.argv[2] != "--from"):
        sys.exit(__doc__)
    version = sys.argv[1]
    if len(sys.argv) == 4:
        read = lambda name: (pathlib.Path(sys.argv[3]) / name).read_bytes()
    else:
        read = lambda name: download(version, name)
    # What the release says of its files, so that a broken download is noticed.
    sums = dict(line.split()[::-1] for line in read("SHA256SUMS").decode().splitlines())

    sha256, sha512 = {}, {}
    for platform, extension in ARCHIVES.items():
        name = f"nativane-{version}-{platform}.{extension}"
        data = read(name)
        sha256[platform] = hashlib.sha256(data).hexdigest()
        sha512[platform] = hashlib.sha512(data).hexdigest()
        if sums.get(name) != sha256[platform]:
            sys.exit(f"{name} does not have the checksum of SHA256SUMS")

    manifest = json.loads((PORT / "vcpkg.json").read_text())
    old = manifest["version"]
    manifest["version"] = version
    manifest.pop("port-version", None)
    write(PORT / "vcpkg.json", json.dumps(manifest, indent=2) + "\n")

    note = "# Written by scripts/release/recipes.py.\n"
    write(
        PORT / "archives.cmake",
        note
        + "".join(
            f"set(nativane_sha512_{platform.replace('-', '_')}\n    {sha512[platform]})\n"
            for platform in ARCHIVES
        ),
    )
    url = f"https://github.com/ventrion/nativane/releases/download/v{version}"
    data = f'{note}sources:\n  "{version}":\n'
    for platform, extension in ARCHIVES.items():
        data += f"    {platform}:\n"
        data += f"      url: {url}/nativane-{version}-{platform}.{extension}\n"
        data += f"      sha256: {sha256[platform]}\n"
    write(ROOT / "packaging/conan/conandata.yml", data)

    fetch = FETCH.read_text()
    for platform, extension in ARCHIVES.items():
        fetch, found = re.subn(
            rf"(set\(platform {platform}\.{extension}\)\s+set\(sha256 )\w+\)",
            rf"\g<1>{sha256[platform]})",
            fetch,
        )
        if found != 1:
            sys.exit(f"{FETCH} has no checksum for {platform}")
    write(FETCH, fetch.replace(old, version))
    for path in COMMANDS:
        text = (ROOT / path).read_text()
        if old not in text:
            sys.exit(f"{path} does not name {old}")
        write(ROOT / path, text.replace(old, version))


def write(path, text):
    path.write_bytes(text.encode())


if __name__ == "__main__":
    main()
