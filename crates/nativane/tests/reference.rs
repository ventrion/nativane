//! The Rust code of the skill for coding agents (`skills/nativane`): `cargo
//! xtask gen` copies what stands between the markers into its reference. Here
//! each part runs without a screen, and the layout rules that the skill states
//! are checked.

#![allow(clippy::unwrap_used)]
// A list of ranges with one entry.
#![allow(clippy::single_range_in_vec_init)]

use nativane::headless::Headless;
use nativane::untyped::{Action, Answer, Application, NodeId, PropertyId, Rect, Value};
use nativane::{
    Align, AlignSelf, App, Button, Checkbox, Child, Column, Grid, Image, Justify, List, MenuItem,
    MenuRole, ProgressBar, RadioGroup, Row, RunError, Select, Separator, Slider, SortOrder, State,
    Table, Tabs, TextAlign, TextArea, TextInput, TextStyle, Toggle, Ui, Window,
};

/// Builds an interface without a wrong call, and shows it.
fn start<T>(build: impl FnOnce(Ui) -> T) -> (T, Application, Headless) {
    let mut parts = None;
    let (app, headless) = App::new("dev.nativane.Reference")
        .on_error(|error| panic!("{error}"))
        .start_headless(|ui| parts = Some(build(ui)))
        .unwrap();
    headless.run().unwrap();
    (parts.unwrap(), app, headless)
}

/// The same for one node, in a window of its own.
fn show<C: Child>(node: impl FnOnce(Ui) -> C) {
    start(|ui| {
        ui.window().child(ui.column().child(node(ui)));
    });
}

fn settings_window(ui: Ui) -> Window {
    // snippet: Window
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
    // end: Window
    window
}

fn column(ui: Ui) -> Column {
    // snippet: Column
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
    // end: Column
    column
}

fn row(ui: Ui) -> Row {
    // snippet: Row
    let row = ui
        .row()
        .gap(8)
        .align(Align::Center)
        .child(ui.text_input().accessible_label("Search").grow(1))
        .child(ui.button().text("Find"));
    // end: Row
    row
}

fn grid(ui: Ui) -> Grid {
    // snippet: Grid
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
    // end: Grid
    form
}

fn scroll_view(ui: Ui) -> Column {
    // snippet: ScrollView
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
    // end: ScrollView
    column
}

fn tabs(ui: Ui) -> Tabs {
    // snippet: Tabs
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
    // end: Tabs
    settings
}

fn tab(ui: Ui) -> Tabs {
    // snippet: Tab
    let unread = ui.state(3);
    // The `key` stays the same while the text changes. Without one, the text is the key.
    let inbox = ui
        .tab()
        .key("inbox")
        .text(unread.map(|unread| format!("Inbox ({unread})")))
        .child(ui.scroll_view().child(ui.column()));
    let sent = ui.tab().text("Sent").child(ui.column());
    let mail = ui.tabs().value("Sent").child(inbox).child(sent);
    // end: Tab
    mail
}

fn label(ui: Ui) -> Column {
    // snippet: Label
    // The heading of a page, for the eyes and for screen readers.
    let title = ui.label().text("Downloads").style(TextStyle::Title);
    let files = ui.state(3);
    let status = ui
        .label()
        .id("status")
        .text(files.map(|files| format!("{files} files")));
    // end: Label
    ui.column().child(title).child(status)
}

fn button(ui: Ui) -> Button {
    // snippet: Button
    let saved = ui.state(0);
    let save = ui
        .button()
        .id("save")
        .text("Save")
        .enabled(saved.map(|saved| *saved < 3))
        .on_click(move || saved.update(|saved| *saved += 1));
    // end: Button
    save
}

fn text_input(ui: Ui) -> TextInput {
    // snippet: TextInput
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
    // end: TextInput
    input
}

