//! The interfaces of the pictures, with invented data and the same texts on all
//! platforms.

use nativane::{Align, Child, Column, MenuRole, SortOrder, TextInput, TextStyle, Ui, Window};

const PORTRAIT: &[u8] = include_bytes!("../../../crates/nativane/examples/portraits/blue.png");

const PEOPLE: [(&str, &str); 4] = [
    ("Ada Lovelace", "London"),
    ("Grace Hopper", "New York"),
    ("Konrad Zuse", "Berlin"),
    ("Radia Perlman", "Boston"),
];

/// A window with `child` in the node `shot`, with a margin around it. A button
/// below that node has the focus, so that none of the controls in the picture
/// shows it.
fn subject(ui: Ui, child: impl Child) -> Window {
    let window = ui.window().id("main").title("Gallery");
    // First, or GTK gives the focus to a control of the picture at the start.
    // The gap keeps the ring around the focused button out of the picture.
    let whole = ui.column().gap(16).align(Align::Start);
    whole.child(ui.button().text("elsewhere").focus());
    let area = ui
        .column()
        .id("shot")
        .padding(12)
        .gap(8)
        .align(Align::Start)
        .child(child);
    // And room below, so that no round corner of the window is in the picture.
    window.child(whole.child(area).child(ui.column().padding(8)));
    window
}

/// A window with some text, over which something opens.
fn page(ui: Ui) -> (Window, Column) {
    let window = ui.window().id("main").title("Reading list").width(420);
    let column = ui.column().id("shot").padding(20).gap(8);
    for text in [
        "The Art of Computer Programming",
        "Structure and Interpretation",
        "A Pattern Language",
    ] {
        column.child(ui.label().text(text));
    }
    window.child(column);
    (window, column)
}

fn field(ui: Ui, id: &str, name: &str) -> TextInput {
    ui.text_input().id(id).accessible_label(name).width(220)
}

