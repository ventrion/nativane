#!/usr/bin/env bash
# Compiles the addon of the binding for TypeScript, nativane.node, next to the library of
# Nativane, where it looks for it: both can be moved together.
#
#   scripts/typescript-addon.sh <directory of the library> [flag of the compiler...]
#
# It needs Node 24 or later and a compiler for C, on Windows Visual Studio. The addon works
# with each later version of Node too, as it only uses Node-API and libuv, whose binary
# interfaces stay. It has to work with the Bash of macOS, version 3.2, and with Git Bash.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
usage() {
    echo "usage: scripts/typescript-addon.sh <directory of the library> [flag...]" >&2
    exit 2
}
[[ -d ${1:-} ]] || usage
beside=$(cd "$1" && pwd)
shift
if [[ ${OS:-} == Windows_NT ]]; then
    root=$(cygpath -m "$root") beside=$(cygpath -m "$beside")
fi

# node_files: prints where the headers of this version of Node are, and on Windows its import
# library. Where they have not come with Node, as on Windows and with the packages of some
# distributions, they are fetched, once, from where Node says they are. With
# NATIVANE_FETCH_NODE_FILES they are fetched in any case, which tries that way.
node_files() {
    local beside directory
    beside=$(node -p 'path.resolve(process.execPath, "../../include/node")')
    if [[ -z ${NATIVANE_FETCH_NODE_FILES:-} && -f $beside/uv.h ]]; then
        echo "$beside"
        return
    fi
    directory=${CARGO_TARGET_DIR:-$root/target}/node-files/$(node -p process.version)
    if [[ ! -f $directory/uv.h ]]; then
        rm -rf "$directory" "$directory.new"
        mkdir -p "$directory.new"
        node "$root/scripts/node-files.mjs" "$directory.new" >&2 || return 1
        # From within, as `tar` takes the `D:` of a path for a computer.
        (cd "$directory.new" && tar -xzf headers.tar.gz --strip-components=3) || return 1
        mv "$directory.new" "$directory"
    fi
    echo "$directory"
}

headers=$(node_files)
sources=(calls.c loop.c generated.c)
# The loop of the platform with which a test holds up Node.
[[ " $* " != *" -DNATIVANE_TEST_SUPPORT "* ]] || sources+=(nested.c)
cd "$root/bindings/typescript/native"
include=$root/crates/nativane-ffi/include
if [[ ${OS:-} == Windows_NT ]]; then
    # shellcheck source=scripts/windows/msvc.sh
    source "$root/scripts/windows/msvc.sh"
    use_msvc
    objects=$(mktemp -d)
    cl -nologo -std:c11 -utf-8 -W3 -O2 -LD -I "$include" -external:W0 -external:I "$headers" \
        "$@" "${sources[@]}" -Fo:"$(cygpath -m "$objects")/" -Fe:"$beside/nativane.node" \
        "$beside/nativane_ffi.dll.lib" "$headers/node.lib" user32.lib
    rm -rf "$objects"
else
    flags=(-std=c11 -Wall -Wextra -O2 -fPIC -I "$include" -isystem "$headers")
    # Node has the functions of Node-API and libuv itself.
    if [[ $(uname) == Darwin ]]; then
        flags+=(-bundle -undefined dynamic_lookup -framework CoreFoundation
            -Wl,-rpath,@loader_path)
    else
        flags+=(-shared -pthread "-Wl,-rpath,\$ORIGIN")
    fi
    "${CC:-cc}" "${sources[@]}" "${flags[@]}" -o "$beside/nativane.node" \
        -L "$beside" -lnativane_ffi -lm "$@"
fi