fn text_area(ui: Ui) -> TextArea {
    // snippet: TextArea
    let notes = ui.state(String::from("Milk\nBread"));
    let area = ui
        .text_area()
        .id("notes")
        .accessible_label("Notes")
        // Four lines high without this.
        .grow(1)
        .value(notes)
        .on_change(move |text| notes.set(text));
    // end: TextArea
    area
}

fn checkbox(ui: Ui) -> Checkbox {
    // snippet: Checkbox
    let is_accepted = ui.state(false);
    let terms = ui
        .checkbox()
        .id("terms")
        .text("I accept the terms")
        .checked(is_accepted)
        .on_change(move |is_checked| is_accepted.set(is_checked));
    // end: Checkbox
    terms
}

fn toggle(ui: Ui) -> Toggle {
    // snippet: Toggle
    let is_dark = ui.state(false);
    let dark = ui
        .toggle()
        .id("dark")
        .text("Dark mode")
        .checked(is_dark)
        .on_change(move |is_on| is_dark.set(is_on));
    // end: Toggle
    dark
}

fn slider(ui: Ui) -> Slider {
    // snippet: Slider
    let volume = ui.state(30.0);
    let slider = ui
        .slider()
        .id("volume")
        .accessible_label("Volume")
        .step(5)
        .value(volume)
        .on_change(move |value| volume.set(value));
    // end: Slider
    slider
}

fn progress_bar(ui: Ui) -> ProgressBar {
    // snippet: ProgressBar
    let done = ui.state(3.0);
    let progress = ui
        .progress_bar()
        .id("upload")
        .accessible_label("Upload")
        .maximum(8)
        .value(done);
    // end: ProgressBar
    progress
}

fn image(ui: Ui) -> Image {
    // snippet: Image
    let logo = ui
        .image()
        .id("logo")
        .accessible_label("Logo of Example")
        .data(include_bytes!("logo.png"))
        .width(120);
    // end: Image
    logo
}

fn dialog(ui: Ui, window: Window) -> Button {
    // snippet: Dialog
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
    // end: Dialog
    button
}

fn message(ui: Ui, window: Window) {
    let save = || println!("saved");
    // snippet: Message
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
    // end: Message
}

fn open_dialog(ui: Ui, window: Window) -> Button {
    let load = |path: &str| println!("{path}");
    // snippet: OpenDialog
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
    // end: OpenDialog
    button
}

fn save_dialog(ui: Ui, window: Window) {
    let save = |path: &str| println!("{path}");
    // snippet: SaveDialog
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
    // end: SaveDialog
}

fn menus(ui: Ui, window: Window, is_changed: State<bool>) {
    let save = move || is_changed.set(false);
    // snippet: Menu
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
    // end: Menu
}

fn menu_item(ui: Ui) -> MenuItem {
    // snippet: MenuItem
    let wraps = ui.state(true);
    let item = ui
        .menu_item()
        .text("Wrap lines")
        .checked(wraps)
        // `checked` shows a mark and nothing else: the handler changes it.
        .on_click(move || wraps.update(|on| *on = !*on));
    // end: MenuItem
    item
}

fn select(ui: Ui) -> Select {
    // snippet: Select
    let paper = ui.state(String::from("A4"));
    let format = ui
        .select()
        .id("format")
        .accessible_label("Paper")
        .options(["A4", "Letter", "Legal"])
        .value(paper)
        .on_change(move |name| paper.set(name));
    // end: Select
    format
}

fn radio_group(ui: Ui) -> RadioGroup {
    // snippet: RadioGroup
    let sides = ui.state(String::from("One"));
    let printed = ui
        .radio_group()
        .id("sides")
        .accessible_label("Sides")
        .options(["One", "Both"])
        .value(sides)
        .on_change(move |name| sides.set(name));
    // end: RadioGroup
    printed
}

#[derive(Clone)]
struct File {
    path: String,
    name: String,
    size: u64,
}

fn read_folder() -> Vec<File> {
    let file = |name: &str, size| File {
        path: format!("src/{name}"),
        name: name.to_owned(),
        size,
    };
    vec![file("main.rs", 12), file("lib.rs", 4)]
}

