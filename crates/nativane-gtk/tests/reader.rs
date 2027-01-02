//! What a screen reader gets over the bus of AT-SPI. The other tests need no bus and use
//! none (`containers/gtk`). This program starts itself as the application that is read,
//! once for each case, and asks it from outside.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use gtk4::gio::{
    BusType, Cancellable, DBusCallFlags, DBusConnection, DBusConnectionFlags, bus_get_sync,
};
use gtk4::glib::variant::{ToVariant, Variant};
use gtk4::glib::{self, ControlFlow};
use nativane_core::{Application, PropertyId, WidgetKind};

/// Names what a started program is to show.
const CASE: &str = "NATIVANE_TEST_READ";
const PATIENCE: Duration = Duration::from_secs(20);

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// What the application shows, and what has to be read of it.
struct Case {
    name: &'static str,
    show: fn(&Application),
    check: fn(&Object) -> bool,
}

const CASES: [Case; 1] = [Case {
    name: "a Message",
    show: show_message,
    check: reads_message,
}];

fn show_message(app: &Application) {
    let window = app.create(WidgetKind::Window).unwrap();
    app.set(window, PropertyId::Title, "Owner").unwrap();
    let message = app.create(WidgetKind::Message).unwrap();
    app.set(message, PropertyId::Title, "Discard the changes?")
        .unwrap();
    app.set(message, PropertyId::Text, "They cannot be brought back.")
        .unwrap();
    app.set(message, PropertyId::Confirm, "Discard").unwrap();
    app.open(message, window).unwrap();
}

fn reads_message(program: &Object) -> bool {
    let Some(message) = program.find("Discard the changes?", &["alert", "alert dialog"]) else {
        return false;
    };
    message.text("Description").as_deref() == Some("They cannot be brought back.")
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
    (case.show)(&app);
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
            .spawn()
            .unwrap(),
    );
    let bus = bus();
    let start = Instant::now();
    loop {
        let found = bus.program(child.0.id());
        if found.as_ref().is_some_and(case.check) {
            println!("{}: ok", case.name);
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
