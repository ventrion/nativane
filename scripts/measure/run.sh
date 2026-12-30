#!/usr/bin/env bash
# Measures the example `counter` for docs/acceptance-m1.md, -m2.md and
# -m4.md: size of the build, startup time and memory.
#
#   scripts/measure/run.sh gtk [<project of a baseline application>]
#   scripts/measure/run.sh web
#   scripts/measure/run.sh bindings [<project of a baseline application>]
#   scripts/measure/run.sh table
#   scripts/measure/run.sh list
#   scripts/measure/run.sh text
#   scripts/measure/run.sh text-web
#   scripts/measure/run.sh table-web|list-web [<directory for pictures>]
#
# `bindings` compares the counter in Rust, C++, Python and Go with GTK4, all
# release builds with inspection, and measures the example `contacts` in Rust
# beside them.
#
# `table` measures a Table with 100,000 records on GTK4, for section 11 of
# docs/proposals/m4-controls.md: scripts/measure/table.rs. `table-web` does it in headless
# Chromium: scripts/measure/table_web.rs and table-web.js. `list` does it for a List on
# GTK4: scripts/measure/list.rs, which also runs without a screen, and `list-web` runs it
# in Chromium with list-web.js. `text` and `text-web` do it for a key in a TextArea:
# scripts/measure/text.rs and text-web.js.
#
# The baseline is a cargo project outside the repository with a binary named
# `baseline`: a GTK4 application that shows an empty window and prints a line
# once its first frame is painted. It gets the workspace's Cargo.lock, so that
# it has the same versions of the GTK crates.
#
# `gtk`, `bindings` and `web` also write measurements.json beside the builds, in the
# form of docs/acceptance-m4/measurements.json.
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
    echo "usage: scripts/measure/run.sh gtk [<baseline project>] | web |" \
        "bindings [<baseline project>] | table | list | text |" \
        "text-web | table-web|list-web [<directory>]" >&2
    exit 2
}

# Runs in the container: build_baseline <variant> <where to> [<variable=value>...].
# Does nothing without a baseline project.
build_baseline() {
    local variant=$1 to=$2
    shift 2
    [[ -d /baseline ]] || return 0
    rm -rf /measure/baseline-source
    cp -r /baseline /measure/baseline-source
    rm -rf /measure/baseline-source/target
    cp Cargo.lock /measure/baseline-source/
    env "$@" CARGO_TARGET_DIR="/measure/$variant-baseline" \
        cargo build -q --release --offline \
        --manifest-path /measure/baseline-source/Cargo.toml
    cp "/measure/$variant-baseline/release/baseline" "$to"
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
        build_baseline "$variant" "target/measure/gtk/$variant-baseline" "${environment[@]}"
    done
}

