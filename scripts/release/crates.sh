#!/usr/bin/env bash
# The crates of Nativane on crates.io.
#
#   scripts/release/crates.sh check [crate...]   packs them, and builds each from what
#                                                is in its package and nothing else; where
#                                                there is no GTK, an application with them
#                                                and the command
#   scripts/release/crates.sh publish            publishes those that are not there yet
#
# `publish` can be started again after a failure: it leaves out what is there. It needs
# CARGO_REGISTRY_TOKEN and is for .github/workflows/release.yml, after `check`.
#
# It has to work with the Bash of macOS, version 3.2.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

# Each after those that it needs, also for its tests.
crates=(nativane-core nativane-headless nativane-inspect nativane-gtk nativane-web
    nativane-win32 nativane-appkit nativane nativane-cli)

usage() {
    echo "usage: scripts/release/crates.sh check [crate...] | publish" >&2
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
    [[ ${OS:-} != Windows_NT ]] || target=$(cygpath -m "$target")
    for crate in application "nativane-cli-$version"; do
        # Only what was packed.
        [[ $crate != application || -d $place/nativane-$version ]] || continue
        [[ -d $place/$crate ]] || continue
        (cd "$place/$crate" && CARGO_TARGET_DIR=$target/release-work/packages cargo build)
    done
    rm -rf "$place"
}

# is_published <crate> <version>: whether the index has it. An answer other than yes or no
# is a failure, not a no.
is_published() {
    local crate=$1 version=$2 index status
    index=$(mktemp)
    status=$(curl --silent --show-error --retry 5 --retry-all-errors --max-time 60 \
        --user-agent nativane-release --header 'Cache-Control: no-cache' \
        --output "$index" --write-out '%{http_code}' \
        "https://index.crates.io/${crate:0:2}/${crate:2:2}/$crate") || status=none
    case $status in
        200) if grep -qF "\"vers\":\"$version\"" "$index"; then status=yes; else status=no; fi ;;
        404) status=no ;;
        *)
            echo "the index of crates.io says $status for $crate" >&2
            exit 1
            ;;
    esac
    rm -f "$index"
    [[ $status == yes ]]
}

publish() {
    local version crate log attempt
    # Without the token, as this compiles and runs code of others.
    version=$(env -u CARGO_REGISTRY_TOKEN cargo --quiet --locked xtask version)
    log=$(mktemp)
    for crate in "${crates[@]}"; do
        if is_published "$crate" "$version"; then
            echo "$crate $version is there already"
            continue
        fi
        # crates.io takes five new crates at once, and then one in ten minutes:
        # https://crates.io/docs/rate-limits. Cargo itself does not wait for that.
        for attempt in 1 2 3 4; do
            # `check` has built it. Cargo waits until the index has the crate.
            if cargo publish --locked --no-verify -p "$crate" 2>&1 | tee "$log"; then
                break
            fi
            if ((attempt == 4)) || ! grep -q '429 Too Many Requests' "$log"; then
                echo "$crate $version was not published" >&2
                exit 1
            fi
            echo "crates.io takes no further new crate for ten minutes"
            sleep 620
        done
    done
    rm -f "$log"
}

case ${1:-} in
    check)
        shift
        check_list
        if (($#)); then check "$@"; else check "${crates[@]}"; fi
        ;;
    publish)
        (($# == 1)) || usage
        check_list
        publish
        ;;
    *) usage ;;
esac
