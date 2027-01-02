# What the scripts that make packages share: library.sh, for Nativane, and extension.sh, for
# an extension, and ../cpp-install.sh. They source it; it sets `root`, `target`, `platform`
# and what follows from it.
#
# It has to work with the Bash of macOS, version 3.2, and with Git Bash.

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)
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
target=$root/target

# A shared library is $prefix<name>$extension, and a program <name>$suffix.
prefix=lib extension=so component=gtk suffix=
targets=("$(uname -m)-unknown-linux-gnu")
platform=linux-$(uname -m)
if [[ $is_macos ]]; then
    extension=dylib component=appkit platform=macos-universal
    targets=(aarch64-apple-darwin x86_64-apple-darwin)
    # The oldest macOS that has all that the backend calls (ADR 0018).
    export MACOSX_DEPLOYMENT_TARGET=11.0
    # As a Python for macOS 11 and both processors builds it.
    python_platform=macosx-11.0-universal2
elif [[ $is_windows ]]; then
    prefix='' extension=dll component=win32 platform=windows-x86_64 suffix=.exe
    targets=(x86_64-pc-windows-msvc)
fi

# operate <directory>: starts the program `counter` there, or with NATIVANE_PYTHON the
# script, and operates it as its user would. Its log goes into $work.
operate() {
    local status=0
    # Into a file and not a pipe, which a program that is left over would hold open.
    NATIVANE_EXAMPLES=$1 timeout --kill-after=10 120 \
        cargo test --locked -p nativane --features inspect --test examples \
        -- --exact the_counter_counts > "$work/operate.log" 2>&1 || status=$?
    cat "$work/operate.log"
    ((status == 0)) && grep -q '^test result: ok. 1 passed' "$work/operate.log"
}

# write_licences <argument>...: licences.py with the toolchain of this shell. `uv run` puts the
# directory of its Python in front of PATH, where another Rust can be, as that of Homebrew.
write_licences() {
    local sysroot
    sysroot=$(rustc --print sysroot | tr -d '\r')
    NATIVANE_SYSROOT=$sysroot uv run --no-project --python '>=3.11' python \
        "$root/scripts/release/licences.py" "$@"
}

# check_licences <package>...: fails unless each that has a library in it names the standard
# library of Rust among the licences.
check_licences() {
    uv run --no-project --python '>=3.11' python "$root/scripts/release/licences.py" --check "$@"
}

# The compiler of TypeScript, in the version of the lock file.
install_typescript() {
    (cd "$root/bindings/typescript" && npm ci --no-audit --no-fund --ignore-scripts)
}

# Has CMake find the compiler of Visual Studio.
cmake_compiler() {
    [[ $is_windows ]] || return 0
    use_msvc
    export CMAKE_GENERATOR=Ninja CXX=cl
}

# merge_library <to> <library>...: the one for both processors of a Mac, and elsewhere the one
# that there is, with what the linker of MSVC takes.
merge_library() {
    local to=$1
    shift
    if [[ $is_macos && $# -gt 1 ]]; then
        lipo -create "$@" -output "$to"
    else
        cp "$1" "$to"
    fi
    [[ ! $is_windows ]] || cp "$1.lib" "$to.lib"
}

# pack <directory> <name> <to>: an archive of <directory>/<name> in <to>.
pack() {
    if [[ $is_windows ]]; then
        (cd "$1" && cmake -E tar cf "$3/$2.zip" --format=zip "$2")
    else
        tar -C "$1" -czf "$3/$2.tar.gz" "$2"
    fi
}

# unpack <from> <name> <directory>
unpack() {
    if [[ $is_windows ]]; then
        (cd "$3" && cmake -E tar xf "$1/$2.zip")
    else
        tar -C "$3" -xzf "$1/$2.tar.gz"
    fi
}

# build_wheel <project> <to>: the wheel of a project of Python that takes its library from
# NATIVANE_LIBRARY, with a tag that PyPI takes.
build_wheel() {
    local built into
    into=$(mktemp -d)
    (
        [[ ! $is_macos ]] || export _PYTHON_HOST_PLATFORM=$python_platform
        uv build --wheel --out-dir "$into" "$1"
    )
    built=("$into"/*.whl)
    if [[ $is_windows || $is_macos || ${NATIVANE_PACKAGES:-} == quick ]]; then
        cp "${built[0]}" "$2"
    else
        # PyPI takes no wheel for "linux" but only one for a version of the C library.
        # The library would do with 2.34, but systems before 2.39 have no GTK 4.14: there
        # pip had better say that it has no wheel. auditwheel refuses if 2.39 is too old.
        uvx auditwheel@6.8.2 repair --plat "manylinux_2_39_$(uname -m)" --only-plat \
            --exclude '*' --wheel-dir "$2" "${built[0]}"
    fi
    rm -rf "$into"
}

# Rust puts the paths of the sources into a library, for what it says when it panics. These
# are not to be those of the computer that builds it.
#
# remap_paths [<directory>=<as>...]: has the next builds write others, for the toolchain, for
# what Cargo has fetched, for this checkout and for what is named. `cargo build` takes
# ${remap[@]+"${remap[@]}"}.
remap=()
remap_paths() {
    local one from flags=() quoted=''
    for one in "$(rustc --print sysroot | tr -d '\r')=/rust" "${CARGO_HOME:-$HOME/.cargo}=/cargo" \
        "$root=/nativane" "$@"; do
        from=${one%=*}
        [[ ! $is_windows ]] || from=$(cygpath -w "$from")
        flags+=("--remap-path-prefix=$from=${one##*=}")
    done
    # MSVC writes where its file of symbols is.
    [[ ! $is_windows ]] || flags+=('-Clink-arg=/PDBALTPATH:%_PDB%')
    if [[ -n ${CARGO_ENCODED_RUSTFLAGS+set}${RUSTFLAGS+set} ]]; then
        # A variable counts instead of all that the configuration of Cargo says.
        one=${CARGO_ENCODED_RUSTFLAGS-$(printf %s "${RUSTFLAGS-}" | tr ' ' '\037')}
        CARGO_ENCODED_RUSTFLAGS=$one$(printf '\037%s' "${flags[@]}")
        export CARGO_ENCODED_RUSTFLAGS=${CARGO_ENCODED_RUSTFLAGS#$'\037'}
    else
        # Added to what the author's configuration says for a target.
        for one in "${flags[@]}"; do
            one=${one//\\/\\\\}
            quoted+="\"${one//\"/\\\"}\","
        done
        remap=(--config "target.'cfg(all())'.rustflags=[$quoted]")
    fi
}

# without_build_paths <library> [<directory>...]: fails if the library names the home
# directory, this checkout or one of these directories, which everybody who gets it would
# see.
without_build_paths() {
    local library=$1 one places place found
    shift
    for one in "$HOME" "$root" "$@"; do
        places=("$one/")
        [[ ! $is_windows ]] || places=("$(cygpath -w "$one")\\" "$(cygpath -m "$one")/")
        for place in "${places[@]}"; do
            ! LC_ALL=C grep -q -a -F -e "$place" "$library" || {
                echo "${library##*/} names the directory $place, as here:" >&2
                found=$(LC_ALL=C tr -c '[:print:]' '\n' < "$library" | grep -F -e "$place" | head -n 3) || true
                printf '%s\n' "$found" >&2
                exit 1
            }
        done
    done
}
