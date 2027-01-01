#!/usr/bin/env bash
# The trial of a binding for C#, on Windows and macOS. Not the binding: see docs/proposals/csharp-binding.md.
set -uo pipefail
cd "$(dirname "$0")"
dotnet --version; root=$PWD/../..
# The runners for macOS have it in a home directory, where a program does not look.
DOTNET_ROOT=$(dotnet --list-sdks | tail -1 | sed 's/.*\[\(.*\)[/\\]sdk\]/\1/'); export DOTNET_ROOT DOTNET_ROLL_FORWARD=Major
echo "$DOTNET_ROOT"; dotnet --list-runtimes; failed=()
case $(uname) in
    Darwin) lib=libnativane_ffi.dylib static=libnativane_ffi.a rid=osx-arm64 exe= ;;
    *) lib=nativane_ffi.dll static=nativane_ffi.lib rid=win-x64 exe=.exe ;;
esac
(cd "$root" && cargo build --locked -p nativane-ffi --features test-support) || exit 1
(python3 gen.py || python gen.py) || exit 1
out=$root/target/debug
try() { echo; echo "### $*"; "$@" 2>&1 | tail -25 || failed+=("$*"); }
(cd Trials && dotnet build -v q -c Release | grep -E "error|warn" | sort -u)
cp "$out/$lib" Trials/bin/Release/net10.0/
for one in counter form errors async end garbage kept stress deadlock threads asyncmain; do
    try "Trials/bin/Release/net10.0/Trials$exe" $one
done
(cd Small && dotnet publish -v q -r $rid -p:PublishAot=true -o ../out-aot | grep -E "error|warn" | sort -u)
cp "$out/$lib" out-aot/; ls -l out-aot; try "out-aot/Small$exe" try
library=$out/$static; [[ $rid != win-x64 ]] || library=$(cygpath -m "$library")
(cd Static && dotnet publish -v q -r $rid "-p:StaticLibrary=$library" -o ../out-static | grep -E "error|warn" | sort -u | cut -c1-400 | head -20)
ls -l out-static; try "out-static/Static$exe" try
if [[ $rid == win-x64 ]]; then
    (cd WindowsTry && dotnet build -v q | grep -E "error|warn" | sort -u)
    cp "$out/$lib" WindowsTry/bin/Debug/net10.0-windows/
    for one in sta mta forms forms2 wpf; do try WindowsTry/bin/Debug/net10.0-windows/WindowsTry.exe $one; done
    (cd FormsTry && dotnet build -v q | grep -E "error|warn" | sort -u)
    cp "$out/$lib" FormsTry/bin/Debug/net10.0-windows/
    for one in forms forms2; do try FormsTry/bin/Debug/net10.0-windows/FormsTry.exe $one; done
fi
# On macOS `threads` has to fail: the interface belongs to the first thread there.
echo "failed: ${failed[*]-nothing}"
for one in ${failed[@]+"${failed[@]}"}; do [[ $(uname) == Darwin && $one == *" threads" ]] || exit 1; done
