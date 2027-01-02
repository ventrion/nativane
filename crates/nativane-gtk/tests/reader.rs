//! What a screen reader gets over the bus of AT-SPI. The other tests need no bus and use
//! none (`containers/gtk`). This program starts itself as the application that is read,
//! once for each case, and asks it from outside. A line on its input has the application
//! change what it shows.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;
use std::ops::Range;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::gio::{
    BusType, Cancellable, DBusCallFlags, DBusConnection, DBusConnectionFlags, bus_get_sync,
};
use gtk4::glib::variant::{ToVariant, Variant};
use gtk4::glib::{self, ControlFlow};
use nativane_core::{
    Application, Length, NodeId, PropertyId, RecordSource, RowSource, SignalId, SortOrder,
    UsageError, Value, WidgetKind,
};

/// Names what a started program is to show.
const CASE: &str = "NATIVANE_TEST_READ";
const PATIENCE: Duration = Duration::from_secs(20);

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// What the application shows, and what has to be read of it, before and after the
/// change that `show` returns.
struct Case {
    name: &'static str,
    show: fn(&Application) -> Change,
    check: fn(&Object) -> bool,
    changed: Option<fn(&Object) -> bool>,
}

type Change = Box<dyn Fn(&Application)>;

const CASES: [Case; 3] = [
    Case {
        name: "a Message",
        show: show_message,
        check: reads_message,
        changed: None,
    },
    Case {
        name: "a Table",
        show: show_table,
        check: |program| reads_table(program, "Who is here\nName \u{2191}, City", 1_000),
        changed: Some(|program| reads_table(program, "Name \u{2193}, Town", 999)),
    },
    Case {
        name: "a List",
        show: show_list,
        check: |program| reads_list(program, 1_000),
        changed: Some(|program| reads_list(program, 500)),
    },
];

/// A window with a title and a Column.
fn window(app: &Application) -> (NodeId, NodeId) {
    let window = app.create(WidgetKind::Window).unwrap();
    app.set(window, PropertyId::Title, "Owner").unwrap();
    let column = add(app, window, WidgetKind::Column, &[]);
    (window, column)
}

fn add(app: &Application, parent: NodeId, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
    let node = app.create(kind).unwrap();
    for (property, value) in set {
        app.set(node, *property, value.clone()).unwrap();
    }
    app.append(parent, node).unwrap();
    node
}

fn text(text: &str) -> Value {
    Value::from(text)
}

fn px(pixels: f64) -> Value {
    Value::Length(Length::px(pixels).unwrap())
}

fn show_message(app: &Application) -> Change {
    let (window, _) = window(app);
    let message = app.create(WidgetKind::Message).unwrap();
    app.set(message, PropertyId::Title, "Discard the changes?")
        .unwrap();
    app.set(message, PropertyId::Text, "They cannot be brought back.")
        .unwrap();
    app.set(message, PropertyId::Confirm, "Discard").unwrap();
    app.open(message, window).unwrap();
    Box::new(|_| {})
}

fn reads_message(program: &Object) -> bool {
    let Some(message) = program.find("Discard the changes?", &["alert", "alert dialog"]) else {
        return false;
    };
    // Orca takes what it says of an alert that has just come up from the labels in
    // it, and does not look into a view that scrolls.
    message.text("Description").as_deref() == Some("They cannot be brought back.")
        && message.all("label").len() == 3
        && message.all("scroll pane").is_empty()
}

/// Records whose texts are their number and column.
struct Records;

impl RecordSource for Records {
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        let row = |row| (0..columns).map(move |column| format!("{row}/{column}"));
        rows.flat_map(row).collect()
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|row| row.to_string()).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        Some(keys.iter().map(|key| key.parse().ok()).collect())
    }
}

impl RowSource for Records {
    fn build(&mut self, app: &Application, list: NodeId, place: usize, _: SignalId) -> bool {
        let name = text(&format!("Task {place}"));
        add(app, list, WidgetKind::Checkbox, &[(PropertyId::Text, name)]);
        true
    }

    fn keys(&mut self, app: &Application, rows: Range<usize>) -> Vec<String> {
        RecordSource::keys(self, app, rows)
    }

