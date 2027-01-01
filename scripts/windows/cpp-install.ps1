# The commands of docs/install-cpp.md on Windows, as scripts/cpp-install-steps.sh has them for
# Linux and macOS. scripts/cpp-install.sh runs it in the directory of an application that has its
# main.cpp, next to a checkout in ..\nativane. `cargo xtask gen` copies what is between the
# markers into the page. scripts/release/recipes.py writes the version.
#
#   scripts/windows/cpp-install.ps1 get|archive|fetch|vcpkg|conan|source|ship
param([Parameter(Mandatory)][ValidateSet("get", "archive", "fetch", "vcpkg", "conan", "source", "ship")][string]$Step)
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true

# Conan without installing it.
function conan { uvx conan @args }

switch ($Step) {
    get {
        # snippet: get-windows
        curl.exe -LO https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-windows-x86_64.zip
        Expand-Archive nativane-0.2.0-windows-x86_64.zip .
        # end: get-windows
    }
    archive {
        # snippet: build-windows
        cmake -B build "-DCMAKE_PREFIX_PATH=$PWD\nativane-0.2.0-windows-x86_64"
        cmake --build build --config Release
        # end: build-windows
    }
    fetch {
        # snippet: fetch-build-windows
        cmake -B build
        cmake --build build --config Release
        # end: fetch-build-windows
    }
    vcpkg {
        # snippet: vcpkg-windows
        cmake -B build "-DCMAKE_TOOLCHAIN_FILE=$env:VCPKG_ROOT\scripts\buildsystems\vcpkg.cmake" `
            "-DVCPKG_OVERLAY_PORTS=$PWD\..\nativane\packaging\vcpkg\ports"
        cmake --build build --config Release
        # end: vcpkg-windows
    }
    conan {
        # snippet: conan-windows
        conan profile detect --exist-ok
        conan export ..\nativane\packaging\conan --version=0.2.0
        conan install . --output-folder=build --build=missing
        cmake -B build "-DCMAKE_TOOLCHAIN_FILE=build\conan_toolchain.cmake"
        cmake --build build --config Release
        # end: conan-windows
    }
    source {
        # snippet: source-windows
        cargo build --release -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
        cmake -S ..\nativane\bindings\cpp -B build-nativane `
            "-DNATIVANE_LIBRARY=$PWD\..\nativane\target\release\nativane_ffi.dll"
        cmake --install build-nativane --config Release --prefix "$PWD\nativane-installed"
        cmake -B build "-DCMAKE_PREFIX_PATH=$PWD\nativane-installed"
        cmake --build build --config Release
        # end: source-windows
    }
    ship {
        # snippet: ship-command-windows
        cmake --install build --config Release --prefix dist
        # end: ship-command-windows
    }
}
