#!/usr/bin/env bash
# Builds the library of the C ABI with one backend, and compiles and runs the
# programs in crates/nativane-ffi/tests/c with it.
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

cargo build --locked -p nativane-ffi --no-default-features --features "$backend test-support"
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

flags=(-g -I "$include")
[[ -z $sanitizer ]] || flags+=("-fsanitize=$sanitizer" -fno-omit-frame-pointer)

"${CXX:-c++}" -std=c++17 "${warnings[@]}" -I "$include" -x c++ -fsyntax-only "$tests/header.c"
export LSAN_OPTIONS=suppressions=$root/$tests/leaks.supp:print_suppressions=0
count=0
for source in "$tests"/*.c; do
    program=$library/$(basename "$source" .c)
    "${CC:-cc}" -std=c11 "${warnings[@]}" "${flags[@]}" -D_POSIX_C_SOURCE=200809L \
        "$source" -o "$program" -L "$library" -lnativane_ffi -lm -pthread \
        -Wl,-rpath,"$library"
    echo "running $(basename "$program")"
    # A window that never closes ends here.
    timeout --kill-after=5 60 "$program"
    count=$((count + 1))
done
echo "$count programs ran"
((count > 0))
