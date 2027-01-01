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

# shellcheck source=scripts/release/common.sh
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
cd "$root"

dist=$target/dist
work=$target/release-work
version=$(cargo --quiet --locked xtask version)
library=${prefix}nativane_ffi.$extension
name=nativane-$version-$platform

build() {
    local one built=()
    rm -rf "$dist" "$work"
    mkdir -p "$dist" "$work/lib"
    remap_paths
    for one in "${targets[@]}"; do
        cargo build --locked --release -p nativane-ffi --target "$one" \
            ${remap[@]+"${remap[@]}"}
        built+=("$target/$one/release/$library")
    done
    merge_library "$work/lib/$library" "${built[@]}"
    without_build_paths "$work/lib/$library"
    uv run --no-project python scripts/release/licences.py "$work/THIRD-PARTY.txt" "${targets[@]}"
    archive
    wheel
    ls -l "$dist"
}

archive() {
    cmake_compiler
    cmake -S bindings/cpp -B "$work/cmake" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_LIBDIR=lib \
        "-DNATIVANE_LIBRARY=$work/lib/$library"
    cmake --install "$work/cmake" --prefix "$work/$name"
    cp LICENSE "$work/THIRD-PARTY.txt" "$work/$name"
    pack "$work" "$name" "$dist"
}

wheel() {
    export NATIVANE_LIBRARY=$work/lib/$library NATIVANE_THIRD_PARTY=$work/THIRD-PARTY.txt
    build_wheel bindings/python "$dist"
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
    local place="$work/test/a place" installed
    rm -rf "$work/test"
    mkdir -p "$place" "$work/test/go"
    unpack "$dist" "$name" "$place"
    cmake_compiler
    installed=$place/$name
    ls "$installed/LICENSE" "$installed/THIRD-PARTY.txt"
    local lib=$installed/lib
    [[ ! $is_windows ]] || lib=$installed/bin
    without_build_paths "$lib/$library"
    cmake -S bindings/cpp/tests/package -B "$work/test/cpp" -DCMAKE_BUILD_TYPE=Release \
        "-DCMAKE_PREFIX_PATH=$installed" "-DCOMPONENTS=$component"
    # Also with the oldest CMake that we promise, which treats packages differently.
    uvx --from cmake==3.21.4 cmake -S bindings/cpp/tests/package -B "$work/test/cpp-oldest" \
        "-DCMAKE_PREFIX_PATH=$installed" "-DCOMPONENTS=$component"
    cmake --build "$work/test/cpp"
    operate "$work/test/cpp"

    # Go, whose linker on Windows takes the DLL itself.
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
    # As the wheel has it, which on Linux is a copy that auditwheel has written.
    local shipped
    shipped=$(find "$installed" -type f -name "*nativane_ffi*.$extension" | head -n 1)
    [[ -n $shipped ]] || { echo "the wheel has no library" >&2; exit 1; }
    without_build_paths "$shipped"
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