# Runs in the container. The release build of the counter in each language, with
# inspection, and that of `contacts` in Rust go to target/measure/bindings.
build_bindings_inside() {
    local to=$root/target/measure/bindings
    CARGO_TARGET_DIR=/measure/releaseinspect cargo build -q --locked --release -p nativane \
        --features inspect --example counter --example contacts
    cp /measure/releaseinspect/release/examples/counter "$to/rust-counter"
    cp /measure/releaseinspect/release/examples/contacts "$to/rust-contacts"
    build_baseline release "$to/baseline"

    # The library of the C ABI, with its default features: GTK4 and inspection.
    CARGO_TARGET_DIR=/measure/ffi cargo build -q --locked --release -p nativane-ffi
    cp /measure/ffi/release/libnativane_ffi.so "$to/"

    rm -rf /measure/cpp
    cmake -S bindings/cpp -B /measure/cpp -DCMAKE_BUILD_TYPE=Release -DNATIVANE_TESTS=ON \
        "-DNATIVANE_LIBRARY=$to/libnativane_ffi.so" > /dev/null
    cmake --build /measure/cpp --target counter > /dev/null
    cp /measure/cpp/examples/counter "$to/cpp-counter"

    CGO_LDFLAGS="-L$to -Wl,-rpath,$to" GOCACHE=/measure/go-cache GOTOOLCHAIN=local \
        GOFLAGS=-mod=readonly GOPROXY=off \
        go -C bindings/go build -o "$to/go-counter" ./examples/counter

    mkdir -p "$to/python/nativane"
    cp bindings/python/src/nativane/*.py bindings/python/src/nativane/py.typed "$to/python/nativane/"
    cp bindings/python/examples/counter.py "$to/python-counter.py"
}

# Sets `image`, and `options` to run something in the container.
measure_container() {
    local home build checkout
    gtk_container
    checkout=${build##*-}
    podman image exists "$image" || build_gtk_image "$image"
    options=(--rm --init --security-opt label=disable
        --volume "$root:/work" --volume "$home:/cargo"
        --volume "nativane-measure-$checkout:/measure"
        --env CARGO_HOME=/cargo --workdir /work)
}

# gtk_measure <gtk|bindings> [<baseline project>]
gtk_measure() {
    local kind=$1 baseline=${2:-} image options
    measure_container
    mkdir -p "$out/$kind"
    if [[ $what == *build* ]]; then
        rm -rf "${out:?}/$kind/"*
        # The program in a container finds its library by the path there.
        podman run "${options[@]}" ${baseline:+--volume "$(cd "$baseline" && pwd):/baseline:ro"} \
            "$image" scripts/measure/run.sh "__build_$kind"
    fi
    [[ $what == *run* ]] || return 0
    local flags=()
    [[ $kind != bindings ]] || flags=(--bindings)
    podman run "${options[@]}" --env "NATIVANE_REVISION=$(git rev-parse --short HEAD)" \
        "$image" dbus-run-session -- \
        xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24 -noreset" \
        python3 scripts/measure/gtk.py "${flags[@]}" "target/measure/$kind"
}

# rows <example>: measures many rows with GTK4.
rows() {
    local image options example=$1
    measure_container
    if [[ $what == *build* ]]; then
        podman run "${options[@]}" --env CARGO_TARGET_DIR=/measure/release "$image" \
            cargo build -q --locked --release -p nativane --example "$example"
    fi
    [[ $what == *run* ]] || return 0
    podman run "${options[@]}" "$image" dbus-run-session -- \
        xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24 -noreset" \
        "/measure/release/release/examples/$example"
}

# rows_web <example> <script> [<directory for pictures>]
rows_web() {
    local version bindgen part=web target=$out/target-$2 example=$1 script=$2
    logs=$out
    mkdir -p "$out/web"
    wasm_bindgen_version
    version=$(< "$logs/web/wasm-bindgen-version")
    bindgen=$root/target/web/tools/wasm-bindgen-$version
    install_wasm_bindgen "$version" "$bindgen"
    install_node_modules
    install_browser
    if [[ $what == *build* ]]; then
        CARGO_TARGET_DIR=$target cargo build -q --locked --release -p nativane \
            --target wasm32-unknown-unknown --example "$example"
        "$bindgen/bin/wasm-bindgen" --target web --out-dir "$target/pkg" \
            "$target/wasm32-unknown-unknown/release/examples/$example.wasm"
    fi
    [[ $what == *run* ]] || return 0
    NODE_PATH=$root/scripts/web/node_modules \
        node "scripts/measure/$script.js" "$target/pkg" "${3:-}"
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
    NATIVANE_REVISION=$(git rev-parse --short HEAD) \
        NODE_PATH=$root/scripts/web/node_modules node scripts/measure/web.js "$out/web"
}

case ${1:-} in
    __build_gtk) build_gtk_inside ;;
    __build_bindings) build_bindings_inside ;;
    gtk | bindings) gtk_measure "$1" "${2:-}" ;;
    table) rows measure-table ;;
    list) rows measure-list ;;
    text) rows measure-text ;;
    text-web) rows_web measure-text text-web ;;
    table-web) rows_web measure-table-web table-web "${2:-}" ;;
    list-web) rows_web measure-list list-web "${2:-}" ;;
    web) web ;;
    *) usage ;;
esac
