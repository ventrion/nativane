#!/usr/bin/env bash
# Begins an extension: copies what is written by hand of extensions/sample into the directory
# that it is run in, under your names. docs/extensions.md goes on from there.
#
#   ../nativane/scripts/extension-new.sh <name> <Kind> <module of Go>
#   ../nativane/scripts/extension-new.sh acme-gauge Gauge github.com/acme/widgets/go
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
sample=$root/extensions/sample

fail() {
    echo "$1" >&2
    exit 2
}
[[ $# == 3 ]] || fail "usage: extension-new.sh <name> <Kind> <module of Go>"
export NAME=$1 KIND=$2 MODULE=$3
[[ $NAME =~ ^[a-z][a-z0-9]*(-[a-z][a-z0-9]*)*$ && $NAME != nativane* ]] ||
    fail "the name is in lower case, with a \`-\` between words, and does not begin with nativane"
[[ $KIND =~ ^[A-Z][A-Za-z0-9]*$ ]] || fail "the kind is written LikeThis"
[[ $MODULE =~ ^[A-Za-z0-9._~/-]+$ && $MODULE == */* ]] ||
    fail "the module of Go is a path, such as github.com/acme/widgets/go"

# That of this checkout, which the packages of the extension will want.
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml")
export VERSION
# The other spellings, as nativane-bindgen derives them.
export PREFIX=${NAME//-/_}
UPPER=$(printf %s "$PREFIX" | tr '[:lower:]' '[:upper:]')
FUNCTION=$(perl -e 'print lc($ARGV[0] =~ s/(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])/_/gr)' "$KIND")
# In Go the function is only `New` if the package is called like the kind.
package=${MODULE%/go}
NEW=New$KIND
[[ ${package##*/} != "$(printf %s "$KIND" | tr '[:upper:]' '[:lower:]')" ]] || NEW=New
# The namespace of C#: `acme-gauge` is `Acme.Gauge`. It has two words at least, and the first one is
# not the kind, as C# would find the namespace where a program names the kind.
NAMESPACE=$(perl -e 'print join ".", map { ucfirst } split /-/, $ARGV[0]' "$NAME")
[[ $NAMESPACE == *.* && ${NAMESPACE%%.*} != "$KIND" ]] || NAMESPACE=Widgets.$NAMESPACE
export UPPER FUNCTION NEW NAMESPACE

written=(extension.toml CMakeLists.txt src/{lib,platform,view,gtk,win32,appkit}.rs
    examples/number.{rs,cpp,py} python/src/nativane_sample/__init__.py
    go/go.mod go/examples/number/main.go
    csharp/Nativane.Sample.csproj csharp/examples/number/{Program.cs,number.csproj}
    python/pyproject.toml examples/operate.sh)
files=("${written[@]/nativane_sample/$PREFIX}" Cargo.toml)
files=("${files[@]/Nativane.Sample/$NAMESPACE}")
# All before the first is copied, so that nothing is half done.
for to in "${files[@]}"; do
    [[ ! -e $to && ! -L $to ]] || fail "$to is there already, and is not written over"
done
for i in "${!written[@]}"; do
    mkdir -p "$(dirname "${files[i]}")"
    cp "$sample/${written[i]}" "${files[i]}"
done
# Not that of the sample, which is a part of the workspace of Nativane.
cp "$root/docs/reference/apps/extension/Cargo.toml" .

perl -pi -e '
    s{\Qgithub.com/ventrion/nativane/extensions/sample/go\E}{$ENV{MODULE}}g;
    s/^# The sample of docs.*\n//;
    s/^# (snippet|end): description\n//;
    s/Nativane\.Sample/$ENV{NAMESPACE}/g;
    s/nativane-sample/$ENV{NAME}/g;
    s/nativane_sample/$ENV{PREFIX}/g;
    s/NATIVANE_SAMPLE/$ENV{UPPER}/g;
    s/NewStepper/$ENV{NEW}/g;
    s/Stepper/$ENV{KIND}/g;
    s/\bstepper\b/$ENV{FUNCTION}/g;
    s{\Q../../../bindings/go\E}{../../nativane/bindings/go};
    s{\Q../../../bindings/csharp\E}{../../nativane/bindings/csharp};
    s{(bindings/go v)[0-9.]+}{$1$ENV{VERSION}};
    s{(nativane~=|^version = ")[0-9.]+}{$1$ENV{VERSION}};
    s/^description = "A number with two buttons"$/description = "$ENV{KIND}, an extension of Nativane"/;
    s/^license = "Apache-2.0"\n//;
' "${files[@]}"
echo "$NAME with the kind $KIND is here: go on with step 2 of docs/extensions.md"
