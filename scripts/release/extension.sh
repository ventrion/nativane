#!/usr/bin/env bash
# The packages of an extension, for the platform on which this runs. Run it in the directory
# of the extension, or name that:
#
#   scripts/release/extension.sh build [directory]    into <target of Cargo>/packages/<name>
#   scripts/release/extension.sh nuget [directory]    makes the package for C# again, of the
#                                                     libraries in `runtimes` there
#   scripts/release/extension.sh test [directory]     uses those and those of Nativane, and
#                                                     nothing else of either but the programs
#   scripts/release/extension.sh test-nuget [directory]  of these the package for C# alone
#   scripts/release/extension.sh join <file>...       into .../packages/<name>/joined
#
# `build` makes the archive for C and C++ with a CMake package, which has the shared library
# that Go links too, the wheel, the module of Go as a proxy of Go serves it, the crate, the
# package for npm with the library for this platform, and the package for C#, which has that
# library alone too. Without an SDK of .NET 10 the last is left out (scripts/csharp.sh).
# It publishes nothing. It needs what scripts/release/library.sh needs, and packs Nativane's
# version of the checkout into what the packages want.
#
# On npm an extension is one package with the libraries of all platforms, which `join` makes of
# those that `build` has made on each. It is run in the directory of the extension. On NuGet it
# is one package too: put `runtimes` of all platforms together and run `nuget`.
#
# `test` needs `scripts/release/library.sh build` of the same checkout, a display, Go and Node.
# It builds in an empty directory the programs of the extension, `examples/*.{rs,cpp,py}`,
# `{go,csharp}/examples/*` and `typescript/examples/*`, starts each and operates it: with
# `examples/operate.sh`, a script of commands of `nativane`, and else by looking at it. The
# window is called `main`.
#
# NATIVANE_PACKAGES=quick is for the checks: a debug build without the controls, and no
# build of the crate from its package.
#
# It has to work with the Bash of macOS, version 3.2, and with Git Bash.
set -euo pipefail

usage() {
    echo "usage: scripts/release/extension.sh build|nuget|test|test-nuget [directory] | join <file>..." >&2
    exit 2
}
action=${1:-}
case $action-$# in
    build-[12] | nuget-[12] | test-[12] | test-nuget-[12]) directory=$(cd "${2:-.}" && pwd -P) ;;
    join-0 | join-1) usage ;;
    join-*) directory=$(pwd -P) ;;
    *) usage ;;
esac
shift

# shellcheck source=scripts/release/common.sh
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
# shellcheck source=scripts/release/nuget.sh
source "$(dirname "${BASH_SOURCE[0]}")/nuget.sh"
[[ ! $is_windows ]] || directory=$(cygpath -m "$directory")

python() {
    uv run --no-project --python '>=3.11' python "$@"
}

nativane_version=$(cd "$root" && cargo --quiet --locked xtask version | tr -d '\r')
described=$(python "$root/scripts/release/extension.py" describe "$directory" "$nativane_version" | tr -d '\r')
eval "$described"

# An extension that a system does not have yet has no packages there. That for C# can be made
# there all the same, of the libraries of other systems.
here=linux
[[ ! $is_macos ]] || here=macos
[[ ! $is_windows ]] || here=windows
if [[ $action != join && $action != nuget && " $platforms " != *" $here "* ]]; then
    echo "$name has no packages for $here: its Cargo.toml names $platforms"
    exit 0
fi

