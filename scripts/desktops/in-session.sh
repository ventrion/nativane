#!/bin/sh
# Runs a command with the environment of the session that the container holds.
set -a
. /tmp/session.env
set +a
unset GDK_BACKEND GSK_RENDERER GTK_A11Y
[ "$DESKTOP" != x11 ] || export GDK_BACKEND=x11 GSK_RENDERER=cairo
export NATIVANE_INSPECT=1 PATH="/work/scripts/desktops:/target/debug:/target/debug/examples:$PATH"
exec "$@"