/// Builds the interface of the shot with this id. An unknown id is an empty
/// window, which the test refuses.
pub fn build(ui: Ui, id: &str) {
    let (kind, state) = id.split_once('-').unwrap_or((id, ""));
    match kind {
        "Window" => {
            let (_, column) = page(ui);
            column.child(ui.column().padding(60));
        }
        "Dialog" => {
            let (window, column) = page(ui);
            column.child(ui.column().padding(90));
            let buttons = ui
                .row()
                .gap(8)
                .child(ui.button().text("Cancel"))
                .child(ui.button().text("Create").primary(true));
            let content = ui
                .column()
                .padding(16)
                .gap(12)
                .child(ui.label().text("Name of the folder"))
                .child(field(ui, "target", "Name of the folder").value("Invoices"))
                .child(buttons);
            let dialog = ui.dialog().title("New folder");
            dialog.child(content);
            dialog.open(window);
        }
        "Message" => {
            let (window, column) = page(ui);
            column.child(ui.column().padding(90));
            let message = ui
                .message()
                .title("Delete report.txt?")
                .text("The file cannot be restored.")
                .confirm("Delete")
                .cancel("Cancel");
            message.open(window);
        }
        "OpenDialog" => {
            let (window, column) = page(ui);
            column.child(ui.column().padding(90));
            ui.open_dialog().title("Open a report").open(window);
        }
        "SaveDialog" => {
            let (window, column) = page(ui);
            column.child(ui.column().padding(90));
            ui.save_dialog()
                .title("Save the report")
                .file_name("report.txt")
                .open(window);
        }
        "Column" | "Row" => {
            let three = ["One", "Two", "Three"].map(|text| ui.button().text(text));
            if kind == "Row" {
                subject(ui, ui.row().gap(8).children(three));
            } else {
                subject(ui, ui.column().gap(8).children(three));
            }
        }
        "Grid" => {
            let grid = ui.grid().columns(2).gap(8).align(Align::Center);
            grid.child(ui.label().text("Name"))
                .child(field(ui, "name", "Name").value("Ada Lovelace"))
                .child(ui.label().text("City"))
                .child(field(ui, "city", "City").value("London"))
                .child(ui.label().text("Newsletter"))
                .child(ui.checkbox().text("Send it").checked(true));
            subject(ui, grid);
        }
        "ScrollView" => {
            let lines = ui.column().gap(6).padding(8);
            for number in 1..=20 {
                let line = ui.label().id(format!("line-{number}"));
                lines.child(line.text(format!("Line number {number}")));
            }
            let view = ui.scroll_view().width(220).height(130);
            view.child(lines);
            subject(ui, view);
        }
        "Tabs" | "Tab" => {
            let tabs = ui.tabs().width(300).value("Display");
            let check = |text: &str, is_on| ui.checkbox().text(text).checked(is_on);
            for title in ["General", "Display", "About"] {
                let content = ui.column().padding(12).gap(8);
                content
                    .child(check("Show line numbers", true))
                    .child(check("Wrap long lines", false));
                let tab = ui.tab().text(title).key(title);
                tab.child(content);
                tabs.child(tab);
            }
            subject(ui, tabs);
        }
        "Label" => match state {
            "heading" | "title" => {
                let (text, style) = match state {
                    "heading" => ("Shipping", TextStyle::Heading),
                    _ => ("Your order", TextStyle::Title),
                };
                let below = ui.label().text("Arrives on Thursday");
                let lines = ui.column().gap(4);
                lines.child(ui.label().text(text).style(style)).child(below);
                subject(ui, lines);
            }
            "wrapped" => {
                let label = ui.label().width(220).wrap(true);
                subject(ui, label.text("A label shows text that the user cannot change. A long one can wrap onto further lines."));
            }
            _ => {
                subject(ui, ui.label().text("Saved a moment ago"));
            }
        },
        "Button" => {
            let button = match state {
                "primary" => ui.button().text("Send").primary(true),
                "disabled" => ui.button().text("Delete").enabled(false),
                _ => ui.button().text("Save"),
            };
            subject(ui, button);
        }
        "TextInput" => {
            // The one that gets the focus later.
            let input = field(ui, "target", "Name");
            match state {
                "placeholder" => input.placeholder("Search people"),
                _ => input.value("Ada Lovelace"),
            };
            subject(ui, input);
        }
        "TextArea" => {
            let area = ui
                .text_area()
                .accessible_label("Notes")
                .width(240)
                .height(90)
                .value("Met at the conference.\nSend the slides on Monday.\nPrefers email.");
            subject(ui, area);
        }
        "Checkbox" => {
            let checkbox = ui
                .checkbox()
                .text("Send a copy")
                .checked(state != "unchecked")
                .enabled(state != "disabled");
            subject(ui, checkbox);
        }
        "Toggle" => {
            let toggle = ui.toggle().text("Notifications").checked(state == "on");
            subject(ui, toggle);
        }
        "Slider" => {
            let slider = ui
                .slider()
                .accessible_label("Volume")
                .width(220)
                .value(40.0)
                .enabled(state != "disabled");
            subject(ui, slider);
        }
        "ProgressBar" => {
            let bar = ui
                .progress_bar()
                .accessible_label("Progress")
                .width(220)
                .value(60.0)
                .indeterminate(state == "indeterminate");
            subject(ui, bar);
        }
        "Image" => {
            let image = ui
                .image()
                .accessible_label("Portrait")
                .width(96)
                .data(PORTRAIT);
            subject(ui, image);
        }
        "Select" if state == "open" => {
            // Alone in a window with room for the list, which the picture shows.
            let window = ui
                .window()
                .id("main")
                .title("Delivery")
                .width(300)
                .height(220);
            let select = ui
                .select()
                .id("target")
                .accessible_label("Country")
                .width(220)
                .options(["Germany", "United Kingdom", "United States"])
                .value("Germany");
            window.child(ui.column().padding(12).align(Align::Start).child(select));
        }
        "Select" => {
            let select = ui
                .select()
                .id("target")
                .accessible_label("Country")
                .width(220)
                .options(["Germany", "United Kingdom", "United States"])
                .value("Germany");
            subject(ui, select);
        }
        "RadioGroup" => {
            let group = ui
                .radio_group()
                .accessible_label("Reach by")
                .options(["Email", "Phone", "Post"])
                .value("Phone")
                .enabled(state != "disabled");
            subject(ui, group);
        }
        "Table" | "TableColumn" => {
            let records = ui.records(PEOPLE.to_vec(), |person| person.0.to_string());
            let selected = ui.state(vec!["Grace Hopper".to_string()]);
            let name = ui.table_column().text("Name").grow(1);
            name.sort(SortOrder::Ascending);
            let height = if kind == "Table" { 160 } else { 60 };
            let table = ui
                .table()
                .accessible_label("People")
                .width(300)
                .height(height)
                .child(name)
                .child(ui.table_column().text("City").width(110))
                .selection(selected);
            if kind == "Table" {
                table.records(records, |person| [person.0, person.1]);
            }
            subject(ui, table);
        }
        "List" => {
            let records = ui.records(PEOPLE.to_vec(), |person| person.0.to_string());
            let list = ui
                .list()
                .accessible_label("People")
                .width(280)
                .height(190)
                .records(records, move |person| {
                    ui.row()
                        .gap(8)
                        .padding(4)
                        .align(Align::Center)
                        .child(
                            ui.label()
                                .grow(1)
                                .text(person.map(|person| person.0.to_string())),
                        )
                        .child(ui.button().text("Call"))
                });
            subject(ui, list);
        }
        "Separator" => {
            let column = ui.column().gap(8).align(Align::Stretch).width(220);
            column
                .child(ui.label().text("Drafts"))
                .child(ui.separator())
                .child(ui.label().text("Sent messages"));
            subject(ui, column);
        }
        "Menu" if state == "context" => {
            let (_, column) = page(ui);
            let menu = ui
                .menu()
                .child(ui.menu_item().text("Open"))
                .child(ui.menu_item().text("Rename…"))
                .child(ui.separator())
                .child(ui.menu_item().text("Delete"));
            let target = ui.label().id("target").text("Right-click here");
            target.context_menu(menu);
            column.child(target).child(ui.column().padding(60));
        }
        "Menu" => {
            let (window, column) = page(ui);
            column.child(ui.column().padding(90));
            let item = |text: &str, keys: &str| ui.menu_item().text(text).shortcut(keys);
            let recent = ui
                .menu()
                .text("Open recent")
                .child(ui.menu_item().text("report.txt"));
            let file = ui
                .menu()
                .text("File")
                .child(item("New", "Ctrl+N"))
                .child(item("Open…", "Ctrl+O"))
                .child(recent)
                .child(ui.separator())
                .child(item("Save", "Ctrl+S"))
                .child(ui.menu_item().role(MenuRole::Quit));
            let edit = ui
                .menu()
                .text("Edit")
                .child(ui.menu_item().role(MenuRole::Copy))
                .child(ui.menu_item().role(MenuRole::Paste));
            window.child(file).child(edit);
        }
        "MenuItem" => {
            let (window, column) = page(ui);
            column.child(ui.column().padding(90));
            let view = ui
                .menu()
                .text("View")
                .child(ui.menu_item().text("Show sidebar").checked(true))
                .child(ui.menu_item().text("Zoom in").shortcut("Ctrl+Plus"))
                .child(ui.menu_item().text("Zoom out").shortcut("Ctrl+Minus"))
                .child(ui.separator())
                .child(ui.menu_item().text("Full screen").enabled(false));
            window.child(view);
        }
        "NativeHost" => {
            let host = ui
                .native_host()
                .accessible_label("A widget of the platform");
            content(host);
            let column = ui.column().gap(8);
            column
                .child(ui.label().text("A widget of the platform:"))
                .child(host);
            subject(ui, column);
        }
        _ => {
            ui.window().id("main");
        }
    }
}

