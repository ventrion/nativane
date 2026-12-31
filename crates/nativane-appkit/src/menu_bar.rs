//! The one menu bar that macOS has for an application: what every application has, and the
//! Menus of the Window in front.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use nativane_core::{NodeId, WidgetKind};
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem, NSWindow};
use objc2_foundation::NSString;

use crate::backend::{Shared, all_backends};
use crate::keys;
use crate::menu::{Menus, own_name, splice};
use crate::sys::{self, EditKeys};

type Item = Retained<NSMenuItem>;

/// The bar of the backend. Its entries come and go, and it stays the same.
struct Bar {
    menu: Retained<NSMenu>,
    shown: Vec<Item>,
    /// The menu of the application, "Edit" and "Window".
    own: (Item, Retained<NSMenu>),
    edit: Item,
    windows: Item,
    /// The keys of "Edit", also where that is not shown.
    edit_keys: EditKeys,
    own_shown: Vec<Item>,
    /// What there is in the menu of the application, in its order, with the line below
    /// "Settings".
    about: Item,
    below_about: Item,
    below_settings: Item,
    middle: Vec<Item>,
    quit: Item,
    /// The entries of macOS that a shortcut of the application may take the key from.
    keyed: Vec<(Item, String, NSEventModifierFlags)>,
    /// What the program had in this place, if it has made a bar itself or has none. It gets
    /// it back when no Window with Menus is in front.
    replaced: Option<Option<Retained<NSMenu>>>,
}

#[derive(Default)]
struct Front {
    /// The Windows that came to the front, the last one at the end.
    all: RefCell<Vec<(Weak<Shared>, NodeId)>>,
    /// Whether one that is not of a backend has come after them.
    is_foreign: Cell<bool>,
    /// Whether the bar is to follow.
    is_stale: Cell<bool>,
    bar: RefCell<Option<Bar>>,
}

thread_local! {
    static FRONT: Front = Front::default();
}

/// Has the bar follow at the next [`update`].
pub(crate) fn outdate() {
    // Without the variable, the thread is ending.
    let _ = FRONT.try_with(|front| front.is_stale.set(true));
}

/// Whether a window is of a backend.
pub(crate) fn is_own(window: &NSWindow) -> bool {
    all_backends()
        .iter()
        .any(|shared| shared.node_of(window).is_some())
}

impl Shared {
    /// A window of the process has come to the front. Each backend hears of it.
    pub fn came_to_front(&self, window: &NSWindow) {
        if let Some(node) = self.node_of(window) {
            self.is_in_front(self.window_below(node));
            update();
        } else if !is_own(window) {
            FRONT.with(|front| front.is_foreign.set(true));
            update_now();
        }
    }

    /// Notes a Window that comes to the front, for the next [`update`].
    pub fn is_in_front(&self, node: NodeId) {
        FRONT.with(|front| {
            let mut all = front.all.borrow_mut();
            all.retain(|(shared, other)| {
                let is_same = *other == node && shared.ptr_eq(&self.own);
                shared.strong_count() > 0 && !is_same
            });
            all.push((Weak::clone(&self.own), node));
            front.is_foreign.set(false);
        });
        outdate();
    }
}

/// The Window in front, if there is one that the user sees.
fn front() -> Option<(Rc<Shared>, NodeId)> {
    FRONT.with(|front| {
        if front.is_foreign.get() {
            return None;
        }
        let all = front.all.borrow();
        let mut shown = all.iter().rev().filter_map(|(shared, node)| {
            let shared = shared.upgrade()?;
            let is_wanted = shared.with_node(*node, |entry| {
                entry.kind == WidgetKind::Window && entry.is_wanted()
            })? && !shared.is_embedded(*node);
            let is_seen = is_wanted && !shared.window(*node)?.isMiniaturized();
            is_seen.then_some((shared, *node))
        });
        shown.next()
    })
}

/// The same as [`outdate`] and [`update`].
pub(crate) fn update_now() {
    outdate();
    update();
}

