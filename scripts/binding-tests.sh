#!/usr/bin/env bash
# Runs everything that a binding has: its own tests, its examples, and the suite
# for bindings of nativane-conformance with its program.
#
#   scripts/binding-tests.sh cpp headless|gtk|win32|appkit [address]
#   scripts/binding-tests.sh python headless|gtk|win32|appkit
#   scripts/binding-tests.sh go headless|gtk|win32|appkit [race]
#   scripts/binding-tests.sh typescript headless|gtk|win32|appkit [address]
#   scripts/binding-tests.sh blood headless|gtk|appkit [address]
#   scripts/binding-tests.sh csharp headless|gtk|win32|appkit
#   scripts/binding-tests.sh browser gtk|appkit
#
# With `address` everything runs with AddressSanitizer, which on Linux also finds
# what is not released, and with `race` with the race detector of Go.
# `gtk` needs GTK4 and a display, so it runs in the container of scripts/check.sh.
# On Windows this runs in Git Bash: C++ with the compiler of Visual Studio, and Go
# with a GCC for Windows, such as MinGW-w64. On macOS all are built with the command
# line tools of Xcode.
#
# `browser` is no language: it is the program of extensions/browser in C++, Python, Go and
# TypeScript, with the engine, which the part `browser` of scripts/check.sh runs.
#
# The binding for Blood is experimental, so no part of scripts/check.sh and no job runs it.
# It needs `blood` in the version of bindings/blood/workspace.blood, and Clang.
# So is the one for C#, which has a part of its own in .github/workflows/check.yml. It needs the
# SDK of .NET 10.
#
# Every language has its files in bindings/<language>, and here a function
# test_<language>. That builds what there is to build, runs the tests that only
# this language has, and then calls `examples` and `suite`, which are the same for
# all.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
is_windows='' is_macos=''
if [[ $(uname) == Darwin ]]; then
    is_macos=yes
    # shellcheck source=scripts/macos/commands.sh
    source "$root/scripts/macos/commands.sh"
    # The windows stay behind those of others, and the clipboard is one of the program.
    export NATIVANE_BACKGROUND=1
elif [[ ${OS:-} == Windows_NT ]]; then
    is_windows=yes
    # As all programs understand it, such as D:/nativane.
    root=$(cygpath -m "$root")
fi
cd "$root"
# shellcheck source=scripts/build-lock.sh
source scripts/build-lock.sh
language=${1:-} backend=${2:-} sanitizer=${3:-}
target=${CARGO_TARGET_DIR:-$root/target}

usage() {
    echo "usage: scripts/binding-tests.sh cpp headless|gtk|win32|appkit [address]" >&2
    echo "       scripts/binding-tests.sh python headless|gtk|win32|appkit" >&2
    echo "       scripts/binding-tests.sh go headless|gtk|win32|appkit [race]" >&2
    echo "       scripts/binding-tests.sh typescript headless|gtk|win32|appkit [address]" >&2
    echo "       scripts/binding-tests.sh blood headless|gtk|appkit [address]" >&2
    echo "       scripts/binding-tests.sh csharp headless|gtk|win32|appkit" >&2
    echo "       scripts/binding-tests.sh browser gtk|appkit" >&2
    exit 2
}
[[ $language-$backend != blood-win32 ]] || usage
# The browser view has an engine only for these, and its stand-in has no programs.
[[ $language != browser || $backend == gtk || $backend == appkit ]] || usage
case $language-$sanitizer in
    *- | cpp-address | go-race | typescript-address | blood-address) ;;
    *) usage ;;
esac

case $backend in
    headless) features=(--no-default-features --features headless) ;;
    gtk | win32 | appkit) features=() ;;
    *) usage ;;
esac

# Cargo lets the tests that it runs search its own build directory for libraries before
# where a program says its library is. There, one with other features can be at this
# moment, from what runs beside. So the programs that a test starts take the one that was
# built for them here.
if [[ ! $is_windows && ! $is_macos ]]; then
    triple=$(rustc -vV | sed -n 's/^host: //p' | tr 'a-z-' 'A-Z_')
    export "CARGO_TARGET_${triple}_RUNNER=env -u LD_LIBRARY_PATH"
fi

# What the name of a program ends with.
suffix=''
[[ ! $is_windows ]] || suffix=.exe

# Where everything goes that is made here.
out=$target/bindings/$language/$backend${sanitizer:+-$sanitizer}
# The library, with the functions by which a test acts as the user.
library=$out/libnativane_ffi.so
[[ ! $is_windows ]] || library=$out/nativane_ffi.dll
[[ ! $is_macos ]] || library=$out/libnativane_ffi.dylib

build_library() {
    build_shared "$library" -p nativane-ffi --features "$backend inspect test-support"
}

# build_shared <library> <argument of cargo...>: builds a shared library, and puts it there.
build_shared() {
    local library=$1
    shift
    [[ $is_windows ]] || lock_builds "$target"
    cargo build --locked --no-default-features "$@"
    mkdir -p "$out"
    local file files=("${library##*/}")
    # The import library, which the linker of MSVC takes.
    [[ ! $is_windows ]] || files+=("${library##*/}.lib")
    for file in "${files[@]}"; do
        # Away from where the next build puts one without these functions. Only if it
        # is another one, so that nothing is linked again for it.
        cmp -s "$target/debug/$file" "$out/$file" && continue
        # macOS ends a program whose library was written over.
        rm -f "$out/$file"
        cp "$target/debug/$file" "$out/$file"
    done
    [[ $is_windows ]] || unlock_builds
}

# The library of the extension that the tests of the bindings have a handle of: with
# `gtk` it shows a widget, and else it is a stand-in without one.
extension_test=$out/libnativane_extension_test.so
[[ ! $is_windows ]] || extension_test=$out/nativane_extension_test.dll
[[ ! $is_macos ]] || extension_test=$out/libnativane_extension_test.dylib
build_extension_test() {
    local source=$root/bindings/extension-test/nativane_extension_test.c flags=()
    if [[ $is_windows ]]; then
        (
            # shellcheck source=scripts/windows/msvc.sh
            source scripts/windows/msvc.sh
            use_msvc
            cd "$out"
            cl -nologo -LD -O2 "$source" -Fe:nativane_extension_test.dll
        )
    elif [[ $is_macos ]]; then
        clang -dynamiclib -O2 -install_name @rpath/libnativane_extension_test.dylib "$source" -o "$extension_test"
    else
        if [[ $backend == gtk ]]; then
            local of_gtk
            of_gtk=$(pkg-config --cflags --libs gtk4)
            # They are many words.
            read -ra flags <<< "-DEXTENSION_TEST_GTK $of_gtk"
        fi
        [[ $sanitizer != address ]] || flags+=(-fsanitize=address -fno-omit-frame-pointer)
        "${CC:-cc}" -shared -fPIC -O2 -pthread "$source" -o "$extension_test" ${flags[@]+"${flags[@]}"}
    fi
}

# The library of the extension in extensions/sample, with controls of the platform or, with
# `headless`, a stand-in.
sample=${library/nativane_ffi/nativane_sample}
build_sample() {
    local features=c-abi
    [[ $backend == headless ]] || features+=" widget"
    build_shared "$sample" -p nativane-sample --lib --features "$features"
}