#[cfg(all(feature = "native", target_os = "linux"))]
fn content(host: nativane::NativeHost) {
    use nativane::gtk::HostContent;
    use nativane::gtk::gtk4::{self, prelude::*};
    let level = gtk4::LevelBar::for_interval(0.0, 1.0);
    level.set_value(0.7);
    level.set_size_request(220, 16);
    host.content(&level);
}

#[cfg(all(feature = "native", windows))]
fn content(host: nativane::NativeHost) {
    use nativane::win32::{HostContent, control, windows::Win32::UI::WindowsAndMessaging};
    let style = WindowsAndMessaging::WS_TABSTOP;
    let text = "Read <a>the manual</a> of this widget";
    match control("SysLink", text, style, 220.0, 20.0) {
        Ok(link) => {
            host.content(link);
        }
        Err(error) => eprintln!("no SysLink: {error}"),
    }
}

#[cfg(all(feature = "native", target_os = "macos"))]
fn content(host: nativane::NativeHost) {
    use nativane::appkit::HostContent;
    use objc2_app_kit::{NSLevelIndicator, NSLevelIndicatorStyle};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    let Some(main) = nativane::appkit::objc2::MainThreadMarker::new() else {
        return;
    };
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(220.0, 18.0));
    let level = NSLevelIndicator::initWithFrame(main.alloc(), frame);
    level.setLevelIndicatorStyle(NSLevelIndicatorStyle::ContinuousCapacity);
    level.setMaxValue(1.0);
    level.setDoubleValue(0.7);
    host.content(&level);
}

#[cfg(all(feature = "native", target_arch = "wasm32"))]
fn content(host: nativane::NativeHost) {
    use nativane::web::HostContent;
    let document = web_sys::window().and_then(|window| window.document());
    let Some(meter) = document.and_then(|document| document.create_element("meter").ok()) else {
        return;
    };
    let _ = meter.set_attribute("value", "0.7");
    let _ = meter.set_attribute("style", "width: 220px");
    let _ = meter.set_attribute("aria-label", "Level");
    host.content(&meter);
}

#[cfg(not(feature = "native"))]
fn content(_: nativane::NativeHost) {}
