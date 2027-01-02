#!/usr/bin/env bash
# Follows docs/extensions.md, the page for whoever writes an extension, as an author does: in an
# empty directory next to a checkout, under a name of its own, `acme-gauge` with the kind
# `Gauge`, and without Windows. A program in each language then shows its control. `cargo xtask
# gen` copies the steps between the markers into the page, so what it says is what is run here.
#
#   scripts/extension-setup.sh
#
# It needs GTK4 and a display, so it runs in the container of scripts/check.sh, after the
# command `nativane` has been built. With UPDATE_SESSION=1 it writes what the page shows of
# that command.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
target=${CARGO_TARGET_DIR:-$root/target}
session=$root/docs/reference/session/extension.txt
# With a space, as the name of a user can give a directory one.
work="$target/extension setup"

# A checkout of its own with links into this one, and one target directory.
rm -rf "$work"
mkdir -p "$work/nativane" "$work/acme-gauge" "$work/run"
chmod 700 "$work/run"
for entry in "$root"/*; do
    [[ ${entry##*/} == target ]] || ln -s "$entry" "$work/nativane/"
done
ln -s "$target" "$work/nativane/target"
# Here the build for others is the debug build, where everything is built already.
mkdir -p "$work/acme-gauge/target" "$target/debug"
ln -s "$target/debug" "$work/acme-gauge/target/debug"
ln -s "$target/debug" "$work/acme-gauge/target/release"
export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=$work/run
export GOCACHE=$target/go-cache GOTOOLCHAIN=local GOPROXY=off
unset CARGO_TARGET_DIR
PATH=$target/debug:$PATH
cd "$work/acme-gauge"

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
    # The page shows that of the sample, whose kind has another name.
    if [[ $1 == run_rust && ${UPDATE_SESSION:-} ]]; then
        sed s/Gauge/Stepper/g seen > "$session"
    fi
    diff <(sed s/Stepper/Gauge/g "$session") seen || fail "the page shows something else"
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
    cmake -B build -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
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
    # Where the library of the extension is.
    export LD_LIBRARY_PATH="$PWD/target/release"
    NATIVANE_INSPECT=1 python3 examples/number.py
    # end: python
}

run_go() {
    # snippet: go
    cd go
    libraries="$PWD/../target/release" nativane="$PWD/../../nativane/target/debug"
    # Go splits it at spaces, but not what is in quotes of its own.
    export CGO_LDFLAGS="'-L$libraries' '-Wl,-rpath,$libraries' '-L$nativane' '-Wl,-rpath,$nativane'"
    NATIVANE_INSPECT=1 go run ./examples/number
    # end: go
}

run_typescript() {
    # snippet: typescript
    # The addon with which Node calls Nativane.
    (cd ../nativane && scripts/typescript-addon.sh target/debug)
    export NATIVANE_ADDON="$PWD/../nativane/target/debug/nativane.node"
    # Where the package looks for the library of the extension.
    mkdir -p typescript/lib
    ln -sfn ../../target/release "typescript/lib/linux-$(node -p process.arch)"
    cd typescript
    npm install --no-save ../../nativane/bindings/typescript
    NATIVANE_INSPECT=1 node examples/number.ts
    # end: typescript
}

run_csharp() {
    export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
    # snippet: csharp
    dotnet build csharp/examples/number -o build-csharp
    # A program takes the libraries that are beside it.
    cp ../nativane/target/debug/libnativane_ffi.so target/release/libacme_gauge.so build-csharp
    NATIVANE_INSPECT=1 ./build-csharp/number
    # end: csharp
}

# It writes over nothing that is there.
mkdir ../taken && touch ../taken/Cargo.toml
if (cd ../taken && ../nativane/scripts/extension-new.sh a-b Ab a.example/go) > log 2>&1 ||
    [[ $(ls ../taken) != Cargo.toml ]]; then
    fail "extension-new.sh writes into a directory that has one of its files"
fi
# snippet: copy
../nativane/scripts/extension-new.sh acme-gauge Gauge github.com/acme/widgets/go
# end: copy
# Windows is left out, as the page says it is done.
sed -i '/"win32.rs"/d' src/lib.rs
rm src/win32.rs
# snippet: generate
cargo run --manifest-path ../nativane/Cargo.toml -p nativane-bindgen -- extension.toml .
# end: generate
# Not for the reader: the checkout above has a workspace, on the host.
printf '\n[workspace]\n' >> Cargo.toml
cp "$root/Cargo.lock" .
operate run_rust
build_libraries
build_cpp
operate run_cpp
operate run_python
operate run_go
export npm_config_audit=false npm_config_fund=false npm_config_ignore_scripts=true
operate run_typescript
# The container of scripts/check.sh has no .NET, so there extension-new.sh leaves it out.
if [[ -d csharp ]]; then
    operate run_csharp
else
    echo "run_csharp: left out"
fi
