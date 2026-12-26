#!/usr/bin/env bash
# Runs an example of the crate `nativane` so that the command `nativane` reaches
# it, with GTK4 in the container of scripts/check.sh under a virtual display, or
# as a page in headless Chromium.
#
#   scripts/run-example.sh gtk|web <example>   build, start, and return
#   scripts/run-example.sh stop [gtk|web]      stop what was started
#
# One example per platform runs at a time: a start replaces the one before.
# What the application writes is in target/run/<platform>/log.

# shellcheck source=scripts/check.sh
source "$(dirname "${BASH_SOURCE[0]}")/check.sh"

run=$root/target/run
# Where the command looks for applications, section 7 of the architecture.
if [[ ${XDG_RUNTIME_DIR:-} == /* ]]; then
    sockets=$XDG_RUNTIME_DIR/nativane
else
    sockets=${TMPDIR:-/tmp}/nativane-$(id -u)
fi
nativane=$root/target/debug/nativane
container=nativane-run-$(printf '%s' "$root" | sha256sum | cut -c1-8)

usage() {
    echo "usage: scripts/run-example.sh gtk|web <example> | stop [gtk|web]" >&2
    exit 2
}

# quietly <log> <command...>: shows the output only if the command fails.
quietly() {
    local log=$1 status=0
    shift
    "$@" > "$log" 2>&1 || status=$?
    ((status == 0)) || { tail -n 40 "$log" >&2; echo "failed, see $log" >&2; exit "$status"; }
}

# The process behind the socket: the application with GTK4, the bridge for a page.
started() {
    [[ -s $run/$1/pid ]] && cat "$run/$1/pid"
}

is_bridge() {
    tr '\0' ' ' 2> /dev/null < "/proc/$1/cmdline" | grep -q 'scripts/web/bridge\.js'
}

stop() {
    local platform=$1 pid
    pid=$(started "$platform") || pid=
    if [[ $platform == gtk ]]; then
        podman rm --force --ignore --time 2 "$container" > /dev/null
    elif [[ -n $pid ]] && is_bridge "$pid"; then
        kill "$pid"
        timeout 15 tail --pid="$pid" -f /dev/null || kill -KILL "$pid"
    fi
    # An application that was stopped from outside leaves its socket behind.
    if [[ -n $pid ]] && ! kill -0 "$pid" 2> /dev/null; then
        rm -f "${sockets:?}/${pid:?}.sock"
    fi
    rm -f "${run:?}/${platform:?}/pid"
}

start_gtk() {
    local example=$1 image home build
    gtk_container
    podman image exists "$image" || quietly "$run/gtk/build.log" build_gtk_image "$image"
    local options=(--security-opt label=disable
        --volume "$root:/work" --volume "$home:/cargo" --volume "$build:/target"
        --env CARGO_HOME=/cargo --env CARGO_TARGET_DIR=/target --workdir /work)
    quietly "$run/gtk/build.log" podman run --rm "${options[@]}" "$image" \
        cargo build --locked -p nativane --features inspect --example "$example"

    # In the host's processes, so that the number in the name of the socket is
    # this application's alone, and means the same to the command outside.
    # Root in the container is the calling user, which both sides check.
    # shellcheck disable=SC2016
    podman run --detach --rm --pid=host --name "$container" "${options[@]}" \
        --volume "$sockets:/run/nativane-host/nativane" \
        "$image" \
        dbus-run-session -- \
        xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24" \
        sh -c 'echo $$ > /work/target/run/gtk/pid
            exec env XDG_RUNTIME_DIR=/run/nativane-host NATIVANE_INSPECT=1 \
                "/target/debug/examples/$1" > /work/target/run/gtk/log 2>&1' \
        sh "$example" > /dev/null
}

start_web() {
    local example=$1 out=$root/target/web part=web version bindgen
    logs=$run
    CARGO_TARGET_DIR=$out quietly "$run/web/build.log" cargo build --locked -p nativane \
        --features inspect --target wasm32-unknown-unknown --example "$example"
    quietly "$run/web/build.log" wasm_bindgen_version
    version=$(< "$run/web/wasm-bindgen-version")
    bindgen=$out/tools/wasm-bindgen-$version
    quietly "$run/web/build.log" install_wasm_bindgen "$version" "$bindgen"
    rm -rf "${run:?}/web/pkg"
    quietly "$run/web/build.log" "$bindgen/bin/wasm-bindgen" --target web --out-dir "$run/web/pkg" \
        "$out/wasm32-unknown-unknown/debug/examples/$example.wasm"
    quietly "$run/web/build.log" install_node_modules
    quietly "$run/web/build.log" install_browser

    # A session of its own, so that it stays when the caller's terminal goes.
    mkdir -p "$run/web/site"
    NODE_PATH=$root/scripts/web/node_modules \
        NATIVANE_WEB_PKG=$run/web/pkg NATIVANE_WEB_TESTS=$run/web/site \
        setsid node "$root/scripts/web/bridge.js" "$example" "$sockets" "$run/web/pid" \
        > "$run/web/log" 2>&1 < /dev/null &
}

# is_running <platform> <process of the bridge, for the web>
is_running() {
    if [[ $1 == gtk ]]; then
        podman container exists "$container"
    else
        kill -0 "$2" 2> /dev/null
    fi
}

start() {
    local platform=$1 example=$2 pid= bridge= deadline
    [[ -f crates/nativane/examples/$example.rs ]] \
        || { echo "there is no example $example in crates/nativane/examples" >&2; exit 2; }
    mkdir -p "$run/$platform"
    stop "$platform"
    rm -f "${run:?}/${platform:?}/log"
    # As an application would; the command and the applications check it.
    [[ -d $sockets ]] || mkdir -m 700 "$sockets"
    CARGO_TARGET_DIR=$root/target quietly "$run/$platform/build.log" \
        cargo build --locked -p nativane-cli
    "start_$platform" "$example"
    [[ $platform != web ]] || bridge=$!

    # Reachable once the command gets a tree whose window has a size: before its
    # first picture GTK shows every node as 0 x 0.
    deadline=$((SECONDS + 60))
    until pid=$(started "$platform") \
        && "$nativane" --pid "$pid" tree 2> /dev/null | head -n 1 | grep -qE ' [1-9][0-9.]*x[1-9]'; do
        if ((SECONDS >= deadline)) \
            || { [[ -n $bridge$pid ]] && ! is_running "$platform" "$bridge"; }; then
            tail -n 20 "$run/$platform/log" >&2 || true
            stop "$platform"
            echo "$example cannot be reached, see $run/$platform/log" >&2
            exit 1
        fi
        sleep 0.1
    done
    echo "$example ($platform) is running: $nativane --pid $pid tree; stop it with: $root/scripts/run-example.sh stop $platform"
}

case ${1:-} in
    gtk | web)
        (($# == 2)) || usage
        start "$1" "$2"
        ;;
    stop)
        case ${2:-} in
            "") stop gtk; stop web ;;
            gtk | web) stop "$2" ;;
            *) usage ;;
        esac
        ;;
    *) usage ;;
esac
