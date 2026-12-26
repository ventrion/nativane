#!/usr/bin/env bash
# Measures the example `counter` for docs/acceptance-m1.md: size of the build,
# startup time and memory.
#
#   scripts/measure/run.sh gtk [<project of a baseline application>]
#   scripts/measure/run.sh web
#
# The baseline is a cargo project outside the repository with a binary named
# `baseline`: a GTK4 application that shows an empty window and prints a line
# once its first frame is painted. It gets the workspace's Cargo.lock, so that
# it has the same versions of the GTK crates.
#
# NATIVANE_MEASURE=build only builds, NATIVANE_MEASURE=run only measures what
# has been built: build first, then measure on a machine at rest.
# shellcheck source=scripts/check.sh
source "$(dirname "${BASH_SOURCE[0]}")/../check.sh"

out=$root/target/measure
what=${NATIVANE_MEASURE:-build run}
# The two builds that are compared: the workspace's release profile, and one
# that is made small.
variants=(release small)
small=(CARGO_PROFILE_RELEASE_STRIP=symbols CARGO_PROFILE_RELEASE_LTO=fat
    CARGO_PROFILE_RELEASE_OPT_LEVEL=z)

usage() {
    echo "usage: scripts/measure/run.sh gtk [<baseline project>] | web" >&2
    exit 2
}

# Runs in the container. Binaries go to target/measure/gtk/<variant>-<what>.
build_gtk_inside() {
    local variant inspect environment
    for variant in "${variants[@]}"; do
        environment=()
        [[ $variant != small ]] || environment=("${small[@]}")
        for inspect in "" inspect; do
            env "${environment[@]}" CARGO_TARGET_DIR="/measure/$variant$inspect" \
                cargo build -q --locked --release -p nativane ${inspect:+--features inspect} \
                --example counter
            cp "/measure/$variant$inspect/release/examples/counter" \
                "target/measure/gtk/$variant-counter${inspect:+-$inspect}"
        done
        if [[ -d /baseline ]]; then
            rm -rf /measure/baseline-source
            cp -r /baseline /measure/baseline-source
            rm -rf /measure/baseline-source/target
            cp Cargo.lock /measure/baseline-source/
            env "${environment[@]}" CARGO_TARGET_DIR="/measure/$variant-baseline" \
                cargo build -q --release --offline \
                --manifest-path /measure/baseline-source/Cargo.toml
            cp "/measure/$variant-baseline/release/baseline" "target/measure/gtk/$variant-baseline"
        fi
    done
}

gtk() {
    local image home build baseline=${1:-} checkout
    gtk_container
    checkout=${build##*-}
    podman image exists "$image" || build_gtk_image "$image"
    local options=(--rm --init --security-opt label=disable
        --volume "$root:/work" --volume "$home:/cargo"
        --volume "nativane-measure-$checkout:/measure"
        --env CARGO_HOME=/cargo --workdir /work)
    mkdir -p "$out/gtk"
    if [[ $what == *build* ]]; then
        rm -f "${out:?}/gtk/"*
        podman run "${options[@]}" ${baseline:+--volume "$(cd "$baseline" && pwd):/baseline:ro"} \
            "$image" scripts/measure/run.sh __build
    fi
    [[ $what == *run* ]] || return 0
    podman run "${options[@]}" "$image" dbus-run-session -- \
        xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24" \
        python3 scripts/measure/gtk.py target/measure/gtk
}

web() {
    local variant inspect environment target version bindgen part=web
    logs=$out
    mkdir -p "$out/web"
    wasm_bindgen_version
    version=$(< "$logs/web/wasm-bindgen-version")
    bindgen=$root/target/web/tools/wasm-bindgen-$version
    install_wasm_bindgen "$version" "$bindgen"
    install_node_modules
    install_browser
    for variant in "${variants[@]}"; do
        [[ $what == *build* ]] || break
        environment=()
        [[ $variant != small ]] || environment=("${small[@]}")
        for inspect in "" inspect; do
            target=$out/target-web-$variant$inspect
            env "${environment[@]}" CARGO_TARGET_DIR="$target" \
                cargo build -q --locked --release -p nativane ${inspect:+--features inspect} \
                --target wasm32-unknown-unknown --example counter
            "$bindgen/bin/wasm-bindgen" --target web \
                --out-dir "$out/web/$variant-counter${inspect:+-$inspect}" \
                "$target/wasm32-unknown-unknown/release/examples/counter.wasm"
        done
    done
    [[ $what == *run* ]] || return 0
    NODE_PATH=$root/scripts/web/node_modules node scripts/measure/web.js "$out/web"
}

case ${1:-} in
    __build) build_gtk_inside ;;
    gtk) gtk "${2:-}" ;;
    web) web ;;
    *) usage ;;
esac
