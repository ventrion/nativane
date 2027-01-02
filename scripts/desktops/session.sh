#!/bin/sh
# The first process of the container: the buses, the compositor and the holder of the seat.
set -eu
# The image of the checks pins these; a desktop and its services decide them themselves.
unset GDK_BACKEND GSK_RENDERER GTK_A11Y
export XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p -m 700 "$XDG_RUNTIME_DIR"
mkdir -p /run/dbus
# The Shell asks logind only where this is; there is none here.
rm -rf /run/systemd/seats
mkdir -p -m 1777 /tmp/.X11-unix
dbus-daemon --system --fork
case $1 in
    gnome) export XDG_CURRENT_DESKTOP=GNOME ;;
    kde) export XDG_CURRENT_DESKTOP=KDE ;;
    x11) export XDG_CURRENT_DESKTOP=X11 ;;
esac
export XDG_SESSION_TYPE=wayland DESKTOP="$1" LANG=C.UTF-8
[ "$1" != x11 ] || export XDG_SESSION_TYPE=x11
exec dbus-run-session -- /work/scripts/desktops/compositor.sh "$1"
