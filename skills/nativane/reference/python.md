<!-- Generated from the API of Nativane. Do not edit. -->
# Nativane in Python

The API of Nativane for applications in Python, on Linux with GTK4, and on Windows and macOS with their own controls. [SKILL.md](../SKILL.md) has what holds for every language: the layout rules, and how to look at and operate a running application.

Contents: [Install it](#install-it), [A whole application](#a-whole-application), [How it works](#how-it-works), [States and signals](#states-and-signals), [Rows that come and go](#rows-that-come-and-go), [Other threads](#other-threads), [Errors](#errors), [Quitting](#quitting), [Widgets of the platform](#widgets-of-the-platform), [Node kinds](#node-kinds), [Shared properties](#shared-properties), [Other methods](#other-methods), [Enums](#enums).

## Install it

Nothing is published on PyPI. The package is in a checkout of the repository, on a shared library that is built from it with Rust 1.92 or later. It needs Python 3.11 or later and no other package; on Linux also GTK 4.14 or later with its development files (`libgtk-4-dev` on Debian), on Windows the build tools of Visual Studio, and on macOS the command line tools of Xcode (`xcode-select --install`), both for Rust. With the checkout in `../nativane`:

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

Then start the application, here with the inspection switched on, which the library has by default:

```sh
NATIVANE_INSPECT=1 python3 notes.py
```

```powershell
$env:NATIVANE_INSPECT = 1
python notes.py
```

A wheel that brings the library along is built with `NATIVANE_LIBRARY=$PWD/target/release/libnativane_ffi.so uv build --wheel bindings/python` in the checkout, after `cargo build --release -p nativane-ffi`. On macOS the file is `libnativane_ffi.dylib`, on Windows `nativane_ffi.dll`. There, `pythonw` runs an application without a console, where printed errors are lost.

On macOS any Python 3.11 or later will do, that of Homebrew, python.org or uv, but not the older `/usr/bin/python3`. `App.run` has to be called on the main thread; on another it raises a `RunError`. In the Dock and the menu bar the application has the name of the interpreter. Command and Q asks every window to close, as the user does with its button. `NATIVANE_BACKGROUND=1` keeps its windows behind those of others, for tests.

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
- `ui` makes everything: a method for each kind of node, `state`, `post` and `quit`.
- A node is a handle with a method for each property and event. Each returns the node, so calls can be chained, and the same call changes the node later: `label.text("Done")`.
- A window takes one child, usually a column. A node is shown only once it is in a window.
- A number is a length in logical pixels, and equal insets on all sides. `Insets(top, right, bottom, left)` sets each side, and `Length.AUTO` is no fixed size.
- A handler is a function; a method that registers it works as a decorator too: `@button.on_click`. It replaces the handler set before.
- **In a loop, a `lambda` sees the last value of the variable.** Make each row in a function of its own, or use `functools.partial`.
- A number is not a text: `f"{n}"`.
- Everything has type annotations, which mypy and pyright check.

## States and signals

`ui.state(value)` makes a `State`, which `set` and `update` change and `get` reads. The function of `update` returns the new value. `map` and `combine` derive a `Signal`, which is read only. A `State` is a `Signal` too, and every signal has `get`. A signal cannot be used as a condition: call `get`. A property that is given a state or a signal follows it; a property that is given a value stops following.

State goes one way. A text input or check box that follows a state needs `on_change` to set it, or what the user enters is undone. The values of a node cannot be read back from it: what the program needs later is in a state.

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

A list is a column that gets a row for each entry, made in a handler and removed with `destroy`. Keep the data of all rows in one state, with an id for each, as `Tasks` above; what removes a row changes the state and destroys the row.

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

## Other threads

Only `ui.post` and `ui.quit` may be called on another thread; another call there is an error. `post(function, *arguments)` runs the function on the thread of the application, in its next turn. A handler that waits or computes for long stops the whole interface, so do that in a thread. However much is posted, the window goes on to react, but the functions run later and later. So report at most as often as the screen changes, about 60 times in a second, and the last state instead of every step. There is no support for `asyncio`: run its loop in a thread and post the results.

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

`window.close()` closes one window. To ask before a window closes, give it `on_close_requested`, as in the example of [Window](#window).

## Widgets of the platform

What no kind of node offers, such as a slider or a drawing, is a widget of the platform in a `NativeHost`.

On Linux it is one of GTK, made with PyGObject. Import `Gtk` from `nativane.gtk`, which asks for the right version. The example is under [NativeHost](#nativehost).

On Windows it is a window, given by the number of its `HWND`, as ctypes and pywin32 have it. `nativane.win32.control` makes one of the controls that Windows has:

```python
# The class of the control, its text, its styles, and its natural size.
ws_tabstop = 0x00010000
calendar = control(ui, "SysMonthCal32", "", ws_tabstop, 230, 165)
host = ui.native_host().accessible_label("Calendar").content(calendar)
```

An `HWND` of any other origin is a child window of the thread of the application whose parent is `HWND_MESSAGE`. It belongs to the application, which destroys it once the host has let it go. What a control tells its parent, such as `WM_NOTIFY`, comes back to the control with `OCM__BASE` added to the number of the message, where a procedure set with `SetWindowSubclass` gets it.

On macOS it is a view of AppKit, made with PyObjC (`pyobjc-framework-Cocoa`): `ui.native_host().content(NSDatePicker.alloc().init())`, after `from AppKit import NSDatePicker`. Any `NSView` that is in no other view will do, and the host keeps it. Its natural size is what AppKit knows of it, and otherwise the size that it has when it comes, so a view that only draws is made with a frame, or the node gets a width and a height. A view from elsewhere is given by its address in a `ctypes.c_void_p`; a wrong address ends the program.

## Node kinds

The kinds are `Window`, `Dialog`, `Message`, `Column`, `Row`, `ScrollView`, `Label`, `Button`, `TextInput`, `Checkbox`, `Toggle`, `Slider`, `ProgressBar`, `Select`, `Separator`, `NativeHost`. Signatures are without `self`, and each method returns the node.

### Window

A top-level window of the application.

`ui.window()` makes one, a `Window`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(title: str \| Signal[str])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words. |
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

`ui.dialog()` makes one, a `Dialog`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(title: str \| Signal[str])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words. |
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

`ui.message()` makes one, a `Message`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(title: str \| Signal[str])` | `""` | Title of the window; of a Message, the question or what has happened, in a few words. |
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `confirm(confirm: str \| Signal[str])` | `"OK"` | Text of the button that confirms, which is always there: an empty text is "OK". |
| `reject(reject: str \| Signal[str])` | `""` | Text of the button that says no, such as "Don't save"; empty means that there is none. |
| `cancel(cancel: str \| Signal[str])` | `""` | Text of the button that leaves everything as it is; empty means that there is none. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `Callable[[], object]` | The user confirmed, with the button or with Enter. |
| `on_reject(handler)` | `Callable[[], object]` | The user chose the button that says no. |
| `on_cancel(handler)` | `Callable[[], object]` | The user cancelled, with the button or with Escape. |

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

### Column

Lays out its children from top to bottom.

`ui.column()` makes one, a `Column`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(gap: float \| Signal[float])` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(padding: float \| Insets \| Signal[float \| Insets])` | `0` | Space between the container's edges and its children. Smallest: `0`. |
| `align(align: Align \| Signal[Align])` | `Align.START` | Placement of the children on the cross axis. |
| `justify(justify: Justify \| Signal[Justify])` | `Justify.START` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children([first, second])`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `detach()`, `destroy()`.

```python
column = (
    ui.column()
    .padding(16)
    .gap(8)
    .align(Align.STRETCH)
    .justify(Justify.CENTER)
    .child(ui.label().text("Name"))
    .child(ui.text_input().accessible_label("Name"))
    # One node can leave the `align` of its container.
    .child(ui.button().text("Save").align_self(AlignSelf.END))
)
```

### Row

Lays out its children from left to right.

`ui.row()` makes one, a `Row`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(gap: float \| Signal[float])` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(padding: float \| Insets \| Signal[float \| Insets])` | `0` | Space between the container's edges and its children. Smallest: `0`. |
| `align(align: Align \| Signal[Align])` | `Align.START` | Placement of the children on the cross axis. |
| `justify(justify: Justify \| Signal[Justify])` | `Justify.START` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children([first, second])`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `detach()`, `destroy()`.

```python
row = (
    ui.row()
    .gap(8)
    .align(Align.CENTER)
    .child(ui.text_input().accessible_label("Search").grow(1))
    .child(ui.button().text("Find"))
)
```

### ScrollView

Shows one child, which may be larger than the view, and lets the user scroll it.

`ui.scroll_view()` makes one, a `ScrollView`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `axis(axis: ScrollAxis \| Signal[ScrollAxis])` | `ScrollAxis.VERTICAL` | Direction in which the content scrolls; in the other one it fills the view. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `scroll_into_view()`, `detach()`, `destroy()`.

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

### Label

A piece of read-only text.

`ui.label()` makes one, a `Label`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `wrap(wrap: bool \| Signal[bool])` | `True` | Whether the text breaks into several lines when it does not fit. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `detach()`, `destroy()`.

```python
files = ui.state(3)
status = ui.label().id("status").text(files.map(lambda files: f"{files} files"))
```

### Button

A push button.

`ui.button()` makes one, a `Button`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `primary(primary: bool \| Signal[bool])` | `False` | Whether Enter presses this button in its window, unless the control with the focus takes the key. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `Callable[[], object]` | The user activated the button, or the header of a column. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `detach()`, `destroy()`.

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

`ui.text_input()` makes one, a `TextInput`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: str \| Signal[str])` | `""` | What the user edits: the content of a text input, or the chosen option, empty for none. It is one line: the core removes line breaks (CR and LF). |
| `placeholder(placeholder: str \| Signal[str])` | `""` | Hint shown while the text input is empty. The core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[str], object]` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text input, or the chosen option, empty for none. It is one line: the core removes line breaks (CR and LF). |
| `on_submit(handler)` | `Callable[[], object]` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `detach()`, `destroy()`.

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

### Checkbox

A box the user can check, with a label.

`ui.checkbox()` makes one, a `Checkbox`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `checked(checked: bool \| Signal[bool])` | `False` | Whether the box is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[bool], object]` | The user changed the node's value. The handler gets `checked`: Whether the box is checked. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `detach()`, `destroy()`.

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

`ui.toggle()` makes one, a `Toggle`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: str \| Signal[str])` | `""` | Text the node shows. |
| `checked(checked: bool \| Signal[bool])` | `False` | Whether the box is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[bool], object]` | The user changed the node's value. The handler gets `checked`: Whether the box is checked. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `detach()`, `destroy()`.

```python
is_dark = ui.state(False)
dark = (
    ui.toggle().id("dark").text("Dark mode").checked(is_dark).on_change(is_dark.set)
)
```

### Slider

A handle on a line that the user moves to choose a number.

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

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `detach()`, `destroy()`.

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

`ui.progress_bar()` makes one, a `ProgressBar`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: float \| Signal[float])` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `maximum(maximum: float \| Signal[float])` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `indeterminate(indeterminate: bool \| Signal[bool])` | `False` | Whether the progress is unknown: the bar then moves by itself and shows no `value`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `detach()`, `destroy()`.

```python
done = ui.state(3.0)
progress = (
    ui.progress_bar().id("upload").accessible_label("Upload").maximum(8).value(done)
)
```

### Select

Shows one of several options and lets the user choose another from a list.

`ui.select()` makes one, a `Select`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `options(options: Texts \| Signal[Texts])` | `[]` | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `value(value: str \| Signal[str])` | `""` | What the user edits: the content of a text input, or the chosen option, empty for none. It is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `Callable[[str], object]` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text input, or the chosen option, empty for none. It is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `detach()`, `destroy()`.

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

### Separator

A line across its container, between what comes before and after it.

`ui.separator()` makes one, a `Separator`. It has no children.

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `detach()`, `destroy()`.

```python
line = ui.separator().id("line")
```

### NativeHost

Hosts one platform widget supplied by the application.

`ui.native_host()` makes one, a `NativeHost`. It has no children.

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `detach()`, `destroy()`, `content(widget)`, `remove_content()`.

```python
# The GTK of this module, in the version that Nativane uses.
from nativane.gtk import Gtk

