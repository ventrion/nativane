#!/usr/bin/env bash
# Runs the project's checks.
#
#   scripts/check.sh                  all parts, at the same time
#   scripts/check.sh core|gtk|web     one part
#
# Environment:
#   VEYRA_CHECK_TIMEOUT   hard limit for each part in seconds (default 900)
#   VEYRA_GTK_CACHE_DIR   keep the container's cargo caches in this directory
#                         instead of named volumes (used by CI)
#   VEYRA_PLAYWRIGHT_WITH_DEPS
#                         also install the browser's system packages; needs
#                         root or passwordless sudo, so only CI sets it
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
script=$root/scripts/check.sh
logs=$root/target/check
parts=(core gtk web)
limit=${VEYRA_CHECK_TIMEOUT:-900}
cd "$root"

usage() {
    echo "usage: scripts/check.sh [core|gtk|web]" >&2
    exit 2
}

# ---------------------------------------------------------------- steps -----

# step <name> <command...>: runs a command with its output in a log file and
# ends the part at the first failure. Reads $part.
step() {
    local name=$1 log=$logs/$part/$1.log start=$SECONDS
    shift
    echo "$name" > "$logs/$part/current"
    if "$@" > "$log" 2>&1; then
        echo "[$part] $name: ok ($((SECONDS - start))s)"
    else
        local status=$?
        echo "[$part] $name: FAILED ($((SECONDS - start))s)"
        exit "$status"
    fi
}

skip_without_crate() {
    if [[ ! -f $root/crates/$1/Cargo.toml ]]; then
        echo "[$part] skipped: crates/$1 does not exist yet" | tee "$logs/$part/skipped"
        exit 0
    fi
}

steps_core() {
    skip_without_crate veyra-core
    local others=(--workspace --exclude veyra-gtk --exclude veyra-web)
    step format cargo fmt --all --check
    step clippy cargo clippy "${others[@]}" --all-targets -- -D warnings
    step test cargo test "${others[@]}"
    step wasm-build cargo build -p veyra-core --target wasm32-unknown-unknown
    step generated cargo xtask gen --check
}

# Runs on the host: builds the image if needed and starts the container.
steps_gtk() {
    skip_without_crate veyra-gtk

    local hash image checkout
    hash=$(sha256sum containers/gtk/Containerfile | cut -c1-16)
    image=localhost/veyra-gtk-check:$hash
    # Build output is per checkout: cargo compares file times, so two
    # worktrees sharing one target directory could reuse each other's builds.
    checkout=$(printf '%s' "$root" | sha256sum | cut -c1-8)

    if ! podman image exists "$image"; then
        step image podman build --tag "$image" \
            --file containers/gtk/Containerfile containers/gtk
    fi

    local registry=veyra-cargo-registry git=veyra-cargo-git
    local build=veyra-gtk-target-$checkout
    if [[ -n ${VEYRA_GTK_CACHE_DIR:-} ]]; then
        local cache
        mkdir -p "$VEYRA_GTK_CACHE_DIR"/{registry,git,target}
        cache=$(cd "$VEYRA_GTK_CACHE_DIR" && pwd)
        registry=$cache/registry git=$cache/git build=$cache/target
    fi

    # Root in a rootless container is the calling user, so files created in
    # the checkout belong to that user. label=disable instead of relabelling
    # the checkout for SELinux.
    echo container > "$logs/$part/current"
    local status=0
    podman run --rm --init \
        --name "${VEYRA_GTK_CONTAINER:?}" \
        --timeout "$limit" \
        --security-opt label=disable \
        --volume "$root:/work" \
        --volume "$registry:/usr/local/cargo/registry" \
        --volume "$git:/usr/local/cargo/git" \
        --volume "$build:/target" \
        --env CARGO_TARGET_DIR=/target \
        ${CARGO_BUILD_JOBS:+--env CARGO_BUILD_JOBS="$CARGO_BUILD_JOBS"} \
        --workdir /work \
        "$image" \
        dbus-run-session -- \
        xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24" \
        /work/scripts/check.sh __steps gtk-inside \
        2> >(tee "$logs/$part/container.log" >&2) || status=$?
    exit "$status"
}