quick=''
[[ ${NATIVANE_PACKAGES:-} != quick ]] || quick=yes
library=$prefix$prefixed.$extension
# Those of Nativane are released with what its lock file says.
lock=''
[[ $directory != "$root"/extensions/* ]] || lock=--locked
packages=$cargo_target/packages/$name
work=$cargo_target/packages-work/$name
archive=$name-$version-$platform
crates=(nativane nativane-appkit nativane-core nativane-gtk nativane-headless nativane-inspect
    nativane-web nativane-win32)

build_library() {
    local one built=()
    if [[ $quick ]]; then
        cargo build --manifest-path "$directory/Cargo.toml" $lock --lib --no-default-features \
            --features c-abi
        built=("$cargo_target/debug/$library")
    else
        remap_paths "$directory=/$name" "$cargo_target=/target"
        for one in "${targets[@]}"; do
            cargo build --manifest-path "$directory/Cargo.toml" $lock --release --lib \
                --no-default-features --features "c-abi widget" --target "$one" \
                ${remap[@]+"${remap[@]}"}
            built+=("$cargo_target/$one/release/$library")
        done
    fi
    merge_library "$work/lib/$library" "${built[@]}"
    # Programs find it beside those that link it, wherever that is. Cargo has written the
    # place where it was built into it.
    if [[ $is_macos ]]; then
        install_name_tool -id "@rpath/$library" "$work/lib/$library"
        codesign --force --sign - "$work/lib/$library"
    fi
    # Last, as on macOS the lines above replace such a path.
    [[ $quick ]] || without_build_paths "$work/lib/$library" "$directory"
}

# licences <directory> <target>...: those that go with the library: that of the extension, and of
# what is in it.
licences() {
    local file into=$1
    shift
    mkdir -p "$into"
    for file in "$directory"/LICENSE*; do
        [[ ! -f $file ]] || cp "$file" "$into"
    done
    # An extension of Nativane has its licence.
    if [[ ! -f $into/LICENSE && $directory == "$root"/extensions/* ]]; then
        cp "$root/LICENSE" "$into"
    fi
    [[ -n $(ls "$into") ]] ||
        echo "warning: there is no file LICENSE in $directory, so the packages have none" >&2
    [[ $quick ]] || python "$root/scripts/release/licences.py" --of "$name" \
        --manifest-path "$directory/Cargo.toml" --package "$name" --features "c-abi widget" \
        "$into/THIRD-PARTY.txt" "$@"
}

build_crate() {
    local crate arguments=() workspace
    # The crates of Nativane from the checkout, as they may not be on crates.io yet.
    for crate in "${crates[@]}"; do
        arguments+=(--config "patch.crates-io.$crate.path='$root/crates/$crate'")
    done
    [[ ! $quick ]] || arguments+=(--no-verify)
    # Cargo would write into the lock file what of these it has not used.
    workspace=$(cargo locate-project --workspace --message-format plain \
        --manifest-path "$directory/Cargo.toml" | tr -d '\r')
    cp "${workspace%Cargo.toml}Cargo.lock" "$work/Cargo.lock"
    local status=0
    cargo package --manifest-path "$directory/Cargo.toml" --allow-dirty "${arguments[@]}" ||
        status=$?
    cp "$work/Cargo.lock" "${workspace%Cargo.toml}Cargo.lock"
    ((status == 0)) || exit "$status"
    cp "$cargo_target/package/$name-$version.crate" "$packages"
}

build_archive() {
    cmake_compiler
    cmake -S "$root/scripts/release/cmake" -B "$work/cmake" \
        "-DEXTENSION_NAME=$name" "-DEXTENSION_VERSION=$version" \
        "-DEXTENSION_DIR=$directory" "-DEXTENSION_LIBRARY=$work/lib/$library" \
        "-DEXTENSION_COMPONENT=$component" "-DNATIVANE_VERSION=$nativane_version"
    cmake --install "$work/cmake" --prefix "$work/$archive"
    cp "$work/licences"/* "$work/$archive" 2> /dev/null || true
    pack "$work" "$archive" "$packages"
}

build_python() {
    local project=$work/python
    cp -R "$directory/python" "$project"
    find "$project" \( -name __pycache__ -o -name '*.egg-info' \) -prune -exec rm -rf {} +
    # What puts the library into the wheel of Nativane.
    cp "$root/bindings/python/hatch_build.py" "$project"
    grep -q '^\[tool.hatch.build.targets.wheel.hooks.custom\]' "$project/pyproject.toml" ||
        printf '\n[tool.hatch.build.targets.wheel.hooks.custom]\n' >> "$project/pyproject.toml"
    (
        export NATIVANE_LIBRARY=$work/lib/$library NATIVANE_WHEEL_PACKAGE=$prefixed
        export NATIVANE_WHEEL_LICENSES=$work/licences
        if [[ -f $work/licences/THIRD-PARTY.txt ]]; then
            export NATIVANE_THIRD_PARTY=$work/licences/THIRD-PARTY.txt
        fi
        build_wheel "$project" "$packages"
    )
}

build_npm() {
    [[ $quick && -d $root/bindings/typescript/node_modules ]] || install_typescript
    node "$root/scripts/release/npm.mts" pack-extension "$directory" "$work" "$packages"
}

join_packages() {
    [[ $npm ]] || { echo "$name has no package for npm" >&2; exit 1; }
    # One of ours has to be whole.
    local systems=''
    [[ $directory != "$root"/extensions/* ]] || systems=$platforms
    node "$root/scripts/release/npm.mts" join "$packages/joined" "$systems" "$@"
}

# The package for C#, of the libraries in `runtimes` of the packages.
build_csharp() {
    local files=$work/nuget/files feed=$work/nuget/nativane nativane versions targets_there root_there=()
    rm -rf "${work:?}/nuget"
    targets_there=$(targets_in "$packages")
    # shellcheck disable=SC2086 # Each is a word.
    licences "$files" $targets_there
    cp -R "$packages/runtimes" "$files"
    # It is compiled with the package Nativane of the checkout, which needs no library for that,
    # and says which versions of it will do.
    fresh_nuget_cache
    dotnet pack "$root/bindings/csharp/src/Nativane/Nativane.csproj" -o "$feed" \
        --artifacts-path "$work/nuget/built-nativane"
    nativane=$(csharp_version)
    versions=$(nuget_py range "$nativane")
    # Where the sources are. Those of Nativane are found by Git.
    [[ $directory == "$root"/extensions/* ]] ||
        root_there=("-p:NativanePackageRoot=$directory/")
    # A package that needs one with a suffix has to have one itself. In an argument `,` begins
    # the next property.
    pack_nuget "$directory/$csharp" "$files" "$packages/nuget" "$work/nuget/built" \
        "-p:Version=$version${nativane#"$nativane_version"}" \
        "-p:NativaneVersions=${versions/,/%2C}" "-p:RestoreAdditionalProjectSources=$feed" \
        ${root_there[@]+"${root_there[@]}"}
}

build() {
    rm -rf "$packages" "$work"
    mkdir -p "$packages" "$work/lib"
    build_library
    licences "$work/licences" "${targets[@]}"
    build_crate
    build_archive
    [[ ! $python ]] || build_python
    [[ ! $module ]] ||
        python "$root/scripts/release/extension.py" module "$directory/go" "$version" \
            "$packages/go-proxy"
    [[ ! $npm ]] || build_npm
    if [[ $csharp ]]; then
        mkdir -p "$packages/runtimes/$runtime/native"
        cp "$work/lib/$library" "$packages/runtimes/$runtime/native"
        ! with_csharp "the package for C#" || build_csharp
    fi
    echo "the packages of $name $version are in $packages:"
    (cd "$packages" && find . -type f -exec ls -l {} + | awk '{ print $5, $NF }')
}

app=''
cli=${CARGO_TARGET_DIR:-$target}/debug
# In PATH, where the `:` of `D:` would divide it.
[[ ! $is_windows ]] || cli=$(cygpath -u "$cli")
test_directory=''

# operate <what> <program> [argument...]: starts the program, and does with it what an agent
# would.
operate() {
    local what=$1 sockets deadline log=$test_directory/$1.log
    shift
    sockets=$(mktemp -d)
    (
        export NATIVANE_INSPECT=1 XDG_RUNTIME_DIR=$sockets PATH=$cli:$PATH
        if [[ $is_windows ]]; then
            LOCALAPPDATA=$(cygpath -w "$sockets")
            export LOCALAPPDATA
        fi
        "$@" > "$log" 2>&1 &
        app=$!
        stop() {
            kill "$app" 2> /dev/null || true
            echo "$what: $1" >&2
            tail -n 30 "$log" >&2
            exit 1
        }
        deadline=$((SECONDS + 60))
        until nativane tree > /dev/null 2>&1; do
            kill -0 "$app" 2> /dev/null || stop "the program has ended"
            ((SECONDS < deadline)) || stop "the program cannot be reached"
            sleep 0.1
        done
        if [[ -f $directory/examples/operate.sh ]]; then
            bash -euo pipefail "$directory/examples/operate.sh" || stop "operating it has failed"
        else
            nativane tree || stop "it cannot be looked at"
            nativane issues || stop "it has issues"
        fi
        nativane close main > /dev/null || stop "its window cannot be closed"
        deadline=$((SECONDS + 20))
        while kill -0 "$app" 2> /dev/null; do
            ((SECONDS < deadline)) || stop "the program does not end"
            sleep 0.1
        done
        wait "$app" || stop "the program has failed"
        echo "$what: built from the packages, operated and closed"
    )
    rm -rf "$sockets"
}

test_rust() {
    local crate file examples=$cargo_target/packages-work/rust
    # Not tar, which takes the `D:` of Windows for another machine.
    (cd "$test_directory" && cmake -E tar xzf "$packages/$name-$version.crate")
    mkdir "$test_directory/.cargo"
    echo '[patch.crates-io]' > "$test_directory/.cargo/config.toml"
    for crate in "${crates[@]}"; do
        echo "$crate = { path = '$root/crates/$crate' }" >> "$test_directory/.cargo/config.toml"
    done
    (cd "$test_directory/$name-$version" &&
        CARGO_TARGET_DIR=$examples cargo build --examples --features nativane/inspect)
    for file in "$test_directory/$name-$version"/examples/*.rs; do
        file=${file##*/}
        operate "rust-${file%.rs}" "$examples/debug/examples/${file%.rs}$suffix"
    done
}