fn open(_: Vec<String>) {}

fn table(ui: Ui) -> Table {
    // snippet: Table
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
    // end: Table
    ui.label().text(count);
    table
}

#[derive(Clone)]
struct Task {
    key: String,
    title: String,
    is_done: bool,
}

fn read_tasks() -> Vec<Task> {
    let task = |key: &str, title: &str| Task {
        key: key.to_owned(),
        title: title.to_owned(),
        is_done: false,
    };
    vec![task("1", "Buy milk"), task("2", "Call Ada")]
}

fn list(ui: Ui) -> List {
    // snippet: List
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
    // end: List
    list
}

fn sorted_table(ui: Ui) -> Table {
    // snippet: TableColumn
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
    // end: TableColumn
    let table = ui.table().accessible_label("Sorted files");
    table.child(name).child(size).records(files, |file| {
        [file.name.clone(), format!("{} kB", file.size)]
    })
}

/// The example of the proposal, as it stands there.
#[test]
fn a_table_of_files() {
    let open = |keys: Vec<String>| assert_eq!(keys, ["src/main.rs"]);
    let ((table, status), app, headless) = start(|ui| {
        #[rustfmt::skip]
        let (table, status) = {
            // snippet: records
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
            // end: records
            (table, status)
        };
        ui.window().child(ui.column().child(table).child(status));
        (table.node_id().unwrap(), status.node_id().unwrap())
    });
    let texts = || -> Vec<String> {
        headless.run().unwrap();
        let rows = headless.control(table).unwrap().rows.rows;
        rows.iter().map(|row| row.cells.join(", ")).collect()
    };
    assert_eq!(texts(), ["main.rs, 12 kB", "lib.rs, 4 kB"]);
    headless.select_rows(table, &[0..1]);
    let name = app.children(table).unwrap()[0];
    app.perform(name, &Action::Click).unwrap();
    assert_eq!(texts(), ["lib.rs, 4 kB", "main.rs, 12 kB"]);
    let shown = app.property(status, PropertyId::Text).unwrap();
    assert_eq!(shown, Value::String("12 kB selected".into()));
    app.perform(table, &Action::Submit).unwrap();
    headless.run().unwrap();
}

#[test]
fn a_list_of_tasks() {
    let (list, app, headless) = start(|ui| {
        #[rustfmt::skip]
        let list = {
            // snippet: list-records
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
            // end: list-records
            ui.window().child(ui.column().child(list).child(ui.label().text(open)));
            list
        };
        list.node_id().unwrap()
    });
    headless.run().unwrap();
    assert_eq!(app.children(list).unwrap().len(), 3);
}

fn separator(ui: Ui) -> Separator {
    // snippet: Separator
    let line = ui.separator().id("line");
    // end: Separator
    line
}

fn states(ui: Ui) -> Column {
    // snippet: states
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
    // end: states
    column
}

fn children(ui: Ui) -> Column {
    // snippet: children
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
    // end: children
    list
}

#[test]
fn every_kind_of_node_runs() {
    start(|ui| {
        settings_window(ui);
    });
    show(column);
    show(row);
    show(grid);
    show(scroll_view);
    show(tabs);
    show(tab);
    show(label);
    show(button);
    show(text_input);
    show(text_area);
    show(checkbox);
    show(toggle);
    show(slider);
    show(progress_bar);
    show(image);
    show(select);
    show(radio_group);
    show(list);
    show(table);
    show(sorted_table);
    show(separator);
    start(|ui| {
        let window = ui.window();
        window.child(
            ui.column()
                .child(dialog(ui, window))
                .child(open_dialog(ui, window)),
        );
        message(ui, window);
        menus(ui, window, ui.state(true));
        window.child(ui.menu().child(menu_item(ui)));
    });
    show(states);
    show(children);
}

