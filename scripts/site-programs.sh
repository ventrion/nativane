#!/usr/bin/env bash
# The programs that run in the pages of the site, and the list of the crates in
# them with their licences: into target/site-programs.
#
#   scripts/site-programs.sh
#
# The settings are those of the page that was there before the site: small
# before fast. No path of the machine gets into a module.

# shellcheck source=scripts/check.sh
source "$(dirname "${BASH_SOURCE[0]}")/check.sh"

programs=(contacts counter)
# The one that the inspection page asks.
out=$root/target/site-programs
build=$root/target/web
logs=$root/target/check/site-programs
part=web
mkdir -p "$logs/web" "$build"

export CARGO_TARGET_DIR=$build
export CARGO_PROFILE_RELEASE_OPT_LEVEL=z
export CARGO_PROFILE_RELEASE_LTO=true
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_STRIP=symbols
# Separated by the unit separator, so that a path may have spaces. The toolchain
# names the sources of the standard library where they are installed.
printf -v CARGO_ENCODED_RUSTFLAGS -- '--remap-path-prefix=%s\x1f--remap-path-prefix=%s\x1f--remap-path-prefix=%s' \
    "$root=/nativane" "${CARGO_HOME:-$HOME/.cargo}=/cargo" "$(rustc --print sysroot)=/rust"
export CARGO_ENCODED_RUSTFLAGS

arguments=()
for program in "${programs[@]}"; do
    arguments+=(--example "$program")
done
cargo build --locked --release -p nativane --features inspect \
    --target wasm32-unknown-unknown "${arguments[@]}"

wasm_bindgen_version
version=$(< "$logs/web/wasm-bindgen-version")
bindgen=$build/tools/wasm-bindgen-$version
install_wasm_bindgen "$version" "$bindgen"

rm -rf "$out"
mkdir -p "$out"
for program in "${programs[@]}"; do
    "$bindgen/bin/wasm-bindgen" --target web --no-typescript --out-dir "$out/$program" \
        "$build/wasm32-unknown-unknown/release/examples/$program.wasm"
done

node "$root/site/checks/crates.mjs" "$out/crates.json"

# What the programs give away of others, for /licences.txt: also the standard library of
# Rust, which `rust-src` has the licences of. `uv run` puts its Python in front of PATH.
NATIVANE_SYSROOT=$(rustc --print sysroot) uv run --no-project --python '>=3.11' python \
    "$root/scripts/release/licences.py" --package nativane --features "web inspect" \
    --intro "The programs that run in the pages of nativane.dev are built of Nativane, which has
the Apache License 2.0, and of these works of others, each under the licence that follows its
name." \
    "$out/licences.txt" wasm32-unknown-unknown