test_cpp() {
    local file one installed=$1 ours=$2 project=$test_directory/cpp
    mkdir "$project"
    cp "$directory"/examples/*.cpp "$project"
    printf '%s\n' 'cmake_minimum_required(VERSION 3.21)' 'project(application LANGUAGES CXX)' \
        '# As a config of somebody else'\''s that looks for the extension, which then goes on with' \
        '# its own prefix. CMake before 3.30 does not give it back by itself.' \
        'set(PACKAGE_PREFIX_DIR "that of the caller")' \
        "find_package($name REQUIRED)" \
        'if(NOT PACKAGE_PREFIX_DIR STREQUAL "that of the caller")' \
        "    message(FATAL_ERROR \"find_package($name) left PACKAGE_PREFIX_DIR as \${PACKAGE_PREFIX_DIR}\")" \
        'endif()' \
        "get_target_property(library $name::$name IMPORTED_LOCATION)" \
        'if(NOT EXISTS "${library}")' \
        '    message(FATAL_ERROR "the package names ${library}, which is not there")' \
        'endif()' > "$project/CMakeLists.txt"
    for file in "$project"/*.cpp; do
        one=${file##*/}
        one=${one%.cpp}
        cat >> "$project/CMakeLists.txt" <<END
add_executable($one $one.cpp)
target_link_libraries($one PRIVATE $name::$name)
if(WIN32)
    # Windows looks for the libraries next to the program.
    add_custom_command(TARGET $one POST_BUILD
        COMMAND \${CMAKE_COMMAND} -E copy_if_different \$<TARGET_RUNTIME_DLLS:$one>
            \$<TARGET_FILE_DIR:$one>
        COMMAND_EXPAND_LISTS)
