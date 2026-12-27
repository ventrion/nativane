#!/usr/bin/env bash
# Runs everything that a binding has: its own tests, its examples, and the suite
# for bindings of nativane-conformance with its program.
#
#   scripts/binding-tests.sh cpp headless|gtk [address]
#   scripts/binding-tests.sh go headless|gtk [race]
#
# With `address` everything runs with AddressSanitizer, which also finds what is
# not released, and with `race` with the race detector of Go. `gtk` needs GTK4 and
# a display, so it runs in the container of scripts/check.sh.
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
    echo "       scripts/binding-tests.sh go headless|gtk [race]" >&2
    exit 2
}
case $language-$sanitizer in
    *- | cpp-address | go-race) ;;
    *) usage ;;
esac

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

# examples <directory> [test...]: operates the programs `counter` and `form` in a
# directory as their user would. The test is that of the examples in Rust, which
# have the same ids and texts.
examples() {
    local directory=$1
    shift
    local names=("$@")
    ((${#names[@]})) || names=(the_counter_counts the_form_greets_whoever_accepts_the_terms)
    NATIVANE_EXAMPLES=$directory timeout --kill-after=10 120 \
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
    # With a space, as a home directory may have one.
    local build=$out/build prefix="$out/a prefix" gtk=OFF components="" program
    if [[ $backend == gtk ]]; then
        gtk=ON components=gtk
    fi
    # The text that everyone reads first is the example that is tested.
    diff <(sed -n '/^```cpp$/,/^```$/p' bindings/cpp/README.md | sed '1d;$d') \
        <(sed 1,2d bindings/cpp/examples/counter.cpp)
    local flags=(-DCMAKE_BUILD_TYPE=Debug)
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

# The installed binding is found with CMake and with pkg-config, as the README
# says it: the prefix is given only when it is installed.
cpp_package() {
    local build=$1 prefix=$2 components=$3 moved=$out/moved
    rm -rf "$prefix" "$out/package" "$out/plain" "$moved"
    cmake --install "$build" --prefix "$prefix"
    cmake -S bindings/cpp/tests/package -B "$out/package" "-DCMAKE_PREFIX_PATH=$prefix" \
        "-DCOMPONENTS=$components"
    cmake --build "$out/package" --parallel
    examples "$out/package" the_counter_counts
    cpp_pkg_config "$prefix" "$components"
    # Without a space in the prefix, the installed files can also be moved.
    cmake --install "$build" --prefix "$out/plain"
    mv "$out/plain" "$moved"
    cpp_pkg_config "$moved" "$components"
}

cpp_pkg_config() {
    local prefix=$1 components=$2 flags config libdir with=$out/with-pkg-config
    config=$(find "$prefix" -name nativane.pc -printf '%h')
    libdir=$(dirname "$config")
    # Without -r, `read` takes the "\ " of pkg-config for a space in a word.
    # shellcheck disable=SC2162
    read -a flags < <(PKG_CONFIG_PATH=$config pkg-config --cflags --libs \
        "nativane${components:+-$components}")
    rm -rf "$with"
    mkdir -p "$with"
    "${CXX:-c++}" -std=c++20 bindings/cpp/examples/counter.cpp -o "$with/counter" "${flags[@]}"
    if [[ $components == gtk ]]; then
        "${CXX:-c++}" -std=c++20 bindings/cpp/tests/package/content.cpp -o "$with/content" \
            "${flags[@]}"
    fi
    LD_LIBRARY_PATH=$libdir examples "$with" the_counter_counts
}

test_go() {
    local programs=$out/programs packages=(.) flags=() flags_of_tests=()
    [[ $sanitizer == race ]] && flags+=(-race)
    if [[ $backend == gtk ]]; then
        flags+=(-tags gtk)
        packages+=(./gtk)
    fi
    export GOCACHE=$target/go-cache GOTOOLCHAIN=local GOFLAGS=-mod=readonly GOPROXY=off
    export CGO_LDFLAGS="-L$out -Wl,-rpath,$out"
    # Otherwise each program waits a second at its end for further reports.
    export GORACE=atexit_sleep_ms=0
    # The text that everyone reads first is the example that is tested.
    diff <(sed -n '/^```go$/,/^```$/p' bindings/go/README.md | sed '1d;$d') \
        <(sed 1d bindings/go/examples/counter/main.go)
    local unformatted
    unformatted=$(gofmt -l bindings/go)
    [[ -z $unformatted ]] || { echo "not as gofmt wants it: $unformatted" >&2; return 1; }
    if [[ -z $sanitizer ]]; then
        go -C bindings/go vet "${flags[@]}" ./...
    else
        # What must not compile is the same here, and takes a build of its own.
        flags_of_tests=(-skip TestTypesAreCheckedByTheCompiler)
    fi
    # -count=1, because Go does not see that the library has changed. The limit is
    # for the tests alone, as the first build takes a while.
    go -C bindings/go test -timeout 60s -count=1 "${flags[@]}" "${flags_of_tests[@]}" "${packages[@]}"
    go -C bindings/go build "${flags[@]}" -o "$programs/" ./examples/... ./conformance
    examples "$programs"
    suite "$programs/conformance"
}

[[ -n $language && $(type -t "test_$language") == function ]] || usage
export LSAN_OPTIONS=suppressions=$root/crates/nativane-ffi/tests/c/leaks.supp:print_suppressions=0
build_library
"test_$language"
