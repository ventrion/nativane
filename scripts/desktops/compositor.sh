#!/bin/sh
set -eu
env | grep -E '^(XDG_|DBUS_|KDE_|DESKTOP=)' > /tmp/session.env
if [ "$1" = x11 ]; then
    # A virtual screen without a window manager. The scale is that of GTK.
    width=$(awk "BEGIN { print int(1280 * $SCALE) }")
    height=$(awk "BEGIN { print int(1024 * $SCALE) }")
    printf 'DISPLAY=:99\nGDK_SCALE=%s\n' "$SCALE" >> /tmp/session.env
    Xvfb :99 -screen 0 "${width}x${height}x24" -noreset > /tmp/xvfb.log 2>&1 &
    i=0
    until [ -e /tmp/.X11-unix/X99 ] || [ "$i" -gt 300 ]; do i=$((i + 1)); sleep 0.1; done
    touch /tmp/seat.sock
    wait
    exit
fi
echo WAYLAND_DISPLAY=wayland-0 >> /tmp/session.env
dbus-update-activation-environment XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XDG_RUNTIME_DIR \
    WAYLAND_DISPLAY=wayland-0 QT_QPA_PLATFORM=wayland
pipewire > /tmp/pipewire.log 2>&1 &
case $1 in
    gnome)
        # A screen of 1280x1024 logical pixels at every scale.
        width=$(awk "BEGIN { print int(1280 * $SCALE) }")
        height=$(awk "BEGIN { print int(1024 * $SCALE) }")
        gsettings set org.gnome.mutter experimental-features "['scale-monitor-framebuffer']"
        gsettings set org.gnome.shell welcome-dialog-last-shown-version 999
        # The pointer of `seat` first goes into the corner, which would open the overview.
        gsettings set org.gnome.desktop.interface enable-hot-corners false
        gnome-shell --wayland --headless --virtual-monitor "${width}x$height" --unsafe-mode \
            --wayland-display wayland-0 > /tmp/compositor.log 2>&1 &
        ;;
    kde)
        # Without a graphics card KWin gives no pictures of itself, so it draws into an X
        # server that keeps its screen in a file.
        mkdir -p /tmp/fb
        Xvfb :99 -screen 0 1280x1024x24 -fbdir /tmp/fb > /tmp/xvfb.log 2>&1 &
        i=0
        until [ -e /tmp/.X11-unix/X99 ] || [ "$i" -gt 300 ]; do i=$((i + 1)); sleep 0.1; done
        /work/scripts/desktops/im configure
        KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 kwin_wayland --x11-display :99 \
            --width 1280 --height 1024 --inputmethod /usr/bin/fcitx5 \
            --socket wayland-0 > /tmp/compositor.log 2>&1 &
        ;;
esac
compositor=$!
/work/scripts/desktops/ready.sh compositor
python3 /work/scripts/desktops/seat.py "$1" "$SCALE" > /tmp/seat.log 2>&1 &
wait "$compositor"