/// Has the bar show the Menus of the Window in front, if something has changed.
pub(crate) fn update() {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let is_stale = FRONT.try_with(|front| front.is_stale.replace(false));
    if is_stale != Ok(true) {
        return;
    }
    let menus = front().and_then(|(shared, node)| {
        let menus = shared.with_window(node, |window| window.menus.clone())?;
        let has_moved = [&menus.about, &menus.settings, &menus.quit];
        let is_empty = menus.entries.is_empty() && has_moved.iter().all(|item| item.is_none());
        (!is_empty).then_some(menus)
    });
    let app = NSApplication::sharedApplication(main);
    FRONT.with(|front| {
        let mut place = front.bar.borrow_mut();
        // An application without Menus keeps what it has.
        if menus.is_none() && place.is_none() {
            return;
        }
        let bar = place.get_or_insert_with(|| Bar::new(main));
        let is_shown = app.mainMenu().is_some_and(|menu| *menu == *bar.menu);
        if menus.is_some() && !is_shown {
            bar.replaced = Some(app.mainMenu());
        }
        let has_menus = menus.is_some();
        bar.show(&menus.unwrap_or_default());
        if has_menus && !is_shown {
            app.setMainMenu(Some(&bar.menu));
        } else if !has_menus
            && is_shown
            && let Some(replaced) = bar.replaced.take()
        {
            app.setMainMenu(replaced.as_deref());
        }
    });
}

/// Gives an application the bar that has none, or no other one than that of the backend.
pub(crate) fn prepare(main: MainThreadMarker, app: &NSApplication) {
    FRONT.with(|front| {
        let mut place = front.bar.borrow_mut();
        let has_other = app.mainMenu().is_some_and(|menu| {
            let own = place.as_ref();
            !own.is_some_and(|own| *own.menu == *menu && matches!(own.replaced, Some(None)))
        });
        if has_other {
            return;
        }
        let bar = place.get_or_insert_with(|| {
            let mut bar = Bar::new(main);
            bar.show(&Menus::default());
            bar
        });
        bar.replaced = None;
        app.setMainMenu(Some(&bar.menu));
        if let Some(windows) = bar.windows.submenu() {
            app.setWindowsMenu(Some(&windows));
        }
    });
}

/// Closes what is open of the bar, if this Window has it.
pub(crate) fn close(shared: &Shared, window: NodeId) {
    let is_front = front()
        .is_some_and(|(other, node)| node == window && std::ptr::eq(Rc::as_ptr(&other), shared));
    let menu = FRONT.with(|front| front.bar.borrow().as_ref().map(|bar| bar.menu.clone()));
    if let Some(menu) = menu.filter(|_| is_front) {
        menu.cancelTrackingWithoutAnimation();
    }
}