# sample_program <word...>: operates the program of the sample with this command line, as an
# agent does it.
sample_program() {
    local program features=(--features c-abi)
    program=$(IFS='|' && echo "$*")
    [[ $backend != headless ]] || features=(--no-default-features --features "nativane c-abi")
    # Cargo puts another library of the sample where `build_shared` takes one from.
    [[ $is_windows ]] || lock_builds "$target"
    NATIVANE_SAMPLE_PROGRAM=$program timeout --kill-after=10 120 \
        cargo test --locked -p nativane-sample "${features[@]}" --test programs \
        | tee "$out/sample.log"
    [[ $is_windows ]] || unlock_builds
    grep -q "^test result: ok. 1 passed" "$out/sample.log"
}

# The library of the canvas, in the same way.
canvas=${library/nativane_ffi/nativane_canvas}
build_canvas() {
    local features=c-abi
    [[ $backend == headless ]] || features+=" widget"
    build_shared "$canvas" -p nativane-canvas --lib --features "$features"
}

# canvas_programs <chart> <stars>: operates the two programs of the canvas, whose command lines
# have a `|` between their words, as an agent and with GTK4 or Win32 as a user does.
canvas_programs() {
    local features=(--features c-abi) expected=2
    local names=(an_agent_operates_the_chart an_agent_operates_the_stars)
    if [[ $backend != headless ]]; then
        names+=(an_agent_has_the_pointer_and_the_keys_for_the_chart
            an_agent_has_the_pointer_and_the_keys_for_the_stars)
        expected=4
    fi
    if [[ $backend == headless ]]; then
        features=(--no-default-features --features "nativane c-abi")
    elif [[ $backend != appkit ]]; then
        names+=(a_user_operates_both_with_the_mouse_and_the_keys
            a_screen_reader_gets_the_parts_and_chooses_one)
        expected=6
    fi
    # Cargo puts another library of the canvas where `build_shared` takes one from.
    [[ $is_windows ]] || lock_builds "$target"
    NATIVANE_CANVAS_CHART=$1 NATIVANE_CANVAS_STARS=$2 timeout --kill-after=10 180 \
        cargo test --locked -p nativane-canvas "${features[@]}" --test programs \
        -- --exact "${names[@]}" | tee "$out/canvas.log"
    [[ $is_windows ]] || unlock_builds
    grep -q "^test result: ok. $expected passed" "$out/canvas.log"
}

# The library of the browser view, with its engine.
browser=${library/nativane_ffi/nativane_browser}
build_browser() {
    build_shared "$browser" -p nativane-browser --lib --features "c-abi widget"
}

# browser_program <word...>: operates the program of the browser view with this command line,
# as an agent does it.
browser_program() {
    local program
    program=$(IFS='|' && echo "$*")
    # Cargo puts another library of the browser view where `build_shared` takes one from. On
    # macOS a program that was linked with that one loads it from there, so it has the
    # functions for C too.
    lock_builds "$target"
    NATIVANE_BROWSER_PROGRAM=$program timeout --kill-after=10 300 \
        cargo test --locked -p nativane-browser --features c-abi --test program \
        | tee "$out/browser.log"
    unlock_builds
    grep -q "^test result: ok. [1-9][0-9]* passed" "$out/browser.log"
}

# The library in whose hand a test has the clock of the canvas, for the tests of the pens.
canvas_stand_in=$out/libnativane_canvas_stand_in.so
[[ ! $is_windows ]] || canvas_stand_in=$out/nativane_canvas_stand_in.dll
[[ ! $is_macos ]] || canvas_stand_in=$out/libnativane_canvas_stand_in.dylib
build_canvas_stand_in() {
    local source=$root/extensions/canvas/tests/stand_in.c
    if [[ $is_windows ]]; then
        (
            # shellcheck source=scripts/windows/msvc.sh
            source scripts/windows/msvc.sh
            use_msvc
            cd "$out"
            cl -nologo -LD -O2 "$source" -Fe:nativane_canvas_stand_in.dll
        )
    elif [[ $is_macos ]]; then
        clang -dynamiclib -O2 -install_name @rpath/libnativane_canvas_stand_in.dylib "$source" \
            -o "$canvas_stand_in"
    else
        "${CC:-cc}" -shared -fPIC -O2 "$source" -o "$canvas_stand_in"
    fi
}

# Windows has nothing like -rpath: it looks next to the program, and then in PATH.
find_library_in_path() {
    [[ ! $is_windows ]] || PATH=$(cygpath "$out"):$PATH
}

# run <seconds> <command...>: a test program. A window that never closes ends here.
run() {
    local limit=$1 status=0
    shift
    echo "running $*"
    timeout --kill-after=5 "$limit" "$@" || status=$?
    ((status != 124)) || echo "ended after $limit s, the limit" >&2
    return "$status"
}

# part <command...>: a part of the tests of a language, which goes on after a failure and names
# all in the end, as a run on Windows or macOS is expensive. In a process of its own, as Bash
# does not end a function at its first failure where somebody asks whether it has failed.
failed_parts=()
part() {
    local status=0
    set +e
    (set -e; "$@")
    status=$?
    set -e
    ((status == 0)) || { echo "FAILED: $*" >&2; failed_parts+=("$*"); }
}

