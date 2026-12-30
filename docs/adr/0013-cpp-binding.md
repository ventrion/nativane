# The C++ binding is headers of C++20 whose handles are plain numbers

The contract is section 10 of the architecture document; the documentation for an application is in `bindings/cpp/include/nativane.hpp`. ADR 0011 and 0012 say what the C ABI does.

## Decisions

**C++20**, for `std::source_location`, without which an error has no line unless every call is a macro, and for concepts, with which a wrong value is an error at the call and not deep inside a header. GCC 14 and 15 are tested. The binding uses nothing of C++23.

**Headers only.** The shared library with its C ABI works with every compiler, standard library and set of flags. A compiled part in C++ would work only with the one it was built with, so every application would have to build it. What does not depend on a type is in functions that are no templates, so a handler adds little more than itself.

| GCC 15 on ARM | C | C++ |
|---|---|---|
| to compile the counter with `-O0` | | 1.0 s |
| the same with `-O2` | 0.07 s | 1.6 s |
| only `nativane.hpp`, of which `<string>`, `<vector>` and `<memory>` are 0.38 s | | 0.43 s |
| the program with `-O2`, stripped | 68 kB | 70 kB |

`std::format` instead of `std::to_string` in the counter makes 3.8 s and 135 kB of it, so the binding and its examples do without. It also does without `<functional>`.

**The callbacks that are passed to C have C++ linkage.** Most are templates, which cannot have C linkage, and the rest do the same. By the standard a pointer to a function with C linkage is another type, which GCC, Clang and MSVC do not tell apart; the compiler of Oracle Developer Studio warns about it, and is not supported.

**A node and `ui` are a number, and nothing else.** So a copy costs nothing and can keep nothing alive. The place for the errors is found the other way round: the library calls its handler for errors with the application of the call that has failed, before that call returns. The handler notes the application for the thread, and the method, which knows its place, reports the error. An alternative was a counted reference to the application in every handle.

**A state is counted**, unlike in Rust (ADR 0010), as copying a value into `[=]` needs no extra line in C++. It has the three objects of ADR 0012. If another thread drops the last copy, the signal is released by a task.

**Records are counted like a state**, so the handle, a derived signal and what the library has for a Table share them, and whichever is last destroys them. A Table therefore goes on to show records whose last handle is gone, instead of reading what is no longer there. They are in one `std::vector`, which `map` hands out as it is: a function that counts or adds up is a loop as over any vector. So a record has to be assignable, not only movable, as others take its place. One that cannot be copied has neither `get` nor `update`, whose function gets a copy, but everything else. `sort_by` takes a member, `&file::name`, a function of one record or a comparison of two, and tells them apart by their parameters. A handle of a node is only a number, so the binding cannot tell that a Table belongs to another application on the same thread, which is an error in Rust, Python and Go. It is no harm: the Table shows the records, and changes of them wait while either application reads them.

**`run` returns what `main` returns, and says on stderr what was wrong.** Section 10 has `run` return the errors. In C++ that would be an exception or an object. An exception that `main` does not catch ends the process with a core dump, for something as harmless as a missing display, and so every program would need a `try`. An object that is not looked at says nothing. `QApplication::exec` and `Gtk::Application::run` return an `int` too, so `return app.run(...)` is what a reader expects. A program that wants the errors passes a `run_error&`, which gets the list and the exception, as functions of `std::filesystem` take a `std::error_code&`.

