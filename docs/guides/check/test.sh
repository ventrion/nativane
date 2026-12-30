# usage: sh test.sh <program> [argument...]
# Starts the program, operates it and fails if it is not as it should be.
set -eu
NATIVANE_INSPECT=1 "$@" &
app=$!
trap 'kill "$app" 2> /dev/null || true' EXIT
# Wait until the program answers, at most about 30 seconds.
tries=0
until nativane --pid "$app" tree > /dev/null 2>&1; do
    tries=$((tries + 1))
    [ "$tries" -lt 300 ] || exit 1
    sleep 0.1
done
nativane --pid "$app" issues
nativane --pid "$app" set-value amount 50
nativane --pid "$app" toggle tip
nativane --pid "$app" node share | grep -F '"Each pays 27.50"'
nativane --pid "$app" close main
wait "$app"
