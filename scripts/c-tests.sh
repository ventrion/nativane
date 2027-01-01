#!/usr/bin/env bash
# Builds the library of the C ABI with one backend, and compiles and runs the
# programs in crates/nativane-ffi/tests/c with it. Those in a directory below that
# has the name of a backend are only for that one.
#
#   scripts/c-tests.sh headless|gtk|win32|appkit [address]
#
# With `address` the programs run with AddressSanitizer, which on Linux also finds
# what is not released. `gtk` needs GTK4 and a display, so it runs in the container of
# scripts/check.sh. On Windows this runs in Git Bash, with the compiler of Visual
# Studio, and on macOS with that of the command line tools.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# On Windows as all programs understand it, such as D:/nativane.
[[ ${OS:-} != Windows_NT ]] || root=$(cygpath -m "$root")
cd "$root"
# shellcheck source=scripts/build-lock.sh
source scripts/build-lock.sh
backend=${1:-} sanitizer=${2:-}
tests=crates/nativane-ffi/tests/c
include=crates/nativane-ffi/include
target=${CARGO_TARGET_DIR:-$root/target}
warnings=(-Wall -Wextra -Wshadow -pedantic -Werror)
is_windows='' is_macos=''
[[ ${OS:-} != Windows_NT ]] || is_windows=yes
if [[ $(uname) == Darwin ]]; then
    is_macos=yes
    # shellcheck source=scripts/macos/commands.sh
    source scripts/macos/commands.sh
    # The windows stay behind those of others, and the clipboard is one of the program.
    export NATIVANE_BACKGROUND=1
fi

case $backend in
    headless | gtk | win32 | appkit) ;;
    *) echo "usage: scripts/c-tests.sh headless|gtk|win32|appkit [address]" >&2; exit 2 ;;
esac

[[ $is_windows ]] || lock_builds "$target"
cargo build --locked -p nativane-ffi --no-default-features --features "$backend inspect test-support"
# Away from where the next build puts one without the functions for tests.
library=$target/c-tests/$backend
archive=$target/debug/libnativane_ffi.a
mkdir -p "$library"
if [[ $is_windows ]]; then
    # shellcheck source=scripts/windows/msvc.sh
    source scripts/windows/msvc.sh
    use_msvc
    file=nativane_ffi.dll
    # The import library, too.
    cp "$target/debug/$file" "$target/debug/$file.lib" "$library/"
else
    file=libnativane_ffi.so
    [[ ! $is_macos ]] || file=libnativane_ffi.dylib
    # A file of its own each time, as macOS ends a program whose library was written over.
    rm -f "$library/$file"
    cp "$target/debug/$file" "$library/"
    # Without a copy, as it is large. Cargo makes a new file, too.
    ln -f "$archive" "$library/"
    archive=$library/libnativane_ffi.a
    unlock_builds
fi

# The programs find it by their own search paths, wherever it is.
if [[ $is_macos ]]; then
    install_name=$(otool -D "$library/$file" | tail -n 1)
    if [[ $install_name != "@rpath/$file" ]]; then
        echo "the install name of the library is $install_name, not @rpath/$file" >&2
        exit 1
    fi
fi

# The names that the library exports.
exports() {
    if [[ $is_windows ]]; then
        # A line has a number, another one, the address and the name.
        dumpbin -nologo -exports "$library/$file" | tr -d '\r' |
            awk '$1 ~ /^[0-9]+$/ && $2 ~ /^[0-9A-F]+$/ && $3 ~ /^[0-9A-F]+$/ && NF >= 4 { print $4 }'
    elif [[ $is_macos ]]; then
        # A name in C begins with a "_" there. objc2 exports variables whose names have
        # a "::", so nothing in C can mean them, and the linker cannot hide them.
        nm -gU "$library/$file" | awk '$3 !~ /::/ { sub(/^_/, "", $3); print $3 }'
    else
        nm -D --defined-only "$library/$file" | awk '{ print $3 }'
    fi
}

# Nothing else may be visible to the program or to other libraries in it.
others=$(exports | grep -v '^nva_' || true)
if [[ -n $others ]]; then
    printf 'the library exports more than nva_*:\n%s\n' "$others" >&2
    exit 1
fi

# And everything of the list is there, whether a program uses it or not.
name=$(tr '[:lower:]' '[:upper:]' <<< "$backend")
lists='^ *FUNCTION'
[[ $backend == headless ]] || lists="^ *(${name}_)?FUNCTION"
declared=$(grep -E "$lists" "$tests/every.h" | grep -o 'nva_[a-z0-9_]*' | sort)
exported=$(exports | grep -v '^nva_test_' | sort)
if ! diff <(echo "$declared") <(echo "$exported") >&2; then
    echo 'the library exports other functions (>) than the header declares (<)' >&2
    exit 1
fi