impl Bar {
    /// What every application has. AppKit handles all of it.
    fn new(main: MainThreadMarker) -> Bar {
        let name = own_name();
        let command = NSEventModifierFlags::Command;
        let item =
            |title: &str, action: Sel, key: &str| sys::new_item(main, title, Some(action), key);
        let line = || NSMenuItem::separatorItem(main);
        let submenu = |title: &str, items: &[Item]| {
            let menu = NSMenu::initWithTitle(NSMenu::alloc(main), &NSString::from_str(title));
            items.iter().for_each(|item| menu.addItem(item));
            let place = sys::new_item(main, title, None, "");
            place.setSubmenu(Some(&menu));
            (place, menu)
        };
        let about = item(
            &format!("About {name}"),
            sel!(orderFrontStandardAboutPanel:),
            "",
        );
        let hide = item(&format!("Hide {name}"), sel!(hide:), "h");
        let others = item("Hide Others", sel!(hideOtherApplications:), "h");
        others.setKeyEquivalentModifierMask(command | NSEventModifierFlags::Option);
        let all = item("Show All", sel!(unhideAllApplications:), "");
        let quit = item(&format!("Quit {name}"), sel!(terminate:), "q");

        // They go to whatever has the focus, and are the only way in which the keys for
        // them work, also in a view of the application.
        let (edit, _) = submenu(
            "Edit",
            &[
                item("Undo", sel!(undo:), "z"),
                // The capital letter stands for Shift.
                item("Redo", sel!(redo:), "Z"),
                line(),
                item("Cut", sel!(cut:), "x"),
                item("Copy", sel!(copy:), "c"),
                item("Paste", sel!(paste:), "v"),
                item("Delete", sel!(delete:), ""),
                item("Select All", sel!(selectAll:), "a"),
            ],
        );

        let close = item("Close", sel!(performClose:), "w");
        let minimize = item("Minimize", sel!(performMiniaturize:), "m");
        let (windows, _) = submenu(
            "Window",
            &[
                close.clone(),
                minimize.clone(),
                item("Zoom", sel!(performZoom:), ""),
                line(),
                item("Bring All to Front", sel!(arrangeInFront:), ""),
            ],
        );
        let menu = NSMenu::new(main);
        // The backend says which Menus can be opened.
        menu.setAutoenablesItems(false);
        let keyed = [&hide, &others, &close, &minimize].map(|item| {
            let key = item.keyEquivalent().to_string();
            (item.clone(), key, item.keyEquivalentModifierMask())
        });
        Bar {
            menu,
            shown: Vec::new(),
            own: submenu(&name, &[]),
            edit,
            windows,
            edit_keys: EditKeys::new(main),
            own_shown: Vec::new(),
            about,
            below_about: line(),
            below_settings: line(),
            middle: vec![hide, others, all, line()],
            quit,
            keyed: keyed.into(),
            replaced: None,
        }
    }

    /// Shows these Menus, and has each key at one entry: AppKit takes it from all but one of
    /// those that do something different, for as long as they are in the bar.
    fn show(&mut self, menus: &Menus) {
        let own_keys: Vec<_> = menus
            .shortcuts
            .iter()
            .map(|(item, shortcut)| {
                // Those that "Edit" has where it is shown.
                let is_double = !menus.has_copy && keys::is_of_edit(*shortcut);
                let (key, held) = keys::equivalent(Some(*shortcut));
                (item, if is_double { String::new() } else { key }, held)
            })
            .collect();
        for (item, key, held) in &self.keyed {
            if own_keys
                .iter()
                .any(|(_, own, own_held)| (own, own_held) == (key, held))
            {
                keys::show(item, "", *held);
            }
        }
        for (item, key, held) in &own_keys {
            if key.is_empty() {
                keys::show(item, key, *held);
            }
        }

        let mut own = vec![menus.about.as_ref().unwrap_or(&self.about).clone()];
        own.push(self.below_about.clone());
        if let Some(settings) = &menus.settings {
            own.extend([settings.clone(), self.below_settings.clone()]);
        }
        own.extend(self.middle.iter().cloned());
        own.push(menus.quit.as_ref().unwrap_or(&self.quit).clone());
        splice(&self.own.1, &mut self.own_shown, own);

        let mut bar = vec![self.own.0.clone()];
        bar.extend(menus.entries.iter().cloned());
        if menus.has_copy {
            // Before all others: AppKit goes no further than to the first entry with a key,
            // also if that is disabled.
            bar.insert(1, self.edit_keys.item.clone());
        } else {
            // Where macOS has it, behind "File".
            bar.insert(bar.len().min(2), self.edit.clone());
        }
        bar.push(self.windows.clone());
        splice(&self.menu, &mut self.shown, bar);

        for (item, key, held) in &self.keyed {
            if !own_keys
                .iter()
                .any(|(_, own, own_held)| (own, own_held) == (key, held))
            {
                keys::show(item, key, *held);
            }
        }
        for (item, key, held) in &own_keys {
            keys::show(item, key, *held);
        }
    }
}
