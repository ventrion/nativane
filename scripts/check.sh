#!/usr/bin/env bash
# Runs the project's checks.
#
#   scripts/check.sh                  core, gtk and web, at the same time
#   scripts/check.sh core|gtk|web     one part
#   scripts/check.sh browser          the browser view with its engine, WebKitGTK or that of
#                                     macOS; only by its name, as it needs a larger image
#   scripts/check.sh site             the website; only by its name, as it shares
#                                     the tools of web
#   scripts/check.sh macos            the part for a Mac, on a Mac
#
# Environment:
#   NATIVANE_CHECK_TIMEOUT   hard limit for each part in seconds (default 1200)
#   NATIVANE_GTK_CACHE_DIR   keep the container's cargo caches in this directory
#                         instead of named volumes (used by CI)
#   NATIVANE_PLAYWRIGHT_WITH_DEPS
#                         also install the browser's system packages; needs
#                         root or passwordless sudo, so only CI sets it
#
# The part macos has to work with the Bash of macOS, version 3.2.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
script=$root/scripts/check.sh
logs=$root/target/check
parts=(core gtk web)
limit=${NATIVANE_CHECK_TIMEOUT:-1200}
cd "$root"
# A check run gains little from incremental builds, whose caches take up to 1 GB.
# The script sets this again when it runs inside the GTK container.
export CARGO_INCREMENTAL=0

usage() {
    echo "usage: scripts/check.sh [core|gtk|web|browser|site|macos]" >&2
    exit 2
}

if [[ $(uname) == Darwin ]]; then
    # shellcheck source=scripts/macos/commands.sh
    source scripts/macos/commands.sh
fi

# shellcheck source=scripts/build-lock.sh
source scripts/build-lock.sh

# ---------------------------------------------------------------- steps -----

# Where a run is expensive, a part goes on after a failure and names all of them.
goes_on=

# step <name> <command...>: runs a command with its output in a log file and
# ends the part at the first failure, or notes it with $goes_on. Reads $part.
step() {
    local name=$1 log=$logs/$part/$1.log start=$SECONDS
    shift
    echo "$name" > "$logs/$part/current"
    if "$@" > "$log" 2>&1; then
        echo "[$part] $name: ok ($((SECONDS - start))s)"
    else
        local status=$?
        echo "[$part] $name: FAILED ($((SECONDS - start))s)"
        [[ -n $goes_on ]] || exit "$status"
        # A file, as some steps run in processes of their own.
        echo "$name" >> "$logs/$part/failed"
        failure_lines "$log" || true
    fi
}

# Ends a part with $goes_on.
end_of_steps() {
    [[ -s $logs/$part/failed ]] || return 0
    echo "[$part] failed: $(paste -s -d ' ' - < "$logs/$part/failed")"
    # The one that the report shows.
    head -n 1 "$logs/$part/failed" > "$logs/$part/current"
    exit 1
}

# Fails on a Cargo.lock that does not match the manifests, before any command
# (cargo fmt among them) gets the chance to rewrite it.
check_lock_file() {
    cargo metadata --locked --format-version 1 > /dev/null
}

# The counts in a log of cargo test: tests that ran, and tests that the test
# binaries contain (ran or ignored). Documentation tests, which cargo runs
# last, are not counted.
test_counts() {
    awk '/Doc-tests/ { exit }
         /^test result:/ { ran += $4 + $6; ignored += $8 }
         END { print ran + 0, ran + ignored + 0 }' "$1"
}

some_tests_ran() {
    local ran listed
    read -r ran listed < <(test_counts "$1")
    echo "$ran tests ran"
    ((ran > 0)) || { echo "no test ran" >&2; return 1; }
}

# Fails when the sources of a crate declare more tests than its test binaries
# contain: those behind a cfg or feature, or written for wasm only, never run.
all_tests_built() {
    local ran listed declared
    read -r ran listed < <(test_counts "$1")
    declared=$({ grep -rhE --include='*.rs' \
        '^[[:space:]]*#\[(test|wasm_bindgen_test)\b' "$2" || true; } | wc -l)
    echo "$declared tests declared in $2, $listed in its test binaries"
    ((listed >= declared)) && return
    echo "some tests in $2 never run (cfg, feature or #[wasm_bindgen_test])" >&2
    return 1
}

gtk_tests_ran() {
    some_tests_ran "$1" && all_tests_built "$1" crates/nativane-gtk
}

# The crates that need no backend for the target but their own.
others=(--workspace --exclude nativane --exclude nativane-gtk --exclude nativane-web
    --exclude nativane-conformance --exclude nativane-ffi --exclude nativane-showcase
    --exclude nativane-sample --exclude nativane-canvas --exclude nativane-browser
    # The library in Rust of the extension for the tests, with its functions for C, and
    # those of the two descriptions of which what is generated only has to compile.
    --features nativane-extension-test/c-abi,bare/c-abi,gauge2/c-abi)
# Without a screen: by default the binding needs the backend of the target.
binding=(-p nativane --no-default-features --features "headless inspect")
ffi=(-p nativane-ffi --no-default-features --features "headless inspect test-support")
# The sample of an extension, with the stand-in for its controls.
sample=(-p nativane-sample --no-default-features --features "nativane c-abi")
# The canvas in the same way.
canvas=(-p nativane-canvas --no-default-features --features "nativane c-abi")
# The browser view, with a stand-in for the engine.
browser=(-p nativane-browser --no-default-features --features "nativane c-abi")
# The same with the engine of the platform.
browser_clippy=(cargo clippy --locked -p nativane-browser --features c-abi --all-targets
    -- -D warnings)
