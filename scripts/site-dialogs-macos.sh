#!/usr/bin/env bash
# Message, OpenDialog and SaveDialog on a Mac that somebody works on: the Macs of
# GitHub do not show these dialogs. No setting is changed and no permission needed
# (site/gallery/own-windows.m).
#
#   scripts/site-dialogs-macos.sh message    saves the windows of Message in the background
#   scripts/site-dialogs-macos.sh files      opens the dialogs for files one after the other,
#                                            for a person who takes their pictures
#
# target/site-dialogs/Message-question-<look>/ then has each window and its place.
# A dialog for files shows the folders of the person at its left: blur them before
# the picture goes anywhere.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
out=$PWD/target/site-dialogs
mkdir -p "$out"
cargo build --locked --offline -p nativane-gallery --features native
clang -dynamiclib -fobjc-arc -framework AppKit site/gallery/own-windows.m -o "$out/own-windows.dylib"

# show <scene> <look> [<variable>...]
show() {
    local scene=$1 look=$2
    shift 2
    [[ $look = light ]] || set -- "$@" OWN_WINDOWS_DARK=1
    env "$@" NATIVANE_GALLERY="$scene" DYLD_INSERT_LIBRARIES="$out/own-windows.dylib" \
        target/debug/nativane-gallery -NSNavPanelExpandedStateForSaveMode NO
}

case ${1:-} in
    message)
        for look in light dark; do
            to=$out/Message-question-$look
            rm -rf "$to"; mkdir -p "$to"
            show Message-question "$look" NATIVANE_BACKGROUND=1 OWN_WINDOWS_TO="$to"
        done
        ;;
    files)
        for look in light dark; do
            for scene in OpenDialog-open SaveDialog-open; do
                echo "$scene, $look: take the picture, then press Cancel."
                show "$scene" "$look"
            done
        done
        ;;
    *)
        echo "usage: scripts/site-dialogs-macos.sh message | files" >&2
        exit 2
        ;;
esac
