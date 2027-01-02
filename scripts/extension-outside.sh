#!/usr/bin/env bash
# Begins the extension `acme-gauge` in an empty directory next to a checkout, as
# docs/extensions.md does, ready for scripts/release/extension.sh: the check of its packages
# and release.yml try with it what works only outside of this repository.
#
#   scripts/extension-outside.sh <directory>
#
# The directory has to have the checkout, or a link to it, as `nativane` next to it.
#
# It has to work with the Bash of macOS, version 3.2, and with Git Bash.
set -euo pipefail

[[ $# == 1 ]] || {
    echo "usage: scripts/extension-outside.sh <directory>" >&2
    exit 2
}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
target=${CARGO_TARGET_DIR:-$root/target}
mkdir "$1"
cd "$1"

../nativane/scripts/extension-new.sh acme-gauge Gauge github.com/acme/widgets/go
(cd "$root" && cargo build --locked --quiet -p nativane-bindgen --target-dir "$target")
"$target/debug/nativane-bindgen" extension.toml .
# The checkout above has a workspace.
printf '\n[workspace]\n' >> Cargo.toml
cp "$root/Cargo.lock" .
# With what this extension needs in it, as after its first build: the packages for C# are made
# where nothing of it was built.
cargo update --workspace --quiet
# Two licences and none that is called LICENSE, as many crates have it.
echo "The licence of Apache." > LICENSE-APACHE
echo "The licence of MIT." > LICENSE-MIT