#[test]
fn the_window_of_the_example_stays_open_the_first_time() {
    let (window, app, headless) = start(settings_window);
    app.perform(window.node_id().unwrap(), &Action::Close)
        .unwrap();
    headless.run().unwrap();
    assert!(!app.is_finished());
}

#[test]
fn the_window_of_the_example_closes_only_after_an_answer() {
    let (window, app, headless) = start(|ui| {
        let window = ui.window();
        window.child(ui.label());
        message(ui, window);
        menus(ui, window, ui.state(true));
        window
    });
    let window = window.node_id().unwrap();
    for answer in [Answer::Cancel, Answer::Reject] {
        app.perform(window, &Action::Close).unwrap();
        headless.run().unwrap();
        let message = app.roots()[1];
        app.perform(message, &Action::Answer(answer)).unwrap();
        headless.run().unwrap();
        assert_eq!(app.is_finished(), answer == Answer::Reject);
    }
}

#[test]
fn the_window_of_the_example_closes_once_the_user_has_said_where_to_save() {
    let (window, app, headless) = start(|ui| {
        let window = ui.window();
        window.child(ui.label());
        save_dialog(ui, window);
        window
    });
    let window = window.node_id().unwrap();
    for (action, is_saved) in [
        (Action::Close, false),
        (Action::SetValue("/notes.txt".into()), true),
    ] {
        app.perform(window, &Action::Close).unwrap();
        headless.run().unwrap();
        let confirm = Action::Answer(Answer::Confirm);
        app.perform(app.roots()[1], &confirm).unwrap();
        headless.run().unwrap();
        app.perform(app.roots()[1], &action).unwrap();
        headless.run().unwrap();
        assert_eq!(app.is_finished(), is_saved);
    }
}

#[test]
fn a_thread_brings_its_result_into_the_interface() {
    let (status, app, headless) = start(|ui| {
        // snippet: threads
        let status = ui.state(String::from("Loading ..."));
        let label = ui.label().text(status);
        // The handler runs on the thread of the application, only the values travel.
        let sender = ui.sender(move |text| status.set(text));
        let download = std::thread::spawn(move || {
            // Fails only once the application has ended: then stop working.
            let _ = sender.send(String::from("Done"));
        });
        // end: threads
        download.join().unwrap();
        ui.window().child(label);
        status
    });
    headless.run().unwrap();
    assert_eq!(status.get(), "Done");
    drop(app);
}

#[test]
fn wrong_calls_are_returned_together_or_go_to_the_handler() {
    // snippet: errors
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
    // end: errors
    let Err(RunError::Interface { errors, .. }) = result else {
        panic!("it was built");
    };
    assert_eq!(errors.len(), 2);
}

#[test]
fn a_program_asks_what_the_platform_has() {
    let (button, app, _headless) = start(|ui| {
        // snippet: capabilities
        use nativane::untyped::Capability;

        // `application` is `None` only once the application has ended.
        let has_dialogs = ui.application().is_some_and(|app| {
            let has = app.backend_info().capabilities;
            has.contains(&Capability::FileDialogs)
        });
        let open = ui.button().text("Open…").visible(has_dialogs);
        // end: capabilities
        ui.window().child(open);
        open.node_id().unwrap()
    });
    let visible = app.property(button, PropertyId::Visible).unwrap();
    assert_eq!(visible, Value::Bool(true));
}

#[test]
fn a_link_is_copied_and_pasted() {
    let ((copy, paste, address), app, headless) = start(|ui| {
        // snippet: clipboard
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
        // end: clipboard
        ui.window().child(ui.row().children([copy, paste]));
        (copy, paste, address)
    });
    for button in [copy, paste] {
        let button = button.node_id().unwrap();
        app.perform(button, &Action::Click).unwrap();
        headless.run().unwrap();
    }
    assert_eq!(headless.clipboard(), "https://nativane.dev");
    assert_eq!(address.get(), "https://nativane.dev");
}

