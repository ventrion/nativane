"""What the scripts that make packages for NuGet compute, and how they look at a package.

    python3 nuget.py range <version>
    python3 nuget.py platforms <package>
    python3 nuget.py check <package> <platforms> [<directory>...]

`range` prints the versions of Nativane that serve a package which was built with this one, and
`platforms` those that a package has a library for. `check` lists what is in the package, and fails
if these are not the named ones, such as "linux-x64 osx", or if a file names one of the
directories.
"""

import re
import sys
import zipfile


def served(version: str) -> str:
    """As `~=` of Python: before 1.0 the same minor version. `-0` comes before every other
    version with the same numbers, as `0.3.0-alpha` counts as less than 0.3.0."""
    major, minor, _ = (int(part) for part in version.split("-")[0].split("."))
    end = f"{major + 1}.0.0-0" if major else f"0.{minor + 1}.0-0"
    return f"[{version},{end})"


def platforms(package: str) -> list[str]:
    with zipfile.ZipFile(package) as archive:
        found = [re.fullmatch(r"runtimes/([^/]+)/native/[^/]+", name) for name in archive.namelist()]
    return sorted(match[1] for match in found if match)


def names(data: bytes, directory: str) -> bool:
    """Whether a file names the directory. An assembly has its texts in UTF-16."""
    ways = {directory.replace("\\", "/"), directory.replace("/", "\\")}
    return any(
        (way.rstrip("/\\") + end).encode(encoding) in data
        for way in ways
        for encoding in ("utf-8", "utf-16-le")
        for end in "/\\"
    )


def check(package: str, wanted: list[str], directories: list[str]) -> None:
    with zipfile.ZipFile(package) as archive:
        for entry in archive.infolist():
            print(f"{entry.file_size:>10} {entry.filename}")
            data = archive.read(entry)
            for directory in directories:
                if names(data, directory):
                    sys.exit(f"{package}: {entry.filename} names the directory {directory}")
    found = platforms(package)
    if found != sorted(wanted):
        sys.exit(f"{package} has the library for {found}, not for {sorted(wanted)}")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["range", version]:
            print(served(version))
        case ["platforms", package]:
            print(*platforms(package))
        case ["check", package, wanted, *directories]:
            check(package, wanted.split(), directories)
        case _:
            sys.exit(__doc__)
