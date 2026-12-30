#!/usr/bin/env bash
# The pictures of the applications in site/showcase on GTK4, into
# target/site-showcase/, with the container of scripts/site-pictures.sh.
#
#   scripts/site-showcase.sh [<program>-<scene>...]     all without an argument
#   scripts/site-showcase.sh --record [light|dark]      the recording of Tremor, and the controls
#                                                       that the front page shows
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
        # Optimised, or it is slower at looking than the application at drawing.
        cargo build --quiet --locked -p nativane-gallery --features native \
            --config profile.dev.package.nativane-gallery.opt-level=3 \
            --config profile.dev.package.x11rb.opt-level=3 \
            --config profile.dev.package.x11rb-protocol.opt-level=3 \
            --config profile.dev.package.fdeflate.opt-level=2 \
            --config profile.dev.package.flate2.opt-level=2 \
            --config profile.dev.package.png.opt-level=2
        # Optimised where Tremor draws its map, for each letter that is typed.
        cargo build --quiet --locked -p nativane-showcase --features inspect \
            --config profile.dev.package.nativane-showcase.opt-level=2 \
            --config profile.dev.package.fdeflate.opt-level=2 \
            --config profile.dev.package.png.opt-level=2
        if [[ ${1:-} == --record ]]; then
            what=record && shift
            cargo build --quiet --locked -p nativane --features inspect --example counter
        else
            what=showcase
        fi
        export what
        export XDG_RUNTIME_DIR=/tmp/run
        mkdir -m 700 "$XDG_RUNTIME_DIR"
        exec dbus-run-session -- xvfb-run --auto-servernum \
            --server-args="-screen 0 2800x1900x24 -noreset" \
            sh -c '\''picom --config /dev/null --backend xrender --no-use-damage --daemon &&
                /target/debug/nativane-gallery "$what" gtk /work/target/site-showcase "$@" &&
                if [ "$what" = record ] && [ $# = 0 ]; then
                    exec /target/debug/nativane-gallery take gtk /work/target/site-showcase/controls \
                        Application-counter Button-primary Toggle-on Slider-normal \
                        RadioGroup-chosen Select-closed ProgressBar-part TextInput-focused
                fi'\'' sh "$@"
    ' bash "$@"