    fn find(&mut self, app: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        RecordSource::find(self, app, keys)
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

fn show_table(app: &Application) -> Change {
    let (_, column) = window(app);
    let set = [
        (PropertyId::Height, px(200.0)),
        (PropertyId::AccessibleLabel, text("People")),
        (PropertyId::AccessibleDescription, text("Who is here")),
    ];
    let table = add(app, column, WidgetKind::Table, &set);
    let name = [(PropertyId::Text, text("Name"))];
    let name = add(app, table, WidgetKind::TableColumn, &name);
    app.set(name, PropertyId::Sort, SortOrder::Ascending)
        .unwrap();
    let city = [(PropertyId::Text, text("City"))];
    let city = add(app, table, WidgetKind::TableColumn, &city);
    app.set_records(table, 1_000, Records).unwrap();
    Box::new(move |app| {
        app.set(name, PropertyId::Sort, SortOrder::Descending)
            .unwrap();
        app.set(city, PropertyId::AccessibleLabel, "Town").unwrap();
        app.set(table, PropertyId::AccessibleDescription, "")
            .unwrap();
        app.reset_records(table, 999).unwrap();
    })
}

/// The Table is a group with its name, which has the headers in its description, and each
/// row says its place.
fn reads_table(program: &Object, description: &str, count: usize) -> bool {
    let Some(table) = program.find("People", &["group", "grouping"]) else {
        return false;
    };
    let rows = table.all("row");
    let places = rows.iter().filter_map(|row| row.text("Description"));
    // The first has the headers.
    let places: Vec<_> = places.filter(|said| !said.is_empty()).collect();
    table.text("Description").as_deref() == Some(description)
        && places.first() == Some(&format!("1 / {count}"))
        && places
            .iter()
            .all(|said| said.ends_with(&format!(" / {count}")))
}

fn show_list(app: &Application) -> Change {
    let (_, column) = window(app);
    let set = [
        (PropertyId::Height, px(200.0)),
        (PropertyId::RowHeight, px(30.0)),
        (PropertyId::AccessibleLabel, text("Tasks")),
    ];
    let list = add(app, column, WidgetKind::List, &set);
    app.set_list_records(list, 1_000, Records).unwrap();
    Box::new(move |app| app.reset_records(list, 500).unwrap())
}

/// Each row says its place in its name.
fn reads_list(program: &Object, count: usize) -> bool {
    let Some(list) = program.find("Tasks", &["list"]) else {
        return false;
    };
    let rows = list.all("article");
    let places: Vec<_> = rows.iter().filter_map(|row| row.text("Name")).collect();
    places.first() == Some(&format!("1 / {count}"))
        && places
            .iter()
            .all(|said| said.ends_with(&format!(" / {count}")))
}

fn main() {
    match std::env::var(CASE) {
        Ok(case) => application(CASES.iter().find(|c| c.name == case).unwrap()),
        Err(_) => CASES.iter().for_each(check),
    }
}

/// The application that is read, until it is ended from outside.
fn application(case: &Case) {
    let (app, _gtk) = nativane_gtk::application().unwrap();
    let app = Rc::new(app);
    let change = (case.show)(&app);
    let changing = Rc::clone(&app);
    // Its lines come in on a thread, and are looked for on that of GTK.
    let (send, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        while std::io::stdin()
            .read_line(&mut line)
            .is_ok_and(|read| read > 0)
        {
            let _ = send.send(());
        }
    });
    glib::timeout_add_local(Duration::from_millis(10), move || {
        if lines.try_recv().is_ok() {
            change(&changing);
        }
        ControlFlow::Continue
    });
    // If who reads it is gone.
    let late = glib::MainLoop::new(None, false);
    let end = late.clone();
    glib::timeout_add_local(2 * PATIENCE, move || {
        end.quit();
        ControlFlow::Break
    });
    late.run();
}

struct Ended(Child);

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn check(case: &Case) {
    let program = std::env::current_exe().unwrap();
    let mut child = Ended(
        Command::new(program)
            .env(CASE, case.name)
            .env("GTK_A11Y", "atspi")
            // What GTK or GLib complain about fails the case.
            .env("G_DEBUG", "fatal-criticals")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let bus = bus();
    read(case, &bus, &mut child, case.check);
    if let Some(changed) = case.changed {
        let input = child.0.stdin.as_mut().unwrap();
        input.write_all(b"\n").unwrap();
        read(case, &bus, &mut child, changed);
    }
    println!("{}: ok", case.name);
}

/// Asks until the program says what `check` wants.
fn read(case: &Case, bus: &Object, child: &mut Ended, check: fn(&Object) -> bool) {
    let start = Instant::now();
    loop {
        let found = bus.program(child.0.id());
        if found.as_ref().is_some_and(check) {
            return;
        }
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "{}: ended",
            case.name
        );
        assert!(
            start.elapsed() < PATIENCE,
            "{}: not read:\n{}",
            case.name,
            found.map_or_else(|| "not on the bus".to_owned(), |it| it.tree(0))
        );
        std::thread::yield_now();
    }
}

/// An object of a program: who has it, and its path.
struct Object {
    bus: DBusConnection,
    owner: String,
    path: String,
}

/// The registry of the bus for accessibility.
fn bus() -> Object {
    let session = bus_get_sync(BusType::Session, None::<&Cancellable>).unwrap();
    let root = Object {
        bus: session,
        owner: "org.a11y.Bus".into(),
        path: "/org/a11y/bus".into(),
    };
    let address = root.call("org.a11y.Bus", "GetAddress", None).unwrap();
    let address: (String,) = address.get().unwrap();
    let flags =
        DBusConnectionFlags::AUTHENTICATION_CLIENT | DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
    let bus = DBusConnection::for_address_sync(&address.0, flags, None, None::<&Cancellable>);
    Object {
        bus: bus.unwrap(),
        owner: "org.a11y.atspi.Registry".into(),
        path: "/org/a11y/atspi/accessible/root".into(),
    }
}

impl Object {
    /// `None` if it is gone, or does not have that.
    fn call(&self, interface: &str, method: &str, arguments: Option<&Variant>) -> Option<Variant> {
        let (owner, flags) = (Some(self.owner.as_str()), DBusCallFlags::NONE);
        let answer = self.bus.call_sync(
            owner,
            &self.path,
            interface,
            method,
            arguments,
            None,
            flags,
            5000,
            None::<&Cancellable>,
        );
        answer.ok()
    }

