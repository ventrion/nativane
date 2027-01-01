"""The shared library of a release of Nativane with its headers, taken from the archive of the
release: building it would need Rust. A recipe in the repository, which is not on Conan Center:
https://nativane.dev/docs/install-cpp/

    conan export packaging/conan --version=<a version in conandata.yml>

With the environment variable NATIVANE_ARCHIVE it takes that archive in place of the released one.
"""

import os

from conan import ConanFile
from conan.errors import ConanInvalidConfiguration
from conan.tools.files import copy, get, unzip


class NativaneConan(ConanFile):
    name = "nativane"
    description = "Native user interfaces with the controls of the platform, for C++20"
    license = "Apache-2.0"
    homepage = "https://nativane.dev/"
    url = "https://github.com/ventrion/nativane"
    package_type = "shared-library"
    # The library has a C interface: neither the compiler nor the build type matters.
    settings = "os", "arch"

    def _platform(self):
        return {
            ("Linux", "x86_64"): "linux-x86_64",
            ("Linux", "armv8"): "linux-aarch64",
            ("Macos", "x86_64"): "macos-universal",
            ("Macos", "armv8"): "macos-universal",
            ("Windows", "x86_64"): "windows-x86_64",
        }.get((str(self.settings.os), str(self.settings.arch)))

    def validate(self):
        if self._platform() is None:
            raise ConanInvalidConfiguration(
                f"Nativane has no archive for {self.settings.os} on {self.settings.arch}"
            )

    def build(self):
        into = os.path.join(self.build_folder, "archive")
        archive = os.getenv("NATIVANE_ARCHIVE")
        if archive:
            unzip(self, archive, destination=into, strip_root=True)
        else:
            source = self.conan_data["sources"][self.version][self._platform()]
            get(self, **source, destination=into, strip_root=True)

    def package(self):
        archive = os.path.join(self.build_folder, "archive")
        copy(self, "*", src=archive, dst=self.package_folder)
        for name in ("LICENSE", "THIRD-PARTY.txt"):
            copy(self, name, src=archive, dst=os.path.join(self.package_folder, "licenses"))

    def package_info(self):
        # The archive has its own files for CMake, which also know the component `gtk`:
        # `find_package` is to find those and none that Conan would write.
        self.cpp_info.set_property("cmake_find_mode", "none")
        self.cpp_info.builddirs = ["."]
        self.cpp_info.set_property("pkg_config_name", "nativane")
        self.cpp_info.libs = ["nativane_ffi.dll" if self.settings.os == "Windows" else "nativane_ffi"]
