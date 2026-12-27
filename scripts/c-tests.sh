#!/usr/bin/env bash
# Builds the library of the C ABI with one backend, and compiles and runs the
# programs in crates/nativane-ffi/tests/c with it. Those in a directory below that
# has the name of a backend are only for that one.
#
#   scripts/c-tests.sh headless|gtk [address]
#
# With `address` the programs run with AddressSanitizer, which also finds what is
# not released. `gtk` needs GTK4 and a display, so it runs in the container of
# scripts/check.sh.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
backend=${1:-} sanitizer=${2:-}
tests=crates/nativane-ffi/tests/c
include=crates/nativane-ffi/include
target=${CARGO_TARGET_DIR:-$root/target}
warnings=(-Wall -Wextra -pedantic -Werror)

case $backend in
    headless | gtk) ;;
    *) echo "usage: scripts/c-tests.sh headless|gtk [address]" >&2; exit 2 ;;
esac

cargo build --locked -p nativane-ffi --no-default-features --features "$backend inspect test-support"
# Away from where the next build puts one without the functions for tests.
library=$target/c-tests/$backend
mkdir -p "$library"
cp "$target/debug/libnativane_ffi.so" "$library/"

# Nothing else may be visible to the program or to other libraries in it.
others=$(nm -D --defined-only "$library/libnativane_ffi.so" | awk '$3 !~ /^nva_/ { print $3 }')
if [[ -n $others ]]; then
    printf 'the library exports more than nva_*:\n%s\n' "$others" >&2
    exit 1
fi

# And everything of the list is there, whether a program uses it or not.
lists='^ *FUNCTION'
[[ $backend != gtk ]] || lists='^ *\(GTK_\)\?FUNCTION'
declared=$(grep "$lists" "$tests/every.h" | grep -o 'nva_[a-z0-9_]*' | sort)
exported=$(nm -D --defined-only "$library/libnativane_ffi.so" |
    awk '$3 ~ /^nva_/ && $3 !~ /^nva_test_/ { print $3 }' | sort)
if ! diff <(echo "$declared") <(echo "$exported") >&2; then
    echo 'the library exports other functions (>) than the header declares (<)' >&2
    exit 1
fi

flags=(-g -I "$include" "-D${backend^^}")
[[ -z $sanitizer ]] || flags+=("-fsanitize=$sanitizer" -fno-omit-frame-pointer)

"${CXX:-c++}" -std=c++17 "${warnings[@]}" -I "$include" -x c++ -fsyntax-only "$tests/header.c"
if [[ $backend == gtk ]]; then
    read -ra gtk_flags < <(pkg-config --cflags gtk4 | sed 's/-I/-isystem /g')
    "${CXX:-c++}" -std=c++17 "${warnings[@]}" -I "$include" "${gtk_flags[@]}" -x c++ \
        -fsyntax-only - <<< '#include "nativane_gtk.h"'
fi
export LSAN_OPTIONS=suppressions=$root/$tests/leaks.supp:print_suppressions=0
count=0
shopt -s nullglob
for source in "$tests"/*.c "$tests/$backend"/*.c; do
    program=$library/$(basename "$source" .c)
    # Only for a program that uses GTK itself. As system headers, which may have
    # warnings.
    gtk_flags=() gtk_libs=()
    if [[ $source == */gtk/* ]]; then
        read -ra gtk_flags < <(pkg-config --cflags gtk4 | sed 's/-I/-isystem /g')
        read -ra gtk_libs < <(pkg-config --libs gtk4)
    fi
    "${CC:-cc}" -std=c11 "${warnings[@]}" "${flags[@]}" "${gtk_flags[@]}" \
        -D_POSIX_C_SOURCE=200809L "$source" -o "$program" -L "$library" -lnativane_ffi \
        "${gtk_libs[@]}" -lm -pthread -Wl,-rpath,"$library"
    echo "running $(basename "$program")"
    # A window that never closes ends here.
    timeout --kill-after=5 60 "$program"
    count=$((count + 1))
done

# Once with the static library, which brings no list of what it needs itself.
libs=(-lm -ldl -pthread)
[[ $backend != gtk ]] || read -ra libs < <(pkg-config --libs gtk4 | sed 's/$/ -lm -ldl -pthread/')
program=$library/application-static
"${CC:-cc}" -std=c11 "${warnings[@]}" "${flags[@]}" -D_POSIX_C_SOURCE=200809L \
    "$tests/application.c" "$target/debug/libnativane_ffi.a" -o "$program" "${libs[@]}"
if ldd "$program" | grep nativane; then
    echo 'the program uses the shared library' >&2
    exit 1
fi
echo "running $(basename "$program")"
timeout --kill-after=5 60 "$program"
echo "$count programs ran"
((count > 0))