end_of_parts() {
    ((${#failed_parts[@]} == 0)) || { printf 'failed: %s\n' "${failed_parts[@]}" >&2; exit 1; }
}

# The programs of the guides in docs/guides, and the test of each.
guides=(form records document list thread check)
guide_tests=(the_guide_form_refuses_what_is_missing_and_says_where
    the_guide_records_are_sorted_selected_and_read
    the_guide_document_is_saved_opened_and_not_lost
    the_guide_list_adds_removes_and_focuses_the_new_row
    the_guide_work_is_cancelled_fails_ends_and_stops_with_the_window
    the_guide_check_has_two_faults_and_then_none)

# Those that draw by themselves, for which there has to be a screen: a directory with files in
# C, the program and the test of each.
drawn=(own-control 3d)
drawn_programs=(guide_own_control guide_3d)
drawn_tests=(the_guide_own_control_is_rated_by_an_agent_the_mouse_and_the_keys
    the_guide_3d_is_turned_by_nodes_by_the_user_and_by_itself)
[[ $backend == headless ]] || guide_tests+=("${drawn_tests[@]}")

# examples <directory> [test...]: operates the programs `counter`, `form` and `tasks` in a
# directory, and those of the guides, as their user would. The test is that of the examples in Rust, which
# have the same ids and texts. With NATIVANE_PYTHON it runs `counter.py` and so on.
examples() {
    local directory=$1
    shift
    local names=("$@")
    ((${#names[@]})) || names=(the_counter_counts the_form_greets_whoever_accepts_the_terms
        the_tasks_are_added_ticked_off_and_removed "${guide_tests[@]}")
    NATIVANE_EXAMPLES=$directory timeout --kill-after=10 120 \
        cargo test --locked -p nativane ${features[@]+"${features[@]}"} --features inspect \
        --test examples -- --exact "${names[@]}" | tee "$out/examples.log"
    grep -q "^test result: ok. ${#names[@]} passed" "$out/examples.log"
}

# suite <command line of the program>. Leaves out what is in $left_out, the arguments for that.
left_out=()
suite() {
    NATIVANE_BINDING=$* timeout --kill-after=10 120 \
        cargo test --locked -p nativane-conformance ${features[@]+"${features[@]}"} \
        --test bindings ${left_out[@]+-- "${left_out[@]}"}
}

test_csharp() {
    local build=$out/dotnet tests=$out/tests examples=$out/examples refused=bindings/csharp/tests/Refused
    local example program scale built=(counter form tasks) fsharp=$out/fsharp conformance=$out/conformance
    local extensions=$out/extensions
    export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
    part csharp_beside_tests
    part csharp_tests
    part csharp_tests_aot
    part csharp_refusals
    part csharp_fsharp
    if [[ $backend == win32 ]]; then
        for program in Forms Wpf; do
            for scale in System PerMonitor; do
                part csharp_within "$program" "$scale"
            done
        done
    elif [[ ! $is_windows && ! $is_macos && $backend == headless ]]; then
        # They run on Windows alone, but compile everywhere.
        part csharp_for_windows
    fi
    part csharp_example_programs
    [[ $backend == headless ]] ||
        part examples "$examples" the_embedded_page_works_in_the_window_of_another_application
    part examples "$examples"
    part csharp_suite
    part csharp_shapes
    part csharp_sample
    if [[ $backend != headless ]]; then
        part csharp_canvas
    fi
    if [[ $backend == appkit ]] || { [[ $backend == gtk ]] && pkg-config --exists webkitgtk-6.0; }; then
        part csharp_browser
    fi
    end_of_parts
}

csharp_build() {
    dotnet build --artifacts-path "$build" "$@"
}

# csharp_library <directory> [library...]: a program takes the library that is beside it, and that
# of each extension. A new file each time, as macOS ends a program whose library was written over.
csharp_library() {
    local one into=$1
    shift
    for one in "$library" "$@"; do
        rm -f "$into/${one##*/}"
        cp "$one" "$into"
    done
}

# What the tests have beside them, in both forms.
csharp_beside_tests() {
    build_extension_test
    build_canvas_stand_in
    # A package that was compiled with a Nativane before this one.
    csharp_build -o "$out/older" bindings/csharp/tests/Older/OlderPackage.csproj
}

# csharp_test_libraries <directory>: the canvas has the clock in the hand of the tests.
csharp_test_libraries() {
    csharp_library "$1" "$extension_test"
    rm -f "$1/${canvas##*/}"
    cp "$canvas_stand_in" "$1/${canvas##*/}"
}

csharp_tests() {
    csharp_build -o "$tests" bindings/csharp/tests/Nativane.Tests
    csharp_test_libraries "$tests"
    mkdir -p "$tests/older"
    cp "$out/older/OlderPackage.dll" "$tests/older"
    run 120 dotnet "$tests/Nativane.Tests.dll"
}

# The same again, compiled ahead of time, which has to do without a warning. It needs Clang, and
# on Windows Visual Studio.
csharp_tests_aot() {
    dotnet publish --artifacts-path "$build" -p:PublishAot=true -o "$tests-aot" \
        bindings/csharp/tests/Nativane.Tests
    csharp_test_libraries "$tests-aot"
    run 120 "$tests-aot/Nativane.Tests$suffix"
}

# What must not compile has the errors that its lines say, and no others.
csharp_refusals() {
    if csharp_build "$refused" >"$out/refused.log"; then
        echo "error: $refused compiles" >&2
        return 1
    fi
    diff <(sed -n 's/^.*Program\.cs(\([0-9]*\),[0-9]*): error \(CS[0-9]*\): .*$/\1 \2/p' \
        "$out/refused.log" | sort -u) \
        <(awk 'sub(/^.* \/\/ wrong: /, "") { for (i = 1; i <= NF; i++) print NR, $i }' \
            "$refused/Program.cs" | sort -u)
}

# A program in F#, and the counter. Their library comes with the SDK.
csharp_fsharp() {
    csharp_build -o "$fsharp" bindings/csharp/tests/FSharp
    csharp_library "$fsharp"
    run 60 "$fsharp/fsharp$suffix"
    csharp_build -o "$fsharp/examples" bindings/csharp/examples/fsharp
    csharp_library "$fsharp/examples"
    examples "$fsharp/examples" the_counter_counts
}

# csharp_within Forms|Wpf System|PerMonitor: a page in a program of Windows Forms or WPF, with one
# scale for all monitors or one for each, which a process says before its first window.
csharp_within() {
    local place=$out/$1-$2
    csharp_build -o "$place" "-p:Scale=$2" "bindings/csharp/tests/$1"
    csharp_library "$place"
    run 120 "$place/$1.exe"
}

csharp_for_windows() {
    local project
    for project in tests/Forms tests/Wpf examples/embedded; do
        csharp_build -p:EnableWindowsTargeting=true -p:ForWindows=true "bindings/csharp/$project"
    done
}

csharp_example_programs() {
    [[ $backend == headless ]] || built+=(embedded)
    for example in "${built[@]}"; do
        csharp_build -o "$examples" "bindings/csharp/examples/$example"
    done
    # All programs of the guides, also those that draw.
    csharp_build "-p:OutDir=$examples/" bindings/csharp/tests/Guides/Guides.proj
    csharp_library "$examples"
    [[ $backend == headless ]] || csharp_libraries "$examples"
}

csharp_suite() {
    csharp_build -o "$conformance" bindings/csharp/conformance
    csharp_library "$conformance"
    suite "$conformance/conformance"
}

# The descriptions that are only compiled, and the browser view, whose engine is not everywhere.
csharp_shapes() {
    local project
    for project in bindings/extension-shapes/*/csharp extensions/browser/csharp/examples/browser; do
        csharp_build "$project"
    done
}

# The programs of the extensions, as in the other languages.
csharp_sample() {
    csharp_build -o "$extensions/sample" extensions/sample/csharp/examples/number
    build_sample
    csharp_library "$extensions/sample" "$sample"
    sample_program "$extensions/sample/number$suffix"
}

csharp_canvas() {
    local program place=$extensions/canvas
    for program in chart stars; do
        csharp_build -o "$place" "extensions/canvas/csharp/examples/$program"
    done
    build_canvas
    csharp_library "$place" "$canvas"
    canvas_programs "$place/chart$suffix" "$place/stars$suffix"
}

csharp_browser() {
    csharp_build -o "$extensions/browser" extensions/browser/csharp/examples/browser
    build_browser
    csharp_library "$extensions/browser" "$browser"
    browser_program "$extensions/browser/browser"
}

# The files in C of the guides that draw, as libraries beside the programs.
csharp_libraries() {
    local flags guides=$root/docs/guides
    if [[ $is_macos ]]; then
        clang -dynamiclib -fobjc-arc -O2 "$guides/own-control/stars_appkit.m" -o "$1/libstars.dylib" \
            -framework AppKit
        clang -dynamiclib -fobjc-arc -O2 "$guides/3d/solid_appkit.m" -o "$1/libsolid.dylib" \
            -framework AppKit -framework Metal -framework MetalKit
        return
    elif [[ $is_windows ]]; then
        (
            # shellcheck source=scripts/windows/msvc.sh
            source scripts/windows/msvc.sh
            use_msvc
            cd "$1"
            cl -nologo -LD -O2 "$guides/own-control/stars_win32.c" -link -EXPORT:stars_new \
                -EXPORT:stars_show -EXPORT:stars_enable -OUT:stars.dll comctl32.lib gdi32.lib \
                gdiplus.lib ole32.lib oleacc.lib user32.lib uuid.lib uxtheme.lib
            cl -nologo -LD -O2 "$guides/3d/solid_win32.c" -link -EXPORT:solid_new \
                -EXPORT:solid_show -EXPORT:solid_paint -EXPORT:solid_turn -OUT:solid.dll \
                d3d11.lib d3dcompiler.lib dxgi.lib dxguid.lib gdi32.lib user32.lib
        )
        return
    fi
    flags=$(pkg-config --cflags --libs gtk4 epoxy)
    # They are many words.
    read -ra flags <<< "$flags"
    "${CC:-cc}" -shared -fPIC -O2 "$guides/own-control/stars_gtk.c" -o "$1/libstars.so" \
        "${flags[@]}" -lm
    "${CC:-cc}" -shared -fPIC -O2 "$guides/3d/solid_gtk.c" -o "$1/libsolid.so" "${flags[@]}" -lm
}

test_cpp() {
    # With a space, as a home directory may have one.
    local build=$out/build prefix="$out/a prefix" gtk=OFF win32=OFF appkit=OFF components="" program
    case $backend in
        gtk) gtk=ON components=gtk ;;
        win32) win32=ON components=win32 ;;
        appkit) appkit=ON components=appkit ;;
    esac
    if [[ $is_windows ]]; then
        # shellcheck source=scripts/windows/msvc.sh
        source scripts/windows/msvc.sh
        use_msvc
        export CMAKE_GENERATOR=Ninja CXX=cl
    fi
    # The text that everyone reads first is the example that is tested.
    diff <(sed -n '/^```cpp$/,/^```$/p' bindings/cpp/README.md | sed '1d;$d') \
        <(sed 1,2d bindings/cpp/examples/counter.cpp)
    local flags=(-DCMAKE_BUILD_TYPE=Debug)
    if [[ $sanitizer && $is_windows ]]; then
        # Without the checks at run time that are on by default, which it excludes.
        flags+=("-DCMAKE_CXX_FLAGS=-DWIN32 -EHsc -fsanitize=$sanitizer"
            "-DCMAKE_CXX_FLAGS_DEBUG=-MDd -Zi -Od" -DCMAKE_EXE_LINKER_FLAGS=-INCREMENTAL:NO)
    elif [[ $sanitizer ]]; then
        flags+=("-DCMAKE_CXX_FLAGS=-fsanitize=$sanitizer -fno-omit-frame-pointer"
            "-DCMAKE_OBJCXX_FLAGS=-fsanitize=$sanitizer -fno-omit-frame-pointer")
    fi
    cmake -S bindings/cpp -B "$build" "${flags[@]}" "-DNATIVANE_LIBRARY=$library" \
        "-DNATIVANE_GTK=$gtk" "-DNATIVANE_WIN32=$win32" "-DNATIVANE_APPKIT=$appkit" \
        -DNATIVANE_TESTS=ON
    cmake --build "$build" --parallel "${CARGO_BUILD_JOBS:-$(nproc)}"
    if [[ -z $sanitizer ]]; then
        cpp_package "$build" "$prefix" "$components"
        # Without a screen its program would need the headers of one.
        [[ $backend == headless ]] || cpp_sample "$prefix"
        [[ $backend == headless ]] || cpp_canvas "$prefix"
    fi
    cpp_refuses "$build" wrong_key "the key of a record is a text"
    find_library_in_path
    for program in "$build"/tests/*; do
        # The compiler of Visual Studio leaves more there than the programs.
        [[ $is_windows && $program != *.exe ]] || run 60 "$program"
    done
    # A page in a program of the platform.
    [[ $backend == headless ]] ||
        examples "$build/examples" the_embedded_page_works_in_the_window_of_another_application
    if [[ -z $sanitizer ]]; then
        examples "$build/examples"
    else
        examples "$build/examples" the_counter_counts \
            the_form_greets_whoever_accepts_the_terms \
            the_tasks_are_added_ticked_off_and_removed "${guide_tests[@]:0:2}" "${guide_tests[@]:3:4}"
        # GTK's dialog for files may still be reading its folder when the program
        # ends, and what it holds then counts as a leak. So does what the driver of OpenGL
        # keeps. Other errors are still found.
        ASAN_OPTIONS=detect_leaks=0 examples "$build/examples" "${guide_tests[2]}" "${guide_tests[@]:7}"
    fi
    suite "$build/conformance/conformance"
}

# cpp_refuses <build> <target> <sentence>: what must not compile, and says why in
# one error. The compiler of Visual Studio names it twice.
cpp_refuses() {
    local build=$1 target=$2 sentence=$3 log=$out/$2.log errors
    if cmake --build "$build" --target "$target" > "$log" 2>&1; then
        echo "$target compiles, but must not" >&2
        return 1
    fi
    errors=$(grep -oE "(error:|error C[0-9]+:).*" "$log" | sort -u)
    if [[ $errors != *"$sentence"* || $errors == *$'\n'* ]]; then
        echo "$target does not say in one error: $sentence" >&2
        cat "$log" >&2
        return 1
    fi
}

# The installed binding is found with CMake and with pkg-config, as the README
# says it: the prefix is given only when it is installed.
cpp_package() {
    local build=$1 prefix=$2 components=$3 moved=$out/moved
    rm -rf "$prefix" "$out/package" "$out/plain" "$moved"
    cmake --install "$build" --prefix "$prefix"
    cmake -S bindings/cpp/tests/package -B "$out/package" "-DCMAKE_PREFIX_PATH=$prefix" \
        "-DCOMPONENTS=$components"
    cmake --build "$out/package" --parallel
    examples "$out/package" the_counter_counts
    # The file for pkg-config is for Linux.
    [[ ! $is_windows && ! $is_macos ]] || return 0
    cpp_pkg_config "$prefix" "$components"
    # Without a space in the prefix, the installed files can also be moved.
    cmake --install "$build" --prefix "$out/plain"
    mv "$out/plain" "$moved"
    cpp_pkg_config "$moved" "$components"
}

# The sample of an extension, with the installed binding.
cpp_sample() {
    build_sample
    cmake -S extensions/sample -B "$out/sample" "-DCMAKE_PREFIX_PATH=$1" \
        "-DNATIVANE_SAMPLE_LIBRARY=$sample"
    cmake --build "$out/sample" --parallel
    local suffix=''
    [[ ! $is_windows ]] || suffix=.exe
    sample_program "$out/sample/number$suffix"
}

# The programs of the canvas, in the same way.
cpp_canvas() {
    build_canvas
    cmake -S extensions/canvas -B "$out/canvas" "-DCMAKE_PREFIX_PATH=$1" \
        "-DNATIVANE_CANVAS_LIBRARY=$canvas"
    cmake --build "$out/canvas" --parallel
    local suffix=''
    [[ ! $is_windows ]] || suffix=.exe
    canvas_programs "$out/canvas/chart$suffix" "$out/canvas/stars$suffix"
}

cpp_pkg_config() {
    local prefix=$1 components=$2 flags config libdir with=$out/with-pkg-config
    config=$(find "$prefix" -name nativane.pc -printf '%h')
    libdir=$(dirname "$config")
    # Without -r, `read` takes the "\ " of pkg-config for a space in a word.
    # shellcheck disable=SC2162
    read -a flags < <(PKG_CONFIG_PATH=$config pkg-config --cflags --libs \
        "nativane${components:+-$components}")
    # Where the program finds the installed library when it runs, as the README says it.
    flags+=("-Wl,-rpath,$libdir")
    rm -rf "$with"
    mkdir -p "$with"
    "${CXX:-c++}" -std=c++20 bindings/cpp/examples/counter.cpp -o "$with/counter" "${flags[@]}"
    if [[ $components == gtk ]]; then
        "${CXX:-c++}" -std=c++20 bindings/cpp/tests/package/content.cpp -o "$with/content" \
            "${flags[@]}"
    fi
    examples "$with" the_counter_counts
}

# The browser view in the other languages than Rust, each with the binding as somebody has
# it who uses it from a checkout.
test_browser() {
    local files=$root/extensions/browser
    build_browser

    # C++, with the installed binding.
    local gtk=OFF appkit=OFF prefix=$out/prefix
    [[ $backend == gtk ]] && gtk=ON || appkit=ON
    rm -rf "$prefix"
    cmake -S bindings/cpp -B "$out/binding" "-DNATIVANE_LIBRARY=$library" \
        "-DNATIVANE_GTK=$gtk" "-DNATIVANE_APPKIT=$appkit"
    cmake --install "$out/binding" --prefix "$prefix"
    cmake -S "$files" -B "$out/cpp" -DCMAKE_BUILD_TYPE=Debug "-DCMAKE_PREFIX_PATH=$prefix" \
        "-DNATIVANE_BROWSER_LIBRARY=$browser"
    cmake --build "$out/cpp" --parallel
    browser_program "$out/cpp/browser"

    local python
    if is_new_enough python3; then
        python=$(command -v python3)
    else
        find_python 3.14+gil
    fi
    NATIVANE_LIBRARY=$library NATIVANE_BROWSER_LIBRARY=$browser \
        PYTHONPATH=$root/bindings/python/src:$files/python/src \
        PYTHONPYCACHEPREFIX=$out/pycache \
        browser_program "$python" "$files/examples/browser.py"

    export GOCACHE=$target/go-cache GOTOOLCHAIN=local GOFLAGS=-mod=readonly GOPROXY=off
    export CGO_LDFLAGS="'-L$out' '-Wl,-rpath,$out'"
    go -C extensions/browser/go build -o "$out/programs/browser" ./examples/browser
    browser_program "$out/programs/browser"

    scripts/typescript-addon.sh "$out"
    typescript_packages
    NATIVANE_ADDON=$out/nativane.node NATIVANE_BROWSER_LIBRARY=$browser \
        browser_program node "$typescript_hooks" "$files/typescript/examples/browser.ts"
}

# On the host with versions of Python that uv installs, and in the container with
# the one that is there, which has PyGObject.
test_python() {
    local files=bindings/python python version versions=(3.14+gil)
    export NATIVANE_LIBRARY=$library PYTHONPATH=$root/$files/src PYTHONPYCACHEPREFIX=$out/pycache
    build_extension_test
    export NATIVANE_EXTENSION_TEST_LIBRARY=$extension_test
    # The binding of it, which the generator has made.
    local separator=:
    [[ ! $is_windows ]] || separator=';'
    PYTHONPATH=$PYTHONPATH$separator$root/bindings/extension-test/python/src
    build_canvas_stand_in
    if [[ $backend == headless ]]; then
        # The text that everyone reads first is the example that is tested.
        diff <(sed -n '/^```python$/,/^```$/p' $files/README.md | sed '1d;$d') \
            $files/examples/counter.py
        # The files are the same everywhere.
        [[ $is_windows || $is_macos ]] || python_checks "$files"
        # The oldest, the newest, and that without the global interpreter lock. On macOS
        # the newest alone, as the others do nothing else there.
        [[ $is_macos ]] || versions=(3.11 3.14t "${versions[@]}")
        for version in "${versions[@]}"; do
            find_python "$version"
            python_tests
        done
        python_wheel "$files" "$python"
    elif [[ $is_macos ]]; then
        # That of Homebrew or python.org runs in a bundle, for which AppKit does some
        # things in another way, and that of uv in none.
        if is_new_enough python3; then
            python=$(command -v python3)
            python_tests
            NATIVANE_PYTHON=$python examples "$root/$files/examples" the_counter_counts
        fi
        find_python 3.14+gil
        # The guide on a control of one's own makes a class of AppKit with it. It has the
        # MIT licence, and needs the network the first time.
        local install=(uv pip install --python "$python" --target "$out/pyobjc"
            pyobjc-framework-Cocoa==13.1 pyobjc-core==13.1)
        "${install[@]}" --offline 2> /dev/null || "${install[@]}"
        export PYTHONPATH=$PYTHONPATH:$out/pyobjc
        python_tests
    elif [[ $is_windows ]]; then
        find_python 3.14+gil
        python_tests
    else
        python=$(command -v python3)
        python_tests
    fi
    # A page in a program of the platform. On macOS its program needs PyObjC.
    [[ $backend == headless ]] ||
        NATIVANE_PYTHON=$python examples "$root/$files/examples" \
            the_embedded_page_works_in_the_window_of_another_application
    NATIVANE_PYTHON=$python examples "$root/$files/examples" the_counter_counts \
        the_form_greets_whoever_accepts_the_terms the_tasks_are_added_ticked_off_and_removed
    # Each guide has its programs in a directory of its own.
    local i
    for i in "${!guides[@]}"; do
        NATIVANE_PYTHON=$python examples "$root/docs/guides/${guides[i]}" "${guide_tests[i]}"
    done
    if [[ $backend != headless ]]; then
        python_library
        NATIVANE_PYTHON=$python examples "$root/docs/guides/own-control" "${drawn_tests[0]}"
        NATIVANE_PYTHON=$python examples "$out/3d" "${drawn_tests[1]}"
    fi
    [[ $backend == headless ]] || python_canvas "$python" "$separator"
    build_sample
    NATIVANE_SAMPLE_LIBRARY=$sample \
        PYTHONPATH=$PYTHONPATH$separator$root/extensions/sample/python/src \
        sample_program "$python" "$root/extensions/sample/examples/number.py"
    # Without a console, so with neither stdout nor stderr.
    [[ ! $is_windows ]] || NATIVANE_PYTHON=${python%.exe}w.exe examples \
        "$root/$files/examples" the_counter_counts
    suite "$python" "$root/$files/conformance"
}

# The two programs of the canvas, with a screen.
python_canvas() {
    local python=$1 files=$root/extensions/canvas
    build_canvas
    NATIVANE_CANVAS_LIBRARY=$canvas PYTHONPATH=$PYTHONPATH$2$files/python/src \
        canvas_programs "$python|$files/examples/chart.py" "$python|$files/examples/stars.py"
}

# The guide on 3D as somebody has it who follows it: on Windows and macOS with the file in C
# as a library beside the program.
python_library() {
    rm -rf "$out/3d"
    cp -R "$root/docs/guides/3d" "$out/3d"
    if [[ $is_macos ]]; then
        clang -dynamiclib -fobjc-arc -O2 "$out/3d/solid_appkit.m" -o "$out/3d/libsolid.dylib" \
            -framework AppKit -framework Metal -framework MetalKit
    elif [[ $is_windows ]]; then
        (
            # shellcheck source=scripts/windows/msvc.sh
            source scripts/windows/msvc.sh
            use_msvc
            cd "$out/3d"
            cl -nologo -LD -O2 solid_win32.c -link -EXPORT:solid_new -EXPORT:solid_show \
                -EXPORT:solid_paint -EXPORT:solid_turn -OUT:solid.dll \
                d3d11.lib d3dcompiler.lib dxgi.lib dxguid.lib gdi32.lib user32.lib
        )
    fi
}

# The tests of the binding with the caller's $python.
python_tests() {
    # All tests are one program, which takes a minute on a slow machine.
    run 240 "$python" -W error -m unittest discover -s "$files/tests"
    # The pen of the canvas, with what the tests of the binding share.
    local separator=:
    [[ ! $is_windows ]] || separator=';'
    local of_canvas=$root/extensions/canvas
    NATIVANE_CANVAS_LIBRARY=$canvas_stand_in \
        PYTHONPATH=$PYTHONPATH$separator$of_canvas/python/src$separator$root/$files/tests \
        run 120 "$python" -W error "$of_canvas/tests/pen.py"
}

is_new_enough() {
    "$1" -c 'import sys; sys.exit(sys.version_info < (3, 11))' 2> /dev/null
}

# Sets the caller's $python to one of this version, which uv installs if it is not
# there.
find_python() {
    python=$(uv python find --offline --no-project "$1" 2> /dev/null) || {
        # "+gil" is only for finding: what is downloaded has that lock by itself.
        uv python install "${1%+gil}"
        python=$(uv python find --offline --no-project "$1")
    }
}

# Runs a tool of Python in a version that never changes by itself. It needs the
# network only the first time.
python_tool() {
    uv tool run --offline "$1" --version > /dev/null 2>&1 || uv tool run "$1" --version
    echo "running $*"
    uv tool run --offline "$@"
}

# The look of the files, and their types: tests/types_rejected.py says what the
# two checkers of types have to refuse.
python_checks() (
    cd "$1"
    export RUFF_CACHE_DIR=$out/ruff MYPY_CACHE_DIR=$out/mypy
    python_tool ruff@0.17.8 format --check .
    python_tool ruff@0.17.8 check .
    # The programs of the guides, with the same settings. Not the guides themselves,
    # whose blocks are parts of these files.
    python_tool ruff@0.17.8 format --check --config pyproject.toml ../../docs/guides/*/*.py
    python_tool ruff@0.17.8 check --config pyproject.toml ../../docs/guides/*/*.py
    # The program of the sample of an extension, to which `nativane` is a package of others.
    python_tool ruff@0.17.8 format --check --config pyproject.toml ../../extensions/sample/examples
    python_tool ruff@0.17.8 check --config pyproject.toml --extend-ignore I001 \
        ../../extensions/sample/examples
    # The pen of the canvas, with its tests and programs, in the same way.
    # Not the whole directory, whose page for agents has parts of these files. The browser
    # view has its program there too.
    local of_canvas=(../../extensions/canvas/{python,examples,tests}
        ../../extensions/browser/{python,examples})
    python_tool ruff@0.17.8 format --check --config pyproject.toml "${of_canvas[@]}"
    python_tool ruff@0.17.8 check --config pyproject.toml --extend-ignore I001 "${of_canvas[@]}"
    python_tool mypy@2.5.0
    python_tool mypy@2.5.0 --platform win32
    python_tool mypy@2.5.0 --platform darwin
    python_tool pyright@1.1.414
)

# The wheel brings the library along, so it needs neither of the variables.
python_wheel() {
    local files=$1 python=$2 build=(uv build --wheel --python "$2" --out-dir "$out/wheel")
    rm -rf "$out/wheel" "$out/installed"
    # On macOS as a Python for two processors builds it, which the library is not.
    if [[ $is_macos ]]; then
        build=(env _PYTHON_HOST_PLATFORM=macosx-10.13-universal2 "${build[@]}")
    fi
    "${build[@]}" --offline "$files" || "${build[@]}" "$files"
    local wheel=("$out"/wheel/*.whl)
    if [[ $is_macos && ${wheel[0]} != *_"$(uname -m)".whl ]]; then
        echo "the wheel is not for the processor of its library: ${wheel[0]##*/}" >&2
        return 1
    fi
    uv pip install --offline --no-deps --python "$python" --target "$out/installed" "$out"/wheel/*.whl
    env -u NATIVANE_LIBRARY PYTHONPATH="$out/installed" "$python" -c '
import nativane, os, sys
assert os.path.samefile(os.path.dirname(nativane.__file__), sys.argv[1]), nativane.__file__
nativane.App("dev.nativane.Wheel").run(lambda ui: (ui.window(), ui.quit()))' "$out/installed/nativane"
}

test_go() {
    local programs=$out/programs packages=(.) flags=() flags_of_tests=()
    [[ $sanitizer == race ]] && flags+=(-race)
    if [[ $backend != headless ]]; then
        flags+=(-tags "$backend")
        packages+=("./$backend")
    fi
    export GOCACHE=$target/go-cache GOTOOLCHAIN=local GOFLAGS=-mod=readonly GOPROXY=off
    # Go splits it at spaces, but not what is in quotes of its own.
    export CGO_LDFLAGS="'-L$out'"
    [[ $is_windows ]] || CGO_LDFLAGS+=" '-Wl,-rpath,$out'"
    find_library_in_path
    build_extension_test
    # Otherwise each program waits a second at its end for further reports.
    export GORACE=atexit_sleep_ms=0
    # The text that everyone reads first is the example that is tested.
    diff <(sed -n '/^```go$/,/^```$/p' bindings/go/README.md | sed '1d;$d') \
        <(sed 1d bindings/go/examples/counter/main.go)
    local unformatted
    unformatted=$(gofmt -l bindings/go docs/guides extensions/sample/go extensions/canvas/go \
        extensions/browser/go)
    [[ -z $unformatted ]] || { echo "not as gofmt wants it: $unformatted" >&2; return 1; }
    if [[ -z $sanitizer ]]; then
        go -C bindings/go vet ${flags[@]+"${flags[@]}"} ./...
    else
        # What must not compile is the same here, and takes a build of its own.
        flags_of_tests=(-skip TestTypesAreCheckedByTheCompiler)
    fi
    # -count=1, because Go does not see that the library has changed. The limit is
    # for the tests alone, as the first build takes a while.
    go -C bindings/go test -timeout 60s -count=1 ${flags[@]+"${flags[@]}"} \
        ${flags_of_tests[@]+"${flags_of_tests[@]}"} "${packages[@]}"
    [[ $backend != gtk ]] || go_with_static_library
    go -C bindings/go build ${flags[@]+"${flags[@]}"} -o "$programs/" ./examples/... ./conformance
    # The guides are outside the module, so each is built as its files.
    local guide suffix=""
    [[ ! $is_windows ]] || suffix=.exe
    local program
    for guide in "${guides[@]}"; do
        # Each file is a program of its own.
        for program in "$root/docs/guides/$guide"/*.go; do
            go -C bindings/go vet ${flags[@]+"${flags[@]}"} "$program"
            go -C bindings/go build ${flags[@]+"${flags[@]}"} \
                -o "$programs/$(basename "$program" .go)$suffix" "$program"
        done
    done
    if [[ $backend != headless ]]; then
        for guide in "${!drawn[@]}"; do
            go_with_c "${drawn[guide]}" "$programs/${drawn_programs[guide]}$suffix" \
                ${flags[@]+"${flags[@]}"}
        done
    fi
    examples "$programs"
    # A page in a program of the platform.
    [[ $backend == headless ]] ||
        examples "$programs" the_embedded_page_works_in_the_window_of_another_application
    build_sample
    go -C extensions/sample/go vet ./...
    # No tag for the backend: the binding finds at run time how a widget is shown.
    go -C extensions/sample/go build ${sanitizer:+-race} -o "$programs/number$suffix" ./examples/number
    sample_program "$programs/number$suffix"
    go_canvas "$programs"
    # The program of the browser view, which `browser` builds and runs with its engine.
    [[ $is_windows ]] || go -C extensions/browser/go vet ./...
    suite "$programs/conformance"
}

# The pen of the canvas in Go: its tests, with a library in whose hand a test has the clock,
# which the linker has to take for that of the canvas, and with a screen its two programs.
go_canvas() {
    local programs=$1 module=extensions/canvas/go of=$out/stand-in suffix=''
    local source=$root/extensions/canvas/tests/stand_in.c
    mkdir -p "$of"
    if [[ $is_windows ]]; then
        suffix=.exe
        (
            # shellcheck source=scripts/windows/msvc.sh
            source scripts/windows/msvc.sh
            use_msvc
            cd "$of"
            cl -nologo -LD -O2 "$source" -Fe:nativane_canvas.dll
        )
    elif [[ $is_macos ]]; then
        clang -dynamiclib -O2 -install_name @rpath/libnativane_canvas.dylib "$source" \
            -o "$of/libnativane_canvas.dylib"
    else
        "${CC:-cc}" -shared -fPIC -O2 "$source" -o "$of/libnativane_canvas.so"
    fi
    (
        export CGO_LDFLAGS="'-L$of' $CGO_LDFLAGS"
        if [[ $is_windows ]]; then
            PATH=$(cygpath "$of"):$PATH
        else
            CGO_LDFLAGS="'-Wl,-rpath,$of' $CGO_LDFLAGS"
        fi
        go -C "$module" vet -tags standin ./...
        go -C "$module" test -timeout 60s -count=1 ${sanitizer:+-race} -tags standin ./...
    )
    [[ $backend != headless ]] || return 0
    build_canvas
    local name
    for name in chart stars; do
        go -C "$module" build ${sanitizer:+-race} -o "$programs/$name$suffix" "./examples/$name"
    done
    canvas_programs "$programs/chart$suffix" "$programs/stars$suffix"
}

# The tests of the root package once more, linked with the static library, whose functions
# a program does not export: what is looked up there at run time is not found.
go_with_static_library() {
    local static=$out/static
    mkdir -p "$static"
    # Built again, as one for other features may have taken its place.
    lock_builds "$target"
    cargo build --locked --no-default-features -p nativane-ffi --features "$backend inspect test-support"
    cp "$target/debug/libnativane_ffi.a" "$static/"
    unlock_builds
    CGO_LDFLAGS="'-L$static' $(pkg-config --libs gtk4) $CGO_LDFLAGS" \
        go -C bindings/go test -c ${flags[@]+"${flags[@]}"} -o "$static/tests" .
    if ldd "$static/tests" | grep -q libnativane_ffi; then
        echo "the tests are linked with the shared library, not the static one" >&2
        return 1
    fi
    (cd bindings/go && run 120 "$static/tests" -test.timeout 90s)
    rm -rf "$static"
}

# go_with_c <guide> <program> [flag...]: a guide with files in C. Go compiles these only as a
# part of a package, so it is one here, in a module of its own like that of an application.
go_with_c() {
    local guide=$1 program=$2 module=$out/$1 binding=github.com/ventrion/nativane/bindings/go
    shift 2
    rm -rf "$module"
    mkdir -p "$module"
    cp "$root"/docs/guides/"$guide"/*.{go,h,c,m} "$module"
    cat > "$module/go.mod" << END
module guide-$guide

go 1.24

require $binding v0.0.0

replace $binding => "$root/bindings/go"
END
    go -C "$module" vet "$@" .
    go -C "$module" build "$@" -o "$program" .
}

# typescript_guides <binding>: copies the programs of the guides to $out/guides, beside a
# `node_modules` from which Node finds the package by its name, as the programs import it,
# and koffi. The links have to lead out of `node_modules`, where Node does not run
# TypeScript. On Windows they are junctions, which need no right that a symbolic link does.
typescript_guides() {
    node -e '
        const fs = require("node:fs"), path = require("node:path");
        const [binding, from, to, ...guides] = process.argv.slice(1);
        // Removes the link itself, not what it leads to.
        fs.rmSync(to, { recursive: true, force: true });
        fs.mkdirSync(path.join(to, "node_modules"), { recursive: true });
        fs.symlinkSync(binding, path.join(to, "node_modules", "nativane"), "junction");
        const koffi = path.join(binding, "node_modules", "koffi");
        fs.symlinkSync(koffi, path.join(to, "node_modules", "koffi"), "junction");
        fs.copyFileSync(path.join(from, "package.json"), path.join(to, "package.json"));
        for (const guide of guides) {
            fs.cpSync(path.join(from, guide), path.join(to, guide), {
                recursive: true,
                filter: (file) => fs.statSync(file).isDirectory() || /\.(ts|c|h|m)$/.test(file),
            });
        }
    ' "$1" "$root/docs/guides" "$out/guides" "${guides[@]}" "${drawn[@]}"
}

# The libraries with the controls of the guides, beside the copies of their programs, built
# as the comments in stars.ts and solid.ts say.
typescript_libraries() {
    local stars=$out/guides/own-control solid=$out/guides/3d
    if [[ $is_macos ]]; then
        clang -dynamiclib -fobjc-arc -O2 "$stars/stars_appkit.m" -o "$stars/libstars.dylib" \
            -framework AppKit
        clang -dynamiclib -fobjc-arc -O2 "$solid/solid_appkit.m" -o "$solid/libsolid.dylib" \
            -framework AppKit -framework Metal -framework MetalKit
    elif [[ $is_windows ]]; then
        (
            # shellcheck source=scripts/windows/msvc.sh
            source scripts/windows/msvc.sh
            use_msvc
            cd "$stars"
            cl -nologo -LD -O2 stars_win32.c -link -EXPORT:stars_new -EXPORT:stars_show \
                -EXPORT:stars_enable -OUT:stars.dll comctl32.lib gdi32.lib gdiplus.lib \
                ole32.lib oleacc.lib uuid.lib uxtheme.lib user32.lib
            cd "$solid"
            cl -nologo -LD -O2 solid_win32.c -link -EXPORT:solid_new -EXPORT:solid_show \
                -EXPORT:solid_paint -EXPORT:solid_turn -OUT:solid.dll \
                d3d11.lib d3dcompiler.lib dxgi.lib dxguid.lib gdi32.lib user32.lib
        )
    else
        # They are many words.
        local of_gtk of_epoxy flags=()
        read -ra of_gtk <<< "$(pkg-config --cflags --libs gtk4)"
        read -ra of_epoxy <<< "$(pkg-config --cflags --libs epoxy)"
        [[ $sanitizer != address ]] || flags+=(-fsanitize=address -fno-omit-frame-pointer)
        "${CC:-cc}" -shared -fPIC -O2 "$stars/stars_gtk.c" -o "$stars/libstars.so" \
            "${of_gtk[@]}" -lm ${flags[@]+"${flags[@]}"}
        "${CC:-cc}" -shared -fPIC -O2 "$solid/solid_gtk.c" -o "$solid/libsolid.so" \
            "${of_gtk[@]}" "${of_epoxy[@]}" -lm ${flags[@]+"${flags[@]}"}
    fi
}

# The packages that the binding for TypeScript is tested with.
typescript_packages() (
    cd "$root/bindings/typescript"
    # On somebody's Mac nothing is fetched without them: what is there has to do.
    if [[ ! $is_macos || -n ${CI:-} || ! -d node_modules ]]; then
        # No package needs its script, koffi neither: what it would build comes with it.
        npm ci --no-audit --no-fund --ignore-scripts
    fi
)

# With this argument Node finds `nativane` and koffi for the package of an extension, where
# nothing is installed.
typescript_hooks=--import=file://${is_windows:+/}$root/bindings/typescript/tests/packages.ts

typescript_canvas() {
    local node=$1 files=$root/extensions/canvas/typescript/examples
    build_canvas
    NATIVANE_CANVAS_LIBRARY=$canvas canvas_programs \
        "$node|$typescript_hooks|$files/chart.ts" "$node|$typescript_hooks|$files/stars.ts"
}

# The addon has the functions by which a test acts as the user, so it only loads with a
# library that has `test-support`.
test_typescript() {
    local files=$root/bindings/typescript addon=$out/nativane.node
    local flags=() tests=() beside=()
    flags=(-DNATIVANE_TEST_SUPPORT "-DNATIVANE_TEST_$(tr 'a-z' 'A-Z' <<< "$backend")")
    if [[ $is_windows ]]; then
        flags+=(-WX)
    else
        flags+=(-Werror)
    fi
    if [[ $backend == gtk ]]; then
        local of_glib
        of_glib=$(pkg-config --cflags --libs glib-2.0)
        # They are many words.
        read -ra of_glib <<< "$of_glib"
        flags+=("${of_glib[@]}")
    fi
    if [[ $sanitizer ]]; then
        flags+=("-fsanitize=$sanitizer" -fno-omit-frame-pointer)
        # Node was built without it, so it has to be there first. What Node keeps to its
        # end is no leak of ours; `callbacks` tells the tests of those.
        beside=(env "LD_PRELOAD=$("${CC:-cc}" -print-file-name=libasan.so)"
            ASAN_OPTIONS=detect_leaks=0)
    fi
    scripts/typescript-addon.sh "$out" "${flags[@]}"
    build_extension_test
    build_canvas_stand_in
    export NATIVANE_EXTENSION_TEST_LIBRARY=$extension_test
    typescript_packages
    cd "$files"
    run 60 npm run check
    # What needs no screen is tested without one.
    tests=(tests/run.test.ts tests/ends.test.ts tests/platform.test.ts tests/platform-blind.test.ts
        tests/content.test.ts tests/extension.test.ts)
    [[ $backend != headless ]] || tests=(tests/*.test.ts)
    # The pen of the canvas, with the library in whose hand its clock is.
    tests+=(../../extensions/canvas/typescript/tests/pen.test.ts)
    NATIVANE_TEST_BACKEND=$backend NATIVANE_ADDON=$addon NATIVANE_CANVAS_LIBRARY=$canvas_stand_in \
        run 240 ${beside[@]+"${beside[@]}"} node --test "${tests[@]}"
    cd "$root"
    # The text that everyone reads first is the example that is tested.
    [[ $backend != headless ]] ||
        diff <(sed -n '/^```ts$/,/^```$/p' "$files/README.md" | sed '1d;$d') \
            "$files/examples/counter.ts"
    export NATIVANE_ADDON=$addon
    # A script and not a command line: the test of the examples starts one program. It ends
    # with `exec`, so the process that it has started is the one that runs the application.
    local node=node
    if ((${#beside[@]})); then
        node=$out/node
        printf '#!/bin/sh\nexec env %s node "$@"\n' \
            "$(printf '"%s" ' "${beside[@]:1}")" > "$node"
        chmod +x "$node"
    fi
    NATIVANE_NODE=$node examples "$files/examples" the_counter_counts \
        the_form_greets_whoever_accepts_the_terms the_tasks_are_added_ticked_off_and_removed
    typescript_guides "$files"
    local i
    for i in "${!guides[@]}"; do
        NATIVANE_NODE=$node examples "$out/guides/${guides[i]}" "${guide_tests[i]}"
    done
    [[ $backend == headless ]] || typescript_canvas "$node"
    if [[ $backend != headless ]]; then
        typescript_libraries
        for i in "${!drawn[@]}"; do
            NATIVANE_NODE=$node examples "$out/guides/${drawn[i]}" "${drawn_tests[i]}"
        done
    fi
    build_sample
    NATIVANE_SAMPLE_LIBRARY=$sample sample_program "$node" "$typescript_hooks" \
        "$root/extensions/sample/typescript/examples/number.ts"
    suite "$node" "$files/conformance/main.ts"
    # The packages, as npm installs them. What they have for a screen is tried for a release.
    [[ $backend == headless ]] || return 0
    local project=$out/project
    node scripts/release/npm.mts pack 0.0.0 "$out" "$out"
    node scripts/release/npm.mts try 0.0.0 "$out" "$project"
    unset NATIVANE_ADDON
    NATIVANE_NODE=node examples "$project" the_counter_counts
}

test_blood() {
    local files=$root/bindings/blood name flags=()
    [[ -z $sanitizer ]] || flags+=(--asan)
    # For the linker, and for the programs.
    export LIBRARY_PATH=$out LD_LIBRARY_PATH=$out DYLD_LIBRARY_PATH=$out
    # The text that everyone reads first is the example that is tested.
    diff <(sed -n '/^```blood$/,/^```$/p' "$files/README.md" | sed '1d;$d') \
        <(sed 1d "$files/examples/counter/main.blood")
    cd "$files"
    blood check
    blood_refusals
    # These act as the user within the program, as only the backend without a screen allows it
    # in the turn after the one that shows the interface.
    [[ $backend != headless ]] || run 60 blood test ${flags[@]+"${flags[@]}"} \
        tests/behaviour_tests.blood slots_tests.blood
    mkdir -p "$out/examples"
    for name in counter form tasks; do
        blood build "$name.main" ${flags[@]+"${flags[@]}"} -o "$out/examples/$name"
    done
    blood build conformance.main ${flags[@]+"${flags[@]}"} -o "$out/conformance"
    cd "$root"
    # The guides have no programs in Blood.
    examples "$out/examples" the_counter_counts the_form_greets_whoever_accepts_the_terms \
        the_tasks_are_added_ticked_off_and_removed
    export NATIVANE_BINDING_WITHOUT_LINES=1 NATIVANE_BINDING_WITHOUT_STATES=1
    # It has no function for a widget of the platform yet. Without a screen there are none.
    [[ $backend == headless ]] || left_out=(--skip content)
    suite "$out/conformance"
}

# What must not compile, line by line. It is no member of the workspace, where it would fail
# every check, so it gets a copy of its own.
blood_refusals() (
    rm -rf "$out/wrong"
    mkdir -p "$out/wrong"
    cp -R ./*.blood bridge.c nativane.h tests "$out/wrong"
    cd "$out/wrong"
    echo 'Workspace { members: [".", "tests/wrong"] }' > workspace.blood
    blood check > check.log 2>&1 && { echo "tests/wrong compiles" >&2; return 1; }
    diff <(grep -n '// wrong$' tests/wrong/wrong.blood | cut -d: -f1) \
        <(sed -n 's/^.* at tests\/wrong\/wrong\.blood:\([0-9]*\).*$/\1/p' check.log | sort -un)
)

[[ -n $language && $(type -t "test_$language") == function ]] || usage
export LSAN_OPTIONS=suppressions=$root/crates/nativane-ffi/tests/c/leaks.supp:print_suppressions=0
build_library
"test_$language"
