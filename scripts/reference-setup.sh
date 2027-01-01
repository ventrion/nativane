#!/usr/bin/env bash
# Follows the steps of the references of the skill for coding agents: makes an
# application next to a checkout, builds it, starts it, reaches it with the
# command `nativane` and closes it. `cargo xtask gen` copies the steps between
# the markers into the skill, so what it says is what is run here.
#
#   scripts/reference-setup.sh rust|cpp|python|go|typescript
#
# It needs GTK4 and a display, so it runs in the container of scripts/check.sh,
# after the command has been built. On macOS it runs as it is, and follows the steps for
# that where they differ.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
target=${CARGO_TARGET_DIR:-$root/target}
language=${1:-}
system=
if [[ $(uname) == Darwin ]]; then
    system=_macos
fi
apps=$root/docs/reference/apps
# The same place each time, so that nothing is built twice. With a space, as the name
# of a user can give a directory one: the steps have to bear it.
work="$target/reference setup"
checkout=$work/nativane
nativane=$target/debug/nativane

usage() {
    echo "usage: scripts/reference-setup.sh rust|cpp|python|go|typescript" >&2
    exit 2
}

# The command, as the skill says to install it. Here as a debug build, which is
# there already.
install_command() {
    export CARGO_INSTALL_ROOT=$work/installed
    cargo() { command cargo "$@" --debug --force; }
    # snippet: command
    cargo install --locked --path ../nativane/crates/nativane-cli
    # end: command
    unset -f cargo
    "$CARGO_INSTALL_ROOT/bin/nativane" --version
}

build_rust() {
    install_command
    cp "$apps/Cargo.toml" .
    # Not for the reader: the checkout above has a workspace, on the host.
    printf '\n[workspace]\n' >> Cargo.toml
    cp "$checkout/Cargo.lock" .
    mkdir src
    cp "$checkout/crates/nativane/examples/tasks.rs" src/main.rs
}

run_rust() {
    # snippet: rust-run
    NATIVANE_INSPECT=1 cargo run
    # end: rust-run
}

build_cpp() {
    cp "$apps/CMakeLists.txt" .
    cp "$checkout/bindings/cpp/examples/tasks.cpp" main.cpp
    # snippet: cpp-build
    # The library of Nativane, installed from the checkout into a directory.
    (cd ../nativane && cargo build -p nativane-ffi)
    cmake -S ../nativane/bindings/cpp -B build-nativane \
        -DNATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.so"
    cmake --install build-nativane --prefix "$PWD/nativane-installed"
    # The application, which finds it there.
    cmake -B build -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
    cmake --build build
    # end: cpp-build
}

build_cpp_macos() {
    cp "$apps/CMakeLists.txt" .
    cp "$checkout/bindings/cpp/examples/tasks.cpp" main.cpp
    # snippet: cpp-build-macos
    (cd ../nativane && cargo build -p nativane-ffi)
    cmake -S ../nativane/bindings/cpp -B build-nativane \
        -DNATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.dylib"
    cmake --install build-nativane --prefix "$PWD/nativane-installed"
    cmake -B build -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
    cmake --build build
    # end: cpp-build-macos
}

run_cpp() {
    # snippet: cpp-run
    NATIVANE_INSPECT=1 ./build/notes
    # end: cpp-run
}

build_python() {
    cp "$checkout/bindings/python/examples/tasks.py" notes.py
    # snippet: python-build
    (cd ../nativane && cargo build -p nativane-ffi)
    export PYTHONPATH="$PWD/../nativane/bindings/python/src"
    export NATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.so"
    # end: python-build
}

build_python_macos() {
    cp "$checkout/bindings/python/examples/tasks.py" notes.py
    # Apple's python3 is too old. Then that of uv, under the same name.
    if ! python3 -c 'import sys; sys.exit(sys.version_info < (3, 11))' 2> /dev/null; then
        uv venv --offline --no-project --python 3.14+gil "$work/python/venv"
        PATH="$work/python/venv/bin:$PATH"
    fi
    # snippet: python-build-macos
    (cd ../nativane && cargo build -p nativane-ffi)
    export PYTHONPATH="$PWD/../nativane/bindings/python/src"
    export NATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.dylib"
    # end: python-build-macos
}

run_python() {
    # snippet: python-run
    NATIVANE_INSPECT=1 python3 notes.py
    # end: python-run
}

