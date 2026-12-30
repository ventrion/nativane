//! A screen reader on Linux, which asks the program over the bus of AT-SPI.

use nativane::gtk::gtk4::gio::{BusType, DBusCallFlags, DBusConnection, DBusConnectionFlags};
use nativane::gtk::gtk4::gio::{Cancellable, bus_get_sync};
use nativane::gtk::gtk4::glib::variant::{ToVariant, Variant};

use super::Heard;

/// The tests of GTK need no bus and use none (`containers/gtk`), but this one does.
pub const LISTENS: [(&str, &str); 1] = [("GTK_A11Y", "atspi")];

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const VALUE: &str = "org.a11y.atspi.Value";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// The bit for what can be used, in what `GetState` answers.
const STATE_SENSITIVE: u32 = 1 << 24;

/// An object of the program: who has it, and its path.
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
        let asked = (interface, name).to_variant();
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

pub fn hears(process: u32, name: &str) -> Option<Heard> {
    let silence = Heard {
        is_slider: false,
        value: f64::NAN,
        is_enabled: false,
    };
    let Some(control) = find(process, name) else {
        return Some(silence);
    };
    let role = control.call(ACCESSIBLE, "GetRoleName", None);
    let value = control.property(VALUE, "CurrentValue");
    let state = control.call(ACCESSIBLE, "GetState", None);
    let state = state.and_then(|state| state.child_value(0).iter().next()?.get::<u32>());
    Some(Heard {
        is_slider: role.is_some_and(|role| role.child_value(0).str() == Some("slider")),
        value: value.and_then(|value| value.get()).unwrap_or(f64::NAN),
        is_enabled: state.is_some_and(|state| state & STATE_SENSITIVE != 0),
    })
}

/// Has the program take this value, as a screen reader sets it.
pub fn says(process: u32, name: &str, value: f64) -> bool {
    let control = find(process, name).unwrap();
    let wanted = (VALUE, "CurrentValue", value.to_variant()).to_variant();
    control.call(PROPERTIES, "Set", Some(&wanted)).unwrap();
    true
}