endif()
END
    done
    cmake_compiler
    # Also with the oldest CMake that we promise, which treats packages differently: the two
    # archives are in directories of their own, and each is to name what is in its own.
    uvx --from cmake==3.21.4 cmake -S "$project" -B "$project/oldest" \
        "-DCMAKE_PREFIX_PATH=$installed;$ours"
    cmake -S "$project" -B "$project/build" -DCMAKE_BUILD_TYPE=Release \
        "-DCMAKE_PREFIX_PATH=$installed;$ours"
    cmake --build "$project/build"
    for file in "$project"/*.cpp; do
        one=${file##*/}
        operate "cpp-${one%.cpp}" "$project/build/${one%.cpp}$suffix"
    done
}

test_go() {
    local program one installed=$1 ours=$2 project=$test_directory/go lib=lib proxy
    [[ ! $is_windows ]] || lib=bin
    mkdir "$project"
    printf '%s\n' 'module application' '' 'go 1.24' > "$project/go.mod"
    python "$root/scripts/release/extension.py" module "$root/bindings/go" "$nativane_version" \
        "$test_directory/go-proxy"
    proxy=file://${is_windows:+/}
    (
        cd "$project"
        export GOWORK=off GOSUMDB=off GOMODCACHE=$test_directory/go-modules
        export GOFLAGS='-mod=mod -modcacherw'
        export GOPROXY="$proxy$test_directory/go-proxy,$proxy$packages/go-proxy"
        export CGO_LDFLAGS="'-L$installed/$lib' '-L$ours/$lib'"
        [[ $is_windows ]] ||
            CGO_LDFLAGS+=" '-Wl,-rpath,$installed/$lib' '-Wl,-rpath,$ours/$lib'"
        go mod edit "-require=$module@v$version" \
            "-require=github.com/ventrion/nativane/bindings/go@v$nativane_version"
        for program in "$directory"/go/examples/*/; do
            one=$(basename "$program")
            mkdir "$one"
            cp "$program"*.go "$one"
            go build -o "bin/$one$suffix" "./$one"
        done
    )
    [[ ! $is_windows ]] || cp "$installed/bin/"*.dll "$ours/bin/"*.dll "$project/bin"
    for program in "$directory"/go/examples/*/; do
        one=$(basename "$program")
        operate "go-$one" "$project/bin/$one$suffix"
    done
}

test_python() {
    local python_3 file installed=$test_directory/python
    uv python install 3.14
    python_3=$(uv python find --no-project 3.14)
    # The wheel names the one of Nativane that it needs, which is found beside it.
    uv pip install --no-index --find-links "$target/dist" --find-links "$packages" \
        --python "$python_3" --target "$installed" "$name==$version"
    cp "$directory"/examples/*.py "$test_directory"
    for file in "$test_directory"/*.py; do
        file=${file##*/}
        (
            export PYTHONPATH=$installed
            operate "python-${file%.py}" "$python_3" "$test_directory/$file"
        )
    done
}