if [[ $is_windows ]]; then
    # Except for the warnings about functions of POSIX and the usual ones of C, and
    # about what is new in C99. The tests of the headers have all.
    flags=(-nologo -utf-8 -W4 -WX -Zi -MD -I "$include" "-D$name")
    [[ -z $sanitizer ]] || flags+=("-fsanitize=$sanitizer")
    cl -std:c++17 "${flags[@]}" -permissive- -TP -Zs "$tests/header.c"
    cl -std:c11 "${flags[@]}" -Zs "$tests/header.c"
    flags+=(-I "$tests/windows" -std:c11 -experimental:c11atomics -wd4204 -wd4221
        -D_CRT_SECURE_NO_WARNINGS -D_CRT_NONSTDC_NO_WARNINGS)
    libs=("$library/$file.lib")
    # What inspect.c, threads and the controls of Windows need.
    system=(user32.lib comctl32.lib advapi32.lib ws2_32.lib)
    # As `cargo rustc -p nativane-ffi --crate-type staticlib -- --print native-static-libs`
    # says it.
    static=("$target/debug/nativane_ffi.lib" kernel32.lib ntdll.lib userenv.lib dbghelp.lib)
else
    flags=(-g -I "$include" "-D$name")
    [[ -z $sanitizer ]] || flags+=("-fsanitize=$sanitizer" -fno-omit-frame-pointer)
    "${CXX:-c++}" -std=c++17 "${warnings[@]}" -I "$include" -x c++ -fsyntax-only "$tests/header.c"
    flags+=(-std=c11 "${warnings[@]}" -D_POSIX_C_SOURCE=200809L)
    libs=(-L "$library" -lnativane_ffi -Wl,-rpath,"$library")
    system=(-lm -pthread)
    # The static library brings no list of what it needs itself.
    static=("$archive" -ldl)
    if [[ $is_macos ]]; then
        flags+=(-D_DARWIN_C_SOURCE)
        # As `cargo rustc -p nativane-ffi --crate-type staticlib -- --print
        # native-static-libs` says it.
        static=("$archive" -liconv -lobjc)
        for framework in AppKit Foundation CoreFoundation; do
            static+=(-framework "$framework")
        done
    fi
fi
if [[ $backend == gtk ]]; then
    read -ra gtk_flags < <(pkg-config --cflags gtk4 | sed 's/-I/-isystem /g')
    read -ra gtk_libs < <(pkg-config --libs gtk4)
    static+=("${gtk_libs[@]}")
    "${CXX:-c++}" -std=c++17 "${warnings[@]}" -I "$include" "${gtk_flags[@]}" -x c++ \
        -fsyntax-only - <<< '#include "nativane_gtk.h"'
fi
if [[ $backend == appkit ]]; then
    # Alone, and with the headers of AppKit before and after it.
    for language in c c++ objective-c objective-c++; do
        standard=-std=c11
        [[ $language != *++ ]] || standard=-std=c++17
        of=('')
        [[ $language != objective* ]] || of+=('#import <AppKit/AppKit.h>')
        for other in "${of[@]}"; do
            printf '%s\n' "$other" '#include "nativane_appkit.h"' "$other" \
                'nva_status put(nva_node node, NSView *view);' \
                'nva_status put(nva_node node, NSView *view)' \
                '{ return nva_appkit_native_host_set_content(node, view); }' |
                "${CC:-cc}" "$standard" "${warnings[@]}" -I "$include" -x "$language" -fsyntax-only -
        done
    done
fi

# compile <source> <program> <libraries and other flags...>
compile() {
    local source=$1 program=$2
    shift 2
    if [[ $is_windows ]]; then
        cl "${flags[@]}" "$source" -Fe:"$program.exe" -Fo:"$program.obj" -Fd:"$program.pdb" \
            -link "$@" "${system[@]}"
    else
        "${CC:-cc}" "${flags[@]}" "$source" -o "$program" "$@" "${system[@]}"
    fi
}

export LSAN_OPTIONS=suppressions=$root/$tests/leaks.supp:print_suppressions=0
count=0
shopt -s nullglob
for source in "$tests"/*.c "$tests/$backend"/*.c "$tests/$backend"/*.m; do
    program=$library/$(basename "${source%.*}")
    # Only for a program that uses GTK itself. As system headers, which may have
    # warnings.
    own=()
    case $source in
        */gtk/*) own=("${gtk_flags[@]}" "${gtk_libs[@]}") ;;
        *.m) own=(-fobjc-arc -framework AppKit) ;;
    esac
    compile "$source" "$program" "${libs[@]}" ${own[@]+"${own[@]}"}
    echo "running $(basename "$program")"
    # A window that never closes ends here.
    timeout --kill-after=5 60 "$program"
    if grep -qE 'test_run|RUN_STEPS' "$source"; then
        echo "running $(basename "$program") in steps"
        NATIVANE_TEST_STEPS=1 timeout --kill-after=5 60 "$program"
    fi
    count=$((count + 1))
done

# Once with the static library.
program=$library/application-static
compile "$tests/application.c" "$program" "${static[@]}"
if [[ $is_windows ]]; then
    needed=$(dumpbin -nologo -dependents "$program.exe")
elif [[ $is_macos ]]; then
    needed=$(otool -L "$program" | tail -n +2)
else
    needed=$(ldd "$program")
fi
if grep nativane_ffi <<< "$needed"; then
    echo 'the program uses the shared library' >&2
    exit 1
fi
echo "running $(basename "$program")"
timeout --kill-after=5 60 "$program"
echo "$count programs ran"
((count > 0))