build_go() {
    cp "$checkout/bindings/go/examples/tasks/main.go" .
    export GOCACHE=$target/go-cache GOTOOLCHAIN=local GOPROXY=off
    # snippet: go-build
    (cd ../nativane && cargo build -p nativane-ffi)
    go mod init example.com/notes
    go mod edit -require github.com/ventrion/nativane/bindings/go@v0.0.0 \
        -replace github.com/ventrion/nativane/bindings/go=../nativane/bindings/go
    # Go splits it at spaces, but not what is in quotes of its own.
    export CGO_LDFLAGS="'-L$PWD/../nativane/target/debug' '-Wl,-rpath,$PWD/../nativane/target/debug'"
    # end: go-build
}

run_go() {
    # snippet: go-run
    NATIVANE_INSPECT=1 go run .
    # end: go-run
}

# What the steps for TypeScript need, as far as the reader has it already.
prepare_typescript() {
    cp "$checkout/bindings/typescript/examples/tasks.ts" notes.ts
    export npm_config_offline=true npm_config_audit=false npm_config_fund=false
    # Some installations of Node come without its headers. Then those of nodejs.org, which
    # scripts/binding-tests.sh fetches in the same way.
    [[ -z ${NODE_HEADERS:-} ]] || return 0
    local beside directory
    beside=$(node -p 'path.resolve(process.execPath, "../../include/node")')
    [[ ! -f $beside/uv.h ]] || return 0
    directory=$target/node-files/$(node -p process.version)
    if [[ ! -f $directory/uv.h ]]; then
        rm -rf "$directory" "$directory.new"
        mkdir -p "$directory.new"
        node "$root/scripts/node-files.mjs" "$directory.new"
        (cd "$directory.new" && tar -xzf headers.tar.gz --strip-components=3)
        mv "$directory.new" "$directory"
    fi
    export NODE_HEADERS=$directory
}

build_typescript() {
    prepare_typescript
    # snippet: typescript-build
    (cd ../nativane && cargo build -p nativane-ffi)
    headers=${NODE_HEADERS:-$(node -p 'path.resolve(process.execPath, "../../include/node")')}
    cc -shared -pthread -fPIC -O2 -o nativane.node ../nativane/bindings/typescript/native/*.c \
        -isystem "$headers" -I ../nativane/crates/nativane-ffi/include \
        -L ../nativane/target/debug -lnativane_ffi -lm -Wl,-rpath,"$PWD/../nativane/target/debug"
    export NATIVANE_ADDON="$PWD/nativane.node"
    npm init --yes
    npm pkg set type=module
    npm install ../nativane/bindings/typescript
    # end: typescript-build
}

build_typescript_macos() {
    prepare_typescript
    # snippet: typescript-build-macos
    (cd ../nativane && cargo build -p nativane-ffi)
    headers=${NODE_HEADERS:-$(node -p 'path.resolve(process.execPath, "../../include/node")')}
    cc -bundle -undefined dynamic_lookup -fPIC -O2 -o nativane.node \
        ../nativane/bindings/typescript/native/*.c \
        -isystem "$headers" -I ../nativane/crates/nativane-ffi/include \
        -L ../nativane/target/debug -lnativane_ffi -framework CoreFoundation \
        -Wl,-rpath,"$PWD/../nativane/target/debug"
    export NATIVANE_ADDON="$PWD/nativane.node"
    npm init --yes
    npm pkg set type=module
    npm install ../nativane/bindings/typescript
    # end: typescript-build-macos
}

run_typescript() {
    # snippet: typescript-run
    NATIVANE_INSPECT=1 node notes.ts
    # end: typescript-run
}

[[ -n $language && $(type -t "build_$language") == function ]] || usage

# A checkout of its own with links into this one, and one target directory.
rm -rf "$checkout" "${work:?}/$language"
mkdir -p "$checkout" "$work/$language/run"
chmod 700 "$work/$language/run"
for entry in "$root"/*; do
    [[ ${entry##*/} == target ]] || ln -s "$entry" "$checkout/"
done
ln -s "$target" "$checkout/target"
cd "$work/$language"
export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=$work/$language/run

build=build_$language
[[ $(type -t "$build$system") != function ]] || build+=$system
"$build"
"run_$language" > log 2>&1 &
app=$!
fail() {
    echo "$1" >&2
    tail -n 30 log >&2
    kill "$app" 2> /dev/null || true
    exit 1
}
# Reachable once the command gets a tree. The first start may compile.
deadline=$((SECONDS + 200))
until tree=$("$nativane" tree 2> /dev/null); do
    kill -0 "$app" 2> /dev/null || fail "the application has ended"
    ((SECONDS < deadline)) || fail "the application cannot be reached"
    sleep 0.1
done
grep -q '"Tasks"' <<< "$tree" || fail "that is another application: $tree"
"$nativane" close main
wait "$app" || fail "the application has failed"
echo "the application in $language was built, reached and closed"
