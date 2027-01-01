<!-- Generated from the API of Nativane. Do not edit. -->
# Nativane in C++

The API of Nativane for applications in C++20, on Linux with GTK4, and on Windows and macOS with their own controls. [SKILL.md](../SKILL.md) has what holds for every language: the layout rules, and how to look at and operate a running application. `nativane skill install` puts this skill into your project; `cargo install --locked nativane-cli` installs the command.

Contents: [Build with it](#build-with-it), [A whole application](#a-whole-application), [How it works](#how-it-works), [States and signals](#states-and-signals), [Rows that come and go](#rows-that-come-and-go), [Many records](#many-records), [Other threads](#other-threads), [Errors](#errors), [Quitting](#quitting), [Widgets of the platform](#widgets-of-the-platform), [In an application that you have](#in-an-application-that-you-have), [Node kinds](#node-kinds), [Shared properties](#shared-properties), [Other methods](#other-methods), [Enums](#enums).

## Build with it

The binding is headers on a shared library, and each release has both in an archive. [Install Nativane for C++](https://nativane.dev/docs/install-cpp/) has every other way: CMake that fetches it, pkg-config, vcpkg, Conan, and how an application ships. It needs C++20 and CMake 3.21, and on Linux the development files of GTK 4.14 or later (`libgtk-4-dev` on Debian), on Windows Visual Studio 2022 or later with "Desktop development with C++", whose CMake is on `PATH` only in the "Developer PowerShell for VS" (in another shell, use a CMake of its own), on macOS the command line tools of Xcode (`xcode-select --install`).

The `CMakeLists.txt` of the application, next to its `main.cpp`:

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

Get the archive.

On Linux, for an ARM processor with `aarch64` in place of `x86_64`:

```sh
curl -L https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-linux-x86_64.tar.gz | tar xz
```

On macOS, for both processors:

```sh
curl -L https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-macos-universal.tar.gz | tar xz
```

On Windows, in PowerShell:

```powershell
curl.exe -LO https://github.com/ventrion/nativane/releases/download/v0.2.0/nativane-0.2.0-windows-x86_64.zip
Expand-Archive nativane-0.2.0-windows-x86_64.zip .
```

Then build with it, on macOS and Windows with the name of the directory there. The archive for Linux needs glibc 2.39 or later, as in Ubuntu 24.04, Debian 13 and Fedora 40.

```sh
cmake -B build -DCMAKE_PREFIX_PATH=$PWD/nativane-0.2.0-linux-x86_64
cmake --build build
```

This is an alpha: a new version may break an application.

Start the application, here with the inspection switched on, which the library has by default:

```sh
NATIVANE_INSPECT=1 ./build/notes
```

```powershell
$env:NATIVANE_INSPECT = 1
.\build\Release\notes.exe
```

For what is not released yet, use a checkout of the repository, here in `../nativane`. Install the library from it once, with Rust 1.92 or later, and build:

```sh
# The library of Nativane, installed from the checkout into a directory.
(cd ../nativane && cargo build -p nativane-ffi)
cmake -S ../nativane/bindings/cpp -B build-nativane \
    -DNATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.so"
cmake --install build-nativane --prefix "$PWD/nativane-installed"
# The application, which finds it there.
cmake -B build -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
cmake --build build
```

The same on macOS, where the library has another ending:

```sh
(cd ../nativane && cargo build -p nativane-ffi)
cmake -S ../nativane/bindings/cpp -B build-nativane \
    -DNATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.dylib"
cmake --install build-nativane --prefix "$PWD/nativane-installed"
cmake -B build -DCMAKE_PREFIX_PATH="$PWD/nativane-installed"
cmake --build build
```

And on Windows, in PowerShell:

```powershell
# The library of Nativane, installed from the checkout into a directory.
cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
cmake -S ..\nativane\bindings\cpp -B build-nativane `
    "-DNATIVANE_LIBRARY=$PWD\..\nativane\target\debug\nativane_ffi.dll"
cmake --install build-nativane --prefix "$PWD\nativane-installed"
# The application, which finds it there.
cmake -B build "-DCMAKE_PREFIX_PATH=$PWD\nativane-installed"
cmake --build build --config Release
```

On Linux, pkg-config finds an installed library as `nativane`, and `nativane-gtk` with the header for widgets of GTK.

On Windows, a program has the library next to it or in a directory of `PATH`. Text is UTF-8 there too: the target `nativane::nativane` compiles with `/utf-8`. Paths, as those of the dialogs for files, are UTF-8 as well, so open one as `std::filesystem::path(std::u8string(path.begin(), path.end()))`, because a stream reads a `std::string` in the code page of Windows. `add_executable(notes WIN32 main.cpp)` with `target_link_options(notes PRIVATE /ENTRY:mainCRTStartup)` makes a program without a console, where printed errors are lost.

On macOS, CMake gives the program an rpath to the library, so it runs from `build`. For others, put `libnativane_ffi.dylib` next to the program, set `INSTALL_RPATH` to `@executable_path` for the target and use `cmake --install`. `run` has to be called on the first thread of the process, as from `main`; on another it is an error. Command and Q asks every window to close, as the user does with its button. A program that is no application bundle has a place in the Dock and a menu bar too, with the name of its file; `NATIVANE_BACKGROUND=1` keeps its windows behind those of others and gives the application a clipboard of its own, so that it neither reads nor changes that of the user, for tests.

## A whole application

A list of tasks: Enter or the button adds one, a check box ticks it off, a button removes it, a label counts the open ones, and a filter hides those that are done.

```cpp
#include <nativane.hpp>

#include <algorithm>
#include <map>
#include <string>

namespace {

// Whether each task is done, by its number.
using tasks_by_number = std::map<int, bool>;

std::string trimmed(const std::string& text)
{
    const auto first = text.find_first_not_of(" \t");
    if (first == std::string::npos)
        return {};
    return text.substr(first, text.find_last_not_of(" \t") - first + 1);
}

// One row of the list. What removes it takes its data out of the state too.
nativane::row task_row(nativane::ui ui, int number, const std::string& title,
    nativane::state<tasks_by_number> tasks, nativane::state<bool> is_open_only)
{
    const std::string suffix = std::to_string(number);
    auto row = ui.row().id("task-" + suffix).gap(8).align(nativane::align::center);
    return row
        .visible(is_open_only.combine(tasks,
            [number](bool open_only, const tasks_by_number& all) {
                const auto task = all.find(number);
                return !(open_only && task != all.end() && task->second);
            }))
        .child(ui.checkbox()
                   .id("done-" + suffix)
                   .text(title)
                   .grow(1)
                   .on_change([=](bool is_done) {
                       tasks.update([=](tasks_by_number& all) { all[number] = is_done; });
                   }))
        .child(ui.button().id("remove-" + suffix).text("Remove").on_click([=] {
            tasks.update([=](tasks_by_number& all) { all.erase(number); });
            row.destroy();
        }));
}

void build(nativane::ui ui)
{
    auto made = ui.state(0);
    auto tasks = ui.state(tasks_by_number{});
    auto draft = ui.state(std::string{});
    auto is_open_only = ui.state(false);

    auto list = ui.column().id("list").gap(4).align(nativane::align::stretch);
    auto input = ui.text_input()
                     .id("new")
                     .accessible_label("New task")
                     .placeholder("What is to do?")
                     .grow(1)
                     .value(draft)
                     .on_change([=](const std::string& text) { draft.set(text); })
                     .focus();

    // The same for Enter in the input and for the button.
    auto add = [=] {
        const std::string title = trimmed(draft.get());
        if (title.empty())
            return;
        const int number = made.get() + 1;
        made.set(number);
        tasks.update([=](tasks_by_number& all) { all[number] = false; });
        list.child(task_row(ui, number, title, tasks, is_open_only));
        draft.set("");
        input.focus();
    };
    input.on_submit(add);

    auto open = tasks.map([](const tasks_by_number& all) {
        return std::count_if(all.begin(), all.end(), [](const auto& task) { return !task.second; });
    });

    ui.window().id("main").title("Tasks").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(nativane::align::stretch)
            .child(ui.row().gap(8).child(input).child(
                ui.button()
                    .id("add")
                    .text("Add")
                    .enabled(draft.map(
                        [](const std::string& text) { return !trimmed(text).empty(); }))
                    .on_click(add)))
            .child(list)
            .child(ui.row()
                       .gap(8)
                       .align(nativane::align::center)
                       .child(ui.label().id("count").grow(1).text(
                           open.map([](auto count) { return std::to_string(count) + " open"; })))
                       .child(ui.checkbox()
                                  .id("open-only")
                                  .text("Open only")
                                  .on_change([=](bool is_on) { is_open_only.set(is_on); }))));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.Tasks").run(build);
}
```

## How it works

- `nativane::app(id)` takes an id with at least two parts, such as `org.example.Notes`. `run` calls the function that builds the interface, shows it, and returns the exit status for `main` when the last window has closed.
- `ui` makes everything: a method for each kind of node, `state`, `records` for a table, `post` and `quit`.
- A property takes a value, or a state or signal that it follows: that is `const property<T> &` in the signatures.
- A node is a handle with a method for each property and event. Each returns the handle, so calls can be chained, and the same call changes the node later: `label.text("Done")`. A handle has no default constructor: one that comes later goes into a `std::optional`, and a `std::map` of handles takes them with `insert_or_assign` and gives them with `at`, not with `[]`.
- `ui`, nodes, signals and states are small handles that are copied. **Capture them by value, `[=]`, never `[&]`**: a handler runs when the function that built the interface has long returned.
- A window takes one child, usually a column. A node is shown only once it is in a window.
- A function that makes a part of an interface returns the type of the node, or `nativane::child`.
- A number is a length in logical pixels, and equal insets on all sides. `nativane::insets{top, right, bottom, left}` sets each side, and `nativane::length::auto_` is no fixed size.
- A name that is a keyword of C++ gets a `_` after it: `nativane::align_self::auto_`.
- A handler replaces the one set before.
- A number is not a text: `std::to_string(n)`.

## States and signals

`ui.state(value)` makes a `nativane::state<T>`, which `set` and `update` change and `get` reads. The function of `update` gets a copy of the value by reference and returns nothing. `map` and `combine` derive a `nativane::signal<T>`, which is read only. A derived signal is computed again only when one of its inputs changes. So it is an error if its function reads another state, signal or records with `get`: name each with `combine`, as in `a.combine(b, f).combine(c, g)`. A `state` is a `signal` too, and every signal has `get`. A property that is given a state or a signal follows it; a property that is given a value stops following. `get` returns a copy, and two calls give two: keep one in a variable before you take its `begin()` and `end()`.

State goes one way. A control that the user changes, such as a text input, check box, select or slider, and that follows a state needs `on_change` to set it, or what the user enters is undone. The values of a node cannot be read back from it: what the program needs later is in a state.

```cpp
auto name = ui.state(std::string{});
auto is_accepted = ui.state(false);

// Derived signals are computed, not set. `map` has one input, `combine` two.
auto greeting = name.map([](const std::string& text) { return "Hello, " + text; });
auto is_complete = name.combine(is_accepted,
    [](const std::string& text, bool accepted) { return !text.empty() && accepted; });

auto input = ui.text_input().accessible_label("Name").value(name).on_change(
    [=](const std::string& text) { name.set(text); });
auto terms = ui.checkbox()
                 .text("I accept the terms")
                 .checked(is_accepted)
                 .on_change([=](bool is_checked) { is_accepted.set(is_checked); });
auto clear = ui.button().text("Clear").on_click([=] {
    name.set("");
    // `update` gets a copy of the value to change.
    is_accepted.update([](bool& accepted) { accepted = false; });
});
// Capture by value: `[=]`, never `[&]`.
auto greet = ui.button().text("Greet").enabled(is_complete).on_click([=] {
    std::cout << "complete: " << is_complete.get() << ", " << name.get() << '\n';
});
auto column = ui.column()
                  .child(input)
                  .child(terms)
                  .child(ui.label().text(greeting))
                  .child(clear)
                  .child(greet);
```

## Rows that come and go

A few entries are a column that gets a row for each, made in a handler and removed with `destroy`; for many there are [records](#many-records). Keep the data of all rows in one state, with an id for each, as `tasks_by_number` above; what removes a row changes the state and destroys the row.

```cpp
auto list = ui.column().gap(4);
auto first = ui.label().text("First");
auto second = ui.label().text("Second");
list.children({first, second});
list.insert(0, ui.label().text("Before the first"));
// Takes a node out. It keeps its state and can be a child again.
second.detach();
list.child(second);
// Destroys a node: using it again is an error.
first.destroy();
// Destroys all children.
list.clear();
```

## Many records

A [table](#table) shows texts of 100,000 items as easily as of ten: it asks only for those in view. The items are `nativane::records<T>`, made by `ui.records(items, key)`; `items` is any range, and `key` returns a text that belongs to one item alone, such as a path, or points to the `std::string` member that has it. Everything about one of them uses this key, never a position. A change copies only the item that it is about, so do not keep such a list in a state.

The function of `records(files, ...)` returns the texts of one record, one for each column, in a `std::vector` or `std::array`. It only computes: it changes nothing. If it uses something else, such as a unit that the user chooses, call `records` again when that changes; selection and position stay.

```cpp
auto files = ui.records(read_folder(), [](const file& f) { return f.path; });
auto chosen = ui.state(std::vector<std::string>{});

auto table = ui.table().grow(1)
    .child(ui.table_column().text("Name").grow(1)
               .on_click([=] { files.sort_by(&file::name); }))
    .child(ui.table_column().text("Size").width(90).text_align(nativane::text_align::end)
               .on_click([=] { files.sort_by(&file::size); }))
    .records(files, [](const file& f) {
        return std::vector{f.name, std::to_string(f.size) + " kB"};
    })
    .on_change([=](const std::vector<std::string>& keys) { chosen.set(keys); })
    .on_submit([=] { open(chosen.get()); });

// It follows the selection and the records.
auto total = ui.label().text(
    files.selected(chosen).map([](const std::vector<file>& found) {
        int size = 0;
        for (const file& f : found)
            size += f.size;
        return std::to_string(size) + " kB selected";
    }));

files.update("src/main.rs", [](file& f) { f.size = 14; });
```

| Method | What it does |
|---|---|
| `get(key)` | A copy of the record, in a `std::optional`. |
| `put(record)` | Replaces the one with the same key, or adds it at the end. |
| `insert(index, record)` | Adds it at this place. |
| `update(key, [](T& record) { ... })` | Changes one in place, and returns whether there was one. The key stays the same. |
| `remove(key)` | Takes it out, and returns whether there was one. |
| `sort_by(by)` | Sorts them by a member, `&file::name`, by what a function of one record returns, or with a function of two that says whether the first comes before the second. Records that come later are not sorted in. |
| `keep_sorted(column, by)` | A click on the header of the column sorts them by `by`, which is as for `sort_by`, and they stay sorted, see below. |
| `set(records)` | Replaces all, by those of any range. |
| `all()` | A copy of all of them, a `std::vector<T>` in their order, as to save them. |
| `map([](const std::vector<T>& records) { ... })` | A signal of all of them, for example for their number. |
| `selected(keys)` | A signal of the records with the keys of another signal, a `std::vector<T>` in their order. What is gone is not in it. |

`records<T>` is a small handle like a state, to be captured by value. The records live as long as a copy, a signal or a table needs them, so a table goes on to show them without one. A type that can only be moved works too, without `get`, `selected` and `update`, which copy.

Two records with the same key, or an empty key, are an error, which changes nothing, and so is an `update` of a record that was replaced while its function ran. `get`, `update` and `remove` of a key that is gone do nothing. If the function for the texts throws, or returns another number of them, the rows stay empty and the handler of `app::on_error` learns of it. `insert` and `remove` move every record after theirs, so take many out with one `set` of those that stay.

**Kept sorted.** Call `keep_sorted` once for each column. The first one named sorts at the start; a click on another sorts by that, a second click on the same one reverses, and the arrow shows it. Equal records keep their order, also reversed, the selection stays with its records, and the column's own click handler runs after the sort. A new, changed or replaced record goes to its place, so `sort_by` and `insert` are errors from then on. Do not sort by hand.

A [List](#list) shows the same records as rows of nodes:

```cpp
auto tasks = ui.records(read_tasks(), &task::key);
auto open = tasks.map([](const std::vector<task>& all) {
    return std::to_string(std::ranges::count(all, false, &task::is_done)) + " open";
});

auto list = ui.list().row_height(30).height(200);
// The row is built once. What may change is bound to the signal of the record.
list.records(tasks, [=](nativane::signal<task> item) {
    return ui.row()
        .child(ui.checkbox()
            .text(item.map([](const task& t) { return t.title; }))
            .checked(item.map([](const task& t) { return t.is_done; }))
            .on_change([=](bool on) {
                tasks.update(item.get().key, [=](task& t) { t.is_done = on; });
            }))
        .child(ui.button().text("Remove").on_click([=] {
            tasks.remove(item.get().key);
        }));
});

tasks.put({"3", "Water the plants"});
tasks.sort_by(&task::title);
list.scroll_to("3");
```

## Menus and shortcuts

The menu bar and its items are described under [Menu](#menu) and [MenuItem](#menuitem).

`context_menu` gives any node that is in a container a Menu of its own, which opens with the right button; the [Table](#table) has an example. It is no child of the node, goes with it, and needs no `text`. Its items are those of the bar, but a shortcut there is only shown.

A shortcut is a text such as `"Ctrl+Shift+S"`: `Ctrl` (Command on macOS), `Alt` and `Shift`, then a letter, a digit, `Plus`, `Minus`, `F1` to `F12`, `Delete`, `Enter`, an arrow (`Up`, `Down`, `Left`, `Right`), `Home`, `End`, `PageUp` or `PageDown`. A letter, a digit, `Plus` and `Minus` need `Ctrl`. Those of text fields, such as `Ctrl+C`, and `Ctrl+Q` belong to the roles and are an error here. The control with the focus comes first, so `Delete` deletes a character while the user types in a TextInput. On the web there are no menus and no shortcuts, and the same program runs without them.

## The clipboard

`ui.copy_text("…")` puts a text on the clipboard, for a button "Copy link", and `ui.paste_text(function)` reads the one that is there. Text fields copy and paste by themselves. The function runs once and never inside the call: many platforms answer later, and some ask the user before a program may read. It gets an empty text if there is none or the platform refuses. The handler of `app::on_error` is told why, if the platform says it. Each line break is `\n`. On Linux a text that was copied is gone when the application ends, unless the desktop has a clipboard manager, as the large ones do.

```cpp
auto copy = ui.button().text("Copy link").on_click(
    [=] { ui.copy_text("https://nativane.dev"); });
auto address = ui.state("");
auto paste = ui.button().text("Paste address").on_click([=] {
    // Runs later, once. Without a text, or if the user refuses, it is empty.
    ui.paste_text([=](const std::string& text) {
        if (!text.empty())
            address.set(text);
    });
});
```

## Other threads

Only `ui.post` and `ui.quit` may be called on another thread; `set` changes nothing there and `get` throws. `post` runs a function on the thread of the application, in its next turn. It returns false once the application has ended, as when its last window has closed; to tell a thread that waits or posts seldom, set a `std::atomic<bool>` or request a stop in `on_closed` of the window. A handler that waits or computes for long stops the whole interface, so do that in a thread. However much is posted, the window goes on to react, but the functions run later and later. So report at most as often as the screen changes, about 60 times in a second, and the last state instead of every step.

```cpp
auto status = ui.state(std::string{"Loading ..."});
ui.label().text(status);
std::thread download([=] {
    // `post` runs the function on the thread of the application. It
    // returns false once that has ended: then stop working.
    ui.post([=] { status.set("Done"); });
});
```

## Errors

No method of a node or state throws because it was used wrongly. Wrong calls are collected with file, line and method. Those of the build function are in the `nativane::run_error` that `run` fills, or printed by `run`, and nothing is shown. Later ones go to the handler of `app::on_error`, or to stderr, and the application goes on; so does an exception that leaves a handler.

```cpp
// Two wrong calls: the use of a destroyed node, and a value out of range.
const auto build = [](nativane::ui ui) {
    auto gone = ui.label();
    gone.destroy();
    gone.text("too late");
    ui.window().child(ui.column().gap(-1));
};
nativane::app app("dev.nativane.Notes");
// Gets the errors that arise after the interface was built.
app.on_error([](const nativane::error& error) { std::cerr << error.what() << '\n'; });
nativane::run_error result;
// `status` is the exit status for `main`.
const int status = app.run(build, result);
// All wrong calls of the build function: nothing was shown.
for (const nativane::error& error : result.errors())
    std::cerr << error.what() << '\n';
```

## Quitting

The application ends when its last window closes. `ui.quit()` closes all windows without asking `on_close_requested`. It does not wait for posted functions, which then do not run; to end after them, post a function that quits:

```cpp
auto quit = ui.button().text("Quit").on_click([=] { ui.quit(); });
```

`window.close()` closes one window, without asking. To ask before the user closes a window, give it `on_close_requested`, as in the example of [window](#window). A MenuItem with the role "quit" asks each window in the same way.

## Widgets of the platform

For a chart, a rating or a diagram with parts that the user chooses, take [the canvas](https://nativane.dev/docs/canvas/), the extension `nativane-canvas`. What else no kind of node offers, such as a video, is a widget of the platform in a `native_host`. Before you write a control that draws itself, read [A control of your own](own-control-cpp.md): it has the code for each platform, with keys, focus, a name for screen readers, dark colours and animation. [Show 3D](https://github.com/ventrion/nativane/blob/main/docs/guides/3d.md) has the graphics card draw, with OpenGL, Direct3D or Metal.

On Linux it is one of GTK. Include `<nativane/gtk.hpp>`, find the component with `find_package(nativane REQUIRED COMPONENTS gtk)` and link `nativane::gtk`. `content` takes a `GtkWidget *`; with gtkmm, pass `widget.gobj()`. The example is under [NativeHost](#nativehost).

On Windows it is a window, given by its `HWND`. Include `<nativane/win32.hpp>`, whose `nativane::win32::control` makes one of the controls that Windows has:

```cpp
// With <windows.h> and <nativane/win32.hpp>: the class of the control, its text,
// its styles, and its natural size.
HWND calendar = nativane::win32::control(ui, "SysMonthCal32", "", WS_TABSTOP, 230, 165);
auto host = ui.native_host().accessible_label("Calendar").content(calendar);
```

An `HWND` of any other origin is a child window of the thread of the application whose parent is `HWND_MESSAGE`. It belongs to the application, which destroys it once the host has let it go. What a control tells its parent, such as `WM_NOTIFY`, comes back to the control with `OCM__BASE` added to the number of the message, where a procedure set with `SetWindowSubclass` gets it.

On macOS it is a view of AppKit. Include `<nativane/appkit.hpp>` in a file of Objective-C++, with the ending `.mm`, and link `"-framework AppKit"` (in CMake with `project(notes LANGUAGES CXX OBJCXX)`):

```objc++
// In a file with the ending .mm, with <AppKit/AppKit.h> and <nativane/appkit.hpp>.
NSDatePicker* calendar = [[NSDatePicker alloc] init];
calendar.datePickerStyle = NSDatePickerStyleClockAndCalendar;
calendar.datePickerElements = NSDatePickerElementFlagYearMonthDay;
auto host = ui.native_host().accessible_label("Calendar").content(calendar);
```

Any `NSView` that is in no other view will do. The host retains it, so compile with `-fobjc-arc` and there is nothing to release. Its natural size is what AppKit knows of it, and otherwise the size that it has when it comes, so a view that only draws is made with a frame, or the node gets a width and a height. Its target and action are Objective-C: a target that holds a `nativane::state` brings a value into the interface.

## In an application that you have

A program with windows and a loop of its own takes one page or panel from Nativane: `start` in place of `run` builds the interface and returns, and `widget` of a `window` goes where any widget of the platform goes. With GTK4 it is a `GtkWidget *`, from `<nativane/gtk.hpp>`:

```cpp
/// Adds the page that Nativane shows.
nativane::running add_appearance(GtkStack* pages)
{
    return nativane::app("dev.nativane.Embedded").start([=](nativane::ui ui) {
        auto window = appearance(ui);
        gtk_stack_add_titled(pages, window.widget(), "appearance", "Appearance");
    });
}
```

`start` returns a `nativane::running`, which can be moved. **Its end ends the page**, so keep it for as long as the page is to be there, or call `detach`. The page also ends with the window around it: `on_closed` runs in both cases. A program that ends its loop itself calls `quit` before, or lets go of the handle. If the interface could not be built, the handle is empty, and the error is on stderr, or in the `run_error` that `start` was given.

You get no reference to the widget: it is held by the container that you put it into. If you keep one, the page stays when its window goes. The widget asks for the size of its content, and has the background and the fonts of its place; Tab goes in and out. Dialogs open over the window around it. Menus of the `window` are not shown, but context menus are.

On Windows it is an `HWND` for `SetParent`, from `<nativane/win32.hpp>`. The program gives it its place, and asks `nativane::win32::sizes` what the content needs, as Windows asks no window for its size:

```cpp
/// Adds the page that Nativane shows.
nativane::running add_appearance(HWND window)
{
    return nativane::app("dev.nativane.Embedded").start([=](nativane::ui ui) {
        page = appearance(ui).widget();
        SetParent(page, window);
    });
}

/// Gives the list its place, and the pages theirs: in `WM_SIZE`, and in a `WM_NOTIFY` with
/// `NVA_WIN32_SIZE_CHANGED`, when the page needs another size than before.
void arrange(HWND window)
{
    RECT area{};
    GetClientRect(window, &area);
    const int side = 160 * static_cast<int>(GetDpiForWindow(window)) / 96;
    MoveWindow(list, 0, 0, side, area.bottom, TRUE);
    // What does not fit is cut off, so the page is never lower than it has to be.
    const int width = area.right - side;
    const int height =
        std::max<int>(area.bottom, nativane::win32::sizes(page, width).least_height);
    for (const HWND one : {general, page})
        MoveWindow(one, side, 0, width, height, TRUE);
}
```

A window has no references: the page closes with the window around it, or with `DestroyWindow`. Tab goes in and out if the loop calls `IsDialogMessage` for the window around, and has the page at its place in the Z order, which is the first after `SetParent`; without that call it goes around in the page. The background is the colour with which the window around erases its own, and where that is dark the page is, too. The font is that of the user. Call `start` with the awareness of the scale that the window around was made with, or `SetParent` fails.

On macOS it is an `NSView *`, from `<nativane/appkit.hpp>`, for constraints or a frame, here in Objective-C++:

```objc++
/// Adds the page that Nativane shows, to the right of the list.
nativane::running add_appearance(NSView* content, NSView* list)
{
    return nativane::app("dev.nativane.Embedded").start([=](nativane::ui ui) {
        NSView* const view = appearance(ui).widget();
        [content addSubview:view];
        arrange(content, list, view);
    });
}
```

With constraints the page is as high as its width needs, and the window gets no smaller than the page needs. With frames the program asks `intrinsicContentSize`. Tab goes in and out by `nextKeyView`, or by the places if the window finds its order itself. The page also closes when `NSApplication` terminates; a program that ends its loop with `stop` calls `quit` before. Dialogs are sheets, of which a window shows one at a time. Create your own subclass of `NSApplication`, if you have one, before you call `start`.

## Node kinds

The kinds are `Window`, `Dialog`, `Message`, `OpenDialog`, `SaveDialog`, `Column`, `Row`, `Grid`, `ScrollView`, `Tabs`, `Tab`, `Label`, `Button`, `TextInput`, `TextArea`, `Checkbox`, `Toggle`, `Slider`, `ProgressBar`, `Image`, `Select`, `RadioGroup`, `Table`, `TableColumn`, `Separator`, `Menu`, `MenuItem`, `List`, `NativeHost`; in C++ their types and methods are in snake_case. Each method returns the handle.

### Window

A top-level window of the application.

`width` and `height` are the first size of its content, not a limit: a window is never smaller than its content needs, it grows when content is added, and the user can resize it. It takes one child, usually a Column, and any number of Menus besides. Without a handler for `on_close_requested` it closes when the user asks; with one it stays open until the handler calls `close`. The application ends when its last window closes.

`ui.window()` makes one, a `nativane::window`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(const property<std::string>& title)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `width(const property<nativane::length>& width)` | `length::auto_` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(const property<nativane::length>& height)` | `length::auto_` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_close_requested(handler)` | `void()` | The user asked to close the window; with a handler the window stays open. |
| `on_closed(handler)` | `void()` | The window was closed. |

[Other methods](#other-methods): `child(node)`, `close()`.

```cpp
auto window = ui.window().id("settings").title("Settings").width(320);
auto is_asked = ui.state(false);
window
    .child(ui.column().padding(16).child(
        ui.label().text("Close the window again to leave.").visible(is_asked)))
    // With this handler the window stays open until `close` is called.
    .on_close_requested([=] {
        if (is_asked.get())
            window.close();
        is_asked.set(true);
    })
    // Runs when the window is closed. The application ends with its last one.
    .on_closed([] { std::cout << "closed\n"; });
```

### Dialog

A small window over another one, which the user cannot operate meanwhile.

Ask for anything with a Dialog: give it one child and `open` it over the window, its owner, which the user cannot operate meanwhile. What follows belongs into the handlers of its buttons, which call `close`. A Button with `primary` is the one that Enter presses. It closes on request as a Window does, so `on_close_requested` decides if it has a handler.

On macOS it has no title bar: its title is a line above its child.

`ui.dialog()` makes one, a `nativane::dialog`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(const property<std::string>& title)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `width(const property<nativane::length>& width)` | `length::auto_` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(const property<nativane::length>& height)` | `length::auto_` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_close_requested(handler)` | `void()` | The user asked to close the window; with a handler the window stays open. |
| `on_closed(handler)` | `void()` | The window was closed. |

[Other methods](#other-methods): `child(node)`, `open(window)`, `close()`.

```cpp
auto name = ui.state("notes.txt");
auto rename = [=] {
    auto text = ui.state(name.get());
    auto dialog = ui.dialog().title("Rename");
    auto cancel = ui.button().text("Cancel").on_click([=] { dialog.close(); });
    // Enter presses it, also in the text input.
    auto confirm = ui.button().text("Rename").primary(true).on_click([=] {
        name.set(text.get());
        dialog.close();
    });
    dialog.child(ui.column()
            .padding(16)
            .gap(12)
            .align(nativane::align::stretch)
            .child(ui.text_input().accessible_label("Name").value(text).on_change(
                [=](const std::string& value) { text.set(value); }))
            .child(ui.row()
                    .gap(8)
                    .justify(nativane::justify::end)
                    .children({cancel, confirm})));
    // Returns at once. Until the dialog is closed, the user cannot operate `window`.
    dialog.open(window);
};
auto button = ui.button().id("rename").text("Rename").on_click(rename);
```

### Message

A question to the user, or something to tell, in the platform's own form, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

Ask a question with up to three answers, or tell something, with a Message, which `open` shows over a window. The button that confirms is always there, and an empty text for it is "OK"; `reject` and `cancel` are there if they have a text. It is answered once: the handler of the first answer runs, and then the Message is destroyed. Enter confirms, and Escape cancels if there is `cancel`. There is no call that waits for the answer: it would stop the interface.

`ui.message()` makes one, a `nativane::message`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(const property<std::string>& title)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `text(const property<std::string>& text)` | `""` | Text the node shows. |
| `confirm(const property<std::string>& confirm)` | `"OK"` | Text of the button that confirms, which is always there: an empty text is "OK". |
| `reject(const property<std::string>& reject)` | `""` | Text of the button that says no, such as "Don't save"; empty means that there is none. |
| `cancel(const property<std::string>& cancel)` | `""` | Text of the button that leaves everything as it is; empty means that there is none. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `void()` | The user confirmed, with the button or with Enter, or chose files or a place for one. |
| `on_reject(handler)` | `void()` | The user chose the button that says no. |
| `on_cancel(handler)` | `void()` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(window)`, `destroy()`.

```cpp
window.on_close_requested([=] {
    ui.message()
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save")
        .on_confirm([=] {
            save();
            window.close();
        })
        .reject("Don't save")
        .on_reject([=] { window.close(); })
        // Without a handler, all stays as it is.
        .cancel("Cancel")
        // Returns at once: what follows the answer is in the handlers.
        .open(window);
});
```

### OpenDialog

The platform's dialog in which the user chooses files or folders that there are, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

`open` shows it over a window. The handler of `on_confirm` gets full paths; reading and writing is up to the application. `on_cancel` runs for everything else that ends the dialog on the user's side. It is answered once, and the node is destroyed after the handler. With `extensions` only files that end in one of them are offered, and without any, all are.

`ui.open_dialog()` makes one, a `nativane::open_dialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(const property<std::string>& title)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `extensions(const property<std::vector<std::string>>& extensions)` | none | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `multiple(const property<bool>& multiple)` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |
| `folder(const property<bool>& folder)` | `false` | Whether the user chooses folders instead of files; `extensions` has no meaning then. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `void(std::vector<std::string>)` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `paths`: The full path of each file or folder that was chosen, at least one. |
| `on_cancel(handler)` | `void()` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(window)`, `destroy()`.

```cpp
auto open = [=] {
    ui.open_dialog()
        .extensions({"txt", "md"})
        .multiple(true)
        // Runs only if the user has chosen something, so `paths` has at least one.
        .on_confirm([=](const std::vector<std::string> &paths) {
            for (const auto &path : paths) {
                load(path);
            }
        })
        // Returns at once: the platform shows its dialog after this turn.
        .open(window);
};
auto button = ui.button().id("open").text("Open…").on_click(open);
```

### SaveDialog

The platform's dialog in which the user says where a file goes and what it is called, over a window that cannot be operated meanwhile. It writes nothing. The first answer destroys it, after its handler.

`open` shows it over a window. The handler of `on_confirm` gets the full path; writing is up to the application. It asks before it replaces a file, so the application does not ask again. `file_name` is a name alone, without a folder. It is answered once, and the node is destroyed after the handler.

`ui.save_dialog()` makes one, a `nativane::save_dialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(const property<std::string>& title)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `extensions(const property<std::vector<std::string>>& extensions)` | none | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `file_name(const property<std::string>& file_name)` | `""` | The name that the file has if the user gives no other: a name alone, without a folder. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `void(std::string)` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `path`: The full path of the file, which need not exist. The user has agreed to replace it if it does. |
| `on_cancel(handler)` | `void()` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(window)`, `destroy()`.

```cpp
auto save_as = [=] {
    ui.save_dialog()
        .file_name("notes.txt")
        .extensions({"txt"})
        .on_confirm([=](const std::string &path) {
            // The platform has asked already whether to replace a file.
            save(path);
            window.close();
        })
        // Without a handler for `cancel`, all stays as it is.
        .open(window);
};
window.on_close_requested([=] {
    ui.message()
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save…")
        .on_confirm(save_as)
        .reject("Don't save")
        .on_reject([=] { window.close(); })
        .cancel("Cancel")
        .open(window);
});
```

### Column

Lays out its children from top to bottom.

`gap` is the space between its children and `padding` that around them, in logical pixels. `align` is `start` by default, so children keep their natural size: set it to `stretch` where fields, rows and buttons should fill the width. Give `grow` 1 to the child that takes the rest of the height. A child that is hidden with `visible` false takes no space and no gap.

`ui.column()` makes one, a `nativane::column`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(const property<double>& gap)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(const property<nativane::insets>& padding)` | `0` on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `align(const property<nativane::align>& align)` | `align::start` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `justify(const property<nativane::justify>& justify)` | `justify::start` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children({first, second})`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto name = ui.text_input();
auto column = ui.column()
                  .padding(16)
                  .gap(8)
                  .align(nativane::align::stretch)
                  .justify(nativane::justify::center)
                  // The text of the label is the name of the field, also for
                  // screen readers.
                  .child(ui.label().text("Name").names(name))
                  .child(name)
                  // One node can leave the `align` of its container.
                  .child(ui.button().text("Save").align_self(nativane::align_self::end));
```

### Row

Lays out its children from left to right.

`gap` is the space between its children and `padding` that around them, in logical pixels. Give `grow` 1 to the child that takes the rest, such as the TextInput next to a Button. `grow` and `justify` do nothing in a Row that is only as wide as its children, as it has no free space: stretch the Row. A child that is hidden with `visible` false takes no space and no gap.

`ui.row()` makes one, a `nativane::row`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(const property<double>& gap)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(const property<nativane::insets>& padding)` | `0` on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `align(const property<nativane::align>& align)` | `align::start` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `justify(const property<nativane::justify>& justify)` | `justify::start` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children({first, second})`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto row = ui.row()
               .gap(8)
               .align(nativane::align::center)
               .child(ui.text_input().accessible_label("Search").grow(1))
               .child(ui.button().text("Find"));
```

### Grid

Lays out its children in rows and columns, which they fill row by row. A column that has a child with `grow` takes the rest of the width.

Its rows have `columns` cells each, and an invisible child takes none. A column is as wide as its widest child, unless one of them has `grow`: then it takes a share of the rest of the width. A form is a Grid of two columns, a Label and its field by turns, with `grow` 1 on the fields. `column_span` lets a child take several columns of its row, and has no effect outside a Grid. A ScrollView in a Grid needs a `height` or `max_height` to scroll.

`ui.grid()` makes one, a `nativane::grid`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `columns(const property<double>& columns)` | `1` | How many columns the Grid has. The whole part counts, and no more than 1,000. Smallest: `1`. |
| `gap(const property<double>& gap)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(const property<nativane::insets>& padding)` | `0` on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `align(const property<nativane::align>& align)` | `align::start` | Placement of the children on the cross axis; in a Grid, of each child in its row. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children({first, second})`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto news = ui.state(false);
// Cells are filled row by row. The column of the fields has `grow` and takes
// the rest of the width, that of the labels is as wide as the widest.
auto name = ui.text_input(), city = ui.text_input();
auto form = ui.grid()
                .columns(2)
                .gap(8)
                .padding(16)
                .align(nativane::align::center)
                .child(ui.label().text("Name").names(name))
                .child(name.grow(1))
                .child(ui.label().text("City").names(city))
                .child(city.grow(1))
                // Takes both columns of a row of its own, and makes neither wider.
                .child(ui.checkbox()
                           .text("Send me news")
                           .checked(news)
                           .on_change([news](bool is_checked) { news.set(is_checked); })
                           .column_span(2));
```

### ScrollView

Shows one child, which may be larger than the view, and lets the user scroll it.

Put what may not fit into a ScrollView: it takes one child, usually a Column, and scrolls along its `axis`. Let it fill its container in the direction in which it scrolls, with `grow` 1 along that direction or `align` `stretch` across it, or give it a `height`; the containers around it fill theirs in the same way. Then it takes what the others leave, at least 100 pixels, and else it is as large as its content. `scroll_into_view` shows a node.

`ui.scroll_view()` makes one, a `nativane::scroll_view`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `axis(const property<nativane::scroll_axis>& axis)` | `scroll_axis::vertical` | Direction in which the content scrolls; in the other one it fills the view. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto lines = ui.column();
// Lower than its content, it scrolls. With `grow` it takes the room there is.
auto log = ui.scroll_view().id("log").height(200).child(lines);
auto add = ui.button().text("Add a line").on_click([=] {
    auto line = ui.label().text("One more");
    lines.child(line);
    // Shows the new line, also if the user has scrolled up.
    line.scroll_into_view();
});
auto column = ui.column().align(nativane::align::stretch).child(log).child(add);
```

### Tabs

Shows one of several pages, and a row of tabs with which the user chooses another. Without a `value` that names one, it is the first.

`value` names the page that is shown, by its `key`, or by its text if it has none; an empty or unknown one shows the first visible page. `on_change` comes when the user has chosen another page. All pages exist at once and keep their state, but what is on a page that is not shown counts as hidden. The Tabs are as large as the largest page, so put a long page into a ScrollView.

`ui.tabs()` makes one, a `nativane::tabs`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `value(const property<std::string>& value)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `void(std::string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `child(node)`, `children({first, second})`, `insert(index, node)`, `clear()`, `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto server = ui.column().padding(16).gap(8);
auto general = ui.column().padding(16).child(ui.checkbox().text("Start at login"));
auto page = ui.state(std::string("general"));
// Which page is shown. Without a `value` it is the first, and the user
// chooses: an application needs this only to know or to change the page.
auto settings = ui.tabs().id("settings").value(page).on_change([=](std::string key) {
    page.set(std::move(key));
});
settings.child(ui.tab().text("General").key("general").child(general));
settings.child(ui.tab().text("Server").key("server").child(server));
// Shows the other page. What is on the first one stays as it is.
page.set("server");
```

### Tab

A page of Tabs, with the text of its tab.

It takes one child. Give it a `key` where its text changes, as in "Inbox (3)": without one, the page that is shown has another name then. Its child fills it like the child of a Window, and what sticks out is cut off. Where it needs more, put a Column into it.

`ui.tab()` makes one, a `nativane::tab`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `text(const property<std::string>& text)` | `""` | Text the node shows. |
| `key(const property<std::string>& key)` | `""` | What the `value` of the Tabs calls this page; empty means its `text`. It is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `child(node)`, `detach()`, `destroy()`.

```cpp
auto unread = ui.state(3);
// The `key` stays the same while the text changes. Without one, the text is the key.
auto inbox = ui.tab().key("inbox").text(
    unread.map([](int count) { return "Inbox (" + std::to_string(count) + ")"; }));
inbox.child(ui.scroll_view().child(ui.column()));
auto sent = ui.tab().text("Sent").child(ui.column());
auto mail = ui.tabs().value("Sent").child(inbox).child(sent);
```

### Label

A piece of read-only text.

Leave its height to the layout: what does not fit is cut off, and the inspection reports `text_clipped`. An empty Label is one line high and has no width. `wrap` is true by default.

`style` makes it a heading, which screen readers find as one: `title` for that of a page, `heading` for that of a section. `names` takes the control beside it, or a container, whose name for screen readers is then the text of the Label, unless it has an `accessible_label`. A second Label for the same control is an error.

`ui.label()` makes one, a `nativane::label`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(const property<std::string>& text)` | `""` | Text the node shows. |
| `wrap(const property<bool>& wrap)` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |
| `style(const property<nativane::text_style>& style)` | `text_style::body` | Whether the text is a heading, for the eyes and for screen readers. |
| `names(const child& other)` | none | The node that the text of the Label names for assistive technology, as if it were its `accessible_label`, which wins if there is one. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
// The heading of a page, for the eyes and for screen readers.
auto title = ui.label().text("Downloads").style(nativane::text_style::title);
auto files = ui.state(3);
auto status = ui.label().id("status").text(
    files.map([](int count) { return std::to_string(count) + " files"; }));
```

### Button

A push button.

Its `on_click` runs when the user presses it. `primary` marks the one that Enter presses in its Window or Dialog, and gives it the colour that the platform has for such a button. The control with the focus comes first, so a Button with the focus presses itself. A key that is held down counts once.

`ui.button()` makes one, a `nativane::button`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(const property<std::string>& text)` | `""` | Text the node shows. |
| `primary(const property<bool>& primary)` | `false` | Whether Enter presses this button in its window, unless the control with the focus takes the key. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `void()` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto saved = ui.state(0);
auto save = ui.button()
                .id("save")
                .text("Save")
                .enabled(saved.map([](int count) { return count < 3; }))
                .on_click([=] { saved.update([](int& count) { count += 1; }); });
```

### TextInput

A single-line text field.

`on_change` gets the text that the user has made, and `on_submit` runs for Enter. A TextInput without a handler for `on_submit` leaves Enter to the primary button. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`: a `placeholder` is not a name.

`ui.text_input()` makes one, a `nativane::text_input`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(const property<std::string>& value)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `placeholder(const property<std::string>& placeholder)` | `""` | Hint shown while the text input is empty. The core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `void(std::string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `on_submit(handler)` | `void()` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto name = ui.state(std::string{});
auto entered = ui.state(std::string{});
auto input = ui.text_input()
                 .id("name")
                 .accessible_label("Name")
                 .placeholder("Your name")
                 .value(name)
                 // The state takes over what the user types. Without this, no
                 // edit stays.
                 .on_change([=](const std::string& text) { name.set(text); })
                 // Enter.
                 .on_submit([=] { entered.set(name.get()); });
```

### TextArea

A text field with several lines, which scrolls by itself.

`value` has `\n` alone between its lines, and each `on_change` carries the whole text. By nature it is as wide as a TextInput and four lines high and does not grow with its content, so give it `grow` or a `height`. Enter starts a new line, and Tab leaves it. It has no `placeholder`, so give it an `accessible_label`.

`ui.text_area()` makes one, a `nativane::text_area`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(const property<std::string>& value)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `wrap(const property<bool>& wrap)` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `void(std::string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto notes = ui.state(std::string{"Milk\nBread"});
auto area = ui.text_area()
                .id("notes")
                .accessible_label("Notes")
                // Four lines high without this.
                .grow(1)
                .value(notes)
                .on_change([=](const std::string& text) { notes.set(text); });
```

### Checkbox

A box the user can check, with a label.

Take it for something that is on or off. `on_change` gets the new state when the user changes it. A `checked` that follows a state needs that handler to set it, or what the user has done is undone. For a setting that takes effect at once, take a Toggle.

`ui.checkbox()` makes one, a `nativane::checkbox`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(const property<std::string>& text)` | `""` | Text the node shows. |
| `checked(const property<bool>& checked)` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `void(bool)` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto is_accepted = ui.state(false);
auto terms = ui.checkbox()
                 .id("terms")
                 .text("I accept the terms")
                 .checked(is_accepted)
                 .on_change([=](bool is_checked) { is_accepted.set(is_checked); });
```

### Toggle

A switch that is on or off, with a label.

Take it for a setting that takes effect at once. Its text is at the left and the switch at the right end of its frame, and a click on the text switches too. `on_change` gets the new state. In a frame that is too narrow for both, the switch keeps its place and the text is cut off before it.

`ui.toggle()` makes one, a `nativane::toggle`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(const property<std::string>& text)` | `""` | Text the node shows. |
| `checked(const property<bool>& checked)` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `void(bool)` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto is_dark = ui.state(false);
auto dark = ui.toggle()
                .id("dark")
                .text("Dark mode")
                .checked(is_dark)
                .on_change([=](bool is_on) { is_dark.set(is_on); });
```

### Slider

A handle on a line that the user moves to choose a number.

For a number where about is enough; where it must be exact, take a TextInput. It allows `minimum` plus whole steps up to `maximum`, and `maximum` itself; with `step` 0 every number between the limits. `on_change` comes for each move while the user drags. It is 160 pixels wide where nothing else says so, and the wheel never changes its value.

`ui.slider()` makes one, a `nativane::slider`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(const property<double>& value)` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `minimum(const property<double>& minimum)` | `0` | The smallest number the user can choose. |
| `maximum(const property<double>& maximum)` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `step(const property<double>& step)` | `1` | How far apart the numbers are that the user can choose, counted from `minimum`; 0 for no steps. Smallest: `0`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `void(double)` | The user changed the node's value. The handler gets `value`: The number the control shows: where a Slider stands, or how far a ProgressBar is. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto volume = ui.state(30.0);
auto slider = ui.slider()
                  .id("volume")
                  .accessible_label("Volume")
                  .step(5)
                  .value(volume)
                  .on_change([=](double value) { volume.set(value); });
```

### ProgressBar

A bar that shows how far some work is.

The part `value` / `maximum` of its bar is filled. With `indeterminate` it shows that something goes on, in the way of the platform, and ignores `value`. It takes no focus. It is 160 pixels wide where nothing else says so, and needs a name: from a Label that `names` it, or its `accessible_label`.

`ui.progress_bar()` makes one, a `nativane::progress_bar`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(const property<double>& value)` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `maximum(const property<double>& maximum)` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `indeterminate(const property<bool>& indeterminate)` | `false` | Whether the progress is unknown: the bar then moves by itself and shows no `value`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto done = ui.state(3.0);
auto progress = ui.progress_bar().id("upload").accessible_label("Upload").maximum(8).value(done);
```

### Image

A picture. Without an `accessible_label` it is decoration, which screen readers pass over.

The application gives the bytes of a PNG or JPEG file as `data`. By nature it has the size of the picture, one pixel of the file for one logical pixel, and `fit` says how it lies in a frame of other proportions. Without an `accessible_label` it is decoration. What is no picture shows nothing, and the inspection reports `broken_image`; the call cannot fail.

`ui.image()` makes one, a `nativane::image`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `data(const property<std::span<const std::byte>>& data)` | none | The file of the picture, PNG or JPEG. One pixel of it is one logical pixel, unless the Image has a `width`: then the height follows. By itself it gets no narrower than the picture: a large one that is to follow its window has a `width` of 0 and `grow` in a Row. |
| `fit(const property<nativane::image_fit>& fit)` | `image_fit::contain` | How the picture lies in a frame of other proportions. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto logo = ui.image().id("logo").accessible_label("Logo of Example").data(file).width(120);
```

### Select

Shows one of several options and lets the user choose another from a list.

Take it for more than about five options. `value` is the text of the chosen option, and empty means that none is. Two equal options, or an empty one, are an error. A `value` that is none of the options shows nothing and stays, so `options` and `value` may change in either order. `on_change` comes once, when the user has chosen.

`ui.select()` makes one, a `nativane::select`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `options(const property<std::vector<std::string>>& options)` | none | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `value(const property<std::string>& value)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `void(std::string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto paper = ui.state(std::string("A4"));
auto format = ui.select()
                  .id("format")
                  .accessible_label("Paper")
                  .options({"A4", "Letter", "Legal"})
                  .value(paper)
                  .on_change([=](const std::string& name) { paper.set(name); });
```

### RadioGroup

Shows several options one below the other, each with a radio button, of which the user chooses one.

Take it for one of a few options, all in sight. What a Select says of `value`, of the options and of what the application sets holds for it too. `on_change` comes once for each choice of the user. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`.

`ui.radio_group()` makes one, a `nativane::radio_group`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `options(const property<std::vector<std::string>>& options)` | none | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `value(const property<std::string>& value)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `void(std::string)` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto sides = ui.state(std::string("One"));
auto printed = ui.radio_group()
                   .id("sides")
                   .accessible_label("Sides")
                   .options({"One", "Both"})
                   .value(sides)
                   .on_change([=](const std::string& name) { sides.set(name); });
```

### Table

Shows the texts of many records as rows, which can be selected, below the headers of its columns.

It scrolls by itself: give it `grow` or a `height`. The selection is a list of keys, also without `multiple`, so it survives sorting; `on_change` gets all that are selected, and `on_submit` runs for Enter and a double click. A `selection` that follows a state needs `on_change` to set it, and the key of a removed record stays in the selection until the user selects again: reading the record by its key tells whether it is still there. `scroll_to` brings the row of a key into view.

`ui.table()` makes one, a `nativane::table`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `selection(const property<std::vector<std::string>>& selection)` | none | Keys of the selected records. A key that no record has is kept and shows nothing. |
| `multiple(const property<bool>& multiple)` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `void(std::vector<std::string>)` | The user changed the node's value. The handler gets `selection`: Keys of the selected records. A key that no record has is kept and shows nothing. |
| `on_submit(handler)` | `void()` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `child(node)`, `children({first, second})`, `insert(index, node)`, `clear()`, `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `records(records, function)`, `scroll_to(key)`, `detach()`, `destroy()`.

```cpp
// Each has a key, a text that no other one has.
auto files = ui.records(read_folder(), &file::path);
// The keys of the selected records.
auto chosen = ui.state(std::vector<std::string>{});
auto table = ui.table()
                 .id("files")
                 .accessible_label("Files")
                 .multiple(true)
                 .child(ui.table_column().text("Name").grow(1))
                 .child(ui.table_column().text("Size").width(90))
                 .records(files,
                     [](const file& f) {
                         return std::vector{f.name, std::to_string(f.size) + " kB"};
                     })
                 .on_change([=](const std::vector<std::string>& keys) { chosen.set(keys); })
                 // Enter, or a double click.
                 .on_submit([=] { open(chosen.get()); });
auto count = files.map(
    [](const std::vector<file>& all) { return std::to_string(all.size()) + " files"; });
// Changes one row, and copies nothing else.
files.update("src/main.rs", [](file& f) { f.size = 13; });
// A right click selects the row first, so it is among the chosen ones.
auto remove = ui.menu_item().text("Delete").on_click([=] {
    for (const auto& key : chosen.get())
        files.remove(key);
});
table.context_menu(ui.menu().child(remove));
```

### TableColumn

A column of a Table, with its header.

`text` is its header. The Table does not sort: name the column to the records with `keep_sorted`, and a click on it sorts them and keeps them so. Else the application sorts, in `on_click` of the TableColumn, and `sort` shows the arrow. A column is 120 pixels wide where `width` says nothing else, and what is left of the width of the Table is shared by `grow`. The user may drag its width, and the application does not learn of that.

`ui.table_column()` makes one, a `nativane::table_column`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(const property<std::string>& text)` | `""` | Text the node shows. |
| `width(const property<nativane::length>& width)` | `length::auto_` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `grow(const property<double>& grow)` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `text_align(const property<nativane::text_align>& text_align)` | `text_align::start` | Where the texts of the column and its header are. |
| `sort(const property<nativane::sort_order>& sort)` | `sort_order::none` | The arrow in the header. The rows are as the records are, which the application sorts, unless the records are kept sorted: then they set this. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `void()` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `detach()`, `destroy()`.

```cpp
auto files = ui.records(read_folder(), &file::path);
auto name = ui.table_column().id("name").text("Name").grow(1);
auto size = ui.table_column().id("size").text("Size").width(90);
size.text_align(nativane::text_align::end);
// The application sorts, and says where the arrow is.
name.on_click([=] {
    files.sort_by(&file::name);
    name.sort(nativane::sort_order::ascending);
    size.sort(nativane::sort_order::none);
});
size.on_click([=] {
    files.sort_by([](const file& a, const file& b) { return a.size > b.size; });
    size.sort(nativane::sort_order::descending);
    name.sort(nativane::sort_order::none);
});
```

### Separator

A line across its container, between what comes before and after it.

It is upright in a Row and lies elsewhere. It has no property for its direction and takes no focus. Its thickness is that of the platform. In a Menu it divides the items.

`ui.separator()` makes one, a `nativane::separator`. It has no children.

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```cpp
auto line = ui.separator().id("line");
```

### Menu

A list of commands that opens: in the menu bar of a Window, or beside an item of another Menu. A Separator divides its items.

The Menus of a Window are its menu bar, and a Window takes any number of them besides its one child. A Menu in a Menu opens beside its entry. A Menu has no frame and takes no part in the layout. `context_menu` gives a node in a container a Menu of its own.

On macOS the Menus are in the bar of the screen while the window is in front.

The guidelines of GNOME want no menu bar but a button in the title bar; Nativane shows a bar there too for now.

`ui.menu()` makes one, a `nativane::menu`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `text(const property<std::string>& text)` | `""` | Text the node shows. |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `child(node)`, `children({first, second})`, `insert(index, node)`, `clear()`, `detach()`, `destroy()`.

```cpp
window.child(
    ui.menu()
        .text("File")
        .child(ui.menu_item()
                .text("Save")
                .shortcut("Ctrl+S")
                .enabled(is_changed)
                .on_click(save))
        .child(ui.separator())
        // Asks each window to close, as its button does.
        .child(ui.menu_item().role(nativane::menu_role::quit)));
window.child(
    ui.menu()
        .text("Edit")
        .child(ui.menu_item().role(nativane::menu_role::undo))
        .child(ui.menu_item().role(nativane::menu_role::redo))
        .child(ui.separator())
        .child(ui.menu_item().role(nativane::menu_role::cut))
        .child(ui.menu_item().role(nativane::menu_role::copy))
        .child(ui.menu_item().role(nativane::menu_role::paste)));
```

### MenuItem

A command in a Menu.

Its `on_click` runs when the user chooses it. A MenuItem with a `role` such as "quit" or "copy" has the text and the shortcut of the platform, and does its work without a handler; only the roles "about" and "settings" need one. `checked` shows a mark that only the application sets. A shortcut belongs to the item in the menu bar; in a context menu it is only shown.

`ui.menu_item()` makes one, a `nativane::menu_item`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(const property<std::string>& text)` | `""` | Text the node shows. |
| `checked(const property<bool>& checked)` | `false` | Whether the box, the switch or the item of a menu is checked. |
| `shortcut(const property<std::string>& shortcut)` | `""` | Keys that choose the item while its menu is closed, such as "Ctrl+S": Ctrl, Alt, Shift, then a letter, a digit, F1 to F12 or a named key such as Delete, Up or Plus. Ctrl is Command on macOS. Empty means none. |
| `role(const property<nativane::menu_role>& role)` | `menu_role::none` | What the item is for, if every platform has such an item. It then has the text and the shortcut of the platform where the application sets none. |

Shared properties: [common](#shared-common), [control](#shared-control).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `void()` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `detach()`, `destroy()`.

```cpp
auto wraps = ui.state(true);
auto item = ui.menu_item()
                .text("Wrap lines")
                .checked(wraps)
                // `checked` shows a mark and nothing else: the handler changes it.
                .on_click([=] { wraps.update([](bool& on) { on = !on; }); });
```

### List

Shows many records as rows of nodes, which a function of the application builds: only those in view and some around them. All rows are equally high.

Nothing in it can be selected; a row has buttons instead. The function of `records` builds the row of one record and returns its node, which may have others in it; it gets a signal of the record, which changes with it. It runs once each time a row is built, for those in view and some around them, and again for one that comes back after scrolling. It changes nothing: making a state and changing records are errors there. What it makes, such as handlers and signals with all that they capture, goes with the row. If it fails, the row stays empty and the error goes where those of handlers go.

The signal of the record is a `nativane::signal<T>`.

`ui.list()` makes one, a `nativane::list`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `row_height(const property<nativane::length>& row_height)` | `length::auto_` | Height of each row in logical pixels; `auto` is that of the first row that the List makes, at the width that it has then, and stays so. A row that needs more is cut off, and its own size has no effect. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `records(records, function)`, `scroll_to(key)`, `detach()`, `destroy()`.

```cpp
auto tasks = ui.records(read_tasks(), &task::key);
// Builds the row of one record, whose signal it gets. `ui.state` is an error in
// there: what has to last belongs into the record.
auto list = ui.list().id("tasks").accessible_label("Tasks").grow(1);
list.records(tasks, [=](nativane::signal<task> item) {
    return ui.checkbox()
        .text(item.map([](const task& t) { return t.title; }))
        .checked(item.map([](const task& t) { return t.is_done; }))
        .on_change([=](bool on) {
            tasks.update(item.get().key, [=](task& t) { t.is_done = on; });
        });
});
```

### NativeHost

Hosts one platform widget supplied by the application.

What no kind of node offers, such as a drawing, a video or a browser view, is a widget of the platform in a NativeHost. It is a leaf in the layout. Give it `grow`, or a `width` and a `height`, where the widget has no size of its own. The widget gets the wheel first. An agent sees only its type and frame, unless `kind_name`, `value` and `parts` tell more. It sets a value and clicks on a part only through `on_set_value` and `on_click_part`, which do what the user does there.

`ui.native_host()` makes one, a `nativane::native_host`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(const property<std::string>& value)` | `""` | What the widget shows, as a text for an agent, such as "3" for a rating. The user does not see it. |
| `kind_name(const property<std::string>& kind_name)` | `""` | What kind of control the widget is, for an agent, such as "Rating". Shown in place of NativeHost. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_set_value(handler)` | `void(std::string)` | An agent asks for a value: do what the user does to choose it. Never sent for what the user does. The handler gets `value`: The value that the widget is to have. |
| `on_click_part(handler)` | `void(std::string)` | An agent clicks on one of the `parts`: do what a click of the user there does. Never sent for one of the user. The handler gets `part`: The name of the part. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`, `content(widget)`, `remove_content()`, `follow(signal, function)`, `parts(function)`.

```cpp
// With <nativane/gtk.hpp>, and `nativane::gtk` to link in CMake.
auto volume = ui.state(50.0);
GtkWidget* scale = gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 0, 100, 1);
// What happens in the widget comes into the interface through a state. GTK
// keeps a copy of the handle and deletes it with the connection.
g_signal_connect_data(scale, "value-changed",
    reinterpret_cast<GCallback>(+[](GtkRange* range, gpointer data) {
        static_cast<nativane::state<double>*>(data)->set(gtk_range_get_value(range));
    }),
    new nativane::state<double>(volume),
    [](gpointer data, GClosure*) { delete static_cast<nativane::state<double>*>(data); },
    GConnectFlags{});
// A widget asks for little space, so say what it gets.
auto host = ui.native_host().id("volume").accessible_label("Volume").width(200).content(scale);
// And the state into the widget.
host.follow(volume, [scale](double value) {
    gtk_range_set_value(reinterpret_cast<GtkRange*>(scale), value);
});
```

## Shared properties

### Shared: common

Every kind has these.

| Property | Default | What it is |
|---|---|---|
| `id(const property<std::string>& id)` | `""` | Application-chosen name of the node for tests and agents; empty means none. |
| `visible(const property<bool>& visible)` | `true` | Whether the node is shown; an invisible node takes no space. |
| `accessible_label(const property<std::string>& accessible_label)` | `""` | Name of the node for assistive technology. |
| `accessible_description(const property<std::string>& accessible_description)` | `""` | Longer description of the node for assistive technology. |

### Shared: control

Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `TableColumn` has these.

| Property | Default | What it is |
|---|---|---|
| `enabled(const property<bool>& enabled)` | `true` | Whether the user can operate the node. |

### Shared: item

How a node takes part in its container's layout. Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `Tab` and `TableColumn` and `Menu` and `MenuItem` has these.

| Property | Default | What it is |
|---|---|---|
| `width(const property<nativane::length>& width)` | `length::auto_` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(const property<nativane::length>& height)` | `length::auto_` | Height in logical pixels; for a Window or Dialog, the initial content height. |
| `min_width(const property<nativane::length>& min_width)` | `length::auto_` | Smallest width the layout may give the node. |
| `min_height(const property<nativane::length>& min_height)` | `length::auto_` | Smallest height the layout may give the node. |
| `max_width(const property<nativane::length>& max_width)` | `length::auto_` | Largest width the layout may give the node. |
| `max_height(const property<nativane::length>& max_height)` | `length::auto_` | Largest height the layout may give the node. |
| `grow(const property<double>& grow)` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `shrink(const property<double>& shrink)` | `1` | How readily the node gives up size when space is short. Smallest: `0`. |
| `align_self(const property<nativane::align_self>& align_self)` | `align_self::auto_` | Placement on the cross axis, overriding the container's `align`. |
| `column_span(const property<double>& column_span)` | `1` | How many columns of a Grid the node takes. It counts only in a Grid. The whole part counts, and more than the Grid has counts as all of them. Smallest: `1`. |

## Other methods

| Method | Kinds | What it does |
|---|---|---|
| `child(node)` | Window, Dialog, Column, Row, Grid, ScrollView, Tabs, Tab, Table, Menu | Adds a node after the other children. One that is a child already, here or elsewhere, is moved. A Window, a Dialog and a ScrollView take one only. |
| `children({first, second})` | Column, Row, Grid, Tabs, Table, Menu | Adds several nodes, as `child` does. |
| `insert(index, node)` | Column, Row, Grid, Tabs, Table, Menu | The same as `child`, but the node is at `index` afterwards, counted from 0. |
| `clear()` | Column, Row, Grid, Tabs, Table, Menu | Destroys all children. |
| `focus()` | Tabs, Button, TextInput, TextArea, Checkbox, Toggle, Slider, Select, RadioGroup, Table, List, NativeHost | Gives it the keyboard focus, when all changes made so far are shown. It may be called at any time, also in the handler that empties the input and before the window is shown; of several calls before the next picture, the last one counts. Without effect if it is not shown or not enabled by then. |
| `scroll_into_view()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Scrolls every ScrollView that it is in, as far as needed to show it, when all changes made so far are shown. It may be called at any time, like `focus` and together with it: the focus is given first. In each ScrollView the last call before the next picture counts. |
| `context_menu(menu)` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Opens this Menu when the user asks for one here: with the right button, with Ctrl and a click on macOS, or with the key for it on Windows and Linux. Of several nodes at one place the innermost one with a menu counts. The Menu is no child, but goes with the node, and with another one in its place. A right click in a Table selects the row first, so the handler of an item finds it in the selection. |
| `remove_context_menu()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Destroys the Menu that `context_menu` has set. |
| `open(window)` | Dialog, Message, OpenDialog, SaveDialog | Shows it over a Window or a Dialog, its owner, and returns at once. While it is shown, the user cannot operate the windows that it is in front of; handlers, posted work and other windows go on. It is open until it is closed or, for a Message, answered, and goes with its owner. Opening it again is an error: make a new one. |
| `records(records, function)` | Table | Shows these records, each as a row, in place of those that it has. The function returns the texts of one, in the order of the columns. It is called again when the record has changed. Selection and position stay. |
| `records(records, function)` | List | Shows these records, each as a row of nodes, in place of those that it has. The function builds the row of one from the signal of its record and returns its node. It runs for the rows in view and some around them, and what it makes goes with the row. |
| `scroll_to(key)` | Table, List | Scrolls to the record with this key, as far as needed to show its row, when all changes made so far are shown. Without effect if there is no such record then. |
| `close()` | Window, Dialog | Closes the window: runs the handler of `closed`, and then destroys it with all that is in it. The Dialogs over it are closed before it, and a Message over it goes without an answer. It does not ask `close_requested`. |
| `detach()` | Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Takes it out of its parent. It keeps its state and can be a child again. |
| `destroy()` | Message, OpenDialog, SaveDialog, Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Destroys it with all that is in it. Its handlers are dropped, and using it again is an error. |
| `content(widget)` | NativeHost | Shows a widget of the platform in it, in place of the one it has. |
| `remove_content()` | NativeHost | Takes the widget out of it, so that it can be used elsewhere. |
| `follow(signal, function)` | NativeHost | Has the widget in it follow a state or signal: the function gets the value and shows it in the widget. It runs once the interface is built, and again after each handler that has changed the signal, until the node is destroyed. It may do what a handler may. A second call adds a function. |
| `parts(function)` | NativeHost | Has a function tell an agent the parts of the widget, such as the bars of a chart, each with a name, a text and a frame in the host. It is asked whenever an agent looks, reads states and sets none. |

## Enums

### Align

How a container places its children on the cross axis.

| Value | What it means |
|---|---|
| `nativane::align::start` | At the start of the cross axis. |
| `nativane::align::center` | Centered on the cross axis. |
| `nativane::align::end` | At the end of the cross axis. |
| `nativane::align::stretch` | Stretched to fill the cross axis. |

### AlignSelf

How one node is placed on the cross axis of its container.

| Value | What it means |
|---|---|
| `nativane::align_self::auto_` | As the container's `align` says. |
| `nativane::align_self::start` | At the start of the cross axis. |
| `nativane::align_self::center` | Centered on the cross axis. |
| `nativane::align_self::end` | At the end of the cross axis. |
| `nativane::align_self::stretch` | Stretched to fill the cross axis. |

### Justify

How a container distributes its children on the main axis.

| Value | What it means |
|---|---|
| `nativane::justify::start` | Packed at the start of the main axis. |
| `nativane::justify::center` | Packed in the middle of the main axis. |
| `nativane::justify::end` | Packed at the end of the main axis. |
| `nativane::justify::space_between` | The free space is spread evenly between the children. |

### ScrollAxis

The direction in which the content of a ScrollView scrolls.

| Value | What it means |
|---|---|
| `nativane::scroll_axis::vertical` | Up and down. |
| `nativane::scroll_axis::horizontal` | To the left and to the right. |

### TextAlign

Where the texts of a TableColumn are.

| Value | What it means |
|---|---|
| `nativane::text_align::start` | At the left. |
| `nativane::text_align::center` | In the middle. |
| `nativane::text_align::end` | At the right, as numbers are. |

### SortOrder

What the arrow in the header of a TableColumn says about the order of the rows.

| Value | What it means |
|---|---|
| `nativane::sort_order::none` | No arrow: the rows are not sorted by this column. |
| `nativane::sort_order::ascending` | The smallest first. |
| `nativane::sort_order::descending` | The largest first. |

### MenuRole

What a MenuItem is for, if every platform has such an item.

| Value | What it means |
|---|---|
| `nativane::menu_role::none` | Something of the application. |
| `nativane::menu_role::about` | Tells about the application, which shows that in its handler. |
| `nativane::menu_role::settings` | Opens the settings of the application, which does that in its handler. |
| `nativane::menu_role::quit` | Asks each Window to close. |
| `nativane::menu_role::undo` | Takes back the last edit in the control with the focus. |
| `nativane::menu_role::redo` | Repeats what was taken back. |
| `nativane::menu_role::cut` | Moves what is selected to the clipboard. |
| `nativane::menu_role::copy` | Copies what is selected to the clipboard. |
| `nativane::menu_role::paste` | Puts in what the clipboard has. |
| `nativane::menu_role::select_all` | Selects all in the control with the focus. |

### ImageFit

How the picture of an Image lies in a frame of other proportions.

| Value | What it means |
|---|---|
| `nativane::image_fit::contain` | All of it, as large as fits, in the middle. |
| `nativane::image_fit::cover` | It fills the frame, and what sticks out of the middle is cut off. |
| `nativane::image_fit::fill` | Stretched to the frame, out of its proportions. |

### TextStyle

What the text of a Label is: how it looks, and what screen readers say of it.

| Value | What it means |
|---|---|
| `nativane::text_style::body` | A text like any other. |
| `nativane::text_style::heading` | The heading of a section, of level 2. |
| `nativane::text_style::title` | The title of a page, a heading of level 1. |
