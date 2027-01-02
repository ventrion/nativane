#!/usr/bin/env bash
# The crates of Nativane on crates.io.
#
#   scripts/release/crates.sh check [crate...]   packs them, and builds each from what
#                                                is in its package and nothing else; where
#                                                there is no GTK, an application with them
#                                                and the command
#   scripts/release/crates.sh msrv [target]      type-checks them, with all their features,
#                                                with the Rust that `rust-version` of the
#                                                workspace promises, for this system or for
#                                                the target, which installs that Rust
#   scripts/release/crates.sh publish            publishes those that are not there yet
#
# `publish` can be started again after a failure: it leaves out what is there. It is for
# .github/workflows/release.yml, after `check`, and needs two tokens: CARGO_REGISTRY_TOKEN,
# which crates.io gives that workflow for the crates that trust it, and for a crate that
# crates.io does not have yet, and which so can trust nobody, CARGO_NEW_CRATES_TOKEN.
#
# It has to work with the Bash of macOS, version 3.2.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

# Each after those that it needs, also for its tests.
crates=(nativane-core nativane-headless nativane-inspect nativane-gtk nativane-web
    nativane-win32 nativane-appkit nativane nativane-cli nativane-canvas nativane-browser)

usage() {
    echo "usage: scripts/release/crates.sh check [crate...] | msrv [target] | publish" >&2
    exit 2
}

# Every crate that says it may be published is in the list, and no other.
check_list() {
    local listed marked
    listed=$(printf '%s\n' "${crates[@]}" | sort)
    marked=$(cargo metadata --locked --no-deps --format-version 1 \
        | python3 -c 'import json, sys
for package in json.load(sys.stdin)["packages"]:
    if package["publish"] is None:
        print(package["name"])' | tr -d '\r' | sort)
    [[ $listed == "$marked" ]] && return
    echo "the crates without \`publish = false\` are not those of this script:" >&2
    diff <(echo "$listed") <(echo "$marked") >&2
}

check() {
    local crate packages=()
    for crate in "$@"; do packages+=(-p "$crate"); done
    # The state of Git does not matter here: the workflow has a fresh checkout.
    if [[ $(uname) == Linux ]]; then
        cargo package --locked --allow-dirty "${packages[@]}"
    else
        # Cargo would build nativane-gtk too, which needs GTK.
        cargo package --locked --allow-dirty --no-verify "${packages[@]}"
        use_packages "$@"
    fi
}

# msrv [target]: whether the crates build with the Rust that we promise. The GTK libraries
# are only there for the Linux that this runs on, so nativane-gtk is left out elsewhere.
msrv() {
    local version target=${1:-} crate arguments=()
    version=$(sed -n 's/^rust-version = "\(.*\)"\r*$/\1/p' Cargo.toml)
    [[ -n $version ]] || {
        echo "Cargo.toml has no rust-version" >&2
        return 1
    }
    rustup toolchain install "$version" --profile minimal
    if [[ -n $target ]]; then
        rustup target add --toolchain "$version" "$target"
        arguments=(--target "$target")
    fi
    for crate in "${crates[@]}"; do
        [[ $crate == nativane-gtk && ($(uname) != Linux || -n $target) ]] && continue
        # The command is no program for a browser.
        [[ $crate == nativane-cli && $target == wasm32-* ]] && continue
        arguments+=(-p "$crate")
    done
    cargo "+$version" check --locked --all-features "${arguments[@]}"
    # The backend for the browser is empty on the systems above.
    [[ $(uname) != Linux || -n $target ]] ||
        msrv wasm32-unknown-unknown
}

# Builds an application and the command with the packages, outside of the checkout. The
# packages stand in for those of crates.io.
use_packages() {
    local version place target=$PWD/target crate
    version=$(cargo --quiet --locked xtask version | tr -d '\r')
    place=$(mktemp -d)
    mkdir -p "$place/.cargo" "$place/application/src"
    echo '[patch.crates-io]' > "$place/.cargo/config.toml"
    for crate in "$@"; do
        tar -C "$place" -xzf "target/package/$crate-$version.crate"
        # Relative to the directory that has `.cargo`.
        echo "$crate = { path = \"$crate-$version\" }" >> "$place/.cargo/config.toml"
    done
    cp crates/nativane/examples/counter.rs "$place/application/src/main.rs"
    printf '%s\n' '[package]' 'name = "application"' 'edition = "2024"' '[dependencies]' \
        "nativane = { version = \"$version\", features = [\"inspect\"] }" \
        > "$place/application/Cargo.toml"
    [[ ! -d $place/nativane-canvas-$version ]] ||
        echo "nativane-canvas = \"$version\"" >> "$place/application/Cargo.toml"
    [[ ${OS:-} != Windows_NT ]] || target=$(cygpath -m "$target")
    for crate in application "nativane-cli-$version"; do
        # Only what was packed.
        [[ $crate != application || -d $place/nativane-$version ]] || continue
        [[ -d $place/$crate ]] || continue
        (cd "$place/$crate" && CARGO_TARGET_DIR=$target/release-work/packages cargo build)
    done
    rm -rf "$place"
}

# index_of <crate>: what the index of crates.io has of it, a line for each version, or
# nothing if it has no such crate. Another answer is a failure, not a no.
index_of() {
    local crate=$1 index status
    index=$(mktemp)
    status=$(curl --silent --show-error --retry 5 --retry-all-errors --max-time 60 \
        --user-agent nativane-release --header 'Cache-Control: no-cache' \
        --output "$index" --write-out '%{http_code}' \
        "https://index.crates.io/${crate:0:2}/${crate:2:2}/$crate") || status=none
    case $status in
        200) cat "$index" ;;
        404) ;;
        *)
            echo "the index of crates.io says $status for $crate" >&2
            return 1
            ;;
    esac
    rm -f "$index"
}

