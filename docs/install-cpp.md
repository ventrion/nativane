<!-- Generated from the API of Nativane. Do not edit. -->
# Install Nativane for C++

Nativane for C++ is headers of C++20 on a shared library. Each [release](https://github.com/ventrion/nativane/releases) has both in an archive for Linux (x86_64 and ARM), Windows (x86_64) and macOS (both processors), so an application needs no Rust. The quickest way is to let CMake fetch the archive; the other ways are below it. Packages are not in the registries of vcpkg or Conan: the repository has [a port and a recipe](#vcpkg) for them.

## What you need

- **Linux:** a compiler with C++20, CMake 3.21 or later, and the development files of GTK 4.14 or later (`libgtk-4-dev` on Debian). The archives need glibc 2.39 or later, as in Ubuntu 24.04, Debian 13 and Fedora 40. Nativane brings no GTK: an application uses that of the desktop.
- **Windows:** Visual Studio 2022 or later with "Desktop development with C++". Its CMake is on `PATH` only in the "Developer PowerShell for VS"; in another shell, use a CMake of its own.
- **macOS:** the command line tools of Xcode (`xcode-select --install`) and CMake. macOS 11 or later.

## CMake fetches the archive

This `CMakeLists.txt` next to your `main.cpp` takes the archive of your platform, checks its checksum and builds against it:

```cmake
cmake_minimum_required(VERSION 3.21)
project(notes LANGUAGES CXX)

if(WIN32)
    set(platform windows-x86_64.zip)
    set(sha256 beb386817a7c137fb3fc5ddcd83c2801e1aeac2df7ea068ef19645a807402902)
elseif(APPLE)
    set(platform macos-universal.tar.gz)
    set(sha256 b08541ccdca8272ce684c779198f8a56b1d3b382f8bcbf678164766f9297b144)
elseif(CMAKE_SYSTEM_PROCESSOR STREQUAL "aarch64")
    set(platform linux-aarch64.tar.gz)
    set(sha256 34b96db2023eb43124eba0bd557cf09346ae62cf3e9eff0926c058ed6a88e1b8)
else()
    set(platform linux-x86_64.tar.gz)
    set(sha256 78f2e8d9befcdcf87ead50d37fc3e93f9cd03abbf003ae1018b7b25a39730ebe)
endif()
# Newer CMake warns unless it is told what time the unpacked files get.
if(POLICY CMP0135)
    cmake_policy(SET CMP0135 NEW)
endif()
include(FetchContent)
FetchContent_Declare(nativane
    URL https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-${platform}
    URL_HASH SHA256=${sha256})
FetchContent_MakeAvailable(nativane)
find_package(nativane REQUIRED PATHS "${nativane_SOURCE_DIR}" NO_DEFAULT_PATH)

add_executable(notes main.cpp)
target_link_libraries(notes PRIVATE nativane::nativane)
if(WIN32)
    # Windows looks for the library next to the program.
    add_custom_command(TARGET notes POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_RUNTIME_DLLS:notes>
            $<TARGET_FILE_DIR:notes>
        COMMAND_EXPAND_LISTS)
endif()
```

On Linux and macOS:

```sh
cmake -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build
```

On Windows, in PowerShell:

```powershell
cmake -B build
cmake --build build --config Release
```

The program is `build/notes`, on Windows `build\Release\notes.exe`. [The reference for C++](../skills/nativane/reference/cpp.md#a-whole-application) has an application to put into `main.cpp`.

## The archive and find_package

Unpack the archive once, and use it for any number of applications. The `CMakeLists.txt` of the application:

```cmake
cmake_minimum_required(VERSION 3.21)
project(notes LANGUAGES CXX)
find_package(nativane REQUIRED)
add_executable(notes main.cpp)
target_link_libraries(notes PRIVATE nativane::nativane)
if(WIN32)
    # Windows looks for the library next to the program.
    add_custom_command(TARGET notes POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_RUNTIME_DLLS:notes>
            $<TARGET_FILE_DIR:notes>
        COMMAND_EXPAND_LISTS)
endif()
```

On Linux:

```sh
curl -L https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-linux-$(uname -m).tar.gz | tar xz
```

```sh
cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$PWD/nativane-0.2.0-linux-$(uname -m)"
cmake --build build
```

On macOS:

```sh
curl -L https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-macos-universal.tar.gz | tar xz
```

```sh
cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$PWD/nativane-0.2.0-macos-universal"
cmake --build build
```

On Windows, in PowerShell:

```powershell
curl.exe -LO https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-windows-x86_64.zip
Expand-Archive nativane-0.2.0-windows-x86_64.zip .
```

```powershell
cmake -B build "-DCMAKE_PREFIX_PATH=$PWD\nativane-0.2.0-windows-x86_64"
cmake --build build --config Release
```

`find_package(nativane REQUIRED COMPONENTS gtk)` also gives `nativane::gtk`, for [widgets of GTK](../skills/nativane/reference/cpp.md#widgets-of-the-platform) in your interface. The headers for the widgets of Windows and macOS need no component.

## pkg-config

The archive for Linux has `nativane.pc` and `nativane-gtk.pc`. After the archive is unpacked as above:

```sh
export PKG_CONFIG_PATH="$PWD/nativane-0.2.0-linux-$(uname -m)/lib/pkgconfig"
c++ -std=c++20 main.cpp -o notes $(pkg-config --cflags --libs nativane) \
    -Wl,-rpath,"$(pkg-config --variable=libdir nativane)"
```

The directory must have no space in its name, as the shell splits what pkg-config prints. Windows and macOS have no files for pkg-config.

## vcpkg

The repository has an overlay port, which takes the archive of the release by its checksum. With a checkout of the repository in `../nativane`, and `VCPKG_ROOT` naming your vcpkg, the application says in `vcpkg.json` what it needs:

```json
{
  "dependencies": ["nativane"]
}
```

Its `CMakeLists.txt` is the one with `find_package` above. On Linux and macOS:

```sh
cmake -B build -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_TOOLCHAIN_FILE="$VCPKG_ROOT/scripts/buildsystems/vcpkg.cmake" \
    -DVCPKG_OVERLAY_PORTS="$PWD/../nativane/packaging/vcpkg/ports"
cmake --build build
```

On Windows:

```powershell
cmake -B build "-DCMAKE_TOOLCHAIN_FILE=$env:VCPKG_ROOT\scripts\buildsystems\vcpkg.cmake" `
    "-DVCPKG_OVERLAY_PORTS=$PWD\..\nativane\packaging\vcpkg\ports"
cmake --build build --config Release
```

The port is not in the registry of vcpkg. The GTK of Linux comes from the system, not from vcpkg.

## Conan

The repository has a recipe for Conan 2, which takes the same archives. The application says in `conanfile.txt` what it needs:

```text
[requires]
nativane/0.2.0

[generators]
CMakeToolchain
```

With the `CMakeLists.txt` with `find_package` above and a checkout in `../nativane`. On Linux and macOS:

```sh
conan profile detect --exist-ok
conan export ../nativane/packaging/conan --version=0.2.0
conan install . --output-folder=build --build=missing
cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_TOOLCHAIN_FILE=build/conan_toolchain.cmake
cmake --build build
```

On Windows:

```powershell
conan profile detect --exist-ok
conan export ..\nativane\packaging\conan --version=0.2.0
conan install . --output-folder=build --build=missing
cmake -B build "-DCMAKE_TOOLCHAIN_FILE=build\conan_toolchain.cmake"
cmake --build build --config Release
```

The recipe is not on Conan Center.

## The library built from the source

For what is not released yet, or a platform that has no archive, build the library from a checkout in `../nativane`, with Rust 1.92 or later, and install it. On Linux:

```sh
(cd ../nativane && cargo build --release -p nativane-ffi)
cmake -S ../nativane/bindings/cpp -B build-nativane \
    -DNATIVANE_LIBRARY="$PWD/../nativane/target/release/libnativane_ffi.so"
cmake --install build-nativane --prefix "$PWD/nativane-installed"
cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
cmake --build build
```

On macOS:

```sh
(cd ../nativane && cargo build --release -p nativane-ffi)
cmake -S ../nativane/bindings/cpp -B build-nativane \
    -DNATIVANE_LIBRARY="$PWD/../nativane/target/release/libnativane_ffi.dylib"
cmake --install build-nativane --prefix "$PWD/nativane-installed"
cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
cmake --build build
```

On Windows:

```powershell
cargo build --release -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
cmake -S ..\nativane\bindings\cpp -B build-nativane `
    "-DNATIVANE_LIBRARY=$PWD\..\nativane\target\release\nativane_ffi.dll"
cmake --install build-nativane --config Release --prefix "$PWD\nativane-installed"
cmake -B build "-DCMAKE_PREFIX_PATH=$PWD\nativane-installed"
cmake --build build --config Release
```

## Ship an application

An application takes the shared library with it. These lines, at the end of the `CMakeLists.txt`, have CMake put both together:

```text
# `cmake --install` puts the program and the library together, and the program looks for the
# library from where it is.
if(APPLE)
    set_target_properties(notes PROPERTIES INSTALL_RPATH "@executable_path/../lib")
elseif(UNIX)
    set_target_properties(notes PROPERTIES INSTALL_RPATH "$ORIGIN/../lib")
endif()
install(TARGETS notes DESTINATION bin)
install(IMPORTED_RUNTIME_ARTIFACTS nativane::nativane
    RUNTIME DESTINATION bin
    LIBRARY DESTINATION lib)
```

Then, on Linux and macOS:

```sh
cmake --install build --prefix dist
```

On Windows:

```powershell
cmake --install build --config Release --prefix dist
```

`dist` can be moved and copied to another computer.

- **Linux:** `bin/notes` and `lib/libnativane_ffi.so`. The computer needs GTK 4.14 or later and glibc 2.39 or later (for the released library).
- **Windows:** `bin\notes.exe` with `nativane_ffi.dll` beside it. The computer needs the runtime of Visual C++ (`vcruntime140.dll`), which most have and the "Visual C++ Redistributable" brings.
- **macOS:** `bin/notes` and `lib/libnativane_ffi.dylib`. For an application bundle, put the library into `Contents/Frameworks` and set `INSTALL_RPATH` to `@executable_path/../Frameworks`. Signing and notarising are yours, as for any program.

Nativane is under Apache-2.0, and the library holds other software. Ship `LICENSE` and `THIRD-PARTY.txt` of the archive with your application; vcpkg has them in `share/nativane/copyright`, Conan in `licenses` of the package.