**An exception may leave every function of the application.** With Qt, one that leaves a slot is [undefined behaviour](https://doc.qt.io/qt-6/exceptionsafety.html). wxWidgets hands it to [`OnExceptionInMainLoop`](https://docs.wxwidgets.org/3.2/overview_exceptions.html), and glibmm to the functions of [`add_exception_handler`](https://github.com/GNOME/glibmm/blob/master/glib/glibmm/exceptionhandler.cc). Here it is one more error for the one handler, which has the place where the function was given to the binding, and the application goes on. An exception from the function that builds the interface ends the start.

**`signal::get` throws if there is no value**: on another thread than that of the application, where the thread of the application may be replacing it at any moment, and if the signal could not be computed, because the function of a `map` or `combine` has thrown the first time, for example. There is no other answer for a type without a default, so without exceptions the program ends. For the same reason `map` and `combine` run no function of the application on another thread, and give a signal without a value.

**`run` refuses to be called in a callback**, before it makes the application. The library would make it, and then refuse both `nva_app_run` and `nva_app_destroy`, so that it would never be released. The binding counts the callbacks that run on each thread.

**`-fno-exceptions` and `-fno-rtti` work** and are tested. Nothing here needs either, and games and embedded programs are built like that. All files of a program have to agree, as with every inline function.

**A value needs no `==`.** Without it every `set` counts as a change, which costs an update that shows nothing new. The binding looks into containers, pairs and tuples for it, since `std::vector<T>` seems to have `==` also where `T` has none, and using it does not compile then.

**Text is what converts to `std::string_view`**, and is UTF-8, as in Dear ImGui and GTK. Qt and wxWidgets have a string type of their own instead, from a time without UTF-8. A signal keeps text as `std::string`, whatever it was given, because a pointer or a `string_view` in it would outlive what it points to. So `ui.state("a")` is a state of `std::string`.

**Conversions are stricter than those of C++.** A `bool` takes only a `bool`, as `visible("false")` would otherwise be true, and a number takes neither a `bool` nor a `char`. Every type of number stands for a `double`, because `size()` is a common one.

**A handler returns nothing, and `update` gets a reference.** `[] { return true; }` looks as if it stopped an event, as in GTK, and `update([](int n) { n += 1; })` changes a copy. Neither compiles.

**A keyword gets a `_`**: `align_self::auto_`, `length::auto_`. Another word would break the rule that no name is replaced.

**`children({a, b})` takes nodes of different kinds**, as every item converts to `nativane::child`. In Rust it takes one kind.

**`content` is a template that the header for the platform completes.** C++ cannot add a method to a class from another header, and a free function would break the chain of calls. Without the header the error of the compiler names it.

**CMake and pkg-config.** CMake is what most projects in C++ use, and pkg-config is how GTK is found, also by Meson. Both are written by hand and have a target of its own for GTK, so that `nativane.hpp` needs none. The file for pkg-config is written during the installation and finds its prefix from the directory that it is in. A prefix with a space is written out in full, as pkgconf 1.7 and 1.8 escape that directory differently.

## On Windows

**MSVC, with the same CMake package.** It is what programs for Windows are built with, and the file for pkg-config would help nobody there. The package names the import library too, and installs the DLL into `bin`. `<nativane/win32.hpp>` needs no component of its own, as it needs nothing but `nativane::nativane`.

**The target compiles with `/utf-8`.** MSVC otherwise takes the text between quotes in the code page of the computer that compiles, and the library then refuses it, or shows other letters. [fmt](https://github.com/fmtlib/fmt/blob/master/CMakeLists.txt) does the same.

**`windows.h` is not included,** not even by the header for an `HWND`. It defines `min`, `max`, `small`, `near` and hundreds more, and a program decides with macros of its own what it wants of it. The type `HWND` is declared as `windows.h` has it. No name of the binding is one of its macros; the test `win32.cpp` includes all of it first.

**The DLL is copied next to the program,** which the documentation shows with two lines of CMake. Windows has nothing like `-rpath`, and a directory in `PATH` is one more thing that can be missing.

**What is printed** is UTF-8, which a console shows as such only after `SetConsoleOutputCP`. The binding does not call that, as it would change the console of the user for good.

## On macOS

**The same CMake package,** which gives the target the name that the library has for itself, `@rpath/libnativane_ffi.dylib`. With that CMake adds the directory of the library to the rpath of a program that it builds, as it does on Linux, so the program runs from its build directory. `cmake --install` takes the rpath out again, and the program that is given to others needs an `INSTALL_RPATH` of its own, such as `@executable_path`. There is no file for pkg-config, which macOS does not have.

**`<nativane/appkit.hpp>` needs no Objective-C,** but fits it: `NSView` is the class there and an unknown type in C++, and both have the same name for the linker, so files of both kinds can be in one program. With `void *` a handler or a window would compile as content.

**AddressSanitizer** finds no leaks there, as the compiler of Apple lacks that part. So `tests/appkit.mm` looks with `__weak` whether a view is gone.

## Consequences

- `[&]` in a handler compiles, and refers to variables that are gone. No library of C++ can notice it, so it is the first rule in the documentation.
- What the handler for errors itself does wrong while it is told of a failed callback or turn is printed by the library, with the name of a function in C and without a line. The library calls it then, and the binding only learns the status.
