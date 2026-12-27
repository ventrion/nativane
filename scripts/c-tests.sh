#!/usr/bin/env bash
# Builds the library of the C ABI with one backend, and compiles and runs the
# programs in crates/nativane-ffi/tests/c with it. Those in a directory below that
# has the name of a backend are only for that one.
#
#   scripts/c-tests.sh headless|gtk|win32 [address]
#
# With `address` the programs run with AddressSanitizer, which also finds what is
# not released, except on Windows. `gtk` needs GTK4 and a display, so it runs in the
# container of scripts/check.sh. On Windows this runs in Git Bash, with the compiler
# of Visual Studio.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# On Windows as all programs understand it, such as D:/nativane.
[[ ${OS:-} != Windows_NT ]] || root=$(cygpath -m "$root")
cd "$root"
backend=${1:-} sanitizer=${2:-}
tests=crates/nativane-ffi/tests/c
include=crates/nativane-ffi/include
target=${CARGO_TARGET_DIR:-$root/target}
warnings=(-Wall -Wextra -Wshadow -pedantic -Werror)
is_windows=
[[ ${OS:-} != Windows_NT ]] || is_windows=yes

case $backend in
    headless | gtk | win32) ;;
    *) echo "usage: scripts/c-tests.sh headless|gtk|win32 [address]" >&2; exit 2 ;;
esac

cargo build --locked -p nativane-ffi --no-default-features --features "$backend inspect test-support"
# Away from where the next build puts one without the functions for tests.
library=$target/c-tests/$backend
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
    cp "$target/debug/$file" "$library/"
fi

# The names that the library exports.
exports() {
    if [[ $is_windows ]]; then
        # A line has a number, another one, the address and the name.
        dumpbin -nologo -exports "$library/$file" | tr -d '\r' |
            awk '$1 ~ /^[0-9]+$/ && $2 ~ /^[0-9A-F]+$/ && $3 ~ /^[0-9A-F]+$/ && NF >= 4 { print $4 }'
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
lists='^ *FUNCTION'
[[ $backend == headless ]] || lists="^ *\\(${backend^^}_\\)\\?FUNCTION"
declared=$(grep "$lists" "$tests/every.h" | grep -o 'nva_[a-z0-9_]*' | sort)
exported=$(exports | grep -v '^nva_test_' | sort)
if ! diff <(echo "$declared") <(echo "$exported") >&2; then
    echo 'the library exports other functions (>) than the header declares (<)' >&2
    exit 1
fi

if [[ $is_windows ]]; then
    # Except for the warnings about functions of POSIX and the usual ones of C, and
    # about what is new in C99. The tests of the headers have all.
    flags=(-nologo -utf-8 -W4 -WX -Zi -MD -I "$include" "-D${backend^^}")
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
    flags=(-g -I "$include" "-D${backend^^}")
    [[ -z $sanitizer ]] || flags+=("-fsanitize=$sanitizer" -fno-omit-frame-pointer)
    "${CXX:-c++}" -std=c++17 "${warnings[@]}" -I "$include" -x c++ -fsyntax-only "$tests/header.c"
    flags+=(-std=c11 "${warnings[@]}" -D_POSIX_C_SOURCE=200809L)
    libs=(-L "$library" -lnativane_ffi -Wl,-rpath,"$library")
    system=(-lm -pthread)
    # The static library brings no list of what it needs itself.
    static=("$target/debug/libnativane_ffi.a" -ldl)
fi
if [[ $backend == gtk ]]; then
    read -ra gtk_flags < <(pkg-config --cflags gtk4 | sed 's/-I/-isystem /g')
    read -ra gtk_libs < <(pkg-config --libs gtk4)
    static+=("${gtk_libs[@]}")
    "${CXX:-c++}" -std=c++17 "${warnings[@]}" -I "$include" "${gtk_flags[@]}" -x c++ \
        -fsyntax-only - <<< '#include "nativane_gtk.h"'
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
for source in "$tests"/*.c "$tests/$backend"/*.c; do
    program=$library/$(basename "$source" .c)
    # Only for a program that uses GTK itself. As system headers, which may have
    # warnings.
    own=()
    [[ $source != */gtk/* ]] || own=("${gtk_flags[@]}" "${gtk_libs[@]}")
    compile "$source" "$program" "${libs[@]}" "${own[@]}"
    echo "running $(basename "$program")"
    # A window that never closes ends here.
    timeout --kill-after=5 60 "$program"
    count=$((count + 1))
done

# Once with the static library.
program=$library/application-static
compile "$tests/application.c" "$program" "${static[@]}"
if [[ $is_windows ]]; then
    needed=$(dumpbin -nologo -dependents "$program.exe")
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
