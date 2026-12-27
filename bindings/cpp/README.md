# Nativane for C++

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

It needs C++20 and consists of headers only, with the shared library of Nativane below them. From a checkout, with Rust and the development files of GTK 4.14 or later:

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

`scripts/binding-tests.sh cpp gtk` runs the tests; AGENTS.md has the rest.
