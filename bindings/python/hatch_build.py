"""Puts the library into the wheel, next to the package.

The variable `NATIVANE_LIBRARY` names the file, which has to be built with the
backend of the platform: `cargo build --release -p nativane-ffi`. `NATIVANE_THIRD_PARTY`
can name a file with the licences of what is compiled into it, for a wheel that goes to
others: scripts/release/library.sh.

The wheel of an extension is made with this too: scripts/release/extension.sh
puts it next to a copy of its project and says with `NATIVANE_WHEEL_PACKAGE` which
package the library goes into, and with `NATIVANE_WHEEL_LICENSES` in which directory
its files `LICENSE*` are.
"""

from __future__ import annotations

import glob
import os
import subprocess
import sys
import sysconfig
from typing import Any

from hatchling.builders.hooks.plugin.interface import BuildHookInterface


class LibraryHook(BuildHookInterface[Any]):
    def initialize(self, version: str, build_data: dict[str, Any]) -> None:
        if version == "editable":
            # The variable says at run time which library it is.
            return
        library = os.environ.get("NATIVANE_LIBRARY")
        if not library or not os.path.isfile(library):
            raise FileNotFoundError(
                "NATIVANE_LIBRARY has to name the library that goes into the wheel, "
                f"not {library!r}"
            )
        name = os.path.basename(library)
        package = os.environ.get("NATIVANE_WHEEL_PACKAGE") or "nativane"
        build_data["force_include"][library] = f"{package}/{name}"
        licences = []
        if directory := os.environ.get("NATIVANE_WHEEL_LICENSES"):
            licences = sorted(
                glob.glob(os.path.join(glob.escape(directory), "LICENSE*"))
            )
        elif package == "nativane":
            licences = [os.path.join(self.root, "../../LICENSE")]
        for licence in licences:
            build_data["force_include"][licence] = (
                f"{package}/{os.path.basename(licence)}"
            )
        if third_party := os.environ.get("NATIVANE_THIRD_PARTY"):
            build_data["force_include"][third_party] = f"{package}/THIRD-PARTY.txt"
        # One wheel for every Python from 3.11 on, with and without the GIL, as
        # nothing in it is compiled for one. The library is for one platform.
        build_data["tag"] = f"py3-none-{_platform(library)}"
        build_data["pure_python"] = False


def _platform(library: str) -> str:
    """What the wheel is for, as its tag says it."""
    platform = sysconfig.get_platform()
    if sys.platform == "darwin":
        # A Python for two processors says "universal2", whatever the library is for.
        system, version, _ = platform.split("-")
        archs = subprocess.check_output(["lipo", "-archs", library], text=True).split()
        arch = "universal2" if len(archs) > 1 else archs[0]
        major, _, minor = version.partition(".")
        # There is no Mac with an arm64 before macOS 11.
        if arch == "arm64" and int(major) < 11:
            major, minor = "11", "0"
        platform = f"{system}-{major}.{minor or 0}-{arch}"
    return platform.replace("-", "_").replace(".", "_")
