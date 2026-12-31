#!/usr/bin/env bash
# Has scripts/release/extension.sh make the packages of an extension that extension-new.sh has
# begun next to a checkout, as docs/extensions.md says it, and looks at what is in them. The
# build is the quick one of the checks: debug, without the controls, and the crate is not
# built from its package. `extension.sh test` tries real packages, in release.yml.
#
#   scripts/extension-packages.sh
#
# It needs uv and CMake.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
target=${CARGO_TARGET_DIR:-$root/target}
# With a space, as the name of a user can give a directory one.
work="$target/extension packages"

rm -rf "$work"
mkdir -p "$work/acme-gauge"
ln -s "$root" "$work/nativane"
# A link from the checkout into itself is not to stay.
trap 'rm -f "$work/nativane"' EXIT
unset CARGO_TARGET_DIR
cd "$work/acme-gauge"

fail() {
    echo "$1" >&2
    exit 1
}
../nativane/scripts/extension-new.sh acme-gauge Gauge github.com/acme/widgets/go
cargo run --locked --quiet --manifest-path "$root/Cargo.toml" --target-dir "$target" \
    -p nativane-bindgen -- extension.toml .
# The checkout above has a workspace.
printf '\n[workspace]\n' >> Cargo.toml
cp "$root/Cargo.lock" .

export NATIVANE_PACKAGES=quick
# snippet: packages
../nativane/scripts/release/extension.sh build
# end: packages

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml")
uv run --no-project --python '>=3.11' python - target/packages/acme-gauge "$version" <<'PYTHON'
import pathlib, sys, tarfile, zipfile

packages, version = pathlib.Path(sys.argv[1]), sys.argv[2]


def one(pattern: str) -> pathlib.Path:
    (found,) = packages.glob(pattern)
    return found


def has(names: list[str], *wanted: str) -> None:
    for name in wanted:
        assert any(found.endswith(name) for found in names), f"{name} is not in {names}"


with tarfile.open(one("*.tar.gz")) as archive:
    (config,) = [name for name in archive.getnames() if name.endswith("/acme-gauge-config.cmake")]
    text = archive.extractfile(config).read().decode()
    assert 'IMPORTED_SONAME "@rpath/libacme_gauge.' in text, text
    has(archive.getnames(), "/include/acme_gauge.h", "/include/acme_gauge.hpp",
        "/lib/cmake/acme-gauge/acme-gauge-config.cmake", "/lib/libacme_gauge" +
        (".dylib" if sys.platform == "darwin" else ".so"))  # fmt: skip
with zipfile.ZipFile(one("*.whl")) as wheel:
    names = wheel.namelist()
    has(names, "acme_gauge/__init__.py", "acme_gauge/_generated.py")
    assert [name for name in names if name.startswith("acme_gauge/libacme_gauge.")], names
    (metadata,) = [name for name in names if name.endswith("/METADATA")]
    assert f"Requires-Dist: nativane~={version}\n" in wheel.read(metadata).decode()
with tarfile.open(one("*.crate")) as crate:
    has(crate.getnames(), "/src/generated.rs", "/extension.toml", "/examples/number.rs")
    assert not [name for name in crate.getnames() if "/python/" in name], crate.getnames()
with zipfile.ZipFile(one(f"go-proxy/github.com/acme/widgets/go/@v/v{version}.zip")) as module:
    has(module.namelist(), f"@v{version}/generated.go", f"@v{version}/acme_gauge.h")
PYTHON

# What does not fit the version of Nativane is refused before anything is built.
sed -i.old 's|bindings/go v.*|bindings/go v0.0.0|' go/go.mod
if ../nativane/scripts/release/extension.sh build > refused 2>&1 ||
    ! grep -q 'go/go.mod has to require' refused; then
    fail "a module of Go that requires no release is not refused"
fi
echo "the packages of an extension were made and looked at"