browser_test=(timeout --kill-after=10 900 cargo test --locked --no-fail-fast -p nativane-browser)
# The conformance suite without a screen. It always has the inspection.
conformance_headless=(-p nativane-conformance --no-default-features --features headless)

# Type-checks the portable crates for a platform that this host does not run.
check_target() {
    local target=$1 status libdir
    cargo check --locked -p nativane-core -p nativane-headless -p nativane-inspect \
        -p nativane-cli -p nativane -p nativane-ffi -p nativane-win32 -p nativane-appkit \
        -p nativane-extension-test -p nativane-sample -p nativane-canvas -p nativane-browser \
        --all-targets --all-features --target "$target" \
        && cargo check --locked "${conformance_headless[@]}" --all-targets --target "$target" \
        && return
    status=$?
    # Asks rustc and not rustup, which not every installation of Rust has.
    if libdir=$(rustc --print target-libdir --target "$target") && [[ ! -d $libdir ]]; then
        echo "the Rust target $target is not installed: rustup target add $target" >&2
    fi
    return "$status"
}

skip_without_crate() {
    if [[ ! -f $root/crates/$1/Cargo.toml ]]; then
        echo "[$part] skipped: crates/$1 does not exist yet" | tee "$logs/$part/skipped"
        exit 0
    fi
}

steps_core() {
    skip_without_crate nativane-core
    step lock-file check_lock_file
    step format cargo fmt --all --check
    step clippy cargo clippy --locked "${others[@]}" --all-targets -- -D warnings
    step test cargo test --locked "${others[@]}"
    step tests-ran some_tests_ran "$logs/core/test.log"
    step binding-clippy cargo clippy --locked "${binding[@]}" --all-targets -- -D warnings
    step showcase-clippy cargo clippy --locked -p nativane-showcase --no-default-features \
        --all-targets -- -D warnings
    step binding-test cargo test --locked "${binding[@]}"
    step binding-tests-built all_tests_built "$logs/core/binding-test.log" crates/nativane
    step sample-clippy cargo clippy --locked "${sample[@]}" --all-targets -- -D warnings
    step sample-test cargo test --locked "${sample[@]}"
    step extension-packages scripts/extension-packages.sh
    step canvas-clippy cargo clippy --locked "${canvas[@]}" --all-targets -- -D warnings
    step canvas-test cargo test --locked "${canvas[@]}"
    step browser-clippy cargo clippy --locked "${browser[@]}" --all-targets -- -D warnings
    step browser-test cargo test --locked "${browser[@]}"
    step ffi-clippy cargo clippy --locked "${ffi[@]}" --all-targets -- -D warnings
    step ffi-test cargo test --locked "${ffi[@]}"
    step ffi-c-tests scripts/c-tests.sh headless
    step ffi-without-inspect cargo check --locked -p nativane-ffi --no-default-features \
        --features headless
    step conformance-clippy cargo clippy --locked "${conformance_headless[@]}" \
        --all-targets -- -D warnings
    step conformance cargo test --locked "${conformance_headless[@]}"
    step conformance-ran some_tests_ran "$logs/core/conformance.log"
    # Each binding: its tests, its examples and the suite for bindings.
    step cpp-binding scripts/binding-tests.sh cpp headless
    step python-binding scripts/binding-tests.sh python headless
    step go-binding scripts/binding-tests.sh go headless
    step typescript-binding scripts/binding-tests.sh typescript headless
    step wasm-build cargo build --locked -p nativane-core -p nativane-inspect \
        --target wasm32-unknown-unknown
    step macos-check check_target aarch64-apple-darwin
    step windows-check check_target x86_64-pc-windows-msvc
    # On this host these crates are empty, so here is where their code is looked at.
    step windows-clippy cargo clippy --locked -p nativane-win32 -p nativane-ffi \
        -p nativane-conformance -p nativane-sample -p nativane-canvas --all-targets \
        --target x86_64-pc-windows-msvc -- -D warnings
    # `nativane-ffi` has the inspection, and with it the input for a NativeHost.
    step windows-without-input cargo clippy --locked -p nativane-win32 \
        --target x86_64-pc-windows-msvc -- -D warnings
    step macos-clippy cargo clippy --locked -p nativane-appkit -p nativane-ffi \
        -p nativane-conformance -p nativane-sample -p nativane-canvas --all-targets \
        --target aarch64-apple-darwin -- -D warnings
    # `nativane-ffi` has the inspection, and with it the input for a NativeHost.
    step macos-without-input cargo clippy --locked -p nativane-appkit --all-targets \
        --target aarch64-apple-darwin -- -D warnings
    # The command line tool must not depend on the core.
    step inspect-client cargo check --locked -p nativane-inspect --no-default-features
    # Alone and without its tests, the command gets no more of that crate than
    # it asks for, so it does not compile if it uses the application's side.
    step cli-client cargo check --locked -p nativane-cli
    step cli-without-mcp cargo check --locked -p nativane-cli --no-default-features
    step generated cargo --locked xtask gen --check
    # Only the branch of a milestone may have a kind that a platform lacks.
    # Elsewhere the gate says so, as nobody else would before the merge.
    if is_for_main; then
        step finished cargo --locked xtask finished
    else
        cargo --quiet --locked xtask finished 2>&1 | sed 's/^/[core] unfinished: /' || true
    fi
}

# Whether this is `main`, or is to be merged into it.
is_for_main() {
    local name
    for name in "${GITHUB_BASE_REF:-}" "${GITHUB_REF_NAME:-}" "$(git branch --show-current)"; do
        [[ $name != main ]] || return 0
    done
    return 1
}

