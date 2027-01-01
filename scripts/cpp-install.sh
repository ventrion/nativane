#!/usr/bin/env bash
# The check of docs/install-cpp.md and of the recipes in packaging/: each way of installing
# Nativane for C++ puts it into an empty application, which is built, installed as one would ship
# it, moved, started and operated. The commands are those of the page.
#
#   scripts/cpp-install.sh [way...]    find-package pkg-config fetch vcpkg conan source
#
# Each way runs with the archive in target/dist, which `scripts/release/library.sh archive`
# makes of this checkout; all but `source` also run with the released one, as the page has it.
# It needs CMake, uv, vcpkg in VCPKG_ROOT or VCPKG_INSTALLATION_ROOT, on Linux the development
# files of GTK 4.14 and a display, and on Windows Visual Studio. The job `cpp-install` of
# check.yml runs it on the three systems.
#
# It has to work with the Bash of macOS, version 3.2, and with Git Bash.
set -euo pipefail

# shellcheck source=scripts/release/common.sh
source "$(dirname "${BASH_SOURCE[0]}")/release/common.sh"
cd "$root"

work=$target/cpp-install
checkout=$work/nativane
apps=$root/docs/reference/apps
version=$(cargo --quiet --locked xtask version)
released=$(sed -n 's/^ *"version": "\(.*\)",/\1/p' packaging/vcpkg/ports/nativane/vcpkg.json)
name=nativane-$version-$platform
archive=$target/dist/$name.tar.gz
[[ ! $is_windows ]] || archive=$target/dist/$name.zip
[[ -f $archive ]] || { echo "no $archive: run scripts/release/library.sh archive" >&2; exit 1; }

export VCPKG_ROOT=${VCPKG_ROOT:-${VCPKG_INSTALLATION_ROOT:-}}
[[ ! $is_windows || -z $VCPKG_ROOT ]] || VCPKG_ROOT=$(cygpath -m "$VCPKG_ROOT")
# Nothing that an earlier run has built.
export VCPKG_BINARY_SOURCES=clear NATIVANE_BACKGROUND=1

conan() { uvx conan "$@"; }
# shellcheck source=scripts/cpp-install-steps.sh
[[ $is_windows ]] || source "$root/scripts/cpp-install-steps.sh"

# steps <step>: a command of the page, in the directory of the application.
steps() {
    if [[ $is_windows ]]; then
        pwsh "$root/scripts/windows/cpp-install.ps1" "$1"
        return
    fi
    local system=linux
    [[ ! $is_macos ]] || system=macos
    case $1 in
        get) "get_$system" ;;
        archive) "build_archive_$system" ;;
        pkg-config) build_pkg_config ;;
        ship) ship ;;
        *) "build_$1" ;;
    esac
}

# A checkout for ../nativane, which has what this one has, and builds into the same target. It
# is never removed: on Windows it is a junction, through which that would remove this one.
link_checkout() {
    mkdir -p "$work"
    if [[ $is_windows ]]; then
        [[ -e $checkout ]] || MSYS2_ARG_CONV_EXCL='*' cmd /c mklink /J \
            "$(cygpath -w "$checkout")" "$(cygpath -w "$root")" > /dev/null
        return
    fi
    rm -rf "$checkout"
    mkdir -p "$checkout"
    local entry
    for entry in "$root"/*; do
        [[ ${entry##*/} == target ]] || ln -s "$entry" "$checkout/"
    done
    ln -s "$target" "$checkout/target"
}

# application <way> <fresh|released>: an empty application with the counter.
application() {
    local way=$1
    app=$work/$way-$2
    rm -rf "$app"
    mkdir -p "$app"
    cp bindings/cpp/examples/counter.cpp "$app/main.cpp"
    if [[ $way == fetch ]]; then
        cp "$apps/cpp-install/CMakeLists.txt" "$app"
    else
        cp "$apps/CMakeLists.txt" "$app"
    fi
    cat "$apps/cpp-install/ship.cmake" >> "$app/CMakeLists.txt"
    [[ $way != vcpkg ]] || cp "$apps/cpp-install/vcpkg.json" "$app"
    [[ $way != conan ]] || cp "$apps/cpp-install/conanfile.txt" "$app"
}

# try <way> <fresh|released>
try() {
    local way=$1 which=$2 app
    echo "== $way, with the $which archive =="
    application "$way" "$which"
    (
        cd "$app"
        export CONAN_HOME=$app/conan-home
        if [[ $which == fresh ]]; then
            export NATIVANE_ARCHIVE=$archive VCPKG_KEEP_ENV_VARS=NATIVANE_ARCHIVE
        fi
        case $way in
            find-package | pkg-config)
                if [[ $which == released ]]; then
                    steps get
                else
                    unpack "$target/dist" "$name" "$app"
                    # Under the name that the commands of the page have.
                    [[ $version == "$released" ]] || mv "$name" "nativane-$released-$platform"
                fi
                ;;
            fetch)
                if [[ $which == fresh ]]; then
                    mkdir unpacked
                    unpack "$target/dist" "$name" "$app/unpacked"
                    sed "s|^project(notes LANGUAGES CXX)|&\\
set(FETCHCONTENT_SOURCE_DIR_NATIVANE \"$app/unpacked/$name\")|" CMakeLists.txt > with-archive
                    mv with-archive CMakeLists.txt
                fi
                ;;
            conan)
                if [[ $which == fresh ]]; then
                    sed "s|nativane/$released|nativane/$version|" conanfile.txt > fresh
                    mv fresh conanfile.txt
                    # The command of the page names the released version.
                    uvx conan export "$checkout/packaging/conan" --version="$version"
                fi
                ;;
        esac
        case $way in
            find-package) steps archive ;;
            *) steps "$way" ;;
        esac
        # As one would ship it: installed, moved away, and what it was built from gone.
        if [[ $way == pkg-config ]]; then
            mkdir -p shipped/bin
            cp notes shipped/bin
        else
            steps ship
            mv dist shipped
            rm -rf build nativane-installed unpacked "nativane-$released-$platform" conan-home
            ls shipped/bin shipped/lib 2> /dev/null || true
        fi
        cp "shipped/bin/notes$suffix" "shipped/bin/counter$suffix"
    )
    operate "$app/shipped/bin"
}

ways=("$@")
if ((${#ways[@]} == 0)); then
    ways=(find-package fetch vcpkg conan source)
    [[ $is_windows || $is_macos ]] || ways+=(pkg-config)
fi

# Before the first `operate`, whose limit is for the program alone.
cargo test --locked -p nativane --features inspect --test examples --no-run
link_checkout
for way in "${ways[@]}"; do
    try "$way" fresh
    [[ $way == source ]] || try "$way" released
done
echo "each way has built an application that counts: ${ways[*]}"
