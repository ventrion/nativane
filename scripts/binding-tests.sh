#!/usr/bin/env bash
# Runs everything that a binding has: its own tests, its examples, and the suite
# for bindings of nativane-conformance with its program.
#
#   scripts/binding-tests.sh cpp headless|gtk [address]
#
# With `address` everything runs with AddressSanitizer, which also finds what is
# not released. `gtk` needs GTK4 and a display, so it runs in the container of
# scripts/check.sh.
#
# Every language has its files in bindings/<language>, and here a function
# test_<language>. That builds what there is to build, runs the tests that only
# this language has, and then calls `examples` and `suite`, which are the same for
# all.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
language=${1:-} backend=${2:-} sanitizer=${3:-}
target=${CARGO_TARGET_DIR:-$root/target}

usage() {
    echo "usage: scripts/binding-tests.sh cpp headless|gtk [address]" >&2
    exit 2
}
[[ $sanitizer == "" || $sanitizer == address ]] || usage

case $backend in
    headless) features=(--no-default-features --features headless) ;;
    gtk) features=() ;;
    *) usage ;;
esac

# Where everything goes that is made here.
out=$target/bindings/$language/$backend${sanitizer:+-$sanitizer}
# The library, with the functions by which a test acts as the user.
library=$out/libnativane_ffi.so

build_library() {
    cargo build --locked -p nativane-ffi --no-default-features \
        --features "$backend inspect test-support"
    mkdir -p "$out"
    # Away from where the next build puts one without these functions. Only if it
    # is another one, so that nothing is linked again for it.
    cmp -s "$target/debug/libnativane_ffi.so" "$library" ||
        cp "$target/debug/libnativane_ffi.so" "$library"
}

# Runs a test program. A window that never closes ends here.
run() {
    echo "running $*"
    timeout --kill-after=5 60 "$@"
}

# examples <directory>: operates the programs `counter` and `form` in a directory
# as their user would. The test is that of the examples in Rust, which have the
# same ids and texts.
examples() {
    local names=(the_counter_counts the_form_greets_whoever_accepts_the_terms)
    NATIVANE_EXAMPLES=$1 timeout --kill-after=10 120 \
        cargo test --locked -p nativane "${features[@]}" --features inspect \
        --test examples -- --exact "${names[@]}" | tee "$out/examples.log"
    grep -q "^test result: ok. ${#names[@]} passed" "$out/examples.log"
}

# suite <command line of the program>
suite() {
    NATIVANE_BINDING=$* timeout --kill-after=10 120 \
        cargo test --locked -p nativane-conformance "${features[@]}" --test bindings
}

test_cpp() {
    local build=$out/build prefix=$out/prefix gtk=OFF components="" program
    if [[ $backend == gtk ]]; then
        gtk=ON components=gtk
    fi
    # The text that everyone reads first is the example that is tested.
    diff <(sed -n '/^```cpp$/,/^```$/p' bindings/cpp/README.md | sed '1d;$d') \
        <(sed 1,2d bindings/cpp/examples/counter.cpp)
    local flags=(-DCMAKE_BUILD_TYPE=Debug "-DCMAKE_INSTALL_PREFIX=$prefix")
    [[ -z $sanitizer ]] ||
        flags+=("-DCMAKE_CXX_FLAGS=-fsanitize=$sanitizer -fno-omit-frame-pointer")
    cmake -S bindings/cpp -B "$build" "${flags[@]}" "-DNATIVANE_LIBRARY=$library" \
        "-DNATIVANE_GTK=$gtk" -DNATIVANE_TESTS=ON
    cmake --build "$build" --parallel "${CARGO_BUILD_JOBS:-$(nproc)}"
    for program in "$build"/tests/*; do
        run "$program"
    done
    if [[ -z $sanitizer ]]; then
        cpp_package "$build" "$prefix" "$components"
    fi
    examples "$build/examples"
    suite "$build/conformance/conformance"
}

# The installed binding is found with CMake and with pkg-config.
cpp_package() {
    local build=$1 prefix=$2 components=$3 flags config
    rm -rf "$prefix" "$out/package"
    cmake --install "$build"
    cmake -S bindings/cpp/tests/package -B "$out/package" "-DCMAKE_PREFIX_PATH=$prefix" \
        "-DCOMPONENTS=$components"
    cmake --build "$out/package" --parallel
    config=$(find "$prefix" -name nativane.pc -printf '%h')
    read -ra flags < <(PKG_CONFIG_PATH=$config pkg-config --cflags --libs \
        "nativane${components:+-$components}")
    "${CXX:-c++}" -std=c++20 "bindings/cpp/examples/counter.cpp" -o "$out/package/with-pkg-config" \
        "${flags[@]}"
}

[[ -n $language && $(type -t "test_$language") == function ]] || usage
export LSAN_OPTIONS=suppressions=$root/crates/nativane-ffi/tests/c/leaks.supp:print_suppressions=0
build_library
"test_$language"
