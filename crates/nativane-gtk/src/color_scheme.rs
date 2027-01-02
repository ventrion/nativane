//! The dark style of the desktop. GTK follows it by itself from 4.20 on, where it is told
//! about it; before that, the backend asks the settings portal, which GNOME and KDE both
//! have, and sets `gtk-application-prefer-dark-theme`.
//!
//! Only where Nativane has initialized GTK: a program that had GTK before decides itself
//! how it looks.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};

use crate::ours::Ours;

const NAME: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";
const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";
const PREFER_DARK: &str = "gtk-application-prefer-dark-theme";

/// How long the start waits for the portal, so that the first picture is right. A portal
/// that runs answers within a few milliseconds, and a tenth of a second is about what a
/// person does not notice as a delay. An answer that comes later is followed then.
const PATIENCE_MS: i32 = 100;

/// What lasts as long as the thread of GTK.
struct Follower {
    /// Keeps the changes coming.
    _changes: Ours<gio::SignalSubscription>,
    /// What the setting of GTK was before the desktop preferred anything.
    before: Cell<Option<bool>>,
    /// Whether the portal has told of a change, which is newer than a late answer.
    has_changed: Cell<bool>,
}

thread_local! {
    static FOLLOWER: RefCell<Option<Rc<Follower>>> = const { RefCell::new(None) };
}

/// Follows the desktop from now on, if GTK does not do it itself.
pub(crate) fn follow() {
    let Some(settings) = gtk4::Settings::default() else {
        return;
    };
    if gtk_follows(&settings) {
        return;
    }
    // Without a bus there is no portal either.
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    // First, so that no change is lost between the answer and this.
    let changes = bus.subscribe_to_signal(
        Some(NAME),
        Some(INTERFACE),
        Some("SettingChanged"),
        Some(PATH),
        Some(NAMESPACE),
        gio::DBusSignalFlags::NONE,
        |signal| {
            let parameter = |index| signal.parameters.try_child_value(index);
            let (Some(key), Some(value)) = (parameter(1), parameter(2)) else {
                return;
            };
            if key.str() == Some(KEY)
                && let Some(follower) = FOLLOWER.with_borrow(Clone::clone)
            {
                follower.has_changed.set(true);
                follower.apply(&value);
            }
        },
    );
    let follower = Rc::new(Follower {
        _changes: Ours::new(changes),
        before: Cell::new(None),
        has_changed: Cell::new(false),
    });
    FOLLOWER.set(Some(Rc::clone(&follower)));
    ask(bus, "ReadOne", Some(PATIENCE_MS));
}

/// Whether GTK has the preference from the desktop itself: from 4.20 on it has a setting
/// for it, and its own theme goes by that. Where nobody has told GTK, as on X11, the
/// setting says that it is unsupported.
fn gtk_follows(settings: &gtk4::Settings) -> bool {
    let name = "gtk-interface-color-scheme";
    settings.find_property(name).is_some() && {
        let value = settings.property_value(name);
        // `GTK_INTERFACE_COLOR_SCHEME_UNSUPPORTED` is 0.
        glib::EnumValue::from_value(&value).is_some_and(|(_, value)| value.value() != 0)
    }
}

/// Asks for the scheme: at once and waiting for it for at most `patience`, or, without
/// one, for the answer to arrive with the main loop.
fn ask(bus: gio::DBusConnection, method: &'static str, patience: Option<i32>) {
    let parameters = (NAMESPACE, KEY).to_variant();
    let flags = gio::DBusCallFlags::NONE;
    match patience {
        Some(patience) => {
            let answer = bus.call_sync(
                Some(NAME),
                PATH,
                INTERFACE,
                method,
                Some(&parameters),
                None,
                flags,
                patience,
                gio::Cancellable::NONE,
            );
            answered(bus, method, answer);
        }
        None => {
            let again = bus.clone();
            bus.call(
                Some(NAME),
                PATH,
                INTERFACE,
                method,
                Some(&parameters),
                None,
                flags,
                -1,
                gio::Cancellable::NONE,
                move |answer| answered(again, method, answer),
            );
        }
    }
}

fn answered(
    bus: gio::DBusConnection,
    method: &'static str,
    answer: Result<glib::Variant, glib::Error>,
) {
    let Some(follower) = FOLLOWER.with_borrow(Clone::clone) else {
        return;
    };
    match answer {
        Ok(answer) => {
            if let Some(value) = answer.try_child_value(0)
                && !follower.has_changed.get()
            {
                follower.apply(&value);
            }
        }
        // Older portals have `Read` only.
        Err(error) if method == "ReadOne" && error.matches(gio::DBusError::UnknownMethod) => {
            ask(bus, "Read", Some(PATIENCE_MS));
        }
        // It takes longer than the start waits: ask again, and follow the answer when it
        // comes.
        Err(error) if error.matches(gio::IOErrorEnum::TimedOut) => ask(bus, method, None),
        // No portal, or one without this setting.
        Err(_) => {}
    }
}

impl Follower {
    /// Takes over what the desktop prefers: 1 is dark, 2 is light, and with anything else
    /// it has no preference, so the setting is what it was.
    fn apply(&self, value: &glib::Variant) {
        let mut value = value.clone();
        // A variant in a variant with `Read`.
        while value.type_() == glib::VariantTy::VARIANT {
            value = value.child_value(0);
        }
        let Some(settings) = gtk4::Settings::default() else {
            return;
        };
        let is_dark = settings.is_gtk_application_prefer_dark_theme();
        let wanted = match value.get::<u32>() {
            Some(1) => Some(true),
            Some(2) => Some(false),
            _ => None,
        };
        let new = match wanted {
            Some(wanted) => {
                self.before.set(self.before.get().or(Some(is_dark)));
                wanted
            }
            None => self.before.take().unwrap_or(is_dark),
        };
        if new != is_dark {
            settings.set_property(PREFER_DARK, new);
        }
    }
}
