<!-- Generated from the API of Nativane. Do not edit. -->
# Nativane in Python

The API of Nativane for applications in Python, on Linux with GTK4, and on Windows and macOS with their own controls. [SKILL.md](../SKILL.md) has what holds for every language: the layout rules, and how to look at and operate a running application. `nativane skill install` puts this skill into your project; `cargo install --locked nativane-cli` installs the command.

Contents: [Install it](#install-it), [A whole application](#a-whole-application), [How it works](#how-it-works), [States and signals](#states-and-signals), [Rows that come and go](#rows-that-come-and-go), [Many records](#many-records), [Other threads](#other-threads), [Errors](#errors), [Quitting](#quitting), [Widgets of the platform](#widgets-of-the-platform), [In an application that you have](#in-an-application-that-you-have), [Node kinds](#node-kinds), [Shared properties](#shared-properties), [Other methods](#other-methods), [Enums](#enums).

## Install it

```sh
pip install nativane
```

The wheel brings the library along. It needs Python 3.11 or later and no other package; on Linux also GTK 4.14 or later and glibc 2.39 or later, as in Ubuntu 24.04, Debian 13 and Fedora 40. On Windows it is for x86_64, on macOS for both processors. This is an alpha: a new version may break an application, so name the exact version in its requirements, `nativane==0.1.0`.

Start the application, here with the inspection switched on, which the library has by default:

```sh
NATIVANE_INSPECT=1 python3 notes.py
```

```powershell
$env:NATIVANE_INSPECT = 1
python notes.py
```

For what is not released yet, use a checkout of the repository, here in `../nativane`, and build the library with Rust 1.92 or later. That needs on Linux the development files of GTK (`libgtk-4-dev` on Debian), on Windows the build tools of Visual Studio, and on macOS the command line tools of Xcode (`xcode-select --install`):

```sh
(cd ../nativane && cargo build -p nativane-ffi)
export PYTHONPATH="$PWD/../nativane/bindings/python/src"
export NATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.so"
```

The same on macOS, where the library has another ending:

```sh
(cd ../nativane && cargo build -p nativane-ffi)
export PYTHONPATH="$PWD/../nativane/bindings/python/src"
export NATIVANE_LIBRARY="$PWD/../nativane/target/debug/libnativane_ffi.dylib"
```

And on Windows, in PowerShell:

```powershell
cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
$env:PYTHONPATH = "$PWD\..\nativane\bindings\python\src"
$env:NATIVANE_LIBRARY = "$PWD\..\nativane\target\debug\nativane_ffi.dll"
```

A wheel of your own is built with `NATIVANE_LIBRARY=$PWD/target/release/libnativane_ffi.so uv build --wheel bindings/python` in the checkout, after `cargo build --release -p nativane-ffi`. On macOS the file is `libnativane_ffi.dylib`, on Windows `nativane_ffi.dll`.

On Windows, `pythonw` runs an application without a console, where printed errors are lost.

On macOS any Python 3.11 or later will do, that of Homebrew, python.org or uv, but not the older `/usr/bin/python3`. `App.run` has to be called on the main thread; on another it raises a `RunError`. In the Dock and the menu bar the application has the name of the interpreter. Command and Q asks every window to close, as the user does with its button. `NATIVANE_BACKGROUND=1` keeps its windows behind those of others and gives the application a clipboard of its own, so that it neither reads nor changes that of the user, for tests.

## A whole application

A list of tasks: Enter or the button adds one, a check box ticks it off, a button removes it, a label counts the open ones, and a filter hides those that are done.

```python
from nativane import Align, App, Row, State, Ui

# Whether each task is done, by its number.
Tasks = dict[int, bool]


def build(ui: Ui) -> None:
    made = ui.state(0)
    tasks: State[Tasks] = ui.state({})
    draft = ui.state("")
    is_open_only = ui.state(False)

    column = ui.column().id("list").gap(4).align(Align.STRETCH)
    text_input = (
        ui.text_input()
        .id("new")
        .accessible_label("New task")
        .placeholder("What is to do?")
        .grow(1)
        .value(draft)
        .on_change(draft.set)
        .focus()
    )

    # The same for Enter in the input and for the button.
    def add() -> None:
        title = draft.get().strip()
        if not title:
            return
        number = made.get() + 1
        made.set(number)
        tasks.update(lambda all_tasks: {**all_tasks, number: False})
        column.child(row(ui, number, title, tasks, is_open_only))
        draft.set("")
        text_input.focus()

    text_input.on_submit(add)

    open_count = tasks.map(lambda all_tasks: list(all_tasks.values()).count(False))

    ui.window().id("main").title("Tasks").width(360).child(
        ui.column()
        .padding(16)
        .gap(12)
        .align(Align.STRETCH)
        .child(
            ui.row()
            .gap(8)
            .child(text_input)
            .child(
                ui.button()
                .id("add")
                .text("Add")
                .enabled(draft.map(lambda text: text.strip() != ""))
                .on_click(add)
            )
        )
        .child(column)
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(
                ui.label()
                .id("count")
                .grow(1)
                .text(open_count.map(lambda count: f"{count} open"))
            )
            .child(
                ui.checkbox()
                .id("open-only")
                .text("Open only")
                .on_change(is_open_only.set)
            )
        )
    )


# One row of the list. A function of its own, so that the handlers see this
# `number`. What removes the row takes its data out of the state too.
def row(
    ui: Ui, number: int, title: str, tasks: State[Tasks], is_open_only: State[bool]
) -> Row:
    node = ui.row().id(f"task-{number}").gap(8).align(Align.CENTER)

    def tick(is_done: bool) -> None:
        tasks.update(lambda all_tasks: {**all_tasks, number: is_done})

    def remove() -> None:
        tasks.update(
            lambda all_tasks: {n: d for n, d in all_tasks.items() if n != number}
        )
        node.destroy()

    return (
        node.visible(
            is_open_only.combine(
                tasks,
                lambda open_only, all_tasks: not (open_only and all_tasks.get(number)),
            )
        )
        .child(ui.checkbox().id(f"done-{number}").text(title).grow(1).on_change(tick))
        .child(ui.button().id(f"remove-{number}").text("Remove").on_click(remove))
    )


if __name__ == "__main__":
    App("dev.nativane.Tasks").run(build)
```

## How it works

- `App(id)` takes an id with at least two parts, such as `org.example.Notes`. `run` calls the function that builds the interface with a `Ui`, shows it, and returns when the last window has closed.
- `ui` makes everything: a method for each kind of node, `state`, `records` for a table, `post` and `quit`.
- A node is a handle with a method for each property and event. Each returns the node, so calls can be chained, and the same call changes the node later: `label.text("Done")`.
- A window takes one child, usually a column. A node is shown only once it is in a window.
- A number is a length in logical pixels, and equal insets on all sides. `Insets(top, right, bottom, left)` sets each side, and `Length.AUTO` is no fixed size.
- A handler is a function; a method that registers it works as a decorator too: `@button.on_click`. It replaces the handler set before.
- **In a loop, a `lambda` sees the last value of the variable.** Make each row in a function of its own, or use `functools.partial`.
- A number is not a text: `f"{n}"`.
- Everything has type annotations, which mypy and pyright check.

## States and signals

`ui.state(value)` makes a `State`, which `set` and `update` change and `get` reads. The function of `update` returns the new value. `map` and `combine` derive a `Signal`, which is read only. A derived signal is computed again only when one of its inputs changes. So it is an error if its function reads another state, signal or records with `get`: name each with `combine`, as in `a.combine(b, f).combine(c, g)`. A `State` is a `Signal` too, and every signal has `get`. A signal cannot be used as a condition: call `get`. A property that is given a state or a signal follows it; a property that is given a value stops following.

State goes one way. A control that the user changes, such as a text input, check box, select or slider, and that follows a state needs `on_change` to set it, or what the user enters is undone. The values of a node cannot be read back from it: what the program needs later is in a state.

```python
name = ui.state("")
is_accepted = ui.state(False)

# Derived signals are computed, not set. `map` has one input, `combine` two.
greeting = name.map(lambda name: f"Hello, {name}")
is_complete = name.combine(
    is_accepted, lambda name, is_accepted: name != "" and is_accepted
)

text_input = ui.text_input().accessible_label("Name").value(name)
text_input.on_change(name.set)
terms = ui.checkbox().text("I accept the terms").checked(is_accepted)
terms.on_change(is_accepted.set)

def clear() -> None:
    name.set("")
    # `update` makes the new value of the present one.
    is_accepted.update(lambda _: False)

greet = (
    ui.button()
    .text("Greet")
    .enabled(is_complete)
    .on_click(lambda: print("complete:", is_complete.get(), name.get()))
)
column = (
    ui.column()
    .child(text_input)
    .child(terms)
    .child(ui.label().text(greeting))
    .child(ui.button().text("Clear").on_click(clear))
    .child(greet)
)
```

## Rows that come and go

A few entries are a column that gets a row for each, made in a handler and removed with `destroy`; for many there are [records](#many-records). Keep the data of all rows in one state, with an id for each, as `Tasks` above; what removes a row changes the state and destroys the row.

```python
list_ = ui.column().gap(4)
first = ui.label().text("First")
second = ui.label().text("Second")
list_.children([first, second])
list_.insert(0, ui.label().text("Before the first"))
# Takes a node out. It keeps its state and can be a child again.
second.detach()
list_.child(second)
# Destroys a node: using it again is an error.
first.destroy()
# Destroys all children.
list_.clear()
```

## Many records

A [Table](#table) shows texts of 100,000 items as easily as of ten: it asks only for those in view. The items are `Records`, made by `ui.records(items, key)`; `key` returns a `str` that belongs to one item alone, such as a path. Everything about one of them uses this key, never a position. A change looks only at the item that it is about, so do not keep such a list in a state.

The function of `records(files, ...)` returns the texts of one record, in a list with one for each column. It only computes: it changes nothing. If it uses something else, such as a unit that the user chooses, call `records` again when that changes; selection and position stay.

```python
files = ui.records(read_folder(), key=lambda file: file.path)
chosen: State[list[str]] = ui.state([])

table = (
    ui.table().grow(1)
    .child(ui.table_column().text("Name").grow(1)
           .on_click(lambda: files.sort(key=lambda file: file.name)))
    .child(ui.table_column().text("Size").width(90).text_align(TextAlign.END)
           .on_click(lambda: files.sort(key=lambda file: file.size)))
    .records(files, lambda file: [file.name, f"{file.size} kB"])
    .on_change(chosen.set)
    .on_submit(lambda: open_all(chosen.get()))
)

# It follows the selection and the records.
size = files.selected(chosen).map(lambda found: sum(f.size for f in found))
status = ui.label().text(size.map(lambda size: f"{size} kB selected"))

files.update("src/main.rs", lambda file: replace(file, size=14))
```

| Method | What it does |
|---|---|
| `get(key)` | The record, or `None`. |
| `put(record)` | Replaces the one with the same key, or adds it at the end. |
| `insert(index, record)` | Adds it at this place. |
| `update(key, function)` | Replaces one by what the function makes of it, and returns whether there was one. The key stays the same. |
| `remove(key)` | Takes it out, and returns whether there was one. |
| `sort(key=function, reverse=False)` | Sorts them by what the function returns for each. Records that come later are not sorted in. |
| `keep_sorted(column, key=function)` | A click on the header of the column sorts them by what the function returns for each, and they stay sorted, see below. |
| `set(records)` | Replaces all. |
| `all()` | A new list of all of them, in their order, as to save them. |
| `map(function)` | A signal of all of them, in a sequence that is read only, for example for their number. |
| `selected(keys)` | A signal of the records with the keys of another signal, a list in their order. What is gone is not in it. |

A record is the object itself, not a copy: one that is changed in place has to go through `put` or `update`, or no Table learns of it. A frozen dataclass and `dataclasses.replace` avoid that.

Two records with the same key, or an empty key, are an error, which changes nothing, and so is an `update` of a record that was replaced while its function ran. `get`, `update` and `remove` of a key that is gone do nothing. If the function for the texts raises, or returns another number of them, the rows stay empty and the handler of `App.on_error` learns of it. `insert` and `remove` move every record after theirs, so take many out with one `set` of those that stay.

**Kept sorted.** Call `keep_sorted` once for each column. The first one named sorts at the start; a click on another sorts by that, a second click on the same one reverses, and the arrow shows it. Equal records keep their order, also reversed, the selection stays with its records, and the column's own click handler runs after the sort. A new, changed or replaced record goes to its place, so `sort` and `insert` are errors from then on. Do not sort by hand.

A [List](#list) shows the same records as rows of nodes:

```python
tasks = ui.records(read_tasks(), key=lambda task: task.key)
open_ = tasks.map(
    lambda tasks: f"{sum(not task.is_done for task in tasks)} open"
)

# The row is built once. What may change is bound to the signal of the
# record.
def row(task: Signal[Task]) -> Row:
    def check(is_done: bool) -> None:
        tasks.update(
            task.get().key, lambda task: replace(task, is_done=is_done)
        )

    return (
        ui.row()
        .child(
            ui.checkbox()
            .text(task.map(lambda task: task.title))
            .checked(task.map(lambda task: task.is_done))
            .on_change(check)
        )
        .child(
            ui.button()
            .text("Remove")
            .on_click(lambda: tasks.remove(task.get().key))
        )
    )

rows = ui.list().row_height(30).height(200).records(tasks, row)

tasks.put(Task("3", "Water the plants"))
tasks.sort(key=lambda task: task.title)
rows.scroll_to("3")
```

## Menus and shortcuts

The menu bar and its items are described under [Menu](#menu) and [MenuItem](#menuitem).

`context_menu` gives any node that is in a container a Menu of its own, which opens with the right button; the [Table](#table) has an example. It is no child of the node, goes with it, and needs no `text`. Its items are those of the bar, but a shortcut there is only shown.

A shortcut is a text such as `"Ctrl+Shift+S"`: `Ctrl` (Command on macOS), `Alt` and `Shift`, then a letter, a digit, `Plus`, `Minus`, `F1` to `F12`, `Delete`, `Enter`, an arrow (`Up`, `Down`, `Left`, `Right`), `Home`, `End`, `PageUp` or `PageDown`. A letter, a digit, `Plus` and `Minus` need `Ctrl`. Those of text fields, such as `Ctrl+C`, and `Ctrl+Q` belong to the roles and are an error here. The control with the focus comes first, so `Delete` deletes a character while the user types in a TextInput. On the web there are no menus and no shortcuts, and the same program runs without them.

## The clipboard

`ui.copy_text("…")` puts a text on the clipboard, for a button "Copy link", and `ui.paste_text(function)` reads the one that is there. Text fields copy and paste by themselves. The function runs once and never inside the call: many platforms answer later, and some ask the user before a program may read. It gets an empty text if there is none or the platform refuses. The handler of `App.on_error` is told why, if the platform says it. Each line break is `\n`. On Linux a text that was copied is gone when the application ends, unless the desktop has a clipboard manager, as the large ones do.

```python
def copy_link() -> None:
    ui.copy_text("https://nativane.dev")

address = ui.state("")

def paste_address() -> None:
    # `take` runs later, once.
    ui.paste_text(take)

def take(text: str) -> None:
    # Empty without a text, or if the user refuses.
    if text:
        address.set(text)

copy = ui.button().text("Copy link").on_click(copy_link)
paste = ui.button().text("Paste address").on_click(paste_address)
```

## Other threads

Only `ui.post` and `ui.quit` may be called on another thread; another call there is an error. `post(function, *arguments)` runs the function on the thread of the application, in its next turn. It returns `False` once the application has ended, as when its last window has closed; to tell a thread that waits or posts seldom, set a `threading.Event` in `on_closed` of the window. A handler that waits or computes for long stops the whole interface, so do that in a thread. However much is posted, the window goes on to react, but the functions run later and later. So report at most as often as the screen changes, about 60 times in a second, and the last state instead of every step. There is no support for `asyncio`: run its loop in a thread and post the results.

```python
status = ui.state("Loading ...")
ui.label().text(status)

def download() -> None:
    # `post` runs the function on the thread of the application. It
    # returns False once that has ended: then stop working.
    ui.post(status.set, "Done")

threading.Thread(target=download).start()
```

## Errors

A wrong call of a method of nodes and states raises nothing, also if an argument has the wrong type. `App.run` raises all wrong calls of the build function together, as an `InterfaceError`, and shows nothing. Later ones, and exceptions of handlers, go to the handler of `App.on_error`, or to stderr, and the application goes on.

```python
# Two wrong calls: the use of a destroyed node, and a value out of range.
def build(ui: Ui) -> None:
    gone = ui.label()
    gone.destroy()
    gone.text("too late")
    ui.window().child(ui.column().gap(-1))

app = App("dev.nativane.Notes")
# Gets the errors that arise after the interface was built.
app.on_error(lambda error: print(error))
try:
    app.run(build)
except InterfaceError as wrong:
    # All wrong calls of the build function: nothing was shown.
    for error in wrong.exceptions:
        print(error)
```

## Quitting

The application ends when its last window closes. `ui.quit()` closes all windows without asking `on_close_requested`. It does not wait for posted functions, which then do not run; `ui.post(ui.quit)` ends after them:

```python
quit_ = ui.button().text("Quit").on_click(ui.quit)
```

`window.close()` closes one window, without asking. To ask before the user closes a window, give it `on_close_requested`, as in the example of [Window](#window). A MenuItem with the role "quit" asks each window in the same way.

## Widgets of the platform

For a chart, a rating or a diagram with parts that the user chooses, take [the canvas](https://nativane.dev/docs/canvas/), the extension `nativane-canvas`. What else no kind of node offers, such as a video, is a widget of the platform in a `NativeHost`. Before you write a control that draws itself, read [A control of your own](own-control-python.md): it has the code for each platform, with keys, focus, a name for screen readers, dark colours and animation. [Show 3D](https://github.com/ventrion/nativane/blob/main/docs/guides/3d.md) has the graphics card draw, with OpenGL, Direct3D or Metal.

On Linux it is one of GTK, made with PyGObject. Import `Gtk` from `nativane.gtk`, which asks for the right version. The example is under [NativeHost](#nativehost). A widget that a library in C has made is given by its address in a `ctypes.c_void_p`; a wrong address ends the program.

On Windows it is a window, given by the number of its `HWND`, as ctypes and pywin32 have it. `nativane.win32.control` makes one of the controls that Windows has:

```python
# The class of the control, its text, its styles, and its natural size.
ws_tabstop = 0x00010000
calendar = control(ui, "SysMonthCal32", "", ws_tabstop, 230, 165)
host = ui.native_host().accessible_label("Calendar").content(calendar)
```

An `HWND` of any other origin is a child window of the thread of the application whose parent is `HWND_MESSAGE`. It belongs to the application, which destroys it once the host has let it go. What a control tells its parent, such as `WM_NOTIFY`, comes back to the control with `OCM__BASE` added to the number of the message, where a procedure set with `SetWindowSubclass` gets it.

On macOS it is a view of AppKit, made with PyObjC (`pyobjc-framework-Cocoa`): `ui.native_host().content(NSDatePicker.alloc().init())`, after `from AppKit import NSDatePicker`. Any `NSView` that is in no other view will do, and the host keeps it. Its natural size is what AppKit knows of it, and otherwise the size that it has when it comes, so a view that only draws is made with a frame, or the node gets a width and a height. A view from elsewhere is given by its address in a `ctypes.c_void_p`; a wrong address ends the program.

## In an application that you have

A program with windows and a loop of its own takes one page or panel from Nativane: `start` in place of `run` builds the interface and returns, and the `widget` function of the platform's module gives what shows a Window, to put where any widget of the platform goes. With GTK4 it is a widget of PyGObject:

```python
def add_appearance(pages: Gtk.Stack) -> Running:
    """Adds the page that Nativane shows."""

    def build(ui: Ui) -> None:
        widget = gtk.widget(appearance(ui))
        pages.add_titled(widget, "appearance", "Appearance")

    return App("dev.nativane.Embedded").start(build)
```

`start` returns a `Running`, with `quit`, which ends the page. It is also a context manager, whose end quits. Unlike in C++, letting go of it ends nothing: the page also ends with the window around it, and `on_closed` runs in both cases. A program that ends its loop itself calls `quit` before. Errors of the interface are raised by `start`, as by `run`.

You get no reference to the widget beyond the variable: Nativane keeps it until it is put into a container, and then that does. **A variable that still holds the widget, or a container or window that it is in, keeps the page open** when the window around it is destroyed. The widget asks for the size of its content, and has the background and the fonts of its place; Tab goes in and out. Dialogs open over the window around it. Menus of the Window are not shown, but context menus are.

On Windows it is the number of an `HWND`, from `nativane.win32`, here with ctypes. The program gives it its place, and asks `win32.sizes` what the content needs, as Windows asks no window for its size:

```python
def add_appearance(self) -> Running:
    """Adds the page that Nativane shows."""

    def build(ui: Ui) -> None:
        self.page = win32.widget(appearance(ui))
        SetParent(self.page, self.window)

    return App("dev.nativane.Embedded").start(build)

def arrange(self) -> None:
    """Gives the list its place, and the pages theirs: in ``WM_SIZE``, and in a
    ``WM_NOTIFY`` with ``win32.SIZE_CHANGED``, when the page needs another size than
    before."""
    area = wintypes.RECT()
    GetClientRect(self.window, ctypes.byref(area))
    side = 160 * GetDpiForWindow(self.window) // 96
    MoveWindow(self.list, 0, 0, side, area.bottom, True)
    # What does not fit is cut off, so the page is never lower than it has to be.
    width = area.right - side
    height = max(area.bottom, win32.sizes(self.page, width).least_height)
    for one in (self.general, self.page):
        MoveWindow(one, side, 0, width, height, True)
```

The page closes with the window around it, or with `DestroyWindow`. Tab goes in and out if the loop calls `IsDialogMessage` for the window around. Start the application with the awareness of the scale that the window around was made with, or `SetParent` fails.

On macOS it is an `NSView` of PyObjC, from `nativane.appkit`, for constraints or a frame:

```python
def add_appearance(content: Any, side: Any, pages: list[Any]) -> Running:
    """Adds the page that Nativane shows, to the right of the list."""

    def build(ui: Ui) -> None:
        view = appkit.widget(appearance(ui))
        content.addSubview_(view)
        arrange(content, side, view)
        pages.append(view)

    return App("dev.nativane.Embedded").start(build)
```

With constraints the page is as high as its width needs, and the window gets no smaller than the page needs. A view in a tab of an `NSTabView` that was never selected has no superview yet, so the page does not end with the window around it. The page also closes when `NSApplication` terminates; a program that ends its loop with `stop` calls `quit` before. Without PyGObject and PyObjC, `widget` returns the address of the widget in a `ctypes.c_void_p`.

## Node kinds

The kinds are `Window`, `Dialog`, `Message`, `OpenDialog`, `SaveDialog`, `Column`, `Row`, `Grid`, `ScrollView`, `Tabs`, `Tab`, `Label`, `Button`, `TextInput`, `TextArea`, `Checkbox`, `Toggle`, `Slider`, `ProgressBar`, `Image`, `Select`, `RadioGroup`, `Table`, `TableColumn`, `Separator`, `Menu`, `MenuItem`, `List`, `NativeHost`. Signatures are without `self`, and each method returns the node.

### Window

A top-level window of the application.

`width` and `height` are the first size of its content, not a limit: a window is never smaller than its content needs, it grows when content is added, and the user can resize it. It takes one child, usually a Column, and any number of Menus besides. Without a handler for `on_close_requested` it closes when the user asks; with one it stays open until the handler calls `close`. The application ends when its last window closes.

`ui.window()` makes one, a `Window`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(title: str \| Signal[str])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `width(width: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(height: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_close_requested(handler)` | `Callable[[], object]` | The user asked to close the window; with a handler the window stays open. |
| `on_closed(handler)` | `Callable[[], object]` | The window was closed. |

[Other methods](#other-methods): `child(node)`, `close()`.

```python
window = ui.window().id("settings").title("Settings").width(320)
is_asked = ui.state(False)

# With this handler the window stays open until `close` is called.
def ask() -> None:
    if is_asked.get():
        window.close()
    is_asked.set(True)

window.child(
    ui.column()
    .padding(16)
    .child(ui.label().text("Close the window again to leave.").visible(is_asked))
)
# `on_closed` runs when the window is closed. The application ends with its
# last window.
window.on_close_requested(ask).on_closed(lambda: print("closed"))
```

### Dialog

A small window over another one, which the user cannot operate meanwhile.

Ask for anything with a Dialog: give it one child and `open` it over the window, its owner, which the user cannot operate meanwhile. What follows belongs into the handlers of its buttons, which call `close`. A Button with `primary` is the one that Enter presses. It closes on request as a Window does, so `on_close_requested` decides if it has a handler.

On macOS it has no title bar: its title is a line above its child.

`ui.dialog()` makes one, a `Dialog`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(title: str \| Signal[str])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `width(width: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(height: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_close_requested(handler)` | `Callable[[], object]` | The user asked to close the window; with a handler the window stays open. |
| `on_closed(handler)` | `Callable[[], object]` | The window was closed. |

[Other methods](#other-methods): `child(node)`, `open(window)`, `close()`.

```python
name = ui.state("notes.txt")

def rename() -> None:
    text = ui.state(name.get())
    dialog = ui.dialog().title("Rename")

    def confirm() -> None:
        name.set(text.get())
        dialog.close()

    cancel = ui.button().text("Cancel").on_click(dialog.close)
    # Enter presses it, also in the text input.
    ok = ui.button().text("Rename").primary(True).on_click(confirm)
    dialog.child(
        ui.column()
        .padding(16)
        .gap(12)
        .align(Align.STRETCH)
        .child(
            ui.text_input().accessible_label("Name").value(text).on_change(text.set)
        )
        .child(ui.row().gap(8).justify(Justify.END).children([cancel, ok]))
    )
    # Returns at once. Until the dialog is closed, the user cannot operate `window`.
    dialog.open(window)

button = ui.button().id("rename").text("Rename").on_click(rename)
```

### Message

A question to the user, or something to tell, in the platform's own form, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

Ask a question with up to three answers, or tell something, with a Message, which `open` shows over a window. The button that confirms is always there, and an empty text for it is "OK"; `reject` and `cancel` are there if they have a text. It is answered once: the handler of the first answer runs, and then the Message is destroyed. Enter confirms, and Escape cancels if there is `cancel`. There is no call that waits for the answer: it would stop the interface.

`ui.message()` makes one, a `Message`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(title: str \| Signal[str])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `confirm(confirm: str \| Signal[str])` | `"OK"` | Text of the button that confirms, which is always there: an empty text is "OK". |
| `reject(reject: str \| Signal[str])` | `""` | Text of the button that says no, such as "Don't save"; empty means that there is none. |
| `cancel(cancel: str \| Signal[str])` | `""` | Text of the button that leaves everything as it is; empty means that there is none. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `Callable[[], object]` | The user confirmed, with the button or with Enter, or chose files or a place for one. |
| `on_reject(handler)` | `Callable[[], object]` | The user chose the button that says no. |
| `on_cancel(handler)` | `Callable[[], object]` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(window)`, `destroy()`.

```python
def save_and_close() -> None:
    save()
    window.close()

def ask() -> None:
    (
        ui.message()
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save")
        .on_confirm(save_and_close)
        .reject("Don't save")
        .on_reject(window.close)
        # Without a handler, all stays as it is.
        .cancel("Cancel")
        # Returns at once: what follows the answer is in the handlers.
        .open(window)
    )

window.on_close_requested(ask)
```

### OpenDialog

The platform's dialog in which the user chooses files or folders that there are, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

`open` shows it over a window. The handler of `on_confirm` gets full paths; reading and writing is up to the application. `on_cancel` runs for everything else that ends the dialog on the user's side. It is answered once, and the node is destroyed after the handler. With `extensions` only files that end in one of them are offered, and without any, all are.

`ui.open_dialog()` makes one, a `OpenDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(title: str \| Signal[str])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `extensions(extensions: Texts \| Signal[Texts])` | `[]` | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `multiple(multiple: bool \| Signal[bool])` | `False` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |
| `folder(folder: bool \| Signal[bool])` | `False` | Whether the user chooses folders instead of files; `extensions` has no meaning then. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `Callable[[list[str]], object]` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `paths`: The full path of each file or folder that was chosen, at least one. |
| `on_cancel(handler)` | `Callable[[], object]` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(window)`, `destroy()`.

```python
def load_all(paths: list[str]) -> None:
    for path in paths:
        load(path)

def open_files() -> None:
    (
        ui.open_dialog()
        .extensions(["txt", "md"])
        .multiple(True)
        # Runs only if the user has chosen something, so `paths` has at least one.
        .on_confirm(load_all)
        # Returns at once: the platform shows its dialog after this turn.
        .open(window)
    )

button = ui.button().id("open").text("Open…").on_click(open_files)
```

### SaveDialog

The platform's dialog in which the user says where a file goes and what it is called, over a window that cannot be operated meanwhile. It writes nothing. The first answer destroys it, after its handler.

`open` shows it over a window. The handler of `on_confirm` gets the full path; writing is up to the application. It asks before it replaces a file, so the application does not ask again. `file_name` is a name alone, without a folder. It is answered once, and the node is destroyed after the handler.

`ui.save_dialog()` makes one, a `SaveDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(title: str \| Signal[str])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `extensions(extensions: Texts \| Signal[Texts])` | `[]` | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `file_name(file_name: str \| Signal[str])` | `""` | The name that the file has if the user gives no other: a name alone, without a folder. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `Callable[[str], object]` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `path`: The full path of the file, which need not exist. The user has agreed to replace it if it does. |
| `on_cancel(handler)` | `Callable[[], object]` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(window)`, `destroy()`.

```python
def save_to(path: str) -> None:
    # The platform has asked already whether to replace a file.
    save(path)
    window.close()

def save_as() -> None:
    (
        ui.save_dialog()
        .file_name("notes.txt")
        .extensions(["txt"])
        .on_confirm(save_to)
        # Without a handler for `cancel`, all stays as it is.
        .open(window)
    )

def ask() -> None:
    (
        ui.message()
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save…")
        .on_confirm(save_as)
        .reject("Don't save")
        .on_reject(window.close)
        .cancel("Cancel")
        .open(window)
    )

window.on_close_requested(ask)
```

### Column

Lays out its children from top to bottom.

`gap` is the space between its children and `padding` that around them, in logical pixels. `align` is `start` by default, so children keep their natural size: set it to `stretch` where fields, rows and buttons should fill the width. Give `grow` 1 to the child that takes the rest of the height. A child that is hidden with `visible` false takes no space and no gap.

`ui.column()` makes one, a `Column`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(gap: float \| Signal[float])` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(padding: float \| Insets \| Signal[float \| Insets])` | `0` | Space between the container's edges and its children. Smallest: `0`. |
| `align(align: Align \| Signal[Align])` | `Align.START` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `justify(justify: Justify \| Signal[Justify])` | `Justify.START` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children([first, second])`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
name = ui.text_input()
column = (
    ui.column()
    .padding(16)
    .gap(8)
    .align(Align.STRETCH)
    .justify(Justify.CENTER)
    # The text of the Label is the name of the field, also for screen readers.
    .child(ui.label().text("Name").names(name))
    .child(name)
    # One node can leave the `align` of its container.
    .child(ui.button().text("Save").align_self(AlignSelf.END))
)
```

### Row

Lays out its children from left to right.

`gap` is the space between its children and `padding` that around them, in logical pixels. Give `grow` 1 to the child that takes the rest, such as the TextInput next to a Button. `grow` and `justify` do nothing in a Row that is only as wide as its children, as it has no free space: stretch the Row. A child that is hidden with `visible` false takes no space and no gap.

`ui.row()` makes one, a `Row`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(gap: float \| Signal[float])` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(padding: float \| Insets \| Signal[float \| Insets])` | `0` | Space between the container's edges and its children. Smallest: `0`. |
| `align(align: Align \| Signal[Align])` | `Align.START` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `justify(justify: Justify \| Signal[Justify])` | `Justify.START` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children([first, second])`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
row = (
    ui.row()
    .gap(8)
    .align(Align.CENTER)
    .child(ui.text_input().accessible_label("Search").grow(1))
    .child(ui.button().text("Find"))
)
```

### Grid

Lays out its children in rows and columns, which they fill row by row. A column that has a child with `grow` takes the rest of the width.

Its rows have `columns` cells each, and an invisible child takes none. A column is as wide as its widest child, unless one of them has `grow`: then it takes a share of the rest of the width. A form is a Grid of two columns, a Label and its field by turns, with `grow` 1 on the fields. `column_span` lets a child take several columns of its row, and has no effect outside a Grid. A ScrollView in a Grid needs a `height` or `max_height` to scroll.

`ui.grid()` makes one, a `Grid`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `columns(columns: float \| Signal[float])` | `1` | How many columns the Grid has. The whole part counts, and no more than 1,000. Smallest: `1`. |
| `gap(gap: float \| Signal[float])` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(padding: float \| Insets \| Signal[float \| Insets])` | `0` | Space between the container's edges and its children. Smallest: `0`. |
| `align(align: Align \| Signal[Align])` | `Align.START` | Placement of the children on the cross axis; in a Grid, of each child in its row. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children([first, second])`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
news = ui.state(False)
# Cells are filled row by row. The column of the fields has `grow` and takes
# the rest of the width, that of the labels is as wide as the widest.
name, city = ui.text_input(), ui.text_input()
form = (
    ui.grid()
    .columns(2)
    .gap(8)
    .padding(16)
    .align(Align.CENTER)
    .child(ui.label().text("Name").names(name))
    .child(name.grow(1))
    .child(ui.label().text("City").names(city))
    .child(city.grow(1))
    # Takes both columns of a row of its own, and makes neither wider.
    .child(
        ui.checkbox()
        .text("Send me news")
        .checked(news)
        .on_change(news.set)
        .column_span(2)
    )
)
```

### ScrollView

Shows one child, which may be larger than the view, and lets the user scroll it.

Put what may not fit into a ScrollView: it takes one child, usually a Column, and scrolls along its `axis`. Let it fill its container in the direction in which it scrolls, with `grow` 1 along that direction or `align` `stretch` across it, or give it a `height`; the containers around it fill theirs in the same way. Then it takes what the others leave, at least 100 pixels, and else it is as large as its content. `scroll_into_view` shows a node.

`ui.scroll_view()` makes one, a `ScrollView`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `axis(axis: ScrollAxis \| Signal[ScrollAxis])` | `ScrollAxis.VERTICAL` | Direction in which the content scrolls; in the other one it fills the view. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
lines = ui.column()
# Lower than its content, it scrolls. With `grow` it takes the room there is.
log = ui.scroll_view().id("log").height(200).child(lines)

def add_line() -> None:
    line = ui.label().text("One more")
    lines.child(line)
    # Shows the new line, also if the user has scrolled up.
    line.scroll_into_view()

add = ui.button().text("Add a line").on_click(add_line)
column = ui.column().align(Align.STRETCH).child(log).child(add)
```

### Tabs

Shows one of several pages, and a row of tabs with which the user chooses another. Without a `value` that names one, it is the first.

`value` names the page that is shown, by its `key`, or by its text if it has none; an empty or unknown one shows the first visible page. `on_change` comes when the user has chosen another page. All pages exist at once and keep their state, but what is on a page that is not shown counts as hidden. The Tabs are as large as the largest page, so put a long page into a ScrollView.

`ui.tabs()` makes one, a `Tabs`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `value(value: str \| Signal[str])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[str], object]` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `child(node)`, `children([first, second])`, `insert(index, node)`, `clear()`, `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
server = ui.column().padding(16).gap(8)
general = ui.column().padding(16).child(ui.checkbox().text("Start at login"))
page = ui.state("general")
settings = (
    ui.tabs()
    .id("settings")
    # Which page is shown. Without a `value` it is the first, and the user
    # chooses: an application needs this only to know or to change the page.
    .value(page)
    .on_change(page.set)
    .child(ui.tab().text("General").key("general").child(general))
    .child(ui.tab().text("Server").key("server").child(server))
)
# Shows the other page. What is on the first one stays as it is.
page.set("server")
```

### Tab

A page of Tabs, with the text of its tab.

It takes one child. Give it a `key` where its text changes, as in "Inbox (3)": without one, the page that is shown has another name then. Its child fills it like the child of a Window, and what sticks out is cut off. Where it needs more, put a Column into it.

`ui.tab()` makes one, a `Tab`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `key(key: str \| Signal[str])` | `""` | What the `value` of the Tabs calls this page; empty means its `text`. It is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `child(node)`, `detach()`, `destroy()`.

```python
unread = ui.state(3)
# The `key` stays the same while the text changes. Without one, the text is the key.
inbox = ui.tab().key("inbox").text(unread.map(lambda unread: f"Inbox ({unread})"))
inbox.child(ui.scroll_view().child(ui.column()))
sent = ui.tab().text("Sent").child(ui.column())
mail = ui.tabs().value("Sent").child(inbox).child(sent)
```

### Label

A piece of read-only text.

Leave its height to the layout: what does not fit is cut off, and the inspection reports `text_clipped`. An empty Label is one line high and has no width. `wrap` is true by default.

`style` makes it a heading, which screen readers find as one: `title` for that of a page, `heading` for that of a section. `names` takes the control beside it, or a container, whose name for screen readers is then the text of the Label, unless it has an `accessible_label`. A second Label for the same control is an error.

`ui.label()` makes one, a `Label`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `wrap(wrap: bool \| Signal[bool])` | `True` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |
| `style(style: TextStyle \| Signal[TextStyle])` | `TextStyle.BODY` | Whether the text is a heading, for the eyes and for screen readers. |
| `names(other: Child)` | none | The node that the text of the Label names for assistive technology, as if it were its `accessible_label`, which wins if there is one. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
# The heading of a page, for the eyes and for screen readers.
title = ui.label().text("Downloads").style(TextStyle.TITLE)
files = ui.state(3)
status = ui.label().id("status").text(files.map(lambda files: f"{files} files"))
```

### Button

A push button.

Its `on_click` runs when the user presses it. `primary` marks the one that Enter presses in its Window or Dialog, and gives it the colour that the platform has for such a button. The control with the focus comes first, so a Button with the focus presses itself. A key that is held down counts once.

`ui.button()` makes one, a `Button`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `primary(primary: bool \| Signal[bool])` | `False` | Whether Enter presses this button in its window, unless the control with the focus takes the key. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `Callable[[], object]` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
saved = ui.state(0)
save = (
    ui.button()
    .id("save")
    .text("Save")
    .enabled(saved.map(lambda saved: saved < 3))
    .on_click(lambda: saved.update(lambda saved: saved + 1))
)
```

### TextInput

A single-line text field.

`on_change` gets the text that the user has made, and `on_submit` runs for Enter. A TextInput without a handler for `on_submit` leaves Enter to the primary button. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`: a `placeholder` is not a name.

`ui.text_input()` makes one, a `TextInput`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: str \| Signal[str])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `placeholder(placeholder: str \| Signal[str])` | `""` | Hint shown while the text input is empty. The core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[str], object]` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `on_submit(handler)` | `Callable[[], object]` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
name = ui.state("")
entered = ui.state("")
text_input = (
    ui.text_input()
    .id("name")
    .accessible_label("Name")
    .placeholder("Your name")
    .value(name)
    # The state takes over what the user types. Without this, no edit stays.
    .on_change(name.set)
    # Enter.
    .on_submit(lambda: entered.set(name.get()))
)
```

### TextArea

A text field with several lines, which scrolls by itself.

`value` has `\n` alone between its lines, and each `on_change` carries the whole text. By nature it is as wide as a TextInput and four lines high and does not grow with its content, so give it `grow` or a `height`. Enter starts a new line, and Tab leaves it. It has no `placeholder`, so give it an `accessible_label`.

`ui.text_area()` makes one, a `TextArea`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: str \| Signal[str])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `wrap(wrap: bool \| Signal[bool])` | `True` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[str], object]` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
notes = ui.state("Milk\nBread")
text_area = (
    ui.text_area()
    .id("notes")
    .accessible_label("Notes")
    # Four lines high without this.
    .grow(1)
    .value(notes)
    .on_change(notes.set)
)
```

### Checkbox

A box the user can check, with a label.

Take it for something that is on or off. `on_change` gets the new state when the user changes it. A `checked` that follows a state needs that handler to set it, or what the user has done is undone. For a setting that takes effect at once, take a Toggle.

`ui.checkbox()` makes one, a `Checkbox`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `checked(checked: bool \| Signal[bool])` | `False` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[bool], object]` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
is_accepted = ui.state(False)
terms = (
    ui.checkbox()
    .id("terms")
    .text("I accept the terms")
    .checked(is_accepted)
    .on_change(is_accepted.set)
)
```

### Toggle

A switch that is on or off, with a label.

Take it for a setting that takes effect at once. Its text is at the left and the switch at the right end of its frame, and a click on the text switches too. `on_change` gets the new state. In a frame that is too narrow for both, the switch keeps its place and the text is cut off before it.

`ui.toggle()` makes one, a `Toggle`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `checked(checked: bool \| Signal[bool])` | `False` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[bool], object]` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
is_dark = ui.state(False)
dark = (
    ui.toggle().id("dark").text("Dark mode").checked(is_dark).on_change(is_dark.set)
)
```

### Slider

A handle on a line that the user moves to choose a number.

For a number where about is enough; where it must be exact, take a TextInput. It allows `minimum` plus whole steps up to `maximum`, and `maximum` itself; with `step` 0 every number between the limits. `on_change` comes for each move while the user drags. It is 160 pixels wide where nothing else says so, and the wheel never changes its value.

`ui.slider()` makes one, a `Slider`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: float \| Signal[float])` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `minimum(minimum: float \| Signal[float])` | `0` | The smallest number the user can choose. |
| `maximum(maximum: float \| Signal[float])` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `step(step: float \| Signal[float])` | `1` | How far apart the numbers are that the user can choose, counted from `minimum`; 0 for no steps. Smallest: `0`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[float], object]` | The user changed the node's value. The handler gets `value`: The number the control shows: where a Slider stands, or how far a ProgressBar is. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
volume = ui.state(30.0)
slider = (
    ui.slider()
    .id("volume")
    .accessible_label("Volume")
    .step(5)
    .value(volume)
    .on_change(volume.set)
)
```

### ProgressBar

A bar that shows how far some work is.

The part `value` / `maximum` of its bar is filled. With `indeterminate` it shows that something goes on, in the way of the platform, and ignores `value`. It takes no focus. It is 160 pixels wide where nothing else says so, and needs a name: from a Label that `names` it, or its `accessible_label`.

`ui.progress_bar()` makes one, a `ProgressBar`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: float \| Signal[float])` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `maximum(maximum: float \| Signal[float])` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `indeterminate(indeterminate: bool \| Signal[bool])` | `False` | Whether the progress is unknown: the bar then moves by itself and shows no `value`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
done = ui.state(3.0)
progress = (
    ui.progress_bar().id("upload").accessible_label("Upload").maximum(8).value(done)
)
```

### Image

A picture. Without an `accessible_label` it is decoration, which screen readers pass over.

The application gives the bytes of a PNG or JPEG file as `data`. By nature it has the size of the picture, one pixel of the file for one logical pixel, and `fit` says how it lies in a frame of other proportions. Without an `accessible_label` it is decoration. What is no picture shows nothing, and the inspection reports `broken_image`; the call cannot fail.

`ui.image()` makes one, a `Image`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `data(data: Data \| Signal[Data])` | `b""` | The file of the picture, PNG or JPEG. One pixel of it is one logical pixel, unless the Image has a `width`: then the height follows. By itself it gets no narrower than the picture: a large one that is to follow its window has a `width` of 0 and `grow` in a Row. |
| `fit(fit: ImageFit \| Signal[ImageFit])` | `ImageFit.CONTAIN` | How the picture lies in a frame of other proportions. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
file = Path(__file__).with_name("logo.png").read_bytes()
logo = (
    ui.image().id("logo").accessible_label("Logo of Example").data(file).width(120)
)
```

### Select

Shows one of several options and lets the user choose another from a list.

Take it for more than about five options. `value` is the text of the chosen option, and empty means that none is. Two equal options, or an empty one, are an error. A `value` that is none of the options shows nothing and stays, so `options` and `value` may change in either order. `on_change` comes once, when the user has chosen.

`ui.select()` makes one, a `Select`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `options(options: Texts \| Signal[Texts])` | `[]` | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `value(value: str \| Signal[str])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[str], object]` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
paper = ui.state("A4")
format = (
    ui.select()
    .id("format")
    .accessible_label("Paper")
    .options(["A4", "Letter", "Legal"])
    .value(paper)
    .on_change(paper.set)
)
```

### RadioGroup

Shows several options one below the other, each with a radio button, of which the user chooses one.

Take it for one of a few options, all in sight. What a Select says of `value`, of the options and of what the application sets holds for it too. `on_change` comes once for each choice of the user. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`.

`ui.radio_group()` makes one, a `RadioGroup`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `options(options: Texts \| Signal[Texts])` | `[]` | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `value(value: str \| Signal[str])` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[str], object]` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
sides = ui.state("One")
printed = (
    ui.radio_group()
    .id("sides")
    .accessible_label("Sides")
    .options(["One", "Both"])
    .value(sides)
    .on_change(sides.set)
)
```

### Table

Shows the texts of many records as rows, which can be selected, below the headers of its columns.

It scrolls by itself: give it `grow` or a `height`. The selection is a list of keys, also without `multiple`, so it survives sorting; `on_change` gets all that are selected, and `on_submit` runs for Enter and a double click. A `selection` that follows a state needs `on_change` to set it, and the key of a removed record stays in the selection until the user selects again: reading the record by its key tells whether it is still there. `scroll_to` brings the row of a key into view.

`ui.table()` makes one, a `Table`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `selection(selection: Texts \| Signal[Texts])` | `[]` | Keys of the selected records. A key that no record has is kept and shows nothing. |
| `multiple(multiple: bool \| Signal[bool])` | `False` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[list[str]], object]` | The user changed the node's value. The handler gets `selection`: Keys of the selected records. A key that no record has is kept and shows nothing. |
| `on_submit(handler)` | `Callable[[], object]` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `child(node)`, `children([first, second])`, `insert(index, node)`, `clear()`, `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `records(records, function)`, `scroll_to(key)`, `detach()`, `destroy()`.

```python
# Each has a key, a text that no other one has.
files = ui.records(read_folder(), key=lambda file: file.path)
# The keys of the selected records.
chosen: State[list[str]] = ui.state([])
table = (
    ui.table()
    .id("files")
    .accessible_label("Files")
    .multiple(True)
    .child(ui.table_column().text("Name").grow(1))
    .child(ui.table_column().text("Size").width(90))
    .records(files, lambda file: [file.name, f"{file.size} kB"])
    .on_change(chosen.set)
    # Enter, or a double click.
    .on_submit(lambda: open_all(chosen.get()))
)
count = files.map(lambda files: f"{len(files)} files")
# Changes one row, and looks at nothing else.
files.update("src/main.rs", lambda file: replace(file, size=13))

# A right click selects the row first, so it is among the chosen ones.
def delete() -> None:
    for key in chosen.get():
        files.remove(key)

table.context_menu(ui.menu().child(ui.menu_item().text("Delete").on_click(delete)))
```

### TableColumn

A column of a Table, with its header.

`text` is its header. The Table does not sort: name the column to the records with `keep_sorted`, and a click on it sorts them and keeps them so. Else the application sorts, in `on_click` of the TableColumn, and `sort` shows the arrow. A column is 120 pixels wide where `width` says nothing else, and what is left of the width of the Table is shared by `grow`. The user may drag its width, and the application does not learn of that.

`ui.table_column()` makes one, a `TableColumn`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `width(width: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `grow(grow: float \| Signal[float])` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `text_align(text_align: TextAlign \| Signal[TextAlign])` | `TextAlign.START` | Where the texts of the column and its header are. |
| `sort(sort: SortOrder \| Signal[SortOrder])` | `SortOrder.NONE` | The arrow in the header. The rows are as the records are, which the application sorts, unless the records are kept sorted: then they set this. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `Callable[[], object]` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `detach()`, `destroy()`.

```python
files = ui.records(read_folder(), key=lambda file: file.path)
name = ui.table_column().id("name").text("Name").grow(1)
size = ui.table_column().id("size").text("Size").width(90)
size.text_align(TextAlign.END)

# The application sorts, and says where the arrow is.
def sort_by_name() -> None:
    files.sort(key=lambda file: file.name)
    name.sort(SortOrder.ASCENDING)
    size.sort(SortOrder.NONE)

def sort_by_size() -> None:
    files.sort(key=lambda file: file.size, reverse=True)
    size.sort(SortOrder.DESCENDING)
    name.sort(SortOrder.NONE)

name.on_click(sort_by_name)
size.on_click(sort_by_size)
```

### Separator

A line across its container, between what comes before and after it.

It is upright in a Row and lies elsewhere. It has no property for its direction and takes no focus. Its thickness is that of the platform. In a Menu it divides the items.

`ui.separator()` makes one, a `Separator`. It has no children.

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```python
line = ui.separator().id("line")
```

### Menu

A list of commands that opens: in the menu bar of a Window, or beside an item of another Menu. A Separator divides its items.

The Menus of a Window are its menu bar, and a Window takes any number of them besides its one child. A Menu in a Menu opens beside its entry. A Menu has no frame and takes no part in the layout. `context_menu` gives a node in a container a Menu of its own.

On macOS the Menus are in the bar of the screen while the window is in front.

The guidelines of GNOME want no menu bar but a button in the title bar; Nativane shows a bar there too for now.

`ui.menu()` makes one, a `Menu`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `child(node)`, `children([first, second])`, `insert(index, node)`, `clear()`, `detach()`, `destroy()`.

```python
(
    window.child(
        ui.menu()
        .text("File")
        .child(
            ui.menu_item()
            .text("Save")
            .shortcut("Ctrl+S")
            .enabled(is_changed)
            .on_click(save)
        )
        .child(ui.separator())
        # Asks each window to close, as its button does.
        .child(ui.menu_item().role(MenuRole.QUIT))
    ).child(
        ui.menu()
        .text("Edit")
        .child(ui.menu_item().role(MenuRole.UNDO))
        .child(ui.menu_item().role(MenuRole.REDO))
        .child(ui.separator())
        .child(ui.menu_item().role(MenuRole.CUT))
        .child(ui.menu_item().role(MenuRole.COPY))
        .child(ui.menu_item().role(MenuRole.PASTE))
    )
)
```

### MenuItem

A command in a Menu.

Its `on_click` runs when the user chooses it. A MenuItem with a `role` such as "quit" or "copy" has the text and the shortcut of the platform, and does its work without a handler; only the roles "about" and "settings" need one. `checked` shows a mark that only the application sets. A shortcut belongs to the item in the menu bar; in a context menu it is only shown.

`ui.menu_item()` makes one, a `MenuItem`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `checked(checked: bool \| Signal[bool])` | `False` | Whether the box, the switch or the item of a menu is checked. |
| `shortcut(shortcut: str \| Signal[str])` | `""` | Keys that choose the item while its menu is closed, such as "Ctrl+S": Ctrl, Alt, Shift, then a letter, a digit, F1 to F12 or a named key such as Delete, Up or Plus. Ctrl is Command on macOS. Empty means none. |
| `role(role: MenuRole \| Signal[MenuRole])` | `MenuRole.NONE` | What the item is for, if every platform has such an item. It then has the text and the shortcut of the platform where the application sets none. |

Shared properties: [common](#shared-common), [control](#shared-control).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `Callable[[], object]` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `detach()`, `destroy()`.

```python
wraps = ui.state(True)
item = (
    ui.menu_item()
    .text("Wrap lines")
    .checked(wraps)
    # `checked` shows a mark and nothing else: the handler changes it.
    .on_click(lambda: wraps.update(lambda on: not on))
)
```

### List

Shows many records as rows of nodes, which a function of the application builds: only those in view and some around them. All rows are equally high.

Nothing in it can be selected; a row has buttons instead. The function of `records` builds the row of one record and returns its node, which may have others in it; it gets a signal of the record, which changes with it. It runs once each time a row is built, for those in view and some around them, and again for one that comes back after scrolling. It changes nothing: making a state and changing records are errors there. What it makes, such as handlers and signals with all that they capture, goes with the row. If it fails, the row stays empty and the error goes where those of handlers go.

The signal of the record is a `Signal[T]`.

`ui.list()` makes one, a `List`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `row_height(row_height: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Height of each row in logical pixels; `auto` is that of the first row that the List makes, at the width that it has then, and stays so. A row that needs more is cut off, and its own size has no effect. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `records(records, function)`, `scroll_to(key)`, `detach()`, `destroy()`.

```python
tasks = ui.records(read_tasks(), key=lambda task: task.key)

# Builds the row of one record, whose signal it gets. `ui.state` is an error in
# there: what has to last belongs into the record.
def row(task: Signal[Task]) -> Checkbox:
    return (
        ui.checkbox()
        .text(task.map(lambda task: task.title))
        .checked(task.map(lambda task: task.is_done))
        .on_change(lambda on: tasks.put(replace(task.get(), is_done=on)))
    )

rows = ui.list().id("tasks").accessible_label("Tasks").grow(1).records(tasks, row)
```

### NativeHost

Hosts one platform widget supplied by the application.

What no kind of node offers, such as a drawing, a video or a browser view, is a widget of the platform in a NativeHost. It is a leaf in the layout. Give it `grow`, or a `width` and a `height`, where the widget has no size of its own. The widget gets the wheel first. An agent sees only its type and frame, unless `kind_name`, `value` and `parts` tell more. It sets a value and clicks on a part only through `on_set_value` and `on_click_part`, which do what the user does there.

`ui.native_host()` makes one, a `NativeHost`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: str \| Signal[str])` | `""` | What the widget shows, as a text for an agent, such as "3" for a rating. The user does not see it. |
| `kind_name(kind_name: str \| Signal[str])` | `""` | What kind of control the widget is, for an agent, such as "Rating". Shown in place of NativeHost. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_set_value(handler)` | `Callable[[str], object]` | An agent asks for a value: do what the user does to choose it. Never sent for what the user does. The handler gets `value`: The value that the widget is to have. |
| `on_click_part(handler)` | `Callable[[str], object]` | An agent clicks on one of the `parts`: do what a click of the user there does. Never sent for one of the user. The handler gets `part`: The name of the part. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`, `content(widget)`, `remove_content()`, `follow(signal, function)`, `parts(function)`.

```python
# The GTK of this module, in the version that Nativane uses.
from nativane.gtk import Gtk

volume = ui.state(50.0)
scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1)
# What happens in the widget comes into the interface through a state.
scale.connect("value-changed", lambda scale: volume.set(scale.get_value()))
# A widget asks for little space, so say what it gets.
host = (
    ui.native_host()
    .id("volume")
    .accessible_label("Volume")
    .width(200)
    .content(scale)
    # And the state into the widget.
    .follow(volume, scale.set_value)
)
```

## Shared properties

### Shared: common

Every kind has these.

| Property | Default | What it is |
|---|---|---|
| `id(id: str \| Signal[str])` | `""` | Application-chosen name of the node for tests and agents; empty means none. |
| `visible(visible: bool \| Signal[bool])` | `True` | Whether the node is shown; an invisible node takes no space. |
| `accessible_label(accessible_label: str \| Signal[str])` | `""` | Name of the node for assistive technology. |
| `accessible_description(accessible_description: str \| Signal[str])` | `""` | Longer description of the node for assistive technology. |

### Shared: control

Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `TableColumn` has these.

| Property | Default | What it is |
|---|---|---|
| `enabled(enabled: bool \| Signal[bool])` | `True` | Whether the user can operate the node. |

### Shared: item

How a node takes part in its container's layout. Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `Tab` and `TableColumn` and `Menu` and `MenuItem` has these.

| Property | Default | What it is |
|---|---|---|
| `width(width: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(height: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Height in logical pixels; for a Window or Dialog, the initial content height. |
| `min_width(min_width: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Smallest width the layout may give the node. |
| `min_height(min_height: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Smallest height the layout may give the node. |
| `max_width(max_width: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Largest width the layout may give the node. |
| `max_height(max_height: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Largest height the layout may give the node. |
| `grow(grow: float \| Signal[float])` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `shrink(shrink: float \| Signal[float])` | `1` | How readily the node gives up size when space is short. Smallest: `0`. |
| `align_self(align_self: AlignSelf \| Signal[AlignSelf])` | `AlignSelf.AUTO` | Placement on the cross axis, overriding the container's `align`. |
| `column_span(column_span: float \| Signal[float])` | `1` | How many columns of a Grid the node takes. It counts only in a Grid. The whole part counts, and more than the Grid has counts as all of them. Smallest: `1`. |

## Other methods

| Method | Kinds | What it does |
|---|---|---|
| `child(node)` | Window, Dialog, Column, Row, Grid, ScrollView, Tabs, Tab, Table, Menu | Adds a node after the other children. One that is a child already, here or elsewhere, is moved. A Window, a Dialog and a ScrollView take one only. |
| `children([first, second])` | Column, Row, Grid, Tabs, Table, Menu | Adds several nodes, as `child` does. |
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
| `Align.START` | At the start of the cross axis. |
| `Align.CENTER` | Centered on the cross axis. |
| `Align.END` | At the end of the cross axis. |
| `Align.STRETCH` | Stretched to fill the cross axis. |

### AlignSelf

How one node is placed on the cross axis of its container.

| Value | What it means |
|---|---|
| `AlignSelf.AUTO` | As the container's `align` says. |
| `AlignSelf.START` | At the start of the cross axis. |
| `AlignSelf.CENTER` | Centered on the cross axis. |
| `AlignSelf.END` | At the end of the cross axis. |
| `AlignSelf.STRETCH` | Stretched to fill the cross axis. |

### Justify

How a container distributes its children on the main axis.

| Value | What it means |
|---|---|
| `Justify.START` | Packed at the start of the main axis. |
| `Justify.CENTER` | Packed in the middle of the main axis. |
| `Justify.END` | Packed at the end of the main axis. |
| `Justify.SPACE_BETWEEN` | The free space is spread evenly between the children. |

### ScrollAxis

The direction in which the content of a ScrollView scrolls.

| Value | What it means |
|---|---|
| `ScrollAxis.VERTICAL` | Up and down. |
| `ScrollAxis.HORIZONTAL` | To the left and to the right. |

### TextAlign

Where the texts of a TableColumn are.

| Value | What it means |
|---|---|
| `TextAlign.START` | At the left. |
| `TextAlign.CENTER` | In the middle. |
| `TextAlign.END` | At the right, as numbers are. |

### SortOrder

What the arrow in the header of a TableColumn says about the order of the rows.

| Value | What it means |
|---|---|
| `SortOrder.NONE` | No arrow: the rows are not sorted by this column. |
| `SortOrder.ASCENDING` | The smallest first. |
| `SortOrder.DESCENDING` | The largest first. |

### MenuRole

What a MenuItem is for, if every platform has such an item.

| Value | What it means |
|---|---|
| `MenuRole.NONE` | Something of the application. |
| `MenuRole.ABOUT` | Tells about the application, which shows that in its handler. |
| `MenuRole.SETTINGS` | Opens the settings of the application, which does that in its handler. |
| `MenuRole.QUIT` | Asks each Window to close. |
| `MenuRole.UNDO` | Takes back the last edit in the control with the focus. |
| `MenuRole.REDO` | Repeats what was taken back. |
| `MenuRole.CUT` | Moves what is selected to the clipboard. |
| `MenuRole.COPY` | Copies what is selected to the clipboard. |
| `MenuRole.PASTE` | Puts in what the clipboard has. |
| `MenuRole.SELECT_ALL` | Selects all in the control with the focus. |

### ImageFit

How the picture of an Image lies in a frame of other proportions.

| Value | What it means |
|---|---|
| `ImageFit.CONTAIN` | All of it, as large as fits, in the middle. |
| `ImageFit.COVER` | It fills the frame, and what sticks out of the middle is cut off. |
| `ImageFit.FILL` | Stretched to the frame, out of its proportions. |

### TextStyle

What the text of a Label is: how it looks, and what screen readers say of it.

| Value | What it means |
|---|---|
| `TextStyle.BODY` | A text like any other. |
| `TextStyle.HEADING` | The heading of a section, of level 2. |
| `TextStyle.TITLE` | The title of a page, a heading of level 1. |
