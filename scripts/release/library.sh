#!/usr/bin/env bash
# The shared library of Nativane for those who do not build it: an archive for C, C++
# and Go, a wheel for Python and two packages of npm for TypeScript, for the platform on
# which this runs, and a package for C#.
#
#   scripts/release/library.sh build           into target/dist
#   scripts/release/library.sh archive         the archive alone
#   scripts/release/library.sh nuget           makes the package for C# again, of the libraries
#                                              of all platforms, which are in
#                                              target/dist/runtimes
#   scripts/release/library.sh test [node...]  uses these files, and nothing else of the
#                                              checkout but the examples and what operates
#                                              them. With each of these programs `node`, or
#                                              with the one of the PATH
#   scripts/release/library.sh test-nuget      of these the package for C# alone
#
# On Linux it needs GTK 4.14 or later, and `test` a display. The files work on every
# system that has the C library and the GTK of this one or newer. On macOS they are for
# both processors, on Windows for x86_64. It needs CMake, uv, Node, and for `test` Go.
# For C#, which scripts/csharp.sh leaves out without it, it needs the SDK of .NET 10, and to try
# that compiled ahead of time Clang, or on Windows the compiler of Visual Studio.
#
# The package for C# that `build` makes has the library of this platform alone. To look how one
# for all is laid out without the other computers, put any file in the place of their libraries,
# such as target/dist/runtimes/win-x64/native/nativane_ffi.dll, and run `nuget` and `test`.
#
# It has to work with the Bash of macOS, version 3.2, and with Git Bash.
set -euo pipefail

# shellcheck source=scripts/release/common.sh
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
# shellcheck source=scripts/release/nuget.sh
source "$(dirname "${BASH_SOURCE[0]}")/nuget.sh"
cd "$root"

dist=$target/dist
work=$target/release-work
version=$(cargo --quiet --locked xtask version)
library=${prefix}nativane_ffi.$extension
name=nativane-$version-$platform

# The library, with what the archive and the wheel take with them.
compile() {
    local one built=()
    rm -rf "$dist" "$work"
    mkdir -p "$dist" "$work/lib"
    remap_paths
    for one in "${targets[@]}"; do
        cargo build --locked --release -p nativane-ffi --target "$one" \
            ${remap[@]+"${remap[@]}"}
        built+=("$target/$one/release/$library")
    done
    merge_library "$work/lib/$library" "${built[@]}"
    without_build_paths "$work/lib/$library"
    uv run --no-project --python '>=3.11' python scripts/release/licences.py "$work/THIRD-PARTY.txt" "${targets[@]}"
}

archive() {
    cmake_compiler
    cmake -S bindings/cpp -B "$work/cmake" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_LIBDIR=lib \
        "-DNATIVANE_LIBRARY=$work/lib/$library"
    cmake --install "$work/cmake" --prefix "$work/$name"
    cp LICENSE "$work/THIRD-PARTY.txt" "$work/$name"
    pack "$work" "$name" "$dist"
}

wheel() {
    export NATIVANE_LIBRARY=$work/lib/$library NATIVANE_THIRD_PARTY=$work/THIRD-PARTY.txt
    build_wheel bindings/python "$dist"
}

npm_packages() {
    local flags=() library_and_addon=$work/npm
    [[ ! $is_macos ]] || flags=(-arch arm64 -arch x86_64)
    rm -rf "$library_and_addon"
    mkdir "$library_and_addon"
    cp "$work/lib/$library"* "$work/THIRD-PARTY.txt" "$library_and_addon"
    scripts/typescript-addon.sh "$library_and_addon" ${flags[@]+"${flags[@]}"}
    without_build_paths "$library_and_addon/nativane.node"
    install_typescript
    node scripts/release/npm.mts pack "$version" "$library_and_addon" "$dist"
}

# The package for C#, of the libraries in target/dist/runtimes.
nuget() {
    local files=$work/nuget targets_there
    rm -rf "${files:?}"
    mkdir -p "$files"
    cp -R "$dist/runtimes" LICENSE "$files"
    # Those of every platform that is in it.
    targets_there=$(targets_in "$dist")
    # shellcheck disable=SC2086 # Each is a word.
    uv run --no-project --python '>=3.11' python scripts/release/licences.py "$files/THIRD-PARTY.txt" $targets_there
    pack_nuget "$root/bindings/csharp/src/Nativane/Nativane.csproj" "$files" "$dist/nuget" \
        "$work/dotnet"
}

test_archive() {
    # With a space, as the name of a user can give a directory one.
    local place="$work/test/a place" installed
    rm -rf "$work/test"
    mkdir -p "$place" "$work/test/go"
    unpack "$dist" "$name" "$place"
    cmake_compiler
    installed=$place/$name
    ls "$installed/LICENSE" "$installed/THIRD-PARTY.txt"
    local lib=$installed/lib
    [[ ! $is_windows ]] || lib=$installed/bin
    without_build_paths "$lib/$library"
    cmake -S bindings/cpp/tests/package -B "$work/test/cpp" -DCMAKE_BUILD_TYPE=Release \
        "-DCMAKE_PREFIX_PATH=$installed" "-DCOMPONENTS=$component"
    # Also with the oldest CMake that we promise, which treats packages differently.
    uvx --from cmake==3.21.4 cmake -S bindings/cpp/tests/package -B "$work/test/cpp-oldest" \
        "-DCMAKE_PREFIX_PATH=$installed" "-DCOMPONENTS=$component"
    cmake --build "$work/test/cpp"
    operate "$work/test/cpp"

    # Go, whose linker on Windows takes the DLL itself.
    export GOFLAGS=-mod=readonly GOPROXY=off CGO_LDFLAGS="'-L$lib'"
    [[ $is_windows ]] || CGO_LDFLAGS+=" '-Wl,-rpath,$lib'"
    go -C bindings/go build -o "$work/test/go/counter$suffix" ./examples/counter
    [[ ! $is_windows ]] || cp "$lib/$library" "$work/test/go"
    operate "$work/test/go"
}

