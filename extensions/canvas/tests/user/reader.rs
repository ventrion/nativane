//! A screen reader on Linux, which asks the program over the bus of AT-SPI.

use nativane::gtk::gtk4::gio::{BusType, DBusCallFlags, DBusConnection, DBusConnectionFlags};
use nativane::gtk::gtk4::gio::{Cancellable, bus_get_sync};
use nativane::gtk::gtk4::glib::variant::{ToVariant as _, Variant};

use super::{Heard, pair};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const ACTION: &str = "org.a11y.atspi.Action";
const COMPONENT: &str = "org.a11y.atspi.Component";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// The bits for what is chosen and what can be used, in what `GetState` answers.
const STATE_CHECKED: u32 = 1 << 4;
const STATE_SENSITIVE: u32 = 1 << 24;

/// An object of the program: who has it, and its path.
#[derive(Clone)]
struct Object {
    bus: DBusConnection,
    owner: String,
    path: String,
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

    fn property(&self, interface: &str, name: &str) -> Option<Variant> {
        let asked = pair(interface, name);
        let answer = self.call(PROPERTIES, "Get", Some(&asked))?;
        answer.child_value(0).as_variant()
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

    fn find(self, name: &str) -> Option<Object> {
        let found = self.property(ACCESSIBLE, "Name");
        if found.is_some_and(|found| found.str() == Some(name)) {
            return Some(self);
        }
        self.children()
            .into_iter()
            .find_map(|child| child.find(name))
    }
}

/// The object with this name in the program, once it is on the bus.
fn find(process: u32, name: &str) -> Option<Object> {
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
    let registry = Object {
        bus: bus.unwrap(),
        owner: "org.a11y.atspi.Registry".into(),
        path: "/org/a11y/atspi/accessible/root".into(),
    };
    let daemon = registry.at(
        "org.freedesktop.DBus".into(),
        "/org/freedesktop/DBus".into(),
    );
    let program = registry.children().into_iter().find(|program| {
        let owner = Some(&(program.owner.as_str(),).to_variant()).cloned();
        let id = daemon.call(
            "org.freedesktop.DBus",
            "GetConnectionUnixProcessID",
            owner.as_ref(),
        );
        id.and_then(|id| id.get::<(u32,)>()) == Some((process,))
    });
    program?.find(name)
}

/// What it gets of each part of the canvas with this name.
pub fn parts_of(process: u32, canvas: &str) -> Vec<Heard> {
    let parts = parts(process, canvas).into_iter();
    // Gone meanwhile.
    parts.filter_map(|part| part.heard()).collect()
}

/// Has the program choose a part, as a screen reader does.
pub fn choose(process: u32, canvas: &str, place: usize) {
    let part = parts(process, canvas).swap_remove(place);
    let done = part.call(ACTION, "DoAction", Some(&(0,).to_variant()));
    assert_eq!(done.unwrap().get(), Some((true,)));
}

/// The role and the name of what is in the canvas with this name, but what has neither a
/// meaning nor a name.
pub fn inside(process: u32, canvas: &str) -> Vec<(String, String)> {
    let all = below(find(process, canvas));
    let of = |one: &Object| Some((one.role()?, one.property(ACCESSIBLE, "Name")?.get()?));
    let all = all.iter().filter_map(of);
    all.filter(|(role, _)| role != "panel" && role != "generic")
        .collect()
}

fn parts(process: u32, canvas: &str) -> Vec<Object> {
    let mut all = below(find(process, canvas));
    all.retain(|one| one.role().as_deref() == Some("radio"));
    all
}

/// All that is in an object, in the order of the tree.
fn below(object: Option<Object>) -> Vec<Object> {
    let children = object.iter().flat_map(Object::children);
    let with_children = children.flat_map(|child| {
        let inside = below(Some(child.clone()));
        std::iter::once(child).chain(inside)
    });
    with_children.collect()
}

impl Object {
    fn role(&self) -> Option<String> {
        let role = self.call(ACCESSIBLE, "GetRoleName", None)?;
        role.child_value(0).get()
    }

    fn heard(&self) -> Option<Heard> {
        let state = self.call(ACCESSIBLE, "GetState", None)?;
        let state = state.child_value(0).iter().next()?.get::<u32>()?;
        let (width, height) = self.call(COMPONENT, "GetSize", None)?.get()?;
        Some(Heard {
            name: self.property(ACCESSIBLE, "Name")?.get()?,
            role: self.role()?,
            is_chosen: state & STATE_CHECKED != 0,
            is_enabled: state & STATE_SENSITIVE != 0,
            size: [width, height],
        })
    }
}
