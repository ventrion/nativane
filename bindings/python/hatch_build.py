"""Puts the library into the wheel, next to the package.

The variable `NATIVANE_LIBRARY` names the file, which has to be built with the
backend of the platform: `cargo build --release -p nativane-ffi`.
"""

from __future__ import annotations

import os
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
        license_file = os.path.join(self.root, "../../LICENSE")
        build_data["force_include"][library] = f"nativane/{name}"
        build_data["force_include"][license_file] = "nativane/LICENSE"
        # One wheel for every Python from 3.11 on, with and without the GIL, as
        # nothing in it is compiled for one. The library is for one platform.
        platform = sysconfig.get_platform().replace("-", "_").replace(".", "_")
        build_data["tag"] = f"py3-none-{platform}"
        build_data["pure_python"] = False
