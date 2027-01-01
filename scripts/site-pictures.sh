#!/usr/bin/env bash
# The pictures of the controls and applications for the website, taken by
# site/gallery: GTK4 in the container of scripts/check.sh under a virtual
# display, and the web in headless Chromium. Those of Windows and macOS are
# taken by .github/workflows/site-pictures.yml.
#
#   scripts/site-pictures.sh [gtk] [web]     both without an argument
#
# They are written to target/site-pictures/, with gallery.json. With shots in
# GALLERY_ONLY, such as "Application-chart Label-title", only these are taken, into
# target/site-pictures-new/, and put among the others.

# shellcheck source=scripts/check.sh
source "$(dirname "${BASH_SOURCE[0]}")/check.sh"

out=$root/target/site-pictures
export GALLERY_ONLY=${GALLERY_ONLY:-}
[[ -z $GALLERY_ONLY ]] || { out+=-new; rm -rf "$out"; }
logs=$out/logs
GALLERY_REVISION=$(git -C "$root" rev-parse --short=12 HEAD)
export GALLERY_REVISION

# quietly <log> <command...>: shows the output only if the command fails.
quietly() {
    local log=$1 status=0
    shift
    "$@" > "$log" 2>&1 || status=$?
    ((status == 0)) || { tail -n 40 "$log" >&2; echo "failed, see $log" >&2; exit "$status"; }
}

take_gtk() {
    local image home build pictures
    gtk_container
    podman image exists "$image" || quietly "$logs/gtk-image.log" build_gtk_image "$image"
    pictures=localhost/nativane-gallery:$(cat containers/gtk/Containerfile site/gallery/Containerfile |
        sha256sum | cut -c1-16)
    podman image exists "$pictures" || quietly "$logs/gtk-image.log" podman build \
        --build-arg "BASE=$image" --tag "$pictures" --file site/gallery/Containerfile site/gallery
    rm -rf "${out:?}/gtk" "${out:?}/gallery.gtk.json"
    podman run --rm --init --security-opt label=disable \
        --volume "$root:/work" --volume "$home:/cargo" --volume "$build:/target" \
        --env CARGO_HOME=/cargo --env CARGO_TARGET_DIR=/target --workdir /work \
        --env GALLERY_REVISION --env GALLERY_ONLY --env "GALLERY_OUT=/work/target/${out##*/}" \
        "$pictures" bash -euo pipefail -c '
            cargo build --locked -p nativane-cli
            cargo build --locked -p nativane-gallery --features native
            cargo build --locked -p nativane --features inspect \
                --example contacts --example tasks --example counter --example embedded
            cargo build --locked -p nativane-canvas --example chart
            export XDG_RUNTIME_DIR=/tmp/run
            mkdir -m 700 "$XDG_RUNTIME_DIR"
            exec dbus-run-session -- xvfb-run --auto-servernum \
                --server-args="-screen 0 2400x1800x24 -noreset" \
                sh -c '\''picom --config /dev/null --backend xrender --no-use-damage --daemon &&
                    exec /target/debug/nativane-gallery take gtk "$GALLERY_OUT" $GALLERY_ONLY'\''
        ' bash
}

take_web() {
    local target=$root/target/web part=web version bindgen program
    mkdir -p "$logs/web" "$out/web-build/site"
    for program in "-p nativane-gallery --features native" \
        "-p nativane --features inspect --example contacts --example tasks --example counter" \
        "-p nativane-canvas --example chart"; do
        # shellcheck disable=SC2086
        CARGO_TARGET_DIR=$target quietly "$logs/web-build.log" \
            cargo build --locked $program --target wasm32-unknown-unknown
    done
    quietly "$logs/web-build.log" wasm_bindgen_version
    version=$(< "$logs/web/wasm-bindgen-version")
    bindgen=$target/tools/wasm-bindgen-$version
    quietly "$logs/web-build.log" install_wasm_bindgen "$version" "$bindgen"
    rm -rf "${out:?}/web-build/pkg" "${out:?}/web" "${out:?}/gallery.web.json"
    local built=$target/wasm32-unknown-unknown/debug wasm
    for wasm in "$built/nativane-gallery" "$built"/examples/{contacts,tasks,counter,chart}; do
        quietly "$logs/web-build.log" "$bindgen/bin/wasm-bindgen" --target web \
            --out-dir "$out/web-build/pkg" "$wasm.wasm"
    done
    quietly "$logs/web-build.log" install_node_modules
    quietly "$logs/web-build.log" install_browser
    quietly "$logs/catalogue.log" cargo build --locked -p nativane-gallery
    cargo run --quiet --locked -p nativane-gallery -- catalogue > "$out/web-build/catalogue.json"
    NODE_PATH=$root/scripts/web/node_modules NATIVANE_WEB_PKG=$out/web-build/pkg \
        NATIVANE_WEB_TESTS=$out/web-build/site \
        node site/gallery/web.cjs "$out/web-build/catalogue.json" "$out"
}

mkdir -p "$logs"
platforms=("$@")
((${#platforms[@]})) || platforms=(gtk web)
status=0
for platform in "${platforms[@]}"; do
    case $platform in
        gtk) take_gtk || status=1 ;;
        web) take_web || status=1 ;;
        *) echo "usage: scripts/site-pictures.sh [gtk] [web]" >&2; exit 2 ;;
    esac
done
if [[ -n $GALLERY_ONLY ]]; then
    cargo run --quiet --locked -p nativane-gallery -- update "$out" "${out%-new}"
else
    cargo run --quiet --locked -p nativane-gallery -- merge "$out"
fi
exit "$status"