# Runs in the container, under the virtual display.
steps_gtk_inside() {
    step format cargo fmt -p veyra-gtk --check
    step clippy cargo clippy -p veyra-gtk --all-targets -- -D warnings
    step test-build cargo test -p veyra-gtk --no-run
    # A window that never closes ends here, long before the part's limit.
    step test timeout --kill-after=10 300 cargo test -p veyra-gtk
}

wasm_bindgen_version() {
    awk '/^name = "wasm-bindgen"$/ { getline; gsub(/version = |"/, ""); print; exit }' Cargo.lock
}

# The wasm-bindgen command must have exactly the version of the library in
# Cargo.lock. It is installed below the target directory, not on the system.
install_wasm_bindgen() {
    local version=$1 into=$2
    [[ -x $into/bin/wasm-bindgen ]] && return
    cargo install wasm-bindgen-cli --version "=$version" --locked --root "$into"
}

build_wasm() {
    cargo build -p veyra-web --target wasm32-unknown-unknown --lib --examples \
        --message-format=json-render-diagnostics > "$logs/web/artifacts.json"
}

# JavaScript bindings for every cdylib of veyra-web (library and examples).
bind_wasm() {
    local bindgen=$1 out=$2 artifacts wasm
    artifacts=$(node scripts/web/wasm-artifacts.js \
        "$root/crates/veyra-web/Cargo.toml" < "$logs/web/artifacts.json")
    if [[ -z $artifacts ]]; then
        echo "veyra-web built no .wasm file: it needs a cdylib library or example" >&2
        return 1
    fi
    rm -rf "$out"
    while IFS= read -r wasm; do
        "$bindgen" --target web --out-dir "$out" "$wasm" || return
    done <<< "$artifacts"
}

install_node_modules() {
    local stamp=scripts/web/node_modules/.veyra-lock-hash hash
    hash=$(sha256sum scripts/web/package-lock.json | cut -d' ' -f1)
    [[ -f $stamp && $(< "$stamp") == "$hash" ]] && return
    (cd scripts/web && npm ci --no-audit --no-fund) || return
    echo "$hash" > "$stamp"
}

# Downloads into the user's Playwright cache; a no-op when already there.
# Browsers of other projects in that cache are left alone.
install_browser() {
    (cd scripts/web && PLAYWRIGHT_SKIP_BROWSER_GC=1 npx --no-install playwright install \
        ${VEYRA_PLAYWRIGHT_WITH_DEPS:+--with-deps} --only-shell chromium)
}

browser_tests() {
    (cd scripts/web \
        && NODE_PATH=$PWD/node_modules \
            VEYRA_WEB_TESTS=$root/crates/veyra-web/tests/browser \
            VEYRA_WEB_PKG=$1/pkg \
            VEYRA_WEB_OUTPUT=$1/test-results \
            npx --no-install playwright test)
}

