#!/usr/bin/env bash
# The pictures of the applications in site/showcase on GTK4, into
# target/site-showcase/, with the container of scripts/site-pictures.sh.
#
#   scripts/site-showcase.sh [<program>-<scene>...]     all without an argument
#
# NATIVANE_GTK_CACHE_DIR names the build cache, as for scripts/check.sh.

# shellcheck source=scripts/check.sh
source "$(dirname "${BASH_SOURCE[0]}")/check.sh"

out=$root/target/site-showcase
mkdir -p "$out"
GALLERY_REVISION=$(git -C "$root" rev-parse --short=12 HEAD)
export GALLERY_REVISION
gtk_container
podman image exists "$image" || build_gtk_image "$image"
pictures=localhost/nativane-gallery:$(cat containers/gtk/Containerfile site/gallery/Containerfile |
    sha256sum | cut -c1-16)
podman image exists "$pictures" || podman build \
    --build-arg "BASE=$image" --tag "$pictures" --file site/gallery/Containerfile site/gallery
# shellcheck disable=SC2016
podman run --rm --init --security-opt label=disable \
    --volume "$root:/work" --volume "$home:/cargo" --volume "$build:/target" \
    --env CARGO_HOME=/cargo --env CARGO_TARGET_DIR=/target --workdir /work \
    --env GALLERY_REVISION \
    "$pictures" bash -euo pipefail -c '
        cargo build --quiet --locked -p nativane-cli
        cargo build --quiet --locked -p nativane-gallery --features native
        cargo build --quiet --locked -p nativane-showcase --features inspect
        export XDG_RUNTIME_DIR=/tmp/run
        mkdir -m 700 "$XDG_RUNTIME_DIR"
        exec dbus-run-session -- xvfb-run --auto-servernum \
            --server-args="-screen 0 2800x1900x24 -noreset" \
            sh -c '\''picom --config /dev/null --backend xrender --no-use-damage --daemon &&
                exec /target/debug/nativane-gallery showcase gtk /work/target/site-showcase "$@"'\'' sh "$@"
    ' bash "$@"
