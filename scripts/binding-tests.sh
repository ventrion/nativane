#!/usr/bin/env bash
# Runs everything that a binding has: its own tests, its examples, and the suite
# for bindings of nativane-conformance with its program.
#
#   scripts/binding-tests.sh cpp headless|gtk [address]
#   scripts/binding-tests.sh python headless|gtk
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
    echo "       scripts/binding-tests.sh python headless|gtk" >&2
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

# examples <directory> [test...]: operates the programs `counter`, `form` and `tasks` in a
# directory as their user would. The test is that of the examples in Rust, which
# have the same ids and texts.
examples() {
    local directory=$1
    shift
    local names=("$@")
    ((${#names[@]})) || names=(the_counter_counts the_form_greets_whoever_accepts_the_terms
        the_tasks_are_added_ticked_off_and_removed)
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

# On the host with versions of Python that uv installs, and in the container with
# the one that is there, which has PyGObject.
test_python() {
    local files=bindings/python python version example programs=$out/examples
    export NATIVANE_LIBRARY=$library PYTHONPATH=$root/$files/src PYTHONPYCACHEPREFIX=$out/pycache
    if [[ $backend == headless ]]; then
        # The text that everyone reads first is the example that is tested.
        diff <(sed -n '/^```python$/,/^```$/p' $files/README.md | sed '1d;$d') \
            $files/examples/counter.py
        python_checks "$files"
        # The oldest, the newest, and that without the global interpreter lock.
        for version in 3.11 3.14t 3.14; do
            python=$(uv python find --offline --no-project "$version" 2> /dev/null) || {
                uv python install "$version"
                python=$(uv python find --offline --no-project "$version")
            }
            run "$python" -W error -m unittest discover -s $files/tests
        done
        python_wheel "$files" "$python"
    else
        python=$(command -v python3)
        run "$python" -W error -m unittest discover -s $files/tests
    fi
    mkdir -p "$programs"
    for example in counter form tasks; do
        printf '#!/bin/sh\nexec "%s" "%s"\n' "$python" "$root/$files/examples/$example.py" \
            > "$programs/$example"
        chmod +x "$programs/$example"
    done
    examples "$programs"
    suite "$python" "$root/$files/conformance"
}

# Runs a tool of Python in a version that never changes by itself. It needs the
# network only the first time.
python_tool() {
    uv tool run --offline "$1" --version > /dev/null 2>&1 || uv tool run "$1" --version
    echo "running $*"
    uv tool run --offline "$@"
}

# The look of the files, and their types: tests/types_rejected.py says what the
# two checkers of types have to refuse.
python_checks() (
    cd "$1"
    export RUFF_CACHE_DIR=$out/ruff MYPY_CACHE_DIR=$out/mypy
    python_tool ruff@0.17.8 format --check .
    python_tool ruff@0.17.8 check .
    python_tool mypy@2.5.0
    python_tool pyright@1.1.414
)

# The wheel brings the library along, so it needs neither of the variables.
python_wheel() {
    local files=$1 python=$2 build=(uv build --wheel --python "$2" --out-dir "$out/wheel")
    rm -rf "$out/wheel" "$out/installed"
    "${build[@]}" --offline "$files" || "${build[@]}" "$files"
    uv pip install --offline --no-deps --python "$python" --target "$out/installed" "$out"/wheel/*.whl
    env -u NATIVANE_LIBRARY PYTHONPATH="$out/installed" "$python" -c '
import nativane, sys
assert nativane.__file__.startswith(sys.argv[1]), nativane.__file__
nativane.App("dev.nativane.Wheel").run(lambda ui: (ui.window(), ui.quit()))' "$out/installed"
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
