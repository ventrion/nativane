#!/usr/bin/env bash
# A trial by hand of the GTK4 backend on a desktop with Wayland, GNOME or KDE, without a screen.
# Not a part of the checks. See scripts/desktops/README.md.
#
#   scripts/desktops.sh build gnome|kde|x11                 the image, and the examples and command
#   scripts/desktops.sh start gnome|kde|x11 [scale]     1280x1024 logical pixels; scale not with KDE
#   scripts/desktops.sh run gnome|kde|x11 <command...>      a command in that session
#   scripts/desktops.sh stop [gnome|kde|x11]
#   scripts/desktops.sh clean                           removes the images and the build

# shellcheck source=scripts/check.sh
source "$(dirname "${BASH_SOURCE[0]}")/check.sh"

target=$root/target/desktops
out=$root/target/desktops-out

usage() {
    echo "usage: scripts/desktops.sh build|start|run|stop|clean [gnome|kde|x11] ..." >&2
    exit 2
}

name() {
    echo "nativane-desktop-$1-$(printf '%s' "$root" | sha256sum | cut -c1-8)"
}

build() {
    local desktop=$1 image home build
    gtk_container
    podman image exists "$image" || build_gtk_image "$image"
    podman build --build-arg "BASE=$image" --tag "localhost/nativane-desktop-$desktop" \
        "containers/$desktop"
    mkdir -p "$target"
    podman run --rm --security-opt label=disable \
        --volume "$root:/work" --volume "$home:/cargo" --volume "$target:/target" \
        --env CARGO_HOME=/cargo --env CARGO_TARGET_DIR=/target --env CARGO_INCREMENTAL=0 \
        --env CARGO_PROFILE_DEV_DEBUG=line-tables-only --workdir /work "$image" \
        sh -c 'cargo build --locked -p nativane --features inspect --examples &&
            cargo build --locked -p nativane-cli &&
            cargo build --locked -p nativane-canvas --example chart --example stars'
}

start() {
    local desktop=$1 scale=${2:-1} container
    container=$(name "$desktop")
    mkdir -p "$out"
    podman rm --force --ignore --time 2 "$container" > /dev/null
    podman run --detach --init --name "$container" --security-opt label=disable \
        --volume "$root:/work:ro" --volume "$target:/target:ro" --volume "$out:/out" \
        --env "SCALE=$scale" \
        "localhost/nativane-desktop-$desktop" \
        /work/scripts/desktops/session.sh "$desktop" > /dev/null
    if ! timeout 60 podman exec "$container" /work/scripts/desktops/ready.sh; then
        podman logs "$container" | tail -n 30 >&2
        exit 1
    fi
    echo "$desktop at scale $scale is running; pictures go to $out"
}

case ${1:-} in
    build) (($# == 2)) || usage; build "$2" ;;
    start) (($# >= 2)) || usage; start "$2" "${3:-1}" ;;
    run)
        (($# >= 3)) || usage
        desktop=$2
        shift 2
        podman exec "$(name "$desktop")" /work/scripts/desktops/in-session.sh "$@"
        ;;
    stop)
        for desktop in ${2:-gnome kde x11}; do
            podman rm --force --ignore --time 2 "$(name "$desktop")" > /dev/null
        done
        ;;
    clean)
        "$0" stop
        podman rmi --force --ignore localhost/nativane-desktop-gnome localhost/nativane-desktop-kde \
            localhost/nativane-desktop-x11
        rm -rf "${target:?}" "${out:?}"
        ;;
    *) usage ;;
esac