publish() {
    local version crate entry missing=() new=' '
    # Without the tokens, as this compiles and runs code of others.
    version=$(env -u CARGO_REGISTRY_TOKEN -u CARGO_NEW_CRATES_TOKEN \
        cargo --quiet --locked xtask version)
    for crate in "${crates[@]}"; do
        entry=$(index_of "$crate")
        if [[ $entry == *"\"vers\":\"$version\""* ]]; then
            echo "$crate $version is there already"
            continue
        fi
        missing+=("$crate")
        [[ -n $entry ]] || new+="$crate "
    done
    # Before anything is published, as a version cannot be taken back.
    if [[ $new != ' ' && -z ${CARGO_NEW_CRATES_TOKEN:-} ]]; then
        echo "crates.io does not have these yet, and CARGO_NEW_CRATES_TOKEN is not set:$new" >&2
        echo "docs/releasing.md says what the first version of a crate needs" >&2
        exit 1
    fi
    for crate in ${missing[@]+"${missing[@]}"}; do
        if [[ $new == *" $crate "* ]]; then
            publish_one "$crate" "${CARGO_NEW_CRATES_TOKEN:-}"
        else
            publish_one "$crate" "${CARGO_REGISTRY_TOKEN:-}"
        fi
    done
}

# publish_one <crate> <token>
publish_one() {
    local crate=$1 token=$2 log attempt
    log=$(mktemp)
    # crates.io takes five new crates at once, and then one in ten minutes:
    # https://crates.io/docs/rate-limits. Cargo itself does not wait for that.
    for attempt in 1 2 3 4; do
        # `check` has built it. Cargo waits until the index has the crate.
        if env -u CARGO_NEW_CRATES_TOKEN CARGO_REGISTRY_TOKEN="$token" \
            cargo publish --locked --no-verify -p "$crate" 2>&1 | tee "$log"; then
            break
        fi
        if ((attempt == 4)) || ! grep -q '429 Too Many Requests' "$log"; then
            echo "$crate was not published" >&2
            exit 1
        fi
        echo "crates.io takes no further new crate for ten minutes"
        sleep 620
    done
    rm -f "$log"
}

case ${1:-} in
    check)
        shift
        check_list
        if (($#)); then check "$@"; else check "${crates[@]}"; fi
        ;;
    msrv)
        (($# <= 2)) || usage
        check_list
        msrv "${2:-}"
        ;;
    publish)
        (($# == 1)) || usage
        check_list
        publish
        ;;
    *) usage ;;
esac