# The GTK container of this checkout. Sets the caller's $image, and $home and
# $build, the volumes or directories with cargo's home and target directory.
gtk_container() {
    local hash checkout
    hash=$(sha256sum containers/gtk/Containerfile | cut -c1-16)
    image=localhost/nativane-gtk-check:$hash
    # Build output is per checkout: cargo compares file times, so two
    # worktrees sharing one target directory could reuse each other's builds.
    checkout=$(printf '%s' "$root" | sha256sum | cut -c1-8)

    # One cargo home for all checkouts, so that they also share cargo's lock.
    home=nativane-cargo-home
    build=nativane-gtk-target-$checkout
    if [[ -n ${NATIVANE_GTK_CACHE_DIR:-} ]]; then
        local cache
        mkdir -p "$NATIVANE_GTK_CACHE_DIR"/{home,target}
        cache=$(cd "$NATIVANE_GTK_CACHE_DIR" && pwd)
        home=$cache/home build=$cache/target
    fi
}

build_gtk_image() {
    podman build --tag "$1" --file containers/gtk/Containerfile containers/gtk
}

# Runs on the host: builds the image if needed and starts the container.
steps_gtk() {
    skip_without_crate nativane-gtk

    local image home build
    gtk_container
    if ! podman image exists "$image"; then
        step image build_gtk_image "$image"
    fi
    run_gtk_container gtk-inside
}

# run_gtk_container <steps> [option of podman...]: runs steps in a container of $image, for
# steps_gtk and steps_browser.
run_gtk_container() {
    local steps=$1
    shift
    # Root in a rootless container is the calling user, so files created in
    # the checkout belong to that user. label=disable instead of relabelling
    # the checkout for SELinux.
    # Without -noreset the X server starts over whenever its last client leaves,
    # and refuses the program that connects meanwhile: "Failed to initialize GTK".
    echo container > "$logs/$part/current"
    local status=0
    podman run --rm --init \
        --name "${NATIVANE_GTK_CONTAINER:?}" \
        --timeout "$limit" \
        --security-opt label=disable \
        --volume "$root:/work" \
        --volume "$home:/cargo" \
        --volume "$build:/target" \
        --env CARGO_HOME=/cargo \
        --env CARGO_TARGET_DIR=/target \
        ${UPDATE_SESSION:+--env UPDATE_SESSION=1} \
        ${CARGO_BUILD_JOBS:+--env CARGO_BUILD_JOBS="$CARGO_BUILD_JOBS"} \
        --workdir /work \
        ${@+"$@"} \
        "$image" \
        dbus-run-session -- \
        xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24 -noreset" \
        /work/scripts/check.sh __steps "$steps" \
        2> >(tee "$logs/$part/container.log" >&2) || status=$?
    exit "$status"
}

# The same for the browser view, with an image that has WebKitGTK on top of that of gtk. On
# a Mac it needs none.
steps_browser() {
    if [[ $(uname) == Darwin ]]; then
        export NATIVANE_BACKGROUND=1
        steps_browser_inside
        return
    fi
    local image home build base
    gtk_container
    base=$image
    podman image exists "$base" || step image build_gtk_image "$base"
    image=localhost/nativane-webkit-check:$(cat containers/{gtk,webkit}/Containerfile \
        | sha256sum | cut -c1-16)
    podman image exists "$image" || step webkit-image podman build --build-arg BASE="$base" \
        --tag "$image" --file containers/webkit/Containerfile containers/webkit
    # For the sandbox of WebKit, which gives its processes namespaces and a /proc of their
    # own. In a rootless container these rights reach no further than the container.
    run_gtk_container browser-inside --security-opt "unmask=/proc/*" \
        --cap-add SYS_ADMIN,NET_ADMIN
}

steps_browser_inside() {
    step lock-file check_lock_file
    step clippy "${browser_clippy[@]}"
    step test-build cargo test --locked -p nativane-browser --no-run
    step test "${browser_test[@]}"
    step tests-ran some_tests_ran "$logs/browser/test.log"
    # The program in the other languages, each operated as the one in Rust is.
    local backend=gtk
    [[ $(uname) != Darwin ]] || backend=appkit
    step programs scripts/binding-tests.sh browser "$backend"
}

# GTK watches the folders of a dialog for files with inotify, and ends a test with
# "invalid (NULL) pointer instance" if the user has no instance left.
inotify_instance_left() {
    python3 - <<'PYTHON'
import ctypes, os, sys
libc = ctypes.CDLL(None, use_errno=True)
if libc.inotify_init1(0) < 0:
    error = os.strerror(ctypes.get_errno())
    sys.exit(f"""no inotify instance is left for this user ({error}), and the tests
of the dialogs for files need them. End programs that watch files, or raise the limit
of the host: sudo sysctl fs.inotify.max_user_instances=512""")
PYTHON
}

# on_own_display <number> <command...>: with a bus, a display and a directory for the
# sockets of its own, so that what runs beside it neither sees its windows nor finds
# its applications.
on_own_display() {
    local number=$1 own
    shift
    own=$(mktemp -d "/tmp/display$number.XXXXXX")
    XDG_RUNTIME_DIR=$own TMPDIR=$own dbus-run-session -- \
        xvfb-run --server-num="$number" --server-args="-screen 0 1280x1024x24 -noreset" "$@"
}

