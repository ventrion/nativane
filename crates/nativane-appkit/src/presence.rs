//! What the process is for the user: its place in the Dock, its menu, and whether
//! its windows come to the front.

use std::cell::OnceCell;

use nativane_core::WidgetKind;
use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSEventModifierFlags, NSMenu, NSMenuItem,
    NSNormalWindowLevel, NSRunningApplication, NSWindow,
};
use objc2_foundation::{NSProcessInfo, NSString};

use crate::backend::{Signal, all_backends};
use crate::event_loop;
use crate::sys::{self, ProcessListener};

/// With `1`, the windows stay behind those of other applications.
const BACKGROUND: &str = "NATIVANE_BACKGROUND";

thread_local! {
    /// `NSApplication` does not hold its delegate.
    static LISTENER: OnceCell<Retained<ProcessListener>> = const { OnceCell::new() };
}

pub(crate) fn is_in_background() -> bool {
    std::env::var_os(BACKGROUND).is_some_and(|value| value == "1")
}

/// Gives the process what it needs for windows and does not have yet.
pub(crate) fn prepare(main: MainThreadMarker) {
    let app = NSApplication::sharedApplication(main);
    if is_in_background() {
        // Windows, but no place in the Dock and no menu bar.
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    } else if app.activationPolicy() == NSApplicationActivationPolicy::Prohibited {
        // That of a program without a bundle. One with a bundle has said in its
        // `Info.plist` what it wants to be.
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    }
    if app.mainMenu().is_none() {
        set_menu(main, &app);
    }
    LISTENER.with(|listener| {
        let listener = listener.get_or_init(|| ProcessListener::new(main));
        if app.delegate().is_none() {
            app.setDelegate(Some(ProtocolObject::from_ref(&**listener)));
        }
    });
}

/// Shows a window. The first one of an application brings it to the front, as the
/// user has just started it.
pub(crate) fn show(main: MainThreadMarker, window: &NSWindow, is_first: bool) {
    if is_in_background() {
        window.orderBack(None);
        return;
    }
    window.makeKeyAndOrderFront(None);
    let app = NSApplication::sharedApplication(main);
    if is_first && app.activationPolicy() == NSApplicationActivationPolicy::Regular {
        // `activate`, which replaces it, leaves the terminal in front that the
        // program was started from.
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    }
}

/// Shows a window as a sheet of `over`, which is `window` or a sheet over that. It gets
/// the keyboard if that has it. Returns when it has moved into its place.
pub(crate) fn show_sheet(window: &NSWindow, over: &NSWindow, sheet: &NSWindow) {
    if is_in_background() {
        // AppKit brings the window to the front of its level for a sheet, which gets the
        // same one.
        window.setLevel(NSNormalWindowLevel - 1);
    }
    over.beginSheet_completionHandler(sheet, None);
}

/// A window has no sheet any more. It gets the level that it had, and stays behind.
pub(crate) fn sheets_gone(window: &NSWindow) {
    if is_in_background() {
        window.setLevel(NSNormalWindowLevel);
        if window.isVisible() {
            window.orderBack(None);
        }
    }
}

/// The user wants the application to end. Asks each Window to close, as its button
/// does, and without one ends the application that runs, which may not have opened
/// its first. Whether there is neither, so that the process may end at once.
///
/// No Dialog is asked: one that is open goes with its Window, one that is not shown
/// is not what the user means, and one that a handler opens for the question is to
/// be answered.
pub(crate) fn may_terminate() -> bool {
    let mut is_free = true;
    for shared in all_backends() {
        for (node, _) in shared.windows() {
            if shared.with_node(node, |entry| entry.kind) != Some(WidgetKind::Window) {
                continue;
            }
            is_free = false;
            shared.signal(node, Signal::Close);
        }
    }
    if is_free && event_loop::is_running() {
        event_loop::ask_to_quit();
        is_free = false;
    }
    is_free
}

/// The menu that every application has, and that for its windows. AppKit handles all
/// of it.
fn set_menu(main: MainThreadMarker, app: &NSApplication) {
    let own = NSRunningApplication::currentApplication().localizedName();
    let name = own.unwrap_or_else(|| NSProcessInfo::processInfo().processName());
    let command = NSEventModifierFlags::Command;
    let item = |menu: &NSMenu, title: &str, action: Sel, key: &str| {
        let item = sys::new_item(main, title, Some(action), key);
        menu.addItem(&item);
        item
    };
    let submenu = |title: &str| {
        let bar = NSMenu::initWithTitle(NSMenu::alloc(main), &NSString::from_str(title));
        let place = sys::new_item(main, title, None, "");
        place.setSubmenu(Some(&bar));
        (place, bar)
    };
    let (own_place, own) = submenu(&name.to_string());
    let about = sel!(orderFrontStandardAboutPanel:);
    item(&own, &format!("About {name}"), about, "");
    own.addItem(&NSMenuItem::separatorItem(main));
    item(&own, &format!("Hide {name}"), sel!(hide:), "h");
    let others = item(&own, "Hide Others", sel!(hideOtherApplications:), "h");
    others.setKeyEquivalentModifierMask(command | NSEventModifierFlags::Option);
    item(&own, "Show All", sel!(unhideAllApplications:), "");
    own.addItem(&NSMenuItem::separatorItem(main));
    item(&own, &format!("Quit {name}"), sel!(terminate:), "q");

    // They go to whatever has the focus, and are the only way in which the keys for
    // them work, also in a view of the application.
    let (edit_place, edit) = submenu("Edit");
    item(&edit, "Undo", sel!(undo:), "z");
    // The capital letter stands for Shift.
    item(&edit, "Redo", sel!(redo:), "Z");
    edit.addItem(&NSMenuItem::separatorItem(main));
    item(&edit, "Cut", sel!(cut:), "x");
    item(&edit, "Copy", sel!(copy:), "c");
    item(&edit, "Paste", sel!(paste:), "v");
    item(&edit, "Delete", sel!(delete:), "");
    item(&edit, "Select All", sel!(selectAll:), "a");

    let (windows_place, windows) = submenu("Window");
    item(&windows, "Close", sel!(performClose:), "w");
    item(&windows, "Minimize", sel!(performMiniaturize:), "m");
    item(&windows, "Zoom", sel!(performZoom:), "");
    windows.addItem(&NSMenuItem::separatorItem(main));
    item(&windows, "Bring All to Front", sel!(arrangeInFront:), "");

    let bar = NSMenu::new(main);
    bar.addItem(&own_place);
    bar.addItem(&edit_place);
    bar.addItem(&windows_place);
    app.setMainMenu(Some(&bar));
    app.setWindowsMenu(Some(&windows));
}