    /// A property of the object that is a text.
    fn text(&self, name: &str) -> Option<String> {
        let asked = (ACCESSIBLE, name).to_variant();
        let answer = self.call(PROPERTIES, "Get", Some(&asked))?;
        answer.child_value(0).as_variant()?.get()
    }

    fn role(&self) -> String {
        let role = self.call(ACCESSIBLE, "GetRoleName", None);
        role.and_then(|role| role.child_value(0).get())
            .unwrap_or_default()
    }

    fn at(&self, owner: String, path: String) -> Object {
        let bus = self.bus.clone();
        Object { bus, owner, path }
    }

    fn children(&self) -> Vec<Object> {
        let answer = self.call(ACCESSIBLE, "GetChildren", None);
        // The type of a path is not that of a text.
        let list = answer.map(|answer| answer.child_value(0));
        let children = list.iter().flat_map(|list| list.iter());
        let children = children.filter_map(|child| {
            let owner = child.child_value(0).str()?.to_owned();
            let path = child.child_value(1).str()?.to_owned();
            Some(self.at(owner, path))
        });
        children.collect()
    }

    /// The program of a process, if it is on the bus. Asked of the registry.
    fn program(&self, process: u32) -> Option<Object> {
        let daemon = self.at(
            "org.freedesktop.DBus".into(),
            "/org/freedesktop/DBus".into(),
        );
        self.children().into_iter().find(|program| {
            let owner = (program.owner.as_str(),).to_variant();
            let id = daemon.call(
                "org.freedesktop.DBus",
                "GetConnectionUnixProcessID",
                Some(&owner),
            );
            id.and_then(|id| id.get::<(u32,)>()) == Some((process,))
        })
    }

    /// The first object below this one with this name and one of these roles.
    fn find(&self, name: &str, roles: &[&str]) -> Option<Object> {
        self.children().into_iter().find_map(|child| {
            if child.text("Name").as_deref() == Some(name) && roles.contains(&child.role().as_str())
            {
                return Some(child);
            }
            child.find(name, roles)
        })
    }

    /// All objects below this one with this role.
    fn all(&self, role: &str) -> Vec<Object> {
        let mut found = Vec::new();
        for child in self.children() {
            if child.role() == role {
                found.push(child);
            } else {
                found.extend(child.all(role));
            }
        }
        found
    }

    /// For the message of a failure.
    fn tree(&self, depth: usize) -> String {
        let mut said = format!(
            "{:depth$}{} {:?} {:?}\n",
            "",
            self.role(),
            self.text("Name").unwrap_or_default(),
            self.text("Description").unwrap_or_default(),
            depth = 2 * depth
        );
        for child in self.children() {
            said += &child.tree(depth + 1);
        }
        said
    }
}
