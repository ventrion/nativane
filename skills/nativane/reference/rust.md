<!-- Generated from the API of Nativane. Do not edit. -->
# Nativane in Rust

The API of Nativane for applications in Rust, on Linux with GTK4, on Windows and macOS with their own controls, and in a browser as WebAssembly. [SKILL.md](../SKILL.md) has what holds for every language: the layout rules, and how to look at and operate a running application. `nativane skill install` puts this skill into your project; `cargo install --locked nativane-cli` installs the command.

Contents: [Depend on it](#depend-on-it), [A whole application](#a-whole-application), [How it works](#how-it-works), [States and signals](#states-and-signals), [Rows that come and go](#rows-that-come-and-go), [Many records](#many-records), [Other threads](#other-threads), [Errors](#errors), [Quitting](#quitting), [Widgets of the platform](#widgets-of-the-platform), [In an application that you have](#in-an-application-that-you-have), [Node kinds](#node-kinds), [Shared properties](#shared-properties), [Other methods](#other-methods), [Enums](#enums).

## Depend on it

```sh
cargo add nativane --features inspect
```

This is an alpha: a new version may break an application, so read the notes of a release before you take it.

It needs Rust 1.92 or later and, on Linux, the development files of GTK 4.14 or later (`libgtk-4-dev` on Debian, `gtk4-devel` on Fedora). Windows and macOS need nothing else. Put the code into `src/main.rs` and start it, here with the inspection switched on:

```sh
NATIVANE_INSPECT=1 cargo run
```

The feature `inspect` compiles the inspection in, and the variable `NATIVANE_INSPECT=1` switches it on for one run. Leave the feature out of a build that you give to others.

For what is not released yet, name the repository, `nativane = { git = "https://github.com/ventrion/nativane", features = ["inspect"] }`, or a checkout of it:

```toml
[package]
name = "notes"
version = "0.1.0"
edition = "2024"

[dependencies]
# A checkout of https://github.com/ventrion/nativane next to the application.
# `inspect` lets the command `nativane` reach it.
nativane = { path = "../nativane/crates/nativane", features = ["inspect"] }
```

For a browser, build for the target `wasm32-unknown-unknown`, run `wasm-bindgen --target web` (in the version of the `wasm-bindgen` library in your `Cargo.lock`) on the `.wasm` file, and load the module from a page: `await init()` runs `main`. The same source runs there; the controls are HTML elements. `run` returns at once in a browser, so put what belongs to the end into `on_closed` of the window.

## A whole application

A list of tasks: Enter or the button adds one, a check box ticks it off, a button removes it, a label counts the open ones, and a filter hides those that are done.

```rust
use std::collections::BTreeMap;

use nativane::{Align, App, Child, RunError, State, Ui};

/// Whether each task is done, by its number. The data of all rows is in one
/// state, because a state is never freed.
type Tasks = BTreeMap<u32, bool>;

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Tasks").run(build)
}

fn build(ui: Ui) {
    let made = ui.state(0);
    let tasks = ui.state(Tasks::new());
    let draft = ui.state(String::new());
    let is_open_only = ui.state(false);

    let list = ui.column().id("list").gap(4).align(Align::Stretch);
    let input = ui
        .text_input()
        .id("new")
        .accessible_label("New task")
        .placeholder("What is to do?")
        .grow(1)
        .value(draft)
        .on_change(move |text| draft.set(text))
        .focus();

    // The same for Enter in the input and for the button.
    let add = move || {
        let title = draft.get().trim().to_owned();
        if title.is_empty() {
            return;
        }
        let number = made.get() + 1;
        made.set(number);
        tasks.update(|all| {
            all.insert(number, false);
        });
        list.child(row(ui, number, &title, tasks, is_open_only));
        draft.set(String::new());
        input.focus();
    };
    input.on_submit(add);

    let open = tasks.map(|all| all.values().filter(|is_done| !**is_done).count());

    ui.window().id("main").title("Tasks").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(
                ui.row().gap(8).child(input).child(
                    ui.button()
                        .id("add")
                        .text("Add")
                        .enabled(draft.map(|text| !text.trim().is_empty()))
                        .on_click(add),
                ),
            )
            .child(list)
            .child(
                ui.row()
                    .gap(8)
                    .align(Align::Center)
                    .child(
                        ui.label()
                            .id("count")
                            .grow(1)
                            .text(open.map(|open| format!("{open} open"))),
                    )
                    .child(
                        ui.checkbox()
                            .id("open-only")
                            .text("Open only")
                            .on_change(move |is_on| is_open_only.set(is_on)),
                    ),
            ),
    );
}

/// One row of the list. What removes it takes its data out of the state too.
fn row(
    ui: Ui,
    number: u32,
    title: &str,
    tasks: State<Tasks>,
    is_open_only: State<bool>,
) -> impl Child {
    let row = ui
        .row()
        .id(format!("task-{number}"))
        .gap(8)
        .align(Align::Center);
    let is_hidden = is_open_only.combine(&tasks, move |open_only, all| {
        *open_only && all.get(&number) == Some(&true)
    });
    row.visible(is_hidden.map(|is_hidden| !is_hidden))
        .child(
            ui.checkbox()
                .id(format!("done-{number}"))
                .text(title)
                .grow(1)
                .on_change(move |is_done| {
                    tasks.update(|all| {
                        all.insert(number, is_done);
                    });
                }),
        )
        .child(
            ui.button()
                .id(format!("remove-{number}"))
                .text("Remove")
                .on_click(move || {
                    tasks.update(|all| {
                        all.remove(&number);
                    });
                    row.destroy();
                }),
        )
}
```

## How it works

- `App::new(id)` takes an id with at least two parts, such as `org.example.Notes`. `run` calls the function that builds the interface, shows it, and returns when the last window has closed.
- `ui` makes everything: a method for each kind of node, `ui.state(value)`, and `ui.records(items, key)` for a table.
- A property takes a value, or a state or signal that it follows: that is `impl IntoProperty<T>` in the signatures.
- A node is a handle with a method for each property and event. Each returns the handle, so calls can be chained, and the same call changes the node later: `label.text("Done")`.
- `Ui`, nodes and states are `Copy`. A `move` closure takes what it needs, and any number of handlers use the same node.
- A window takes one child, usually a column. A node is shown only once it is in a window.
- A function that makes a part of an interface returns `impl Child`, or the type of the node if its caller goes on with it.
- A number is a length in logical pixels, and equal insets on all sides. `Insets::new(top, right, bottom, left)` sets each side, and `Length::AUTO` is no fixed size.
- A handler replaces the one set before. An event is not heard twice.
- A text is a `&str` or a `String`. A number is not a text: `format!("{n}")`.

## States and signals

`ui.state(value)` makes a `State<T>`, which `set` and `update` change and `get` reads. `map` and `combine` derive a `Signal<T>`, which is read only. A derived signal is computed again only when one of its inputs changes. So it is an error if its function reads another state, signal or records with `get`: name each with `combine`, as in `a.combine(&b, f).combine(&c, g)`. A `State` can be used wherever a `&Signal` is taken, and both have `get`. A property that is given a state or a signal follows it; a property that is given a value stops following.

State goes one way. A control that the user changes, such as a text input, check box, select or slider, and that follows a state needs `on_change` to set it, or what the user enters is undone. The values of a node cannot be read back from it: what the program needs later is in a state.

```rust
let name = ui.state(String::new());
let is_accepted = ui.state(false);

// Derived signals are computed, not set. `map` has one input, `combine` two.
let greeting = name.map(|name| format!("Hello, {name}"));
let is_complete = name.combine(&is_accepted, |name, is_accepted| {
    !name.is_empty() && *is_accepted
});

let input = ui
    .text_input()
    .accessible_label("Name")
    .value(name)
    .on_change(move |text| name.set(text));
let terms = ui
    .checkbox()
    .text("I accept the terms")
    .checked(is_accepted)
    .on_change(move |is_checked| is_accepted.set(is_checked));
let clear = ui.button().text("Clear").on_click(move || {
    name.set(String::new());
    is_accepted.update(|is_accepted| *is_accepted = false);
});
// `enabled(&is_complete)` leaves the signal for the handler, which takes it.
let greet = ui
    .button()
    .text("Greet")
    .enabled(&is_complete)
    .on_click(move || println!("complete: {}, {}", is_complete.get(), name.get()));
let column = ui
    .column()
    .child(input)
    .child(terms)
    .child(ui.label().text(greeting))
    .child(clear)
    .child(greet);
```

A `State` is `Copy`. A `Signal` is not: give a property `&signal`, and `clone` it for a second closure.

## Rows that come and go

A few entries are a column that gets a row for each, made in a handler and removed with `destroy`; for many there are [records](#many-records). A state is never freed, so **do not make a state for each row**: keep the data of all rows in one state, with an id for each, as `Tasks` above. What removes a row changes the state and destroys the row.

```rust
let list = ui.column().gap(4);
let first = ui.label().text("First");
let second = ui.label().text("Second");
// `children` takes several nodes of one kind.
list.children([first, second]);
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

A [Table](#table) shows texts of 100,000 items as easily as of ten: it asks only for those in view. The items are `Records<T>`, made by `ui.records(items, key)`; `key` returns a text that belongs to one item alone, such as a path. Everything about one of them uses this key, never a position. A change copies only the item that it is about, so do not keep such a list in a state.

The function of `records(files, ...)` returns the texts of one record, in the order of the columns. It only computes: it changes nothing. If it uses something else, such as a unit that the user chooses, call `records` again when that changes; selection and position stay.

```rust
let files = ui.records(read_folder(), |file: &File| file.path.clone());
let chosen = ui.state(Vec::new());

let table = ui.table().grow(1)
    .child(ui.table_column().text("Name").grow(1)
        .on_click(move || files.sort_by(|a, b| a.name.cmp(&b.name))))
    .child(ui.table_column().text("Size").width(90).text_align(TextAlign::End)
        .on_click(move || files.sort_by(|a, b| a.size.cmp(&b.size))))
    .records(files, |file| [file.name.clone(), format!("{} kB", file.size)])
    .on_change(move |keys| chosen.set(keys))
    .on_submit(move || open(chosen.get()));

// It follows the selection and the records.
let size = files.selected(&chosen)
    .map(|found| found.iter().map(|file| file.size).sum::<u64>());
let status = ui.label().text(size.map(|size| format!("{size} kB selected")));

files.update("src/main.rs", |file| file.size = 12);
```

| Method | What it does |
|---|---|
| `get(key)` | A copy of the record, or `None`. |
| `put(record)` | Replaces the one with the same key, or adds it at the end. |
| `insert(index, record)` | Adds it at this place. |
| `update(key, \|record\| ...)` | Changes one in place, and returns whether there was one. The key stays the same. |
| `remove(key)` | Takes it out, and returns whether there was one. |
| `sort_by(\|a, b\| ...)` | Sorts them. Records that come later are not sorted in. |
| `keep_sorted(column, \|a, b\| ...)` | A click on the header of the column sorts them by this order, and they stay sorted, see below. |
| `set(records)` | Replaces all. |
| `all()` | A copy of all of them, a `Vec<T>` in their order, as to save them. |
| `map(\|records\| ...)` | A signal of all of them, a slice, for example for their number. |
| `selected(&keys)` | A signal of the records with the keys of another signal, a `Vec<T>` in their order. What is gone is not in it. |

Two records with the same key, or an empty key, are an error, which changes nothing, and so is an `update` of a record that was replaced while its function ran. `get`, `update` and `remove` of a key that is gone do nothing. `insert` and `remove` move every record after theirs, so take many out with one `set` of those that stay.

**Kept sorted.** Call `keep_sorted` once for each column. The first one named sorts at the start; a click on another sorts by that, a second click on the same one reverses, and the arrow shows it. Equal records keep their order, also reversed, the selection stays with its records, and the column's own click handler runs after the sort. A new, changed or replaced record goes to its place, so `sort_by` and `insert` are errors from then on. Do not sort by hand.

A [List](#list) shows the same records as rows of nodes:

```rust
let tasks = ui.records(read_tasks(), |task: &Task| task.key.clone());
let open = tasks.map(|tasks| {
    format!("{} open", tasks.iter().filter(|task| !task.is_done).count())
});

let list = ui.list().row_height(30).height(200);
// The row is built once. What may change is bound to the signal of the record.
list.records(tasks, move |task| {
    let (done, removed) = (ui.checkbox(), task.clone());
    ui.row()
        .child(done.text(task.map(|task| task.title.clone()))
            .checked(task.map(|task| task.is_done))
            .on_change(move |on| {
                tasks.update(&task.get().key, |task| task.is_done = on);
            }))
        .child(ui.button().text("Remove").on_click(move || {
            tasks.remove(&removed.get().key);
        }))
});

tasks.put(Task { key: "3".to_owned(), title: "Water the plants".to_owned(), is_done: false });
tasks.sort_by(|a, b| a.title.cmp(&b.title));
list.scroll_to("3");
```

## Menus and shortcuts

The menu bar and its items are described under [Menu](#menu) and [MenuItem](#menuitem).

`context_menu` gives any node that is in a container a Menu of its own, which opens with the right button; the [Table](#table) has an example. It is no child of the node, goes with it, and needs no `text`. Its items are those of the bar, but a shortcut there is only shown.

A shortcut is a text such as `"Ctrl+Shift+S"`: `Ctrl` (Command on macOS), `Alt` and `Shift`, then a letter, a digit, `Plus`, `Minus`, `F1` to `F12`, `Delete`, `Enter`, an arrow (`Up`, `Down`, `Left`, `Right`), `Home`, `End`, `PageUp` or `PageDown`. A letter, a digit, `Plus` and `Minus` need `Ctrl`. Those of text fields, such as `Ctrl+C`, and `Ctrl+Q` belong to the roles and are an error here. The control with the focus comes first, so `Delete` deletes a character while the user types in a TextInput. On the web there are no menus and no shortcuts, and the same program runs without them.

## The clipboard

`ui.copy_text("…")` puts a text on the clipboard, for a button "Copy link", and `ui.paste_text(|text| …)` reads the one that is there. Text fields copy and paste by themselves. The handler runs once and never inside the call: many platforms answer later, and some ask the user before a program may read. It gets an empty text if there is none or the platform refuses. An error of the turn, which `run` prints, tells why, if the platform says it. In a browser both need a page from `https` or `localhost`, and only work right after a click or a key. Each line break is `\n`. On Linux a text that was copied is gone when the application ends, unless the desktop has a clipboard manager, as the large ones do.

```rust
let copy = ui
    .button()
    .text("Copy link")
    .on_click(move || ui.copy_text("https://nativane.dev"));
let address = ui.state(String::new());
let paste = ui.button().text("Paste address").on_click(move || {
    // Runs later, once. Without a text, or if the user refuses, it is empty.
    ui.paste_text(move |text| {
        if !text.is_empty() {
            address.set(text);
        }
    });
});
```

## Other threads

Nodes and states stay on the thread of the application: they are not `Send`. `ui.sender(handler)` returns a `Sender<T>`, which another thread uses and which can be cloned; `handler` gets each value on the thread of the application. In a browser, which has no threads, a future sends in the same way (`wasm_bindgen_futures::spawn_local`). `send` returns an error once the application has ended, as when its last window has closed; to tell a thread that waits or sends seldom, set an `Arc<AtomicBool>` in `on_closed` of the window. A handler that waits or computes for long stops the whole interface, so do that in a thread. However much is sent, the window goes on to react, but the values arrive later and later. So report at most as often as the screen changes, about 60 times in a second, and the last state instead of every step.

```rust
let status = ui.state(String::from("Loading ..."));
let label = ui.label().text(status);
// The handler runs on the thread of the application, only the values travel.
let sender = ui.sender(move |text| status.set(text));
let download = std::thread::spawn(move || {
    // Fails only once the application has ended: then stop working.
    let _ = sender.send(String::from("Done"));
});
```

## Errors

The methods of nodes and states return nothing to check. A wrong value or the use of a destroyed node is collected with file, line and method, and never panics. Errors of the build function are returned by `run` as `RunError::Interface`, and nothing is shown. Later ones go to the handler of `App::on_error`, or to stderr, and the application goes on. The build function may return a `Result`; its error comes out of `run` too.

```rust
// Two wrong calls: the use of a destroyed node, and a value out of range.
let build = |ui: Ui| {
    let gone = ui.label();
    gone.destroy();
    gone.text("too late");
    ui.window().child(ui.column().gap(-1));
};
let result = App::new("dev.nativane.Notes")
    // Gets the errors that arise after the interface was built.
    .on_error(|error| eprintln!("{error}"))
    // Those of the build function are returned together: nothing is shown.
    .run(build);
if let Err(RunError::Interface { errors, .. }) = &result {
    for error in errors {
        eprintln!("{error}");
    }
}
```

## Quitting

The application ends when its last window closes. `ui.quit()` closes all windows without asking `on_close_requested`. It does not wait for values that were sent, which then do not arrive; to end after them, or from another thread, send a value whose handler quits:

```rust
let quit = ui.button().text("Quit").on_click(move || ui.quit());
```

`window.close()` closes one window, without asking. To ask before the user closes a window, give it `on_close_requested`, as in the example of [Window](#window). A MenuItem with the role "quit" asks each window in the same way.

## What a platform lacks

A browser shows no Menus and no dialogs for files, and has one window. All of it can be described, and the same program runs there; a second Window is an error. To leave out what would do nothing, such as a button "Open…", ask for the capability:

```rust
use nativane::untyped::Capability;

// `application` is `None` only once the application has ended.
let has_dialogs = ui.application().is_some_and(|app| {
    let has = app.backend_info().capabilities;
    has.contains(&Capability::FileDialogs)
});
let open = ui.button().text("Open…").visible(has_dialogs);
```

The others are `Menus`, `MultipleWindows`, `NativeHost` and `Screenshot`.

## Widgets of the platform

For a chart, a rating or a diagram with parts that the user chooses, take [the canvas](https://nativane.dev/docs/canvas/), the extension `nativane-canvas`. What else no kind of node offers, such as a video, is a widget of the platform in a `NativeHost`. The method `content` comes from a trait in the module of the platform, `nativane::gtk`, `nativane::win32`, `nativane::appkit` or `nativane::web`, and takes the widget type of that platform: a `gtk4` widget, an `HWND`, an `NSView` or a `web_sys::Element`. Use the `gtk4`, `windows`, `objc2_app_kit` and `web_sys` that these modules export, so that both sides have the same version. The example for GTK is under [NativeHost](#nativehost). Before you write a control that draws itself, read [A control of your own](own-control-rust.md): it has the code for each platform, with keys, focus, a name for screen readers, dark colours and animation. [Show 3D](https://github.com/ventrion/nativane/blob/main/docs/guides/3d.md) has the graphics card draw, with OpenGL, Direct3D, Metal or WebGL. In a browser:

```rust
use nativane::web::HostContent;
use nativane::web::web_sys;

let document = web_sys::window()?.document()?;
let progress = document.create_element("progress").ok()?;
progress.set_attribute("value", "0.3").ok()?;
let host = ui
    .native_host()
    .accessible_label("Progress")
    .content(&progress);
```

On Windows, `control` makes one of the controls that Windows has. An `HWND` of any other origin is a child window of the UI thread whose parent is `HWND_MESSAGE`. It belongs to the application, which destroys it once the host has let it go. What a control tells its parent, such as `WM_NOTIFY`, comes back to the control with `OCM__BASE` added to the number of the message, where a procedure set with `SetWindowSubclass` gets it.

```rust
use nativane::win32::windows::Win32::UI::WindowsAndMessaging::WS_TABSTOP;
use nativane::win32::{HostContent, control};

// The class of the control, its text, its styles, and its natural size.
let calendar = control("SysMonthCal32", "", WS_TABSTOP, 230.0, 165.0)?;
let host = ui
    .native_host()
    .accessible_label("Calendar")
    .content(calendar);
```

On macOS, any `NSView` that is in no other view will do. Its natural size is what AppKit knows of it, and otherwise the size that it has when it comes, so a view that only draws is made with a frame, or the node gets a width and a height.

```rust
use nativane::appkit::HostContent;
use nativane::appkit::objc2::MainThreadMarker;
use nativane::appkit::objc2_app_kit::NSDatePicker;

// The interface is built on the main thread, the only one with views.
let main = MainThreadMarker::new().ok_or("not on the main thread")?;
let picker = NSDatePicker::new(main);
let host = ui.native_host().accessible_label("Date").content(&picker);
```

A class of AppKit that `objc2_app_kit` lacks there has a feature with its name. For it, add `objc2-app-kit` in the same version to the dependencies of the application, with that feature.

## In an application that you have

A GTK4 application with windows and a loop of its own takes one page or panel from Nativane: `start` in place of `run` builds the interface and returns, and the `widget` of a `Window` goes where any `gtk4::Widget` goes. It asks for the size of its content, and has the background and the fonts of its place; Tab goes in and out.

```rust
/// Adds the page that Nativane shows.
fn add_appearance(pages: &Stack) -> Result<Running, RunError> {
    App::new("dev.nativane.Embedded").start(|ui| {
        let page = appearance(ui);
        pages.add_titled(&page.widget(), Some("appearance"), "Appearance");
    })
}
```

The window closes, with `on_closed`, when nobody holds the widget any more. An application that keeps it in a variable, or that ends its loop itself, calls `quit` on what `start` has returned: `on_closed` has run when it returns, and the widget stays, empty. Dialogs open over the window around the widget. Menus of the `Window` are not shown, but context menus are.

On Windows `widget` is an `HWND` for `SetParent`, from the trait `EmbeddedWindow` in `nativane::win32`. The program gives it its place, and asks `sizes` what the content needs, as Windows asks no window for its size:

```rust
/// Adds the page that Nativane shows.
fn add_appearance(window: HWND) -> std::result::Result<Running, RunError> {
    App::new("dev.nativane.Embedded").start(|ui| {
        let page = appearance(ui).widget();
        // SAFETY: takes handles.
        unsafe { wm::SetParent(page, Some(window)) }?;
        PARTS.set(Parts {
            appearance: page,
            ..PARTS.get()
        });
        Ok(())
    })
}

/// Gives the list its place, and the pages theirs: in `WM_SIZE`, and in a `WM_NOTIFY` with
/// `SIZE_CHANGED`, when the page needs another size than before.
fn arrange(window: HWND) {
    let Parts {
        list,
        general,
        appearance,
    } = PARTS.get();
    // SAFETY: takes handles, valid or not, and numbers. The rectangle is there for the call.
    unsafe {
        let mut area = Default::default();
        let _ = wm::GetClientRect(window, &mut area);
        let side = 160 * GetDpiForWindow(window) as i32 / 96;
        let _ = wm::MoveWindow(list, 0, 0, side, area.bottom, true);
        // What does not fit is cut off, so the page is never lower than it has to be.
        let width = area.right - side;
        let height = area.bottom.max(sizes(appearance, Some(width)).least.1);
        for page in [general, appearance] {
            let _ = wm::MoveWindow(page, side, 0, width, height, true);
        }
    }
}
```

The page closes with the window around it. Destroy that before the loop ends, or call `quit`. Tab goes in and out if the loop calls `IsDialogMessage` for the window around, and has the page at its place in the Z order, which is the first after `SetParent`; without that call it goes around in the page. The background is the colour with which the window around erases its own, and where that is dark the page is, too. The font is that of the user. Call `start` with the awareness of the scale that the window around was made with, or `SetParent` fails.

On macOS `widget` is an `Option` of an `NSView`, without one only where an error is reported, from the trait `EmbeddedWindow` in `nativane::appkit`, for constraints or a frame:

```rust
/// Adds the page that Nativane shows, to the right of the list.
fn add_appearance(
    content: &NSView,
    list: &NSView,
) -> Result<(Retained<NSView>, Running), RunError> {
    let mut page = None;
    let running = App::new("dev.nativane.Embedded").start(|ui| {
        // There is one on the main thread, and the start has checked that.
        if let Some(view) = appearance(ui).widget() {
            content.addSubview(&view);
            arrange(content, list, &view);
            page = Some(view);
        }
    })?;
    // The function above has run.
    let page = page.unwrap_or_else(|| content.into());
    Ok((page, running))
}

/// Gives a page the room beside the list. The window gets no smaller than the page needs.
fn arrange(content: &NSView, list: &NSView, page: &NSView) {
    page.setTranslatesAutoresizingMaskIntoConstraints(false);
    for side in [
        page.leadingAnchor()
            .constraintEqualToAnchor(&list.trailingAnchor()),
        page.trailingAnchor()
            .constraintEqualToAnchor(&content.trailingAnchor()),
        page.topAnchor()
            .constraintEqualToAnchor(&content.topAnchor()),
        page.bottomAnchor()
            .constraintEqualToAnchor(&content.bottomAnchor()),
    ] {
        side.setActive(true);
    }
}
```

With constraints the page is as high as its width needs, and the window gets no smaller than the page needs. With frames the program asks `intrinsicContentSize`. Tab goes in and out by `nextKeyView`, or by the places if the window finds its order itself. The page also closes when `NSApplication` terminates; a program that ends its loop with `stop` calls `quit` before. Dialogs are sheets, of which a window shows one at a time. Create your own subclass of `NSApplication`, if you have one, before you call `start`.

In a page of the web an application is always in an element.

## Node kinds

The kinds are `Window`, `Dialog`, `Message`, `OpenDialog`, `SaveDialog`, `Column`, `Row`, `Grid`, `ScrollView`, `Tabs`, `Tab`, `Label`, `Button`, `TextInput`, `TextArea`, `Checkbox`, `Toggle`, `Slider`, `ProgressBar`, `Image`, `Select`, `RadioGroup`, `Table`, `TableColumn`, `Separator`, `Menu`, `MenuItem`, `List`, `NativeHost`. Signatures are without `&self`, and each method returns the handle.

### Window

A top-level window of the application.

`width` and `height` are the first size of its content, not a limit: a window is never smaller than its content needs, it grows when content is added, and the user can resize it. It takes one child, usually a Column, and any number of Menus besides. Without a handler for `on_close_requested` it closes when the user asks; with one it stays open until the handler calls `close`. The application ends when its last window closes.

In a browser the page gives the window its size.

`ui.window()` makes one, a `Window`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(title: impl IntoProperty<String>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `width(width: impl IntoProperty<Length>)` | `Length::AUTO` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(height: impl IntoProperty<Length>)` | `Length::AUTO` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_close_requested(handler)` | `FnMut() + 'static` | The user asked to close the window; with a handler the window stays open. |
| `on_closed(handler)` | `FnMut() + 'static` | The window was closed. |

[Other methods](#other-methods): `child(node)`, `close()`.

```rust
let window = ui.window().id("settings").title("Settings").width(320);
let is_asked = ui.state(false);
window
    .child(
        ui.column().padding(16).child(
            ui.label()
                .text("Close the window again to leave.")
                .visible(is_asked),
        ),
    )
    // With this handler the window stays open until `close` is called.
    .on_close_requested(move || {
        if is_asked.get() {
            window.close();
        }
        is_asked.set(true);
    })
    // Runs when the window is closed. The application ends with its last one.
    .on_closed(|| println!("closed"));
```

### Dialog

A small window over another one, which the user cannot operate meanwhile.

Ask for anything with a Dialog: give it one child and `open` it over the window, its owner, which the user cannot operate meanwhile. What follows belongs into the handlers of its buttons, which call `close`. A Button with `primary` is the one that Enter presses. It closes on request as a Window does, so `on_close_requested` decides if it has a handler.

On macOS it has no title bar: its title is a line above its child.

It has no title bar in a browser either.

`ui.dialog()` makes one, a `Dialog`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `title(title: impl IntoProperty<String>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `width(width: impl IntoProperty<Length>)` | `Length::AUTO` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(height: impl IntoProperty<Length>)` | `Length::AUTO` | Height in logical pixels; for a Window or Dialog, the initial content height. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_close_requested(handler)` | `FnMut() + 'static` | The user asked to close the window; with a handler the window stays open. |
| `on_closed(handler)` | `FnMut() + 'static` | The window was closed. |

[Other methods](#other-methods): `child(node)`, `open(window)`, `close()`.

```rust
let name = ui.state(String::from("notes.txt"));
let rename = move || {
    let input = ui.state(name.get());
    let dialog = ui.dialog().title("Rename");
    let cancel = ui.button().text("Cancel").on_click(move || dialog.close());
    // Enter presses it, also in the text input.
    let confirm = ui.button().text("Rename").primary(true).on_click(move || {
        name.set(input.get());
        dialog.close();
    });
    dialog
        .child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(Align::Stretch)
                .child(
                    ui.text_input()
                        .accessible_label("Name")
                        .value(input)
                        .on_change(move |text| input.set(text)),
                )
                .child(
                    ui.row()
                        .gap(8)
                        .justify(Justify::End)
                        .children([cancel, confirm]),
                ),
        )
        // Returns at once. Until the dialog is closed, the user cannot operate `window`.
        .open(window);
};
let button = ui.button().id("rename").text("Rename").on_click(rename);
```

### Message

A question to the user, or something to tell, in the platform's own form, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

Ask a question with up to three answers, or tell something, with a Message, which `open` shows over a window. The button that confirms is always there, and an empty text for it is "OK"; `reject` and `cancel` are there if they have a text. It is answered once: the handler of the first answer runs, and then the Message is destroyed. Enter confirms, and Escape cancels if there is `cancel`. There is no call that waits for the answer: it would stop the interface.

`ui.message()` makes one, a `Message`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(title: impl IntoProperty<String>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `text(text: impl IntoProperty<String>)` | `""` | Text the node shows. |
| `confirm(confirm: impl IntoProperty<String>)` | `"OK"` | Text of the button that confirms, which is always there: an empty text is "OK". |
| `reject(reject: impl IntoProperty<String>)` | `""` | Text of the button that says no, such as "Don't save"; empty means that there is none. |
| `cancel(cancel: impl IntoProperty<String>)` | `""` | Text of the button that leaves everything as it is; empty means that there is none. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `FnMut() + 'static` | The user confirmed, with the button or with Enter, or chose files or a place for one. |
| `on_reject(handler)` | `FnMut() + 'static` | The user chose the button that says no. |
| `on_cancel(handler)` | `FnMut() + 'static` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(window)`, `destroy()`.

```rust
window.on_close_requested(move || {
    ui.message()
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save")
        .on_confirm(move || {
            save();
            window.close();
        })
        .reject("Don't save")
        .on_reject(move || window.close())
        // Without a handler, all stays as it is.
        .cancel("Cancel")
        // Returns at once: what follows the answer is in the handlers.
        .open(window);
});
```

### OpenDialog

The platform's dialog in which the user chooses files or folders that there are, over a window that cannot be operated meanwhile. The first answer destroys it, after its handler.

`open` shows it over a window. The handler of `on_confirm` gets full paths; reading and writing is up to the application. `on_cancel` runs for everything else that ends the dialog on the user's side. It is answered once, and the node is destroyed after the handler. With `extensions` only files that end in one of them are offered, and without any, all are.

On the web, where a page never learns a path, this only runs `on_cancel`.

`ui.open_dialog()` makes one, a `OpenDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(title: impl IntoProperty<String>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `extensions(extensions: impl IntoProperty<Vec<String>>)` | none | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `multiple(multiple: impl IntoProperty<bool>)` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |
| `folder(folder: impl IntoProperty<bool>)` | `false` | Whether the user chooses folders instead of files; `extensions` has no meaning then. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `FnMut(Vec<String>) + 'static` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `paths`: The full path of each file or folder that was chosen, at least one. |
| `on_cancel(handler)` | `FnMut() + 'static` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(window)`, `destroy()`.

```rust
let open = move || {
    ui.open_dialog()
        .extensions(["txt", "md"])
        .multiple(true)
        // Runs only if the user has chosen something, so `paths` has at least one.
        .on_confirm(move |paths| paths.iter().for_each(|path| load(path)))
        // Returns at once: the platform shows its dialog after this turn.
        .open(window);
};
let button = ui.button().id("open").text("Open…").on_click(open);
```

### SaveDialog

The platform's dialog in which the user says where a file goes and what it is called, over a window that cannot be operated meanwhile. It writes nothing. The first answer destroys it, after its handler.

`open` shows it over a window. The handler of `on_confirm` gets the full path; writing is up to the application. It asks before it replaces a file, so the application does not ask again. `file_name` is a name alone, without a folder. It is answered once, and the node is destroyed after the handler.

On the web, where a page never learns a path, this only runs `on_cancel`.

`ui.save_dialog()` makes one, a `SaveDialog`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `title(title: impl IntoProperty<String>)` | `""` | Title of the window; of a Message, the question or what has happened, in a few words; of an OpenDialog or a SaveDialog, what the file is for, or nothing for the platform's own words. |
| `extensions(extensions: impl IntoProperty<Vec<String>>)` | none | Which files are offered, by what comes after the last dot of their names, such as `txt`, without a dot. Without any, all. |
| `file_name(file_name: impl IntoProperty<String>)` | `""` | The name that the file has if the user gives no other: a name alone, without a folder. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_confirm(handler)` | `FnMut(String) + 'static` | The user confirmed, with the button or with Enter, or chose files or a place for one. The handler gets `path`: The full path of the file, which need not exist. The user has agreed to replace it if it does. |
| `on_cancel(handler)` | `FnMut() + 'static` | The user cancelled, with the button or with Escape. Also a dialog for files that chose nothing which can be used. |

[Other methods](#other-methods): `open(window)`, `destroy()`.

```rust
let save_as = move || {
    ui.save_dialog()
        .file_name("notes.txt")
        .extensions(["txt"])
        .on_confirm(move |path| {
            // The platform has asked already whether to replace a file.
            save(&path);
            window.close();
        })
        // Without a handler for `cancel`, all stays as it is.
        .open(window);
};
window.on_close_requested(move || {
    ui.message()
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save…")
        .on_confirm(save_as)
        .reject("Don't save")
        .on_reject(move || window.close())
        .cancel("Cancel")
        .open(window);
});
```

### Column

Lays out its children from top to bottom.

`gap` is the space between its children and `padding` that around them, in logical pixels. `align` is `start` by default, so children keep their natural size: set it to `stretch` where fields, rows and buttons should fill the width. Give `grow` 1 to the child that takes the rest of the height. A child that is hidden with `visible` false takes no space and no gap.

`ui.column()` makes one, a `Column`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(gap: impl IntoProperty<f64>)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(padding: impl IntoProperty<Insets>)` | `0` on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `align(align: impl IntoProperty<Align>)` | `Align::Start` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `justify(justify: impl IntoProperty<Justify>)` | `Justify::Start` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children(nodes_of_one_kind)`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let name = ui.text_input();
let column = ui
    .column()
    .padding(16)
    .gap(8)
    .align(Align::Stretch)
    .justify(Justify::Center)
    // The text of the Label is the name of the field, also for screen readers.
    .child(ui.label().text("Name").names(name))
    .child(name)
    // One node can leave the `align` of its container.
    .child(ui.button().text("Save").align_self(AlignSelf::End));
```

### Row

Lays out its children from left to right.

`gap` is the space between its children and `padding` that around them, in logical pixels. Give `grow` 1 to the child that takes the rest, such as the TextInput next to a Button. `grow` and `justify` do nothing in a Row that is only as wide as its children, as it has no free space: stretch the Row. A child that is hidden with `visible` false takes no space and no gap.

`ui.row()` makes one, a `Row`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `gap(gap: impl IntoProperty<f64>)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(padding: impl IntoProperty<Insets>)` | `0` on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `align(align: impl IntoProperty<Align>)` | `Align::Start` | Placement of the children on the cross axis; in a Grid, of each child in its row. |
| `justify(justify: impl IntoProperty<Justify>)` | `Justify::Start` | Distribution of the children on the main axis. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children(nodes_of_one_kind)`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let row = ui
    .row()
    .gap(8)
    .align(Align::Center)
    .child(ui.text_input().accessible_label("Search").grow(1))
    .child(ui.button().text("Find"));
```

### Grid

Lays out its children in rows and columns, which they fill row by row. A column that has a child with `grow` takes the rest of the width.

Its rows have `columns` cells each, and an invisible child takes none. A column is as wide as its widest child, unless one of them has `grow`: then it takes a share of the rest of the width. A form is a Grid of two columns, a Label and its field by turns, with `grow` 1 on the fields. `column_span` lets a child take several columns of its row, and has no effect outside a Grid. A ScrollView in a Grid needs a `height` or `max_height` to scroll.

`ui.grid()` makes one, a `Grid`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `columns(columns: impl IntoProperty<f64>)` | `1` | How many columns the Grid has. The whole part counts, and no more than 1,000. Smallest: `1`. |
| `gap(gap: impl IntoProperty<f64>)` | `0` | Space between adjacent children in logical pixels. Smallest: `0`. |
| `padding(padding: impl IntoProperty<Insets>)` | `0` on all sides | Space between the container's edges and its children. Smallest: `0`. |
| `align(align: impl IntoProperty<Align>)` | `Align::Start` | Placement of the children on the cross axis; in a Grid, of each child in its row. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `children(nodes_of_one_kind)`, `insert(index, node)`, `clear()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let news = ui.state(false);
// Cells are filled row by row. The column of the fields has `grow` and takes
// the rest of the width, that of the labels is as wide as the widest.
let (name, city) = (ui.text_input(), ui.text_input());
let form = ui
    .grid()
    .columns(2)
    .gap(8)
    .padding(16)
    .align(Align::Center)
    .child(ui.label().text("Name").names(name))
    .child(name.grow(1))
    .child(ui.label().text("City").names(city))
    .child(city.grow(1))
    // Takes both columns of a row of its own, and makes neither wider.
    .child(
        ui.checkbox()
            .text("Send me news")
            .checked(news)
            .on_change(move |is_checked| news.set(is_checked))
            .column_span(2),
    );
```

### ScrollView

Shows one child, which may be larger than the view, and lets the user scroll it.

Put what may not fit into a ScrollView: it takes one child, usually a Column, and scrolls along its `axis`. Let it fill its container in the direction in which it scrolls, with `grow` 1 along that direction or `align` `stretch` across it, or give it a `height`; the containers around it fill theirs in the same way. Then it takes what the others leave, at least 100 pixels, and else it is as large as its content. `scroll_into_view` shows a node.

`ui.scroll_view()` makes one, a `ScrollView`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `axis(axis: impl IntoProperty<ScrollAxis>)` | `ScrollAxis::Vertical` | Direction in which the content scrolls; in the other one it fills the view. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `child(node)`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let lines = ui.column();
// Lower than its content, it scrolls. With `grow` it takes the room there is.
let log = ui.scroll_view().id("log").height(200).child(lines);
let add = ui.button().text("Add a line").on_click(move || {
    let line = ui.label().text("One more");
    lines.child(line);
    // Shows the new line, also if the user has scrolled up.
    line.scroll_into_view();
});
let column = ui.column().align(Align::Stretch).child(log).child(add);
```

### Tabs

Shows one of several pages, and a row of tabs with which the user chooses another. Without a `value` that names one, it is the first.

`value` names the page that is shown, by its `key`, or by its text if it has none; an empty or unknown one shows the first visible page. `on_change` comes when the user has chosen another page. All pages exist at once and keep their state, but what is on a page that is not shown counts as hidden. The Tabs are as large as the largest page, so put a long page into a ScrollView.

`ui.tabs()` makes one, a `Tabs`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `value(value: impl IntoProperty<String>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `FnMut(String) + 'static` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `child(node)`, `children(nodes_of_one_kind)`, `insert(index, node)`, `clear()`, `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let server = ui.column().padding(16).gap(8);
let general = ui.column().padding(16);
general.child(ui.checkbox().text("Start at login"));
let page = ui.state(String::from("general"));
let settings = ui
    .tabs()
    .id("settings")
    // Which page is shown. Without a `value` it is the first, and the user
    // chooses: an application needs this only to know or to change the page.
    .value(page)
    .on_change(move |key| page.set(key))
    .child(ui.tab().text("General").key("general").child(general))
    .child(ui.tab().text("Server").key("server").child(server));
// Shows the other page. What is on the first one stays as it is.
page.set("server".into());
```

### Tab

A page of Tabs, with the text of its tab.

It takes one child. Give it a `key` where its text changes, as in "Inbox (3)": without one, the page that is shown has another name then. Its child fills it like the child of a Window, and what sticks out is cut off. Where it needs more, put a Column into it.

`ui.tab()` makes one, a `Tab`. It takes one child.

| Property | Default | What it is |
|---|---|---|
| `text(text: impl IntoProperty<String>)` | `""` | Text the node shows. |
| `key(key: impl IntoProperty<String>)` | `""` | What the `value` of the Tabs calls this page; empty means its `text`. It is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `child(node)`, `detach()`, `destroy()`.

```rust
let unread = ui.state(3);
// The `key` stays the same while the text changes. Without one, the text is the key.
let inbox = ui
    .tab()
    .key("inbox")
    .text(unread.map(|unread| format!("Inbox ({unread})")))
    .child(ui.scroll_view().child(ui.column()));
let sent = ui.tab().text("Sent").child(ui.column());
let mail = ui.tabs().value("Sent").child(inbox).child(sent);
```

### Label

A piece of read-only text.

Leave its height to the layout: what does not fit is cut off, and the inspection reports `text_clipped`. An empty Label is one line high and has no width. `wrap` is true by default.

`style` makes it a heading, which screen readers find as one: `title` for that of a page, `heading` for that of a section. `names` takes the control beside it, or a container, whose name for screen readers is then the text of the Label, unless it has an `accessible_label`. A second Label for the same control is an error.

`ui.label()` makes one, a `Label`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: impl IntoProperty<String>)` | `""` | Text the node shows. |
| `wrap(wrap: impl IntoProperty<bool>)` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |
| `style(style: impl IntoProperty<TextStyle>)` | `TextStyle::Body` | Whether the text is a heading, for the eyes and for screen readers. |
| `names(other: impl Child)` | none | The node that the text of the Label names for assistive technology, as if it were its `accessible_label`, which wins if there is one. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
// The heading of a page, for the eyes and for screen readers.
let title = ui.label().text("Downloads").style(TextStyle::Title);
let files = ui.state(3);
let status = ui
    .label()
    .id("status")
    .text(files.map(|files| format!("{files} files")));
```

### Button

A push button.

Its `on_click` runs when the user presses it. `primary` marks the one that Enter presses in its Window or Dialog, and gives it the colour that the platform has for such a button. The control with the focus comes first, so a Button with the focus presses itself. A key that is held down counts once.

`ui.button()` makes one, a `Button`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: impl IntoProperty<String>)` | `""` | Text the node shows. |
| `primary(primary: impl IntoProperty<bool>)` | `false` | Whether Enter presses this button in its window, unless the control with the focus takes the key. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `FnMut() + 'static` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let saved = ui.state(0);
let save = ui
    .button()
    .id("save")
    .text("Save")
    .enabled(saved.map(|saved| *saved < 3))
    .on_click(move || saved.update(|saved| *saved += 1));
```

### TextInput

A single-line text field.

`on_change` gets the text that the user has made, and `on_submit` runs for Enter. A TextInput without a handler for `on_submit` leaves Enter to the primary button. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`: a `placeholder` is not a name.

`ui.text_input()` makes one, a `TextInput`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: impl IntoProperty<String>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `placeholder(placeholder: impl IntoProperty<String>)` | `""` | Hint shown while the text input is empty. The core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `FnMut(String) + 'static` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `on_submit(handler)` | `FnMut() + 'static` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let name = ui.state(String::new());
let entered = ui.state(String::new());
let input = ui
    .text_input()
    .id("name")
    .accessible_label("Name")
    .placeholder("Your name")
    .value(name)
    // The state takes over what the user types. Without this, no edit stays.
    .on_change(move |text| name.set(text))
    // Enter.
    .on_submit(move || entered.set(name.get()));
```

### TextArea

A text field with several lines, which scrolls by itself.

`value` has `\n` alone between its lines, and each `on_change` carries the whole text. By nature it is as wide as a TextInput and four lines high and does not grow with its content, so give it `grow` or a `height`. Enter starts a new line, and Tab leaves it. It has no `placeholder`, so give it an `accessible_label`.

`ui.text_area()` makes one, a `TextArea`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: impl IntoProperty<String>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |
| `wrap(wrap: impl IntoProperty<bool>)` | `true` | Whether the text breaks into several lines when it does not fit. A TextArea without it scrolls sideways. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `FnMut(String) + 'static` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let notes = ui.state(String::from("Milk\nBread"));
let area = ui
    .text_area()
    .id("notes")
    .accessible_label("Notes")
    // Four lines high without this.
    .grow(1)
    .value(notes)
    .on_change(move |text| notes.set(text));
```

### Checkbox

A box the user can check, with a label.

Take it for something that is on or off. `on_change` gets the new state when the user changes it. A `checked` that follows a state needs that handler to set it, or what the user has done is undone. For a setting that takes effect at once, take a Toggle.

`ui.checkbox()` makes one, a `Checkbox`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: impl IntoProperty<String>)` | `""` | Text the node shows. |
| `checked(checked: impl IntoProperty<bool>)` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `FnMut(bool) + 'static` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let is_accepted = ui.state(false);
let terms = ui
    .checkbox()
    .id("terms")
    .text("I accept the terms")
    .checked(is_accepted)
    .on_change(move |is_checked| is_accepted.set(is_checked));
```

### Toggle

A switch that is on or off, with a label.

Take it for a setting that takes effect at once. Its text is at the left and the switch at the right end of its frame, and a click on the text switches too. `on_change` gets the new state. In a frame that is too narrow for both, the switch keeps its place and the text is cut off before it.

`ui.toggle()` makes one, a `Toggle`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: impl IntoProperty<String>)` | `""` | Text the node shows. |
| `checked(checked: impl IntoProperty<bool>)` | `false` | Whether the box, the switch or the item of a menu is checked. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `FnMut(bool) + 'static` | The user changed the node's value. The handler gets `checked`: Whether the box, the switch or the item of a menu is checked. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let is_dark = ui.state(false);
let dark = ui
    .toggle()
    .id("dark")
    .text("Dark mode")
    .checked(is_dark)
    .on_change(move |is_on| is_dark.set(is_on));
```

### Slider

A handle on a line that the user moves to choose a number.

For a number where about is enough; where it must be exact, take a TextInput. It allows `minimum` plus whole steps up to `maximum`, and `maximum` itself; with `step` 0 every number between the limits. `on_change` comes for each move while the user drags. It is 160 pixels wide where nothing else says so, and the wheel never changes its value.

`ui.slider()` makes one, a `Slider`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: impl IntoProperty<f64>)` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `minimum(minimum: impl IntoProperty<f64>)` | `0` | The smallest number the user can choose. |
| `maximum(maximum: impl IntoProperty<f64>)` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `step(step: impl IntoProperty<f64>)` | `1` | How far apart the numbers are that the user can choose, counted from `minimum`; 0 for no steps. Smallest: `0`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `FnMut(f64) + 'static` | The user changed the node's value. The handler gets `value`: The number the control shows: where a Slider stands, or how far a ProgressBar is. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let volume = ui.state(30.0);
let slider = ui
    .slider()
    .id("volume")
    .accessible_label("Volume")
    .step(5)
    .value(volume)
    .on_change(move |value| volume.set(value));
```

### ProgressBar

A bar that shows how far some work is.

The part `value` / `maximum` of its bar is filled. With `indeterminate` it shows that something goes on, in the way of the platform, and ignores `value`. It takes no focus. It is 160 pixels wide where nothing else says so, and needs a name: from a Label that `names` it, or its `accessible_label`.

`ui.progress_bar()` makes one, a `ProgressBar`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: impl IntoProperty<f64>)` | `0` | The number the control shows: where a Slider stands, or how far a ProgressBar is. |
| `maximum(maximum: impl IntoProperty<f64>)` | `100` | The largest number: the end of a Slider, or a full ProgressBar. |
| `indeterminate(indeterminate: impl IntoProperty<bool>)` | `false` | Whether the progress is unknown: the bar then moves by itself and shows no `value`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let done = ui.state(3.0);
let progress = ui
    .progress_bar()
    .id("upload")
    .accessible_label("Upload")
    .maximum(8)
    .value(done);
```

### Image

A picture. Without an `accessible_label` it is decoration, which screen readers pass over.

The application gives the bytes of a PNG or JPEG file as `data`. By nature it has the size of the picture, one pixel of the file for one logical pixel, and `fit` says how it lies in a frame of other proportions. Without an `accessible_label` it is decoration. What is no picture shows nothing, and the inspection reports `broken_image`; the call cannot fail.

`ui.image()` makes one, a `Image`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `data(data: impl IntoProperty<Bytes>)` | none | The file of the picture, PNG or JPEG. One pixel of it is one logical pixel, unless the Image has a `width`: then the height follows. By itself it gets no narrower than the picture: a large one that is to follow its window has a `width` of 0 and `grow` in a Row. |
| `fit(fit: impl IntoProperty<ImageFit>)` | `ImageFit::Contain` | How the picture lies in a frame of other proportions. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let logo = ui
    .image()
    .id("logo")
    .accessible_label("Logo of Example")
    .data(include_bytes!("logo.png"))
    .width(120);
```

### Select

Shows one of several options and lets the user choose another from a list.

Take it for more than about five options. `value` is the text of the chosen option, and empty means that none is. Two equal options, or an empty one, are an error. A `value` that is none of the options shows nothing and stays, so `options` and `value` may change in either order. `on_change` comes once, when the user has chosen.

`ui.select()` makes one, a `Select`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `options(options: impl IntoProperty<Vec<String>>)` | none | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `value(value: impl IntoProperty<String>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `FnMut(String) + 'static` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let paper = ui.state(String::from("A4"));
let format = ui
    .select()
    .id("format")
    .accessible_label("Paper")
    .options(["A4", "Letter", "Legal"])
    .value(paper)
    .on_change(move |name| paper.set(name));
```

### RadioGroup

Shows several options one below the other, each with a radio button, of which the user chooses one.

Take it for one of a few options, all in sight. What a Select says of `value`, of the options and of what the application sets holds for it too. `on_change` comes once for each choice of the user. It has no `text` of its own, so have the Label beside it name it with `names`, or give it an `accessible_label`.

`ui.radio_group()` makes one, a `RadioGroup`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `options(options: impl IntoProperty<Vec<String>>)` | none | Texts to choose from, all different and none empty. Each is one line: the core removes line breaks (CR and LF). |
| `value(value: impl IntoProperty<String>)` | `""` | What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `FnMut(String) + 'static` | The user changed the node's value. The handler gets `value`: What the user edits: the content of a text field, the chosen option, empty for none, or the `key` of the page that Tabs show, or its `text` if it has none. In a TextArea each line break is one LF: the core turns CR LF and CR into it. Elsewhere it is one line: the core removes line breaks (CR and LF). |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let sides = ui.state(String::from("One"));
let printed = ui
    .radio_group()
    .id("sides")
    .accessible_label("Sides")
    .options(["One", "Both"])
    .value(sides)
    .on_change(move |name| sides.set(name));
```

### Table

Shows the texts of many records as rows, which can be selected, below the headers of its columns.

It scrolls by itself: give it `grow` or a `height`. The selection is a list of keys, also without `multiple`, so it survives sorting; `on_change` gets all that are selected, and `on_submit` runs for Enter and a double click. A `selection` that follows a state needs `on_change` to set it, and the key of a removed record stays in the selection until the user selects again: reading the record by its key tells whether it is still there. `scroll_to` brings the row of a key into view.

`ui.table()` makes one, a `Table`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `selection(selection: impl IntoProperty<Vec<String>>)` | none | Keys of the selected records. A key that no record has is kept and shows nothing. |
| `multiple(multiple: impl IntoProperty<bool>)` | `false` | Whether several rows can be selected, or several files chosen. Without it, a Table shows the first of several in `selection`. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_change(handler)` | `FnMut(Vec<String>) + 'static` | The user changed the node's value. The handler gets `selection`: Keys of the selected records. A key that no record has is kept and shows nothing. |
| `on_submit(handler)` | `FnMut() + 'static` | The user confirmed the text input, or the selected rows. |

[Other methods](#other-methods): `child(node)`, `children(nodes_of_one_kind)`, `insert(index, node)`, `clear()`, `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `records(records, |record| texts)`, `scroll_to(key)`, `detach()`, `destroy()`.

```rust
// Each has a key, a text that no other one has.
let files = ui.records(read_folder(), |file: &File| file.path.clone());
// The keys of the selected records.
let chosen = ui.state(Vec::new());
let table = ui
    .table()
    .id("files")
    .accessible_label("Files")
    .multiple(true)
    .child(ui.table_column().text("Name").grow(1))
    .child(ui.table_column().text("Size").width(90))
    .records(files, |file| {
        [file.name.clone(), format!("{} kB", file.size)]
    })
    .on_change(move |keys| chosen.set(keys))
    // Enter, or a double click.
    .on_submit(move || open(chosen.get()));
let count = files.map(|files| format!("{} files", files.len()));
// Changes one row, and copies nothing else.
files.update("src/main.rs", |file| file.size = 13);
// A right click selects the row first, so it is among the chosen ones.
let delete = move || {
    for key in chosen.get() {
        files.remove(&key);
    }
};
let delete = ui.menu_item().text("Delete").on_click(delete);
table.context_menu(ui.menu().child(delete));
```

### TableColumn

A column of a Table, with its header.

`text` is its header. The Table does not sort: name the column to the records with `keep_sorted`, and a click on it sorts them and keeps them so. Else the application sorts, in `on_click` of the TableColumn, and `sort` shows the arrow. A column is 120 pixels wide where `width` says nothing else, and what is left of the width of the Table is shared by `grow`. The user may drag its width, and the application does not learn of that.

`ui.table_column()` makes one, a `TableColumn`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: impl IntoProperty<String>)` | `""` | Text the node shows. |
| `width(width: impl IntoProperty<Length>)` | `Length::AUTO` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `grow(grow: impl IntoProperty<f64>)` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `text_align(text_align: impl IntoProperty<TextAlign>)` | `TextAlign::Start` | Where the texts of the column and its header are. |
| `sort(sort: impl IntoProperty<SortOrder>)` | `SortOrder::None` | The arrow in the header. The rows are as the records are, which the application sorts, unless the records are kept sorted: then they set this. |

Shared properties: [common](#shared-common).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `FnMut() + 'static` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `detach()`, `destroy()`.

```rust
let files = ui.records(read_folder(), |file: &File| file.path.clone());
let name = ui.table_column().id("name").text("Name").grow(1);
let size = ui.table_column().id("size").text("Size").width(90);
size.text_align(TextAlign::End);
// The application sorts, and says where the arrow is.
name.on_click(move || {
    files.sort_by(|a, b| a.name.cmp(&b.name));
    name.sort(SortOrder::Ascending);
    size.sort(SortOrder::None);
});
size.on_click(move || {
    files.sort_by(|a, b| b.size.cmp(&a.size));
    size.sort(SortOrder::Descending);
    name.sort(SortOrder::None);
});
```

### Separator

A line across its container, between what comes before and after it.

It is upright in a Row and lies elsewhere. It has no property for its direction and takes no focus. Its thickness is that of the platform. In a Menu it divides the items.

`ui.separator()` makes one, a `Separator`. It has no children.

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`.

```rust
let line = ui.separator().id("line");
```

### Menu

A list of commands that opens: in the menu bar of a Window, or beside an item of another Menu. A Separator divides its items.

The Menus of a Window are its menu bar, and a Window takes any number of them besides its one child. A Menu in a Menu opens beside its entry. A Menu has no frame and takes no part in the layout. `context_menu` gives a node in a container a Menu of its own.

On macOS the Menus are in the bar of the screen while the window is in front.

The guidelines of GNOME want no menu bar but a button in the title bar; Nativane shows a bar there too for now.

The browser shows no Menus, also no context menus, so give what matters a Button too.

`ui.menu()` makes one, a `Menu`. It takes any number of children.

| Property | Default | What it is |
|---|---|---|
| `text(text: impl IntoProperty<String>)` | `""` | Text the node shows. |

Shared properties: [common](#shared-common), [control](#shared-control).

[Other methods](#other-methods): `child(node)`, `children(nodes_of_one_kind)`, `insert(index, node)`, `clear()`, `detach()`, `destroy()`.

```rust
window
    .child(
        ui.menu()
            .text("File")
            .child(
                ui.menu_item()
                    .text("Save")
                    .shortcut("Ctrl+S")
                    .enabled(is_changed)
                    .on_click(save),
            )
            .child(ui.separator())
            // Asks each window to close, as its button does.
            .child(ui.menu_item().role(MenuRole::Quit)),
    )
    .child(
        ui.menu()
            .text("Edit")
            .children([MenuRole::Undo, MenuRole::Redo].map(|role| ui.menu_item().role(role)))
            .child(ui.separator())
            .children(
                [MenuRole::Cut, MenuRole::Copy, MenuRole::Paste]
                    .map(|role| ui.menu_item().role(role)),
            ),
    );
```

### MenuItem

A command in a Menu.

Its `on_click` runs when the user chooses it. A MenuItem with a `role` such as "quit" or "copy" has the text and the shortcut of the platform, and does its work without a handler; only the roles "about" and "settings" need one. `checked` shows a mark that only the application sets. A shortcut belongs to the item in the menu bar; in a context menu it is only shown.

`ui.menu_item()` makes one, a `MenuItem`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `text(text: impl IntoProperty<String>)` | `""` | Text the node shows. |
| `checked(checked: impl IntoProperty<bool>)` | `false` | Whether the box, the switch or the item of a menu is checked. |
| `shortcut(shortcut: impl IntoProperty<String>)` | `""` | Keys that choose the item while its menu is closed, such as "Ctrl+S": Ctrl, Alt, Shift, then a letter, a digit, F1 to F12 or a named key such as Delete, Up or Plus. Ctrl is Command on macOS. Empty means none. |
| `role(role: impl IntoProperty<MenuRole>)` | `MenuRole::None` | What the item is for, if every platform has such an item. It then has the text and the shortcut of the platform where the application sets none. |

Shared properties: [common](#shared-common), [control](#shared-control).

| Event | The handler | When |
|---|---|---|
| `on_click(handler)` | `FnMut() + 'static` | The user activated the button, the header of a column or the item of a menu. |

[Other methods](#other-methods): `detach()`, `destroy()`.

```rust
let wraps = ui.state(true);
let item = ui
    .menu_item()
    .text("Wrap lines")
    .checked(wraps)
    // `checked` shows a mark and nothing else: the handler changes it.
    .on_click(move || wraps.update(|on| *on = !*on));
```

### List

Shows many records as rows of nodes, which a function of the application builds: only those in view and some around them. All rows are equally high.

Nothing in it can be selected; a row has buttons instead. The function of `records` builds the row of one record and returns its node, which may have others in it; it gets a signal of the record, which changes with it. It runs once each time a row is built, for those in view and some around them, and again for one that comes back after scrolling. It changes nothing: making a state and changing records are errors there. What it makes, such as handlers and signals with all that they capture, goes with the row. If it fails, the row stays empty and the error goes where those of handlers go.

The signal of the record is a `Signal<T>`.

`ui.list()` makes one, a `List`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `row_height(row_height: impl IntoProperty<Length>)` | `Length::AUTO` | Height of each row in logical pixels; `auto` is that of the first row that the List makes, at the width that it has then, and stays so. A row that needs more is cut off, and its own size has no effect. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `records(records, |record| node)`, `scroll_to(key)`, `detach()`, `destroy()`.

```rust
let tasks = ui.records(read_tasks(), |task: &Task| task.key.clone());
// Builds the row of one record, whose signal it gets. `ui.state` is an error in
// there: what has to last belongs into the record.
let list = ui.list().id("tasks").accessible_label("Tasks").grow(1);
list.records(tasks, move |task| {
    let row = ui.checkbox();
    row.text(task.map(|task| task.title.clone()))
        .checked(task.map(|task| task.is_done))
        .on_change(move |on| {
            tasks.update(&task.get().key, |task| task.is_done = on);
        })
});
```

### NativeHost

Hosts one platform widget supplied by the application.

What no kind of node offers, such as a drawing, a video or a browser view, is a widget of the platform in a NativeHost. It is a leaf in the layout. Give it `grow`, or a `width` and a `height`, where the widget has no size of its own. The widget gets the wheel first. An agent sees only its type and frame, unless `kind_name`, `value` and `parts` tell more. It sets a value and clicks on a part only through `on_set_value` and `on_click_part`, which do what the user does there.

`ui.native_host()` makes one, a `NativeHost`. It has no children.

| Property | Default | What it is |
|---|---|---|
| `value(value: impl IntoProperty<String>)` | `""` | What the widget shows, as a text for an agent, such as "3" for a rating. The user does not see it. |
| `kind_name(kind_name: impl IntoProperty<String>)` | `""` | What kind of control the widget is, for an agent, such as "Rating". Shown in place of NativeHost. |

Shared properties: [common](#shared-common), [control](#shared-control), [item](#shared-item).

| Event | The handler | When |
|---|---|---|
| `on_set_value(handler)` | `FnMut(String) + 'static` | An agent asks for a value: do what the user does to choose it. Never sent for what the user does. The handler gets `value`: The value that the widget is to have. |
| `on_click_part(handler)` | `FnMut(String) + 'static` | An agent clicks on one of the `parts`: do what a click of the user there does. Never sent for one of the user. The handler gets `part`: The name of the part. |

[Other methods](#other-methods): `focus()`, `scroll_into_view()`, `context_menu(menu)`, `remove_context_menu()`, `detach()`, `destroy()`, `content(&widget)`, `remove_content()`, `follow(signal, |value| ...)`, `parts(|| vec![Part { name, text, frame }])`.

```rust
use nativane::gtk::HostContent;
// The GTK of this module, so that both sides have the same version.
use nativane::gtk::gtk4::prelude::*;
use nativane::gtk::gtk4::{Orientation, Scale};

let volume = ui.state(50.0);
let scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
// What happens in the widget comes into the interface through a state.
scale.connect_value_changed(move |scale| volume.set(scale.value()));
// A widget asks for little space, so say what it gets.
let host = ui
    .native_host()
    .id("volume")
    .accessible_label("Volume")
    .width(200)
    .content(&scale)
    // And the state into the widget.
    .follow(volume, move |volume| scale.set_value(*volume));
```

## Shared properties

### Shared: common

Every kind has these.

| Property | Default | What it is |
|---|---|---|
| `id(id: impl IntoProperty<String>)` | `""` | Application-chosen name of the node for tests and agents; empty means none. |
| `visible(visible: impl IntoProperty<bool>)` | `true` | Whether the node is shown; an invisible node takes no space. |
| `accessible_label(accessible_label: impl IntoProperty<String>)` | `""` | Name of the node for assistive technology. |
| `accessible_description(accessible_description: impl IntoProperty<String>)` | `""` | Longer description of the node for assistive technology. |

### Shared: control

Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `TableColumn` has these.

| Property | Default | What it is |
|---|---|---|
| `enabled(enabled: impl IntoProperty<bool>)` | `true` | Whether the user can operate the node. |

### Shared: item

How a node takes part in its container's layout. Every kind except `Window` and `Dialog` and `Message` and `OpenDialog` and `SaveDialog` and `Tab` and `TableColumn` and `Menu` and `MenuItem` has these.

| Property | Default | What it is |
|---|---|---|
| `width(width: impl IntoProperty<Length>)` | `Length::AUTO` | Width in logical pixels; for a Window or Dialog, the initial content width. |
| `height(height: impl IntoProperty<Length>)` | `Length::AUTO` | Height in logical pixels; for a Window or Dialog, the initial content height. |
| `min_width(min_width: impl IntoProperty<Length>)` | `Length::AUTO` | Smallest width the layout may give the node. |
| `min_height(min_height: impl IntoProperty<Length>)` | `Length::AUTO` | Smallest height the layout may give the node. |
| `max_width(max_width: impl IntoProperty<Length>)` | `Length::AUTO` | Largest width the layout may give the node. |
| `max_height(max_height: impl IntoProperty<Length>)` | `Length::AUTO` | Largest height the layout may give the node. |
| `grow(grow: impl IntoProperty<f64>)` | `0` | Share of the container's free space the node takes. In a Grid, it fills its cell, and its column takes the rest of the width. Smallest: `0`. |
| `shrink(shrink: impl IntoProperty<f64>)` | `1` | How readily the node gives up size when space is short. Smallest: `0`. |
| `align_self(align_self: impl IntoProperty<AlignSelf>)` | `AlignSelf::Auto` | Placement on the cross axis, overriding the container's `align`. |
| `column_span(column_span: impl IntoProperty<f64>)` | `1` | How many columns of a Grid the node takes. It counts only in a Grid. The whole part counts, and more than the Grid has counts as all of them. Smallest: `1`. |

## Other methods

| Method | Kinds | What it does |
|---|---|---|
| `child(node)` | Window, Dialog, Column, Row, Grid, ScrollView, Tabs, Tab, Table, Menu | Adds a node after the other children. One that is a child already, here or elsewhere, is moved. A Window, a Dialog and a ScrollView take one only. |
| `children(nodes_of_one_kind)` | Column, Row, Grid, Tabs, Table, Menu | Adds several nodes, as `child` does. |
| `insert(index, node)` | Column, Row, Grid, Tabs, Table, Menu | The same as `child`, but the node is at `index` afterwards, counted from 0. |
| `clear()` | Column, Row, Grid, Tabs, Table, Menu | Destroys all children. |
| `focus()` | Tabs, Button, TextInput, TextArea, Checkbox, Toggle, Slider, Select, RadioGroup, Table, List, NativeHost | Gives it the keyboard focus, when all changes made so far are shown. It may be called at any time, also in the handler that empties the input and before the window is shown; of several calls before the next picture, the last one counts. Without effect if it is not shown or not enabled by then. |
| `scroll_into_view()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Scrolls every ScrollView that it is in, as far as needed to show it, when all changes made so far are shown. It may be called at any time, like `focus` and together with it: the focus is given first. In each ScrollView the last call before the next picture counts. |
| `context_menu(menu)` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Opens this Menu when the user asks for one here: with the right button, with Ctrl and a click on macOS, or with the key for it on Windows and Linux. Of several nodes at one place the innermost one with a menu counts. The Menu is no child, but goes with the node, and with another one in its place. A right click in a Table selects the row first, so the handler of an item finds it in the selection. |
| `remove_context_menu()` | Column, Row, Grid, ScrollView, Tabs, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, Separator, List, NativeHost | Destroys the Menu that `context_menu` has set. |
| `open(window)` | Dialog, Message, OpenDialog, SaveDialog | Shows it over a Window or a Dialog, its owner, and returns at once. While it is shown, the user cannot operate the windows that it is in front of; handlers, posted work and other windows go on. It is open until it is closed or, for a Message, answered, and goes with its owner. Opening it again is an error: make a new one. |
| `records(records, \|record\| texts)` | Table | Shows these records, each as a row, in place of those that it has. The function returns the texts of one, in the order of the columns. It is called again when the record has changed. Selection and position stay. |
| `records(records, \|record\| node)` | List | Shows these records, each as a row of nodes, in place of those that it has. The function builds the row of one from the signal of its record and returns its node. It runs for the rows in view and some around them, and what it makes goes with the row. |
| `scroll_to(key)` | Table, List | Scrolls to the record with this key, as far as needed to show its row, when all changes made so far are shown. Without effect if there is no such record then. |
| `close()` | Window, Dialog | Closes the window: runs the handler of `closed`, and then destroys it with all that is in it. The Dialogs over it are closed before it, and a Message over it goes without an answer. It does not ask `close_requested`. |
| `detach()` | Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Takes it out of its parent. It keeps its state and can be a child again. |
| `destroy()` | Message, OpenDialog, SaveDialog, Column, Row, Grid, ScrollView, Tabs, Tab, Label, Button, TextInput, TextArea, Checkbox, Toggle, Slider, ProgressBar, Image, Select, RadioGroup, Table, TableColumn, Separator, Menu, MenuItem, List, NativeHost | Destroys it with all that is in it. Its handlers are dropped, and using it again is an error. |
| `content(&widget)` | NativeHost | Shows a widget of the platform in it, in place of the one it has. |
| `remove_content()` | NativeHost | Takes the widget out of it, so that it can be used elsewhere. |
| `follow(signal, \|value\| ...)` | NativeHost | Has the widget in it follow a state or signal: the function gets the value and shows it in the widget. It runs once the interface is built, and again after each handler that has changed the signal, until the node is destroyed. It may do what a handler may. A second call adds a function. |
| `parts(\|\| vec![Part { name, text, frame }])` | NativeHost | Has a function tell an agent the parts of the widget, such as the bars of a chart, each with a name, a text and a frame in the host. It is asked whenever an agent looks, reads states and sets none. |

## Enums

### Align

How a container places its children on the cross axis.

| Value | What it means |
|---|---|
| `Align::Start` | At the start of the cross axis. |
| `Align::Center` | Centered on the cross axis. |
| `Align::End` | At the end of the cross axis. |
| `Align::Stretch` | Stretched to fill the cross axis. |

### AlignSelf

How one node is placed on the cross axis of its container.

| Value | What it means |
|---|---|
| `AlignSelf::Auto` | As the container's `align` says. |
| `AlignSelf::Start` | At the start of the cross axis. |
| `AlignSelf::Center` | Centered on the cross axis. |
| `AlignSelf::End` | At the end of the cross axis. |
| `AlignSelf::Stretch` | Stretched to fill the cross axis. |

### Justify

How a container distributes its children on the main axis.

| Value | What it means |
|---|---|
| `Justify::Start` | Packed at the start of the main axis. |
| `Justify::Center` | Packed in the middle of the main axis. |
| `Justify::End` | Packed at the end of the main axis. |
| `Justify::SpaceBetween` | The free space is spread evenly between the children. |

### ScrollAxis

The direction in which the content of a ScrollView scrolls.

| Value | What it means |
|---|---|
| `ScrollAxis::Vertical` | Up and down. |
| `ScrollAxis::Horizontal` | To the left and to the right. |

### TextAlign

Where the texts of a TableColumn are.

| Value | What it means |
|---|---|
| `TextAlign::Start` | At the left. |
| `TextAlign::Center` | In the middle. |
| `TextAlign::End` | At the right, as numbers are. |

### SortOrder

What the arrow in the header of a TableColumn says about the order of the rows.

| Value | What it means |
|---|---|
| `SortOrder::None` | No arrow: the rows are not sorted by this column. |
| `SortOrder::Ascending` | The smallest first. |
| `SortOrder::Descending` | The largest first. |

### MenuRole

What a MenuItem is for, if every platform has such an item.

| Value | What it means |
|---|---|
| `MenuRole::None` | Something of the application. |
| `MenuRole::About` | Tells about the application, which shows that in its handler. |
| `MenuRole::Settings` | Opens the settings of the application, which does that in its handler. |
| `MenuRole::Quit` | Asks each Window to close. |
| `MenuRole::Undo` | Takes back the last edit in the control with the focus. |
| `MenuRole::Redo` | Repeats what was taken back. |
| `MenuRole::Cut` | Moves what is selected to the clipboard. |
| `MenuRole::Copy` | Copies what is selected to the clipboard. |
| `MenuRole::Paste` | Puts in what the clipboard has. |
| `MenuRole::SelectAll` | Selects all in the control with the focus. |

### ImageFit

How the picture of an Image lies in a frame of other proportions.

| Value | What it means |
|---|---|
| `ImageFit::Contain` | All of it, as large as fits, in the middle. |
| `ImageFit::Cover` | It fills the frame, and what sticks out of the middle is cut off. |
| `ImageFit::Fill` | Stretched to the frame, out of its proportions. |

### TextStyle

What the text of a Label is: how it looks, and what screen readers say of it.

| Value | What it means |
|---|---|
| `TextStyle::Body` | A text like any other. |
| `TextStyle::Heading` | The heading of a section, of level 2. |
| `TextStyle::Title` | The title of a page, a heading of level 1. |
