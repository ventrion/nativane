# The commands of docs/install-cpp.md on Linux and macOS, for `source`: scripts/cpp-install.sh
# runs each in the directory of an application that has its main.cpp, next to a checkout in
# ../nativane. `cargo xtask gen` copies what is between the markers into the page. Windows has
# its commands in scripts/windows/cpp-install.ps1. scripts/release/recipes.py writes the version.
# shellcheck shell=bash

# The archive of the release, unpacked here.
get_linux() {
    # snippet: get-linux
    curl -L https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-linux-$(uname -m).tar.gz | tar xz
    # end: get-linux
}

get_macos() {
    # snippet: get-macos
    curl -L https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-macos-universal.tar.gz | tar xz
    # end: get-macos
}

build_archive_linux() {
    # snippet: build-linux
    cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$PWD/nativane-0.2.0-linux-$(uname -m)"
    cmake --build build
    # end: build-linux
}

build_archive_macos() {
    # snippet: build-macos
    cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$PWD/nativane-0.2.0-macos-universal"
    cmake --build build
    # end: build-macos
}

build_pkg_config() {
    # snippet: pkg-config
    export PKG_CONFIG_PATH="$PWD/nativane-0.2.0-linux-$(uname -m)/lib/pkgconfig"
    c++ -std=c++20 main.cpp -o notes $(pkg-config --cflags --libs nativane) \
        -Wl,-rpath,"$(pkg-config --variable=libdir nativane)"
    # end: pkg-config
}

build_fetch() {
    # snippet: fetch-build
    cmake -B build -DCMAKE_BUILD_TYPE=Release
    cmake --build build
    # end: fetch-build
}

build_vcpkg() {
    # snippet: vcpkg
    cmake -B build -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_TOOLCHAIN_FILE="$VCPKG_ROOT/scripts/buildsystems/vcpkg.cmake" \
        -DVCPKG_OVERLAY_PORTS="$PWD/../nativane/packaging/vcpkg/ports"
    cmake --build build
    # end: vcpkg
}

build_conan() {
    # snippet: conan
    conan profile detect --exist-ok
    conan export ../nativane/packaging/conan --version=0.2.0
    conan install . --output-folder=build --build=missing
    cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_TOOLCHAIN_FILE=build/conan_toolchain.cmake
    cmake --build build
    # end: conan
}

build_source() {
    local library=libnativane_ffi.so
    [[ $(uname) != Darwin ]] || library=libnativane_ffi.dylib
    if [[ $(uname) == Darwin ]]; then
        # snippet: source-macos
        (cd ../nativane && cargo build --release -p nativane-ffi)
        cmake -S ../nativane/bindings/cpp -B build-nativane \
            -DNATIVANE_LIBRARY="$PWD/../nativane/target/release/libnativane_ffi.dylib"
        cmake --install build-nativane --prefix "$PWD/nativane-installed"
        cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
        cmake --build build
        # end: source-macos
    else
        # snippet: source-linux
        (cd ../nativane && cargo build --release -p nativane-ffi)
        cmake -S ../nativane/bindings/cpp -B build-nativane \
            -DNATIVANE_LIBRARY="$PWD/../nativane/target/release/libnativane_ffi.so"
        cmake --install build-nativane --prefix "$PWD/nativane-installed"
        cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
        cmake --build build
        # end: source-linux
    fi
}

ship() {
    # snippet: ship-command
    cmake --install build --prefix dist
    # end: ship-command
}