volume = ui.state(50.0)
scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1)
scale.set_value(volume.get())
# What happens in the widget comes into the interface through a state.
scale.connect("value-changed", lambda scale: volume.set(scale.get_value()))
# A widget asks for little space, so say what it gets.
host = (
    ui.native_host()
    .id("volume")
    .accessible_label("Volume")
    .width(200)
    .content(scale)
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

Every kind except `Window` and `Dialog` and `Message` has these.

| Property | Default | What it is |
|---|---|---|
| `enabled(enabled: bool \| Signal[bool])` | `True` | Whether the user can operate the node. |

### Shared: item

How a node takes part in its container's layout. Every kind except `Window` and `Dialog` and `Message` has these.

| Property | Default | What it is |
|---|---|---|
| `width(width: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(height: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Height in logical pixels; for a Window or Dialog, the initial content height. |
| `min_width(min_width: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Smallest width the layout may give the node. |
| `min_height(min_height: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Smallest height the layout may give the node. |
| `max_width(max_width: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Largest width the layout may give the node. |
| `max_height(max_height: float \| Length \| Signal[float \| Length])` | `Length.AUTO` | Largest height the layout may give the node. |
| `grow(grow: float \| Signal[float])` | `0` | Share of the container's free space the node takes. Smallest: `0`. |
| `shrink(shrink: float \| Signal[float])` | `1` | How readily the node gives up size when space is short. Smallest: `0`. |
| `align_self(align_self: AlignSelf \| Signal[AlignSelf])` | `AlignSelf.AUTO` | Placement on the cross axis, overriding the container's `align`. |

## Other methods

| Method | Kinds | What it does |
|---|---|---|
| `child(node)` | Window, Dialog, Column, Row, ScrollView | Adds a node after the other children. One that is a child already, here or elsewhere, is moved. A Window, a Dialog and a ScrollView take one only. |
| `children([first, second])` | Column, Row | Adds several nodes, as `child` does. |
| `insert(index, node)` | Column, Row | The same as `child`, but the node is at `index` afterwards, counted from 0. |
| `clear()` | Column, Row | Destroys all children. |
| `focus()` | Button, TextInput, Checkbox, Toggle, Slider, Select, NativeHost | Gives it the keyboard focus, when all changes made so far are shown. It may be called at any time, also in the handler that empties the input and before the window is shown; of several calls before the next picture, the last one counts. Without effect if it is not shown or not enabled by then. |
| `scroll_into_view()` | Column, Row, ScrollView, Label, Button, TextInput, Checkbox, Toggle, Slider, ProgressBar, Select, Separator, NativeHost | Scrolls every ScrollView that it is in, as far as needed to show it, when all changes made so far are shown. It may be called at any time, like `focus` and together with it: the focus is given first. In each ScrollView the last call before the next picture counts. |
| `open(window)` | Dialog, Message | Shows it over a Window or a Dialog, its owner, and returns at once. While it is shown, the user cannot operate the windows that it is in front of; handlers, posted work and other windows go on. It is open until it is closed or, for a Message, answered, and goes with its owner. Opening it again is an error: make a new one. |
| `close()` | Window, Dialog | Closes the window: runs the handler of `closed`, and then destroys it with all that is in it. The Dialogs over it are closed before it, and a Message over it goes without an answer. It does not ask `close_requested`. |
| `detach()` | Column, Row, ScrollView, Label, Button, TextInput, Checkbox, Toggle, Slider, ProgressBar, Select, Separator, NativeHost | Takes it out of its parent. It keeps its state and can be a child again. |
| `destroy()` | Message, Column, Row, ScrollView, Label, Button, TextInput, Checkbox, Toggle, Slider, ProgressBar, Select, Separator, NativeHost | Destroys it with all that is in it. Its handlers are dropped, and using it again is an error. |
| `content(widget)` | NativeHost | Shows a widget of the platform in it, in place of the one it has. |
| `remove_content()` | NativeHost | Takes the widget out of it, so that it can be used elsewhere. |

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