# The tests of nativane-gtk wait for windows nearly all of their time, so the large
# program with its tests runs several times at once, each with some of the modules and a
# display of its own. The last takes all that no other one names, so a new module is
# never left out. A filter also takes the names that end in it: "menu::" has those of
# context_menu too.
gtk_shards=(
    "table:: dialog:: tabs:: slider::"
    "menu:: list:: resize::"
    "image:: files:: clipboard:: native_host:: radio:: host_input::"
)
gtk_tests() {
    local gtk=(cargo test --locked -p nativane-gtk --features host-input --test gtk --) dir=$logs/gtk/test.shards
    local shard words filter skipped=() pids=() failed=() passed=()
    rm -rf "$dir"
    mkdir -p "$dir"
    cargo test --locked -p nativane-gtk --features host-input --lib --test ends --test color_scheme --test reader || return
    # A window that never closes ends here, long before the part's limit.
    for shard in "${!gtk_shards[@]}"; do
        read -ra words <<< "${gtk_shards[shard]}"
        for filter in "${words[@]}"; do
            skipped+=(--skip "$filter")
        done
        on_own_display $((111 + shard)) timeout --kill-after=10 300 "${gtk[@]}" "${words[@]}" \
            > "$dir/$shard.log" 2>&1 &
        pids+=($!)
    done
    on_own_display 110 timeout --kill-after=10 300 "${gtk[@]}" "${skipped[@]}" \
        > "$dir/rest.log" 2>&1 &
    pids+=($!)
    local logs_of=("${!gtk_shards[@]}" rest) i
    for i in "${!pids[@]}"; do
        if wait "${pids[i]}"; then
            passed+=("$dir/${logs_of[i]}.log")
        else
            failed+=("$dir/${logs_of[i]}.log")
        fi
    done
    # Those that failed last, as the end of the log is shown.
    cat ${passed[@]+"${passed[@]}"} ${failed[@]+"${failed[@]}"}
    ((${#failed[@]} == 0)) || return 1
    # Each test in one of them, and in no other.
    local listed ran
    listed=$("${gtk[@]}" --list 2> /dev/null | grep -c ': test$')
    ran=$(awk '/^test result:/ { n += $4 + $6 + $8 } END { print n + 0 }' "$dir"/*.log)
    echo "$ran of the $listed tests of the program ran or were ignored"
    ((ran == listed)) || return 1
    cargo test --locked -p nativane-gtk --features host-input --doc
}

# with_built_libraries <command...>: no script for a binding builds or takes a library
# meanwhile, as cargo puts one with other features where it takes it from.
with_built_libraries() {
    local status=0
    lock_builds "${CARGO_TARGET_DIR:-$root/target}"
    "$@" || status=$?
    unlock_builds
    return "$status"
}

# What is built before the tests run side by side: cargo builds one thing at a time, on
# all processors.
gtk_builds() {
    step clippy cargo clippy --locked -p nativane-gtk --features host-input --all-targets -- -D warnings
    step test-build cargo test --locked -p nativane-gtk --features host-input --no-run
    step binding-clippy cargo clippy --locked -p nativane --features inspect \
        --all-targets -- -D warnings
    # The command, for the sessions that the skill for agents shows.
    step cli-build cargo build --locked -p nativane-cli
    step binding-test-build cargo test --locked -p nativane --features inspect --no-run
    step extension-clippy cargo clippy --locked -p nativane-extension-test --features gtk \
        --all-targets -- -D warnings
    step extension-test-build cargo test --locked -p nativane-extension-test --features gtk \
        --test extension_gtk --no-run
    step sample-clippy cargo clippy --locked -p nativane-sample --features c-abi --all-targets \
        -- -D warnings
    step sample-test-build cargo test --locked -p nativane-sample --no-run
    step canvas-clippy cargo clippy --locked -p nativane-canvas --features c-abi --all-targets \
        -- -D warnings
    step canvas-test-build cargo test --locked -p nativane-canvas --features c-abi --no-run
    step ffi-clippy cargo clippy --locked -p nativane-ffi --features test-support \
        --all-targets -- -D warnings
    step conformance-clippy cargo clippy --locked -p nativane-conformance \
        --all-targets -- -D warnings
    step conformance-build cargo test --locked -p nativane-conformance --no-run
}

# The tests, in lanes that run side by side, each with a display of its own.
gtk_lane_gtk() {
    step test gtk_tests
    step tests-ran gtk_tests_ran "$logs/gtk/test.log"
    # Here, as these tests wait nearly all of their time and are soon done. With the
    # race detector, which also checks the use of pointers.
    step go-binding-race scripts/binding-tests.sh go gtk race
}

gtk_lane_rust() {
    # The examples of the binding, each started and operated once.
    step binding-test timeout --kill-after=10 120 \
        cargo test --locked -p nativane --features inspect --test examples
    # The widget of GTK that the skill for agents shows.
    step widget-test timeout --kill-after=10 60 \
        cargo test --locked -p nativane --features inspect --test widget
    # A program that ends by the input of an agent, as the command tells it.
    step input-test timeout --kill-after=10 120 \
        cargo test --locked -p nativane --features inspect --test input_that_ends
    # What the inspection and other threads ask for in a loop that is never idle.
    step never-idle-test timeout --kill-after=10 60 \
        cargo test --locked -p nativane --features inspect --test never_idle
    # The handle of an extension, around a widget of a library in Rust.
    step extension-test timeout --kill-after=10 120 \
        cargo test --locked -p nativane-extension-test --features gtk --test extension_gtk
    # The sample, and its program in Rust. Those in the other languages are with the bindings.
    step sample-test with_built_libraries timeout --kill-after=10 120 \
        cargo test --locked -p nativane-sample
    # The canvas, and its programs in Rust, with a user and a screen reader.
    step canvas-test with_built_libraries timeout --kill-after=10 180 \
        cargo test --locked -p nativane-canvas --features c-abi
    step binding-tests-ran some_tests_ran "$logs/gtk/binding-test.log"
    step ffi-c-tests scripts/c-tests.sh gtk
    # Here, because the compiler of the container has AddressSanitizer.
    step ffi-c-tests-address scripts/c-tests.sh gtk address
    step ffi-c-tests-headless-address scripts/c-tests.sh headless address
    step conformance timeout --kill-after=10 120 \
        cargo test --locked -p nativane-conformance --test conformance
    step conformance-ran some_tests_ran "$logs/gtk/conformance.log"
    # The program in Rust, the reference for those of the bindings.
    step bindings timeout --kill-after=10 120 \
        cargo test --locked -p nativane-conformance --test bindings
    step bindings-ran some_tests_ran "$logs/gtk/bindings.log"
    # Here, as this lane ends first. One after the other, as both install the same packages of npm.
    step typescript-binding scripts/binding-tests.sh typescript gtk
    step typescript-binding-address scripts/binding-tests.sh typescript gtk address
}

# Each binding: its tests, its examples and the suite for bindings.
gtk_lane_cpp() {
    step cpp-binding scripts/binding-tests.sh cpp gtk
    step python-binding scripts/binding-tests.sh python gtk
}

gtk_lane_address() {
    step cpp-binding-address scripts/binding-tests.sh cpp gtk address
}

# The skill says how to depend on Nativane from a checkout: follow it, one
# language after the other, until the application is on the screen.
gtk_lane_reference() {
    local language
    for language in rust cpp python go typescript; do
        step "reference-setup-$language" timeout --kill-after=10 300 scripts/reference-setup.sh "$language"
    done
}

# So does the page for whoever writes an extension, from an empty directory on.
gtk_lane_extension() {
    step extension-setup timeout --kill-after=10 900 scripts/extension-setup.sh
}

# run_gtk_lanes <number> <name...>: runs these lanes side by side, each on a display of
# its own, with numbers from this one on.
run_gtk_lanes() {
    local number=$1 lane lanes=()
    shift
    for lane in "$@"; do
        # Counted here, as what runs beside has a copy of the number.
        number=$((number + 1))
        on_own_display "$number" "$script" __steps gtk-lane "$lane" &
        lanes+=("$! $lane")
    done
    # A failed step is noted already, but not what ends a lane outside one.
    for lane in "${lanes[@]}"; do
        wait "${lane%% *}" && continue
        echo "[$part] ${lane#* }: FAILED outside its steps"
        echo "${lane#* }" >> "$logs/$part/failed"
    done
}

# Runs in the container, under the virtual display.
steps_gtk_inside() {
    step inotify inotify_instance_left
    step lock-file check_lock_file
    step format cargo fmt -p nativane-gtk --check
    gtk_builds

    # From here on a failure does not stop what runs beside it, and all are named.
    goes_on=1
    run_gtk_lanes 120 gtk rust cpp address
    # The two that follow steps for a reader take the library for C as an application
    # does, without what the tests before have built it with. So it is built for them
    # first, and neither builds it while the other one uses it.
    step reference-library cargo build --locked -p nativane-ffi
    run_gtk_lanes 130 reference extension
    end_of_steps
}

wasm_bindgen_version() {
    local id
    id=$(cargo pkgid --locked wasm-bindgen) || return
    echo "${id##*[@#]}" > "$logs/web/wasm-bindgen-version"
}

# The wasm-bindgen command must have exactly the version of the library in
# Cargo.lock. It is installed below the target directory, not on the system.
install_wasm_bindgen() {
    local version=$1 into=$2
    [[ -x $into/bin/wasm-bindgen ]] && return
    # The build takes several hundred MB and is of no use after the install. It
    # has a directory of its own, so two runs at the same time cannot remove
    # each other's.
    (
        mkdir -p "$into" && build=$(mktemp -d "$into/build.XXXXXX") || exit
        trap 'rm -rf "$build"' EXIT
        CARGO_TARGET_DIR=$build cargo install wasm-bindgen-cli \
            --version "=$version" --locked --root "$into"
    )
}

build_wasm() {
    cargo build --locked -p nativane-web -p nativane --target wasm32-unknown-unknown \
        --lib --examples \
        --message-format=json-render-diagnostics > "$logs/web/artifacts.json"
}

# JavaScript bindings for every .wasm file of nativane-web (library and
# examples) and for the examples of nativane.
bind_wasm() {
    local bindgen=$1 out=$2 artifacts wasm
    artifacts=$(node scripts/web/wasm-artifacts.js \
        "$root/crates/nativane-web/Cargo.toml" "$root/crates/nativane/Cargo.toml" \
        < "$logs/web/artifacts.json") || return
    if [[ -z $artifacts ]]; then
        echo "no .wasm file was built: nativane-web needs a cdylib library or example" >&2
        return 1
    fi
    rm -rf "$out"
    while IFS= read -r wasm; do
        "$bindgen" --target web --out-dir "$out" "$wasm" || return
    done <<< "$artifacts"
}

# install_node_modules [directory of the package.json]
install_node_modules() {
    local package=${1:-scripts/web}
    local stamp=$package/node_modules/.nativane-lock-hash hash
    hash=$(cat "$package/package.json" "$package/package-lock.json" | sha256sum | cut -d' ' -f1)
    [[ -f $stamp && $(< "$stamp") == "$hash" ]] && return
    (cd "$package" && npm ci --no-audit --no-fund) || return
    echo "$hash" > "$stamp"
}

# Downloads into the user's Playwright cache; a no-op when already there.
# Browsers of other projects in that cache are left alone.
install_browser() {
    (cd "${1:-scripts/web}" && PLAYWRIGHT_SKIP_BROWSER_GC=1 npx --no-install playwright install \
        ${NATIVANE_PLAYWRIGHT_WITH_DEPS:+--with-deps} --only-shell chromium)
}

browser_tests() {
    local report=$1/browser-results.json
    rm -f "$report"
    (cd scripts/web \
        && NODE_PATH=$PWD/node_modules \
            NATIVANE_WEB_TESTS=$root/crates/nativane-web/tests/browser \
            NATIVANE_WEB_PKG=$1/pkg \
            NATIVANE_WEB_OUTPUT=$1/test-results \
            NATIVANE_WEB_REPORT=$report \
            npx --no-install playwright test) || return
    # Playwright succeeds when every test is skipped.
    node -e '
        const { stats } = require(process.argv[1]);
        if (stats.expected + stats.unexpected + stats.flaky === 0) {
            console.error("no browser test ran");
            process.exit(1);
        }' "$report"
}

# The application under test as a page, next to the others. Not built with them,
# as it would switch on the inspection in the examples too.
conformance_page() {
    local bindgen=$1 out=$2
    cargo build --locked -p nativane-conformance --target wasm32-unknown-unknown --bins || return
    "$bindgen" --target web --out-dir "$out/pkg" \
        "$out/wasm32-unknown-unknown/debug/nativane-conformance.wasm"
}

# The example whose spec asks the inspection for its issues, built once more.
signup_page() {
    local bindgen=$1 out=$2
    cargo build --locked -p nativane --features inspect --target wasm32-unknown-unknown \
        --example signup || return
    "$bindgen" --target web --out-dir "$out/pkg" \
        "$out/wasm32-unknown-unknown/debug/examples/signup.wasm"
}

# The programs of the canvas and the page of its tests. Not built with the others, as its
# dev-dependencies would switch on the inspection in their examples too.
canvas_pages() {
    local bindgen=$1 out=$2 name
    cargo build --locked -p nativane-canvas --target wasm32-unknown-unknown --examples || return
    for name in canvas_fixture chart stars; do
        "$bindgen" --target web --out-dir "$out/pkg" \
            "$out/wasm32-unknown-unknown/debug/examples/$name.wasm" || return
    done
}

# The checks run here, on the host; only the applications are in the browser.
conformance_tests() {
    NATIVANE_WEB_PKG=$1/pkg \
        NATIVANE_WEB_TESTS=$root/crates/nativane-web/tests/browser \
        timeout --kill-after=10 120 \
        cargo test --locked "${conformance_headless[@]}" --test conformance
}

steps_web() {
    skip_without_crate nativane-web
    # An own target directory, so that this part does not wait for the build
    # lock of the core part when both run at the same time.
    local out=${CARGO_TARGET_DIR:-$root/target}
    [[ $out == /* ]] || out=$root/$out
    out=$out/web
    export CARGO_TARGET_DIR=$out

    step lock-file check_lock_file
    step clippy cargo clippy --locked -p nativane-web --target wasm32-unknown-unknown \
        --all-targets -- -D warnings
    step binding-clippy cargo clippy --locked -p nativane --features inspect \
        --target wasm32-unknown-unknown --lib --examples --test widget -- -D warnings
    step test cargo test --locked -p nativane-web
    step tests-built all_tests_built "$logs/web/test.log" crates/nativane-web
    step wasm-build build_wasm

    local version bindgen
    step wasm-bindgen-version wasm_bindgen_version
    version=$(< "$logs/web/wasm-bindgen-version")
    bindgen=$out/tools/wasm-bindgen-$version
    step wasm-bindgen-install install_wasm_bindgen "$version" "$bindgen"
    step wasm-bindings bind_wasm "$bindgen/bin/wasm-bindgen" "$out/pkg"
    step conformance-clippy cargo clippy --locked -p nativane-conformance \
        --target wasm32-unknown-unknown --lib --bins -- -D warnings
    step conformance-page conformance_page "$bindgen/bin/wasm-bindgen" "$out"
    step signup-page signup_page "$bindgen/bin/wasm-bindgen" "$out"
    step canvas-clippy cargo clippy --locked -p nativane-canvas \
        --target wasm32-unknown-unknown --lib --examples -- -D warnings
    step canvas-pages canvas_pages "$bindgen/bin/wasm-bindgen" "$out"
    step conformance-build cargo test --locked "${conformance_headless[@]}" --no-run
    step npm install_node_modules
    step browser install_browser
    step browser-tests browser_tests "$out"
    step conformance conformance_tests "$out"
    step conformance-ran some_tests_ran "$logs/web/conformance.log"
}

# The C ABI and the bindings on macOS, each in a function of its own, as they run at the
# same time.
# in_site <command...>
in_site() {
    (cd site && ASTRO_TELEMETRY_DISABLED=1 "$@")
}

site_data() {
    cargo --locked xtask site-data --revision "$(git rev-parse HEAD)"
}

# The website, docs/proposals/website.md, "The check".
steps_site() {
    step lock-file check_lock_file
    step npm install_node_modules site
    step browser install_browser site
    step data site_data
    step programs scripts/site-programs.sh
    step build in_site npm run build
    step whole in_site node checks/content.ts
    step whole-proof in_site node --test checks/content.test.ts
    step right in_site node checks/links.ts
    step small in_site node checks/size.ts
    step usable-and-alive in_site timeout --kill-after=10 600 node checks/browser.ts
}

macos_c() {
    step ffi-c-tests scripts/c-tests.sh appkit
    step ffi-c-tests-address scripts/c-tests.sh appkit address
    step ffi-c-tests-headless-address scripts/c-tests.sh headless address
}
macos_cpp() {
    step cpp-binding scripts/binding-tests.sh cpp appkit
    step cpp-binding-address scripts/binding-tests.sh cpp appkit address
    step cpp-binding-headless scripts/binding-tests.sh cpp headless
}
macos_python() {
    step python-binding scripts/binding-tests.sh python appkit
    step python-binding-headless scripts/binding-tests.sh python headless
}
macos_go() {
    step go-binding scripts/binding-tests.sh go appkit
    # With the race detector, which also checks the use of pointers.
    step go-binding-race scripts/binding-tests.sh go appkit race
    step go-binding-headless scripts/binding-tests.sh go headless
}
# The browser view, with pages of its own server, and its programs in the other languages.
macos_browser() {
    step browser-test "${browser_test[@]}"
    step browser-programs scripts/binding-tests.sh browser appkit
}
macos_typescript() {
    # On the Mac of somebody nothing is installed for it, and nothing fetched.
    if [[ -z ${CI:-} ]]; then
        local lacks='' headers='path.resolve(process.execPath, "../../include/node/uv.h")'
        [[ -f $(node -p "$headers" 2> /dev/null) ]] ||
            lacks="the headers of its Node, which would come from nodejs.org"
        [[ -d bindings/typescript/node_modules ]] ||
            lacks="its packages, which \`npm ci\` in bindings/typescript would fetch"
        command -v node > /dev/null || lacks=Node
        if [[ $lacks ]]; then
            echo "[$part] typescript-binding: skipped, as this Mac does not have $lacks"
            return
        fi
    fi
    step typescript-binding scripts/binding-tests.sh typescript appkit
    step typescript-binding-headless scripts/binding-tests.sh typescript headless
}

# run_lanes <function...>: one after the other.
run_lanes() {
    local lane
    for lane in "$@"; do "$lane"; done
}

# is_older <version> <other>: by the major and the minor number.
is_older() {
    local major minor other_major other_minor
    IFS=. read -r major minor _ <<< "$1"
    IFS=. read -r other_major other_minor _ <<< "$2"
    ((major < other_major || (major == other_major && minor < other_minor)))
}

# What core does with the crates that need no other backend, with the sockets and
# processes of macOS, and what gtk does, with the controls of macOS. The windows stay
# behind those of others.
steps_macos() {
    if [[ $(uname) != Darwin ]]; then
        echo "the part macos needs a Mac" >&2
        exit 2
    fi
    goes_on=1
    # Else what a test starts may come to the front, with an icon in the Dock.
    export NATIVANE_BACKGROUND=1
    step lock-file check_lock_file
    # An older Clippy finds other things than that of the workflow, which decides.
    local lint=step ours theirs
    ours=$(rustc --version | awk '{ print $2 }')
    theirs=$(sed -n 's/.*rustup default \([0-9.]*\).*/\1/p' .github/workflows/check.yml | head -n 1)
    if is_older "$ours" "$theirs"; then
        echo "[$part] clippy: skipped, as Rust $ours is older than the $theirs of the workflow"
        lint=:
    fi
    $lint clippy cargo clippy --locked "${others[@]}" --all-targets -- -D warnings
    # The command alone has only the client's side of the inspection.
    $lint cli-clippy cargo clippy --locked -p nativane-cli -- -D warnings
    $lint binding-clippy cargo clippy --locked "${binding[@]}" --all-targets -- -D warnings
    $lint conformance-clippy cargo clippy --locked "${conformance_headless[@]}" \
        --all-targets -- -D warnings
    $lint ffi-clippy cargo clippy --locked "${ffi[@]}" --all-targets -- -D warnings
    # With the backend of the target.
    $lint appkit-clippy cargo clippy --locked -p nativane-appkit --features host-input \
        --all-targets -- -D warnings
    $lint appkit-ffi-clippy cargo clippy --locked -p nativane-ffi --features test-support \
        --all-targets -- -D warnings
    $lint appkit-binding-clippy cargo clippy --locked -p nativane --features inspect \
        --all-targets -- -D warnings
    $lint appkit-conformance-clippy cargo clippy --locked -p nativane-conformance \
        --all-targets -- -D warnings

    # A window that never closes ends here, long before the part's limit.
    # On GitHub's Macs the tests alone take four minutes.
    local appkit=(timeout --kill-after=10 480
        cargo test --locked --no-fail-fast -p nativane-appkit --features host-input)
    # Whether Tab goes to all controls or only to those with a text is a setting of the
    # user, whose Mac keeps it. Only in CI the tests run with both.
    if [[ -n ${CI:-} ]]; then
        defaults write NSGlobalDomain AppleKeyboardUIMode -int 3
        step appkit-test-tab-to-all "${appkit[@]}"
        defaults write NSGlobalDomain AppleKeyboardUIMode -int 0
    fi
    step appkit-test "${appkit[@]}"
    step appkit-conformance timeout --kill-after=10 300 \
        cargo test --locked --no-fail-fast -p nativane-conformance --test conformance
    # The program in Rust, the reference for those of the bindings.
    step appkit-bindings timeout --kill-after=10 300 \
        cargo test --locked --no-fail-fast -p nativane-conformance --test bindings
    step appkit-binding-test timeout --kill-after=10 300 \
        cargo test --locked --no-fail-fast -p nativane --features inspect
    $lint browser-clippy "${browser_clippy[@]}"
    # What an application without a screen gets from the handles of the backend.
    step appkit-headless-test timeout --kill-after=10 300 \
        cargo test --locked --no-fail-fast -p nativane --features "headless inspect" \
        --test off_the_main_thread
    # The sample of an extension, and its program in Rust.
    $lint sample-clippy cargo clippy --locked -p nativane-sample --features c-abi \
        --all-targets -- -D warnings
    step sample-test timeout --kill-after=10 300 \
        cargo test --locked --no-fail-fast -p nativane-sample
    # The canvas, and its programs in Rust.
    $lint canvas-clippy cargo clippy --locked -p nativane-canvas --features c-abi \
        --all-targets -- -D warnings
    step canvas-test timeout --kill-after=10 300 \
        cargo test --locked --no-fail-fast -p nativane-canvas --features c-abi

    step test cargo test --locked --no-fail-fast "${others[@]}" --exclude nativane-appkit
    step binding-test cargo test --locked --no-fail-fast "${binding[@]}"
    step conformance cargo test --locked --no-fail-fast "${conformance_headless[@]}"
    step ffi-test cargo test --locked --no-fail-fast "${ffi[@]}"
    # Here, as what runs beside it would wait for this build within its time limits.
    step browser-build cargo test --locked -p nativane-browser --no-run

    # What these share is built by now, and they lock what they build themselves.
    local lane lanes=() groups
    groups=(macos_c macos_cpp macos_python macos_go macos_typescript macos_browser)
    # On few processors, such as the three of GitHub's Macs, all of them would only slow
    # each other down until they reach their time limits.
    # Both take about as long. The browser view waits for most of its time.
    (($(nproc) > 6)) ||
        groups=("macos_c macos_python macos_browser" "macos_cpp macos_go macos_typescript")
    for lane in "${groups[@]}"; do
        # shellcheck disable=SC2086 # Each word is a function.
        run_lanes $lane &
        lanes+=("$! $lane")
    done
    # A failed step is noted already, but not what ends a lane outside one.
    for lane in "${lanes[@]}"; do
        wait "${lane%% *}" && continue
        echo "[$part] ${lane#* }: FAILED outside its steps"
        echo "${lane#* }" >> "$logs/$part/failed"
    done
    # The skill says how to depend on Nativane from a checkout: follow it, one language
    # after the other, until the application is on the screen.
    step cli-build cargo build --locked -p nativane-cli
    local language languages=(rust cpp python go)
    local headers='path.resolve(process.execPath, "../../include/node/uv.h")'
    # As for the tests of the binding, nothing is fetched on the Mac of somebody.
    if [[ -n ${CI:-} || -f $(node -p "$headers" 2> /dev/null) ]]; then
        languages+=(typescript)
    else
        echo "[$part] reference-setup-typescript: skipped, as this Mac does not have the headers of Node"
    fi
    for language in "${languages[@]}"; do
        step "reference-setup-$language" timeout --kill-after=10 300 \
            scripts/reference-setup.sh "$language"
    done
    end_of_steps
}

# ---------------------------------------------------------------- parts -----

# What a log says of a failure, in up to 200 lines. A message stands where its
# test fails, or far above the names at the end, so the lines of what passed and
# of what was built are left out. If that is still too much, it starts a little
# before the first sign of a failure and ends with the last lines. Without
# colours, which cargo has in CI. For the Bash and the tools of macOS too.
failure_lines() {
    sed "s/$(printf '\033')\[[0-9;]*m//g" "$1" 2> /dev/null |
        grep -Ev -e '^test .* \.\.\. (ok|ignored.*)$' \
            -e '^ *(Compiling|Checking|Documenting|Downloading|Downloaded|Locking|Adding|Fresh) ' \
            -e '^\[[0-9]+/[0-9]+\] ' |
        awk '
            { line[NR] = $0 }
            !first && /panicked at|^---- |^error|FAILED|^ +[0-9]+\) / { first = NR }
            END {
                if (NR <= 200) { from = 1; to = NR }
                else {
                    from = first > 5 ? first - 5 : 1
                    if (!first || from > NR - 199) from = NR - 199
                    to = from + 199 < NR ? from + 178 : NR
                }
                for (i = from; i <= to; i++) print line[i]
                if (to < NR) {
                    print "[...]"
                    for (i = NR - 19; i <= NR; i++) print line[i]
                }
            }'
}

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
    echo "---- $part failed at step '$name' ($reason); up to 200 lines about it:"
    failure_lines "$log" || true
    echo "---- full log: $log"
}

# Runs one part under its hard time limit and records the outcome.
run_part() {
    local part=$1 start=$SECONDS status=0 container=nativane-gtk-check-$$
    rm -rf "${logs:?}/$part"
    mkdir -p "$logs/$part"

    # timeout puts the part in its own process group, so a signal to this
    # script has to be passed on. The container is removed by name because it
    # is not a child of this shell.
    NATIVANE_GTK_CONTAINER=$container \
        timeout --kill-after=15 "$limit" "$script" __steps "$part" \
        > >(tee "$logs/$part/output.log") 2>&1 &
    local child=$!
    trap 'kill -TERM "$child" 2> /dev/null; [[ $part != gtk && $part != browser ]] || podman rm --force --ignore "$container" > /dev/null 2>&1; exit 130' INT TERM
    wait "$child" || status=$?
    trap - INT TERM

    if ((status != 0)); then
        [[ $part != gtk && $part != browser ]] || podman rm --force --ignore "$container" > /dev/null 2>&1 || true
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

# scripts/run-example.sh takes the functions above with `source`.
[[ ${BASH_SOURCE[0]} == "$0" ]] || return 0

case ${1:-} in
    __steps)
        case ${2:-} in
            core) part=core; steps_core ;;
            gtk) part=gtk; steps_gtk ;;
            gtk-inside) part=gtk; steps_gtk_inside ;;
            browser) part=browser; steps_browser ;;
            browser-inside) part=browser; steps_browser_inside ;;
            gtk-lane) part=gtk; goes_on=1; "gtk_lane_${3:?}" ;;
            web) part=web; steps_web ;;
            site) part=site; steps_site ;;
            macos) part=macos; steps_macos ;;
            *) usage ;;
        esac
        ;;
    core | gtk | web | browser | site | macos)
        (($# == 1)) || usage
        status=0
        run_part "$1" || status=$?
        [[ ! -f $logs/$1/report ]] || cat "$logs/$1/report"
        exit "$status"
        ;;
    "") run_all ;;
    *) usage ;;
esac