test_wheel() {
    local python installed=$work/test/python wheels=("$dist"/*.whl)
    uv python install 3.14
    python=$(uv python find --no-project 3.14)
    uv pip install --no-deps --python "$python" --target "$installed" "${wheels[0]}"
    # As the wheel has it, which on Linux is a copy that auditwheel has written.
    local shipped
    shipped=$(find "$installed" -type f -name "*nativane_ffi*.$extension" | head -n 1)
    [[ -n $shipped ]] || { echo "the wheel has no library" >&2; exit 1; }
    without_build_paths "$shipped"
    (
        # The interpreter itself and not that of a virtual environment, which on Windows
        # starts another process than the one that the test then looks for.
        unset NATIVANE_LIBRARY
        export PYTHONPATH=$installed
        NATIVANE_PYTHON=$python operate "$root/bindings/python/examples"
        cd "$work/test"
        "$python" -c 'import nativane, os, sys
assert os.path.samefile(os.path.dirname(os.path.dirname(nativane.__file__)), sys.argv[1])' \
            "$installed"
    )
}

# test_npm <node>: an empty project into which npm installs the packages.
test_npm() {
    local node=$1 project
    project="$work/test/npm with $("$node" -p process.version)"
    "$node" scripts/release/npm.mts try "$version" "$dist" "$project"
    (
        unset NATIVANE_ADDON
        NATIVANE_NODE=$node operate "$project"
    )
}

test_nuget() {
    local place version examples=bindings/csharp/examples way triple status
    # Outside of the checkout, whose Directory.Build.props would count.
    place=$(mktemp -d)
    [[ ! $is_windows ]] || place=$(cygpath -m "$place")
    nuget_place "$place" "$dist/nuget"
    version=$(csharp_version)
    # Cargo lets its tests look for libraries in its own directory. A program that lacks the one of
    # the package would find that.
    triple=$(rustc -vV | sed -n 's/^host: //p' | tr 'a-z-' 'A-Z_' | tr -d '\r')
    [[ $is_windows || $is_macos ]] ||
        export "CARGO_TARGET_${triple}_RUNNER=env -u LD_LIBRARY_PATH"

    cat > "$work/Hello.cs" <<'END'
using Nativane;

new App("dev.nativane.Hello").Run(ui =>
{
    ui.Window().Title("Hello");
    ui.Post(ui.Quit);
});
System.Console.WriteLine("it has run");
END
    nuget_program "$place" hello "$work/Hello.cs" Nativane "$version"
    (cd "$place/hello" && dotnet run) | tee "$work/hello.log"
    grep -q '^it has run' "$work/hello.log"

    # The text that everyone reads first is the example that is tried.
    diff <(sed -n '/^```csharp$/,/^```$/p' bindings/csharp/README.md | sed '1d;$d') \
        <(sed 1d "$examples/counter/Program.cs")
    nuget_program "$place" counter "$examples/counter/Program.cs" Nativane "$version"
    dotnet build "$place/counter" -o "$place/out/counter/build"
    operate "$place/out/counter/build"
    publish_ways "$place" counter
    for way in "${nuget_ways[@]}"; do
        operate "$place/out/counter/$way"
    done
    publish_elsewhere "$place" counter "$dist/nuget/Nativane.$version.nupkg" nativane_ffi

    # Without the library it says so.
    rm "$place/out/counter/framework/$library"
    status=0
    "$place/out/counter/framework/counter$suffix" > "$work/missing.log" 2>&1 || status=$?
    grep 'the library of Nativane cannot be loaded: there is none' "$work/missing.log"
    ((status != 0))

    nuget_program "$place" fsharp bindings/csharp/tests/FSharp/Program.fs Nativane "$version"
    dotnet build "$place/fsharp"
    rm -rf "${place:?}"
}

case ${1:-} in
    build)
        compile
        archive
        wheel
        npm_packages
        mkdir -p "$dist/runtimes/$runtime/native"
        cp "$work/lib/$library" "$dist/runtimes/$runtime/native"
        ! with_csharp "the package for C#" || nuget
        ls -l "$dist"
        ;;
    nuget)
        need_runtimes "$dist" "${runtimes[@]}"
        ! with_csharp "the package for C#" || nuget
        ;;
    archive)
        compile
        archive
        ls -l "$dist"
        ;;
    test)
        # Before the first `operate`, whose limit is for the program alone.
        cargo test --locked -p nativane --features inspect --test examples --no-run
        shopt -s nullglob
        check_licences "$dist"/*.{tar.gz,zip,whl,tgz} "$dist"/nuget/*.nupkg
        shopt -u nullglob
        test_archive
        test_wheel
        install_typescript
        shift
        (($#)) || set -- "$(command -v node)"
        for node in "$@"; do test_npm "$node"; done
        ! with_csharp "the test of the package for C#" || test_nuget
        ;;
    test-nuget)
        cargo test --locked -p nativane --features inspect --test examples --no-run
        mkdir -p "$work"
        ! with_csharp "the test of the package for C#" || check_licences "$dist"/nuget/*.nupkg
        ! with_csharp "the test of the package for C#" || test_nuget
        ;;
    *)
        echo "usage: scripts/release/library.sh build|archive|nuget|test [node...]|test-nuget" >&2
        exit 2
        ;;
esac
