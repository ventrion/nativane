# Nativane for C++

**This is an alpha.** The API still changes, and a new version may break an application: name the exact version that you use.

```cpp
#include <nativane.hpp>

#include <string>

int main()
{
    return nativane::app("dev.nativane.Counter").run([](nativane::ui ui) {
        auto count = ui.state(0);

        ui.window().id("main").title("Counter").width(280).child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(nativane::align::stretch)
                .child(ui.label().id("count").text(
                    count.map([](int n) { return "Count: " + std::to_string(n); })))
                .child(
                    ui.row()
                        .gap(8)
                        .justify(nativane::justify::end)
                        .child(ui.button().id("reset").text("Reset").on_click([=] {
                            count.set(0);
                        }))
                        .child(ui.button().id("increment").text("Increment").on_click([=] {
                            count.update([](int& n) { n += 1; });
                        }))));
    });
}
```

[include/nativane.hpp](include/nativane.hpp) says how it works, and the methods of [include/nativane/generated.hpp](include/nativane/generated.hpp) what each kind of node has. [examples/form.cpp](examples/form.cpp) has text fields and checks what the user enters. The reasons for its shape are in [ADR 0013](../../docs/adr/0013-cpp-binding.md).

It needs C++20 and consists of headers only, with the shared library of Nativane below them. Each [release](https://github.com/ventrion/nativane/releases) has both in an archive, and [the reference for C++](../../skills/nativane/reference/cpp.md#build-with-it) says how to build with it. [Install Nativane for C++](../../docs/install-cpp.md) has every way to install it. From a checkout, on Linux with Rust and the development files of GTK 4.14 or later:

```sh
cargo build --release -p nativane-ffi
cmake -S bindings/cpp -B build -DNATIVANE_LIBRARY=$PWD/target/release/libnativane_ffi.so
cmake --install build --prefix ~/.local
```

Then a program finds it with CMake, or with pkg-config as `nativane` and `nativane-gtk`:

```cmake
find_package(nativane REQUIRED)
target_link_libraries(notes PRIVATE nativane::nativane)
```

For a prefix that the system does not search, such as `~/.local`, CMake needs `-DCMAKE_PREFIX_PATH=$HOME/.local` and pkg-config `PKG_CONFIG_PATH`. A program built with pkg-config also has to be told where the library is when it runs, with `LD_LIBRARY_PATH` or `-Wl,-rpath`.

`find_package(nativane REQUIRED COMPONENTS gtk)` also gives `nativane::gtk`, for a program that places widgets of GTK in a native host with [`<nativane/gtk.hpp>`](include/nativane/gtk.hpp).

## On Windows

It needs Rust, and Visual Studio 2022 or later with "Desktop development with C++", which brings CMake. That CMake is on `PATH` only in the "Developer PowerShell for VS"; in another shell, install [CMake](https://cmake.org/download/) of its own. `NATIVANE_LIBRARY` is `target\release\nativane_ffi.dll`, and its import library `nativane_ffi.dll.lib` has to be next to it, as cargo leaves it. In PowerShell:

```powershell
cargo build --release -p nativane-ffi
cmake -S bindings\cpp -B build "-DNATIVANE_LIBRARY=$PWD\target\release\nativane_ffi.dll"
cmake --install build --prefix "$HOME\nativane"
```

- **Where a program finds the library:** Windows looks next to the program, and then in the directories of `PATH`. So copy it there, for which the installed library is in `bin`. With CMake 3.21 or later this does it for the program `notes`:

  ```cmake
  add_custom_command(TARGET notes POST_BUILD
      COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_RUNTIME_DLLS:notes>
          $<TARGET_FILE_DIR:notes>
      COMMAND_EXPAND_LISTS)
  ```

- **Text is UTF-8,** also between the quotes of the source. `nativane::nativane` therefore compiles with `/utf-8`, which a program built without CMake has to say itself. What is printed is UTF-8 too, which a console shows after `SetConsoleOutputCP(CP_UTF8)`.
- **Without a console window:** a program made with `add_executable(notes WIN32 main.cpp)` has none, and keeps its `main` with `target_link_options(notes PRIVATE /ENTRY:mainCRTStartup)`. Errors that are printed are then lost, so give `run` a `run_error`.
- **`<windows.h>`** may be included before or after the headers of Nativane, with or without `NOMINMAX`.
- **Other computers** need the runtime of Visual C++ (`vcruntime140.dll`), which most have and the "Visual C++ Redistributable" brings.

[`<nativane/win32.hpp>`](include/nativane/win32.hpp) places a window in a native host, given by its `HWND`, and makes one of the controls of Windows for it. It needs no component. pkg-config is for Linux only.

## On macOS

It needs Rust, CMake, and the command line tools of Xcode (`xcode-select --install`). The library has another ending:

```sh
cargo build --release -p nativane-ffi
cmake -S bindings/cpp -B build -DNATIVANE_LIBRARY=$PWD/target/release/libnativane_ffi.dylib
cmake --install build --prefix ~/nativane
```

- **Where a program finds the library:** the program has the directories for that in itself (`-rpath`). CMake adds that of the installed library, so a program runs from its build directory. `cmake --install` takes it out again. For a program that others get with the library next to it, set `INSTALL_RPATH` of the target to `@executable_path`. Without CMake, the flags are `-std=c++20 -I<prefix>/include -L<prefix>/lib -lnativane_ffi -Wl,-rpath,<prefix>/lib`.
- **The first thread** of the process is the only one that may have windows, so call `run` from `main`. On another it returns an error.
- **In the Dock and the menu bar** the program has the name of its file, also without an application bundle. Command and Q asks every window to close, as the user does with its button. `NATIVANE_BACKGROUND=1` keeps the windows behind those of others and gives the application a clipboard of its own, so that it neither reads nor changes that of the user, for tests.

[`<nativane/appkit.hpp>`](include/nativane/appkit.hpp) places an `NSView` in a native host, from Objective-C++ (`.mm`) or C++. The host retains it. It needs no component; the program links `"-framework AppKit"` for what it uses of AppKit itself.

`scripts/binding-tests.sh cpp gtk` runs the tests, `cpp win32` in Git Bash those on Windows, and `cpp appkit` those on macOS; AGENTS.md has the rest.