test_typescript() {
    local file files=("$packages"/*.tgz) project=$test_directory/typescript
    install_typescript
    node "$root/scripts/release/npm.mts" try-extension "$nativane_version" "$target/dist" \
        "$directory" "${files[0]}" "$project"
    (
        unset NATIVANE_ADDON
        cd "$project"
        for file in "$directory"/typescript/examples/*.ts; do
            file=${file##*/}
            operate "typescript-${file%.ts}" node "$file"
        done
    )
}

test_csharp() {
    local program one way first='' id place=$test_directory/csharp nativane
    mkdir "$place"
    id=$(basename "$csharp" .csproj)
    nativane=$(csharp_version)
    nuget_place "$place" "$target/dist/nuget" "$packages/nuget"
    for program in "$directory"/csharp/examples/*/; do
        one=$(basename "$program")
        # It names the extension alone, which brings Nativane along.
        nuget_program "$place" "$one" "$program/Program.cs" "$id" \
            "$version${nativane#"$nativane_version"}"
        dotnet build "$place/$one" -o "$place/out/$one/build"
        operate "csharp-$one" "$place/out/$one/build/$one$suffix"
        [[ ! $first ]] || continue
        first=$one
        publish_ways "$place" "$one"
        for way in "${nuget_ways[@]}"; do
            operate "csharp-$one-$way" "$place/out/$one/$way/$one$suffix"
        done
        publish_elsewhere "$place" "$one" \
            "$packages/nuget/$id.$version${nativane#"$nativane_version"}.nupkg" "$prefixed"
    done
}

test_packages() {
    local ours=nativane-$nativane_version-$platform place
    [[ -d $packages ]] || {
        echo "there are no packages: run \`extension.sh build\` first" >&2
        exit 1
    }
    # The checks make the packages without the licences.
    if [[ ! $quick ]]; then
        shopt -s nullglob
        if [[ $action == test ]]; then
            check_licences "$packages"/*.{tar.gz,zip,whl,tgz} "$packages"/nuget/*.nupkg
        elif [[ $csharp ]]; then
            ! with_csharp "the test of the package for C#" || check_licences "$packages"/nuget/*.nupkg
        fi
        shopt -u nullglob
    fi
    cargo build --locked --manifest-path "$root/Cargo.toml" -p nativane-cli
    test_directory=$(mktemp -d)
    [[ ! $is_windows ]] || test_directory=$(cygpath -m "$test_directory")
    # With a space, as the name of a user can give a directory one.
    place="$test_directory/a place"
    mkdir "$place"
    if [[ $action == test ]]; then
        unpack "$target/dist" "$ours" "$place"
        unpack "$packages" "$archive" "$place"
    fi
    unset NATIVANE_LIBRARY LD_LIBRARY_PATH DYLD_LIBRARY_PATH
    # What the libraries are built for. A program says that for itself.
    unset MACOSX_DEPLOYMENT_TARGET
    unset "$(printf %s "$prefixed" | tr '[:lower:]' '[:upper:]')_LIBRARY"
    cd "$test_directory"
    if [[ $action == test ]]; then
        test_rust
        ! compgen -G "$directory/examples/*.cpp" > /dev/null ||
            test_cpp "$place/$archive" "$place/$ours"
        [[ ! $module ]] || test_go "$place/$archive" "$place/$ours"
        [[ ! $python ]] || test_python
        [[ ! $npm ]] || test_typescript
    fi
    if compgen -G "$directory/csharp/examples/*/Program.cs" > /dev/null; then
        ! with_csharp "the test of the package for C#" || test_csharp
    fi
    cd "$root"
    rm -rf "$test_directory"
}

case $action in
    build) build ;;
    nuget)
        [[ $csharp ]] || {
            echo "$name has no project for C#"
            exit 0
        }
        mkdir -p "$work"
        # One of Nativane is for all the systems that it names. That of others is made of what
        # they have put there.
        if [[ $directory == "$root"/extensions/* ]]; then
            # shellcheck disable=SC2046,SC2086 # Each is a word.
            need_runtimes "$packages" $(runtimes_of $platforms)
        fi
        ! with_csharp "the package for C#" || build_csharp
        ;;
    test | test-nuget) test_packages ;;
    join) join_packages "$@" ;;
esac