#[test]
fn quitting_closes_every_window() {
    let (quit, app, headless) = start(|ui| {
        // snippet: quit
        let quit = ui.button().text("Quit").on_click(move || ui.quit());
        // end: quit
        ui.window().child(quit);
        quit
    });
    app.perform(quit.node_id().unwrap(), &Action::Click)
        .unwrap();
    headless.run().unwrap();
    assert!(app.is_finished());
}

// The layout rules of the skill.

fn frame(headless: &Headless, node: Option<NodeId>) -> Rect {
    headless.control(node.unwrap()).unwrap().frame
}

#[test]
fn a_container_does_not_stretch_its_children() {
    let ((narrow, wide), _app, headless) = start(|ui| {
        let narrow = ui.text_input();
        let wide = ui.text_input();
        ui.window().width(400).child(
            ui.column().child(narrow).child(
                ui.column()
                    .align_self(AlignSelf::Stretch)
                    .align(Align::Stretch)
                    .child(wide),
            ),
        );
        (narrow, wide)
    });
    assert!(frame(&headless, narrow.node_id()).width < 400.0);
    assert!((frame(&headless, wide.node_id()).width - 400.0).abs() < 0.5);
}

#[test]
fn a_row_has_free_space_only_if_it_is_wider_than_its_children() {
    let (inputs, _app, headless) = start(|ui| {
        let inputs = [ui.text_input().grow(1), ui.text_input().grow(1)];
        let row = |input: TextInput| ui.row().child(input).child(ui.button().text("Go"));
        ui.window().width(600).child(
            ui.column()
                .child(row(inputs[0]))
                .child(row(inputs[1]).align_self(AlignSelf::Stretch)),
        );
        inputs
    });
    let [unstretched, stretched] = inputs.map(|input| frame(&headless, input.node_id()).width);
    assert!(
        stretched > unstretched + 100.0,
        "{unstretched}, {stretched}"
    );
}

#[test]
fn a_window_is_never_smaller_than_its_content_and_grows_with_it() {
    let ((window, add), app, headless) = start(|ui| {
        let list = ui.column();
        let add = ui
            .button()
            .text("A button that is wider than the window")
            .on_click(move || {
                (0..5).for_each(|_| {
                    list.child(ui.label().text("Row"));
                });
            });
        let column = ui.column().child(add).child(list);
        let window = ui.window().width(40).height(40).child(column);
        (window, add)
    });
    let before = frame(&headless, window.node_id());
    assert!(before.width > 40.0 && before.height >= 20.0, "{before:?}");
    app.perform(add.node_id().unwrap(), &Action::Click).unwrap();
    headless.run().unwrap();
    assert!(frame(&headless, window.node_id()).height > before.height);
}

#[test]
fn a_scroll_view_takes_the_rest_of_the_window_but_not_of_a_row() {
    let build = |ui: Ui, align: Align| {
        let lines = |count| {
            let label = |_| ui.label().text("Line");
            ui.column().children((0..count).map(label))
        };
        let view = ui.scroll_view().grow(1).child(lines(100));
        ui.window().height(300).child(
            ui.column()
                .align(Align::Stretch)
                .child(ui.label().text("Top"))
                .child(ui.row().grow(1).align(align).child(view)),
        );
        view
    };
    let (view, _app, headless) = start(|ui| build(ui, Align::Stretch));
    assert!(frame(&headless, view.node_id()).height < 300.0);
    let (view, _app, headless) = start(|ui| build(ui, Align::Start));
    assert!(frame(&headless, view.node_id()).height > 1000.0);
}

#[test]
fn an_invisible_node_takes_no_space_and_no_gap() {
    let (column, _app, headless) = start(|ui| {
        let column = ui
            .column()
            .gap(10)
            .child(ui.label().text("a").height(20))
            .child(ui.label().text("b").height(20).visible(false))
            .child(ui.label().text("c").height(20));
        ui.window().child(column);
        column
    });
    assert!((frame(&headless, column.node_id()).height - 50.0).abs() < 0.5);
}
