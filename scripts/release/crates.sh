#!/usr/bin/env bash
# The crates of Nativane on crates.io.
#
#   scripts/release/crates.sh check [crate...]   packs them, and builds each from what
#                                                is in its package and nothing else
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
        print(package["name"])' | sort)
    [[ $listed == "$marked" ]] && return
    echo "the crates without \`publish = false\` are not those of this script:" >&2
    diff <(echo "$listed") <(echo "$marked") >&2
}

check() {
    local crate packages=()
    for crate in "$@"; do packages+=(-p "$crate"); done
    # The state of Git does not matter here: the workflow has a fresh checkout.
    cargo package --locked --allow-dirty "${packages[@]}"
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
