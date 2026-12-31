#!/usr/bin/env bash
# Follows docs/extensions.md, the page for whoever writes an extension: makes the sample in an
# empty directory next to a checkout, with the files of extensions/sample that are written by
# hand, and has a program in each language show its control. `cargo xtask gen` copies the
# steps between the markers into the page, so what it says is what is run here.
#
#   scripts/extension-setup.sh
#
# It needs GTK4 and a display, so it runs in the container of scripts/check.sh, after the
# command `nativane` has been built. With UPDATE_SESSION=1 it writes what the page shows of
# that command.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
target=${CARGO_TARGET_DIR:-$root/target}
sample=$root/extensions/sample
session=$root/docs/reference/session/extension.txt
# With a space, as the name of a user can give a directory one.
work="$target/extension setup"

# A checkout of its own with links into this one, and one target directory.
rm -rf "$work"
mkdir -p "$work/nativane" "$work/stepper" "$work/run"
chmod 700 "$work/run"
for entry in "$root"/*; do
    [[ ${entry##*/} == target ]] || ln -s "$entry" "$work/nativane/"
done
ln -s "$target" "$work/nativane/target"
# Here the build for others is the debug build, where everything is built already.
mkdir -p "$work/stepper/target" "$target/debug"
ln -s "$target/debug" "$work/stepper/target/debug"
ln -s "$target/debug" "$work/stepper/target/release"
export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=$work/run
export GOCACHE=$target/go-cache GOTOOLCHAIN=local GOPROXY=off
unset CARGO_TARGET_DIR
PATH=$target/debug:$PATH
cd "$work/stepper"

# What the author writes.
copy() {
    local file
    for file in "$@"; do
        mkdir -p "$(dirname "$file")"
        cp "$sample/$file" "$file"
    done
}

app=''
fail() {
    echo "$1" >&2
    tail -n 30 log >&2
    [[ -z $app ]] || kill "$app" 2> /dev/null || true
    exit 1
}

look() {
    # snippet: look
    nativane tree
    nativane set-value number 7
    nativane click number more
    nativane click reset
    nativane issues
    # end: look
}

# operate <function>: starts the program, and does with it what the page says.
operate() {
    "$1" > log 2>&1 &
    app=$!
    # The first start may compile.
    local deadline=$((SECONDS + 200))
    until nativane tree > tree 2> /dev/null; do
        kill -0 "$app" 2> /dev/null || fail "the program has ended"
        ((SECONDS < deadline)) || fail "the program cannot be reached"
        sleep 0.1
    done
    # The commands and what they print, as somebody sees it who types them.
    local command
    while read -r command; do
        printf '$ %s\n' "$command"
        bash -c "$command" || fail "$command has failed"
    done < <(declare -f look | sed -n 's/^    \(nativane .*[^;]\);*$/\1/p') > seen
    nativane close main > /dev/null
    wait "$app" || fail "the program has failed"
    app=''
    if [[ $1 == run_rust && ${UPDATE_SESSION:-} ]]; then
        cp seen "$session"
    fi
    diff "$session" seen || fail "the page shows something else"
    echo "$1: the program was built, operated and closed"
}

run_rust() {
    # snippet: rust
    NATIVANE_INSPECT=1 cargo run --example number
    # end: rust
}

build_libraries() {
    cargo() {
        [[ $2 != --release ]] || set -- "$1" "${@:3}"
        command cargo "$@"
    }
    # snippet: libraries
    cargo build --release --lib --no-default-features --features "c-abi widget"
    (cd ../nativane && cargo build -p nativane-ffi)
    # end: libraries
    unset -f cargo
}

build_cpp() {
    # snippet: cpp
    cmake -S ../nativane/bindings/cpp -B build-nativane \
        -DNATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.so"
    cmake --install build-nativane --prefix "$PWD/nativane-installed"
    cmake -B build -DCMAKE_PREFIX_PATH="$PWD/nativane-installed" \
        -DNATIVANE_SAMPLE_LIBRARY="$PWD/target/release/libnativane_sample.so"
    cmake --build build
    # end: cpp
}

run_cpp() {
    # snippet: cpp-run
    NATIVANE_INSPECT=1 ./build/number
    # end: cpp-run
}

run_python() {
    # snippet: python
    export PYTHONPATH="$PWD/python/src:$PWD/../nativane/bindings/python/src"
    export NATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.so"
    export NATIVANE_SAMPLE_LIBRARY="$PWD/target/release/libnativane_sample.so"
    NATIVANE_INSPECT=1 python3 examples/number.py
    # end: python
}

run_go() {
    # snippet: go
    cd go
    go mod init github.com/ventrion/nativane/extensions/sample/go
    go mod edit -require github.com/ventrion/nativane/bindings/go@v0.0.0 \
        -replace github.com/ventrion/nativane/bindings/go=../../nativane/bindings/go
    libraries="$PWD/../target/release" nativane="$PWD/../../nativane/target/debug"
    # Go splits it at spaces, but not what is in quotes of its own.
    export CGO_LDFLAGS="'-L$libraries' '-Wl,-rpath,$libraries' '-L$nativane' '-Wl,-rpath,$nativane'"
    NATIVANE_INSPECT=1 go run ./examples/number
    # end: go
}

copy extension.toml
# snippet: generate
cargo run --manifest-path ../nativane/Cargo.toml -p nativane-bindgen -- extension.toml .
# end: generate
cp "$root/docs/reference/apps/extension/Cargo.toml" .
# Not for the reader: the checkout above has a workspace, on the host.
printf '\n[workspace]\n' >> Cargo.toml
cp "$root/Cargo.lock" .
copy src/{lib,platform,gtk,stand_in}.rs examples/number.rs
operate run_rust
build_libraries
copy CMakeLists.txt examples/number.cpp
build_cpp
operate run_cpp
copy python/src/nativane_sample/__init__.py examples/number.py
operate run_python
copy go/examples/number/main.go
operate run_go
