#!/bin/sh
# Waits, with a bound set here, for the compositor or for the whole session.
if [ "${1:-}" = compositor ]; then
    file=/tmp/xdg/wayland-0
else
    file=/tmp/seat.sock
fi
i=0
until [ -e "$file" ]; do
    i=$((i + 1))
    if [ "$i" -gt 300 ]; then
        tail -n 20 /tmp/compositor.log /tmp/seat.log >&2
        exit 1
    fi
    sleep 0.1
done
