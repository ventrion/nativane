#!/usr/bin/env bash
# The shared library of Nativane for those who do not build it: an archive for C, C++
# and Go, and a wheel for Python, for the platform on which this runs.
#
#   scripts/release/library.sh build    into target/dist
#   scripts/release/library.sh test     uses these files, and nothing else of the
#                                       checkout but the examples and what operates them
#
# On Linux it needs GTK 4.14 or later, and `test` a display. The files work on every
# system that has the C library and the GTK of this one or newer. On macOS they are for
# both processors, on Windows for x86_64. It needs CMake, uv, and for `test` Go.
#
# It has to work with the Bash of macOS, version 3.2, and with Git Bash.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
is_windows='' is_macos=''
if [[ $(uname) == Darwin ]]; then
    is_macos=yes
    # shellcheck source=scripts/macos/commands.sh
    source "$root/scripts/macos/commands.sh"
elif [[ ${OS:-} == Windows_NT ]]; then
    is_windows=yes
    # As all programs understand it, such as D:/nativane.
    root=$(cygpath -m "$root")
    # shellcheck source=scripts/windows/msvc.sh
    source "$root/scripts/windows/msvc.sh"
fi
cd "$root"

target=$root/target
dist=$target/dist
work=$target/release-work
version=$(cargo --quiet --locked xtask version)
library=libnativane_ffi.so component=gtk suffix=
targets=("$(uname -m)-unknown-linux-gnu")
platform=linux-$(uname -m)
if [[ $is_macos ]]; then
    library=libnativane_ffi.dylib component=appkit platform=macos-universal
    targets=(aarch64-apple-darwin x86_64-apple-darwin)
    # The oldest macOS that has all that the backend calls (ADR 0018).
    export MACOSX_DEPLOYMENT_TARGET=11.0
elif [[ $is_windows ]]; then
    library=nativane_ffi.dll component=win32 platform=windows-x86_64 suffix=.exe
    targets=(x86_64-pc-windows-msvc)
fi
name=nativane-$version-$platform

build() {
    local one built=()
    rm -rf "$dist" "$work"
    mkdir -p "$dist" "$work/lib"
    for one in "${targets[@]}"; do
        cargo build --locked --release -p nativane-ffi --target "$one"
        built+=("$target/$one/release/$library")
    done
    if [[ $is_macos ]]; then
        lipo -create "${built[@]}" -output "$work/lib/$library"
    else
        cp "${built[0]}" "$work/lib/$library"
    fi
    # The import library, which the linker of MSVC takes.
    [[ ! $is_windows ]] || cp "${built[0]}.lib" "$work/lib/$library.lib"
    uv run --no-project python scripts/release/licences.py "$work/THIRD-PARTY.txt" "${targets[@]}"
    archive
    wheel
    ls -l "$dist"
}

archive() {
    if [[ $is_windows ]]; then
        use_msvc
        export CMAKE_GENERATOR=Ninja CXX=cl
    fi
    cmake -S bindings/cpp -B "$work/cmake" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_LIBDIR=lib \
        "-DNATIVANE_LIBRARY=$work/lib/$library"
    cmake --install "$work/cmake" --prefix "$work/$name"
    cp LICENSE "$work/THIRD-PARTY.txt" "$work/$name"
    if [[ $is_windows ]]; then
        (cd "$work" && cmake -E tar cf "$dist/$name.zip" --format=zip "$name")
    else
        tar -C "$work" -czf "$dist/$name.tar.gz" "$name"
    fi
}

wheel() {
    local built
    export NATIVANE_LIBRARY=$work/lib/$library NATIVANE_THIRD_PARTY=$work/THIRD-PARTY.txt
    # As a Python for macOS 11 and both processors builds it.
    [[ ! $is_macos ]] || export _PYTHON_HOST_PLATFORM=macosx-11.0-universal2
    uv build --wheel --out-dir "$work/wheel" bindings/python
    built=("$work"/wheel/*.whl)
    if [[ $is_windows || $is_macos ]]; then
        cp "${built[0]}" "$dist"
    else
        # PyPI takes no wheel for "linux" but only one for a version of the C library.
        # The library would do with 2.34, but systems before 2.39 have no GTK 4.14: there
        # pip had better say that it has no wheel. auditwheel refuses if 2.39 is too old.
        uvx auditwheel@6.8.2 repair --plat "manylinux_2_39_$(uname -m)" --only-plat \
            --exclude '*' --wheel-dir "$dist" "${built[0]}"
    fi
}

# operate <directory>: starts the program `counter` there, or with NATIVANE_PYTHON the
# script, and operates it as its user would.
operate() {
    local status=0
    # Into a file and not a pipe, which a program that is left over would hold open.
    NATIVANE_EXAMPLES=$1 timeout --kill-after=10 120 \
        cargo test --locked -p nativane --features inspect --test examples \
        -- --exact the_counter_counts > "$work/operate.log" 2>&1 || status=$?
    cat "$work/operate.log"
    ((status == 0)) && grep -q '^test result: ok. 1 passed' "$work/operate.log"
}

test_archive() {
    # With a space, as the name of a user can give a directory one.
    local place="$work/test/a place" prefix
    rm -rf "$work/test"
    mkdir -p "$place" "$work/test/go"
    if [[ $is_windows ]]; then
        (cd "$place" && cmake -E tar xf "$dist/$name.zip")
        use_msvc
        export CMAKE_GENERATOR=Ninja CXX=cl
    else
        tar -C "$place" -xzf "$dist/$name.tar.gz"
    fi
    prefix=$place/$name
    ls "$prefix/LICENSE" "$prefix/THIRD-PARTY.txt"
    cmake -S bindings/cpp/tests/package -B "$work/test/cpp" -DCMAKE_BUILD_TYPE=Release \
        "-DCMAKE_PREFIX_PATH=$prefix" "-DCOMPONENTS=$component"
    cmake --build "$work/test/cpp"
    operate "$work/test/cpp"

    # Go, whose linker on Windows takes the DLL itself.
    local lib=$prefix/lib
    [[ ! $is_windows ]] || lib=$prefix/bin
    export GOFLAGS=-mod=readonly GOPROXY=off CGO_LDFLAGS="'-L$lib'"
    [[ $is_windows ]] || CGO_LDFLAGS+=" '-Wl,-rpath,$lib'"
    go -C bindings/go build -o "$work/test/go/counter$suffix" ./examples/counter
    [[ ! $is_windows ]] || cp "$lib/$library" "$work/test/go"
    operate "$work/test/go"
}

test_wheel() {
    local python installed=$work/test/python wheels=("$dist"/*.whl)
    uv python install 3.14
    python=$(uv python find --no-project 3.14)
    uv pip install --no-deps --python "$python" --target "$installed" "${wheels[0]}"
    (
        # The interpreter itself and not that of a virtual environment, which on Windows
        # starts another process than the one that the test then looks for.
        unset NATIVANE_LIBRARY
        export PYTHONPATH=$installed
        NATIVANE_PYTHON=$python operate "$root/bindings/python/examples"
        cd "$work/test"
        "$python" -c 'import nativane, os, sys
assert os.path.samefile(os.path.dirname(os.path.dirname(nativane.__file__)), sys.argv[1])' \
            "$installed"
    )
}

case ${1:-} in
    build) build ;;
    test)
        # Before the first `operate`, whose limit is for the program alone.
        cargo test --locked -p nativane --features inspect --test examples --no-run
        test_archive
        test_wheel
        ;;
    *)
        echo "usage: scripts/release/library.sh build|test" >&2
        exit 2
        ;;
esac