steps_web() {
    skip_without_crate veyra-web
    # An own target directory, so that this part does not wait for the build
    # lock of the core part when both run at the same time.
    local out=${CARGO_TARGET_DIR:-$root/target}
    [[ $out == /* ]] || out=$root/$out
    out=$out/web
    export CARGO_TARGET_DIR=$out

    step clippy cargo clippy -p veyra-web --target wasm32-unknown-unknown \
        --all-targets -- -D warnings
    step wasm-build build_wasm

    local version bindgen
    version=$(wasm_bindgen_version)
    if [[ -z $version ]]; then
        echo "[web] FAILED: veyra-web does not depend on wasm-bindgen" \
            | tee "$logs/web/wasm-bindgen-install.log"
        echo wasm-bindgen-install > "$logs/web/current"
        exit 1
    fi
    bindgen=$out/tools/wasm-bindgen-$version
    step wasm-bindgen-install install_wasm_bindgen "$version" "$bindgen"
    step wasm-bindings bind_wasm "$bindgen/bin/wasm-bindgen" "$out/pkg"
    step npm install_node_modules
    step browser install_browser
    step browser-tests browser_tests "$out"
}

# ---------------------------------------------------------------- parts -----

report_failure() {
    local part=$1 status=$2 start=$3 name log reason
    name=$(cat "$logs/$part/current" 2> /dev/null || echo start)
    log=$logs/$part/$name.log
    [[ -s $log ]] || log=$logs/$part/output.log
    reason="exit status $status"
    if ((SECONDS - start >= limit)); then
        reason="timed out after ${limit}s"
    elif ((status == 124)); then
        reason="timed out"
    fi
    echo "---- $part failed at step '$name' ($reason); last 40 lines:"
    tail -n 40 "$log" 2> /dev/null || true
    echo "---- full log: $log"
}

# Runs one part under its hard time limit and records the outcome.
run_part() {
    local part=$1 start=$SECONDS status=0 container=veyra-gtk-check-$$
    rm -rf "${logs:?}/$part"
    mkdir -p "$logs/$part"

    # timeout puts the part in its own process group, so a signal to this
    # script has to be passed on. The container is removed by name because it
    # is not a child of this shell.
    VEYRA_GTK_CONTAINER=$container \
        timeout --kill-after=15 "$limit" "$script" __steps "$part" \
        > >(tee "$logs/$part/output.log") 2>&1 &
    local child=$!
    trap 'kill -TERM "$child" 2> /dev/null; [[ $part != gtk ]] || podman rm --force --ignore "$container" > /dev/null 2>&1; exit 130' INT TERM
    wait "$child" || status=$?
    trap - INT TERM

    if ((status != 0)); then
        [[ $part != gtk ]] || podman rm --force --ignore "$container" > /dev/null 2>&1 || true
        report_failure "$part" "$status" "$start" > "$logs/$part/report"
    fi
    echo "$((SECONDS - start))" > "$logs/$part/seconds"
    return "$status"
}

run_all() {
    # Three builds at once: share the processors between them.
    export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-$((($(nproc) + 2) / 3))}
    local part pids=() failed=0
    for part in "${parts[@]}"; do
        run_part "$part" &
        pids+=($!)
    done
    trap 'kill -TERM "${pids[@]}" 2> /dev/null; wait; exit 130' INT TERM
    local results=()
    for i in "${!parts[@]}"; do
        if wait "${pids[$i]}"; then results+=(ok); else results+=(FAILED) failed=1; fi
    done

    for part in "${parts[@]}"; do
        [[ ! -f $logs/$part/report ]] || { echo; cat "$logs/$part/report"; }
    done
    echo
    echo "Summary"
    for i in "${!parts[@]}"; do
        part=${parts[$i]}
        local result=${results[$i]}
        [[ ! -f $logs/$part/skipped ]] || result="skipped (crate does not exist yet)"
        printf '  %-5s %4ss  %s\n' "$part" "$(cat "$logs/$part/seconds")" "$result"
    done
    return "$failed"
}

case ${1:-} in
    __steps)
        case ${2:-} in
            core) part=core; steps_core ;;
            gtk) part=gtk; steps_gtk ;;
            gtk-inside) part=gtk; steps_gtk_inside ;;
            web) part=web; steps_web ;;
            *) usage ;;
        esac
        ;;
    core | gtk | web)
        (($# == 1)) || usage
        status=0
        run_part "$1" || status=$?
        [[ ! -f $logs/$1/report ]] || cat "$logs/$1/report"
        exit "$status"
        ;;
    "") run_all ;;
    *) usage ;;
esac
