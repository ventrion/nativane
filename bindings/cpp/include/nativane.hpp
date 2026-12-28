// Nativane for C++: native user interfaces, written in plain C++20.
//
//     #include <nativane.hpp>
//
//     #include <string>
//
//     int main()
//     {
//         return nativane::app("org.example.Counter").run([](nativane::ui ui) {
//             auto count = ui.state(0);
//
//             ui.window().title("Counter").child(
//                 ui.column()
//                     .padding(16)
//                     .gap(12)
//                     .child(ui.label().text(
//                         count.map([](int n) { return "Count: " + std::to_string(n); })))
//                     .child(ui.button().text("Increment").on_click([=] {
//                         count.update([](int& n) { n += 1; });
//                     })));
//         });
//     }
//
// How it works
//
// - `ui` makes everything. It has a method for each kind of node, and
//   `ui.state(value)` for the values that change. `ui.records(items, key)` is for
//   the many that a table shows: see `nativane::records`.
// - A node is a handle with a method for each property. `label.text("a")` sets the
//   text, whether the interface is being built or a handler runs an hour later.
//   Each such method returns the handle, so that calls can be chained.
// - A property takes a value or a signal, and follows the signal. `map` and
//   `combine` compute a signal from others. See `nativane::property` for what
//   can be passed.
// - Handlers get what the event carries, and return nothing. A handler can be
//   replaced but not added to; it lives as long as its node.
//
// Capture by value
//
// A handler runs when the function that builds the interface has long returned.
// So write `[=]` and never `[&]`. `ui`, nodes, signals, states and records are small
// handles: a copy refers to the same thing, and keeps neither a node nor the
// application alive. What else a handler has captured is destroyed when the
// handler is replaced, its node is destroyed, or the application ends, and never
// while the handler runs. A handler that can only be moved works as well.
//
// Errors
//
// No method of a node or signal throws because it was used wrongly. `app::run`
// tells of all wrong calls that were made while the interface was built, each
// with file and line, and then shows nothing. Later ones go to the handler of
// `app::on_error`, or to stderr, and the application goes on. So does an
// exception that leaves a handler, a function given to `map` or `ui.post`, or the
// conversion of a value, or the function for the rows of a table. A null pointer in place of text is an error too.
//
// Threads
//
// Everything belongs to the thread that called `app::run`, which on macOS has to be
// the first one of the program. Only `ui.post` and
// `ui.quit` work on any thread, and copying and dropping the handles. Everything
// else is refused there: `set` changes nothing, `get` throws, and `map` and
// `combine` do not run their function and give a signal without a value. See
// `ui.post` for bringing in the result of another thread.
//
// Building
//
// It needs C++20, the standard library, and the shared library of Nativane, and
// consists of headers only, so any compiler and any flags fit the library.
// -fno-rtti and -fno-exceptions work too. Without exceptions, `signal::get` prints
// the error and ends the program where it would throw: on another thread than
// that of the application, and if a function given to `map` or `combine` has
// failed. All files of a program have to agree on whether there are exceptions.
//
// With MSVC, compile with /utf-8, as text between quotes has to be UTF-8 too.
//
// Widgets of the platform are in headers of their own, <nativane/gtk.hpp>,
// <nativane/win32.hpp> and <nativane/appkit.hpp>.
#ifndef NATIVANE_HPP
#define NATIVANE_HPP

#include "nativane/app.hpp"
#include "nativane/error.hpp"
#include "nativane/generated.hpp"
#include "nativane/node.hpp"
#include "nativane/property.hpp"
#include "nativane/records.hpp"
#include "nativane/signal.hpp"

#undef NATIVANE_TRY
#undef NATIVANE_CATCH
#undef NATIVANE_THROW

#endif
