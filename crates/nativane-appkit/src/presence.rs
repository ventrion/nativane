//! What the process is for the user: its place in the Dock, and whether
//! its windows come to the front.

use std::cell::OnceCell;

use nativane_core::WidgetKind;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSNormalWindowLevel, NSWindow};

use crate::backend::{Signal, all_backends};
use crate::sys::{Board, ProcessListener};
use crate::{event_loop, menu_bar};

/// With `1`, the windows stay behind those of other applications, and the clipboard of the
/// user is left alone.
const BACKGROUND: &str = "NATIVANE_BACKGROUND";

thread_local! {
    /// `NSApplication` does not hold its delegate.
    static LISTENER: OnceCell<Retained<ProcessListener>> = const { OnceCell::new() };
}

pub(crate) fn is_in_background() -> bool {
    std::env::var_os(BACKGROUND).is_some_and(|value| value == "1")
}

/// The clipboard for what the application copies and pastes. Text fields have that of the
/// user, but then it is the user who copies.
pub(crate) fn clipboard() -> Board {
    match is_in_background() {
        true => Board::Own,
        false => Board::General,
    }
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
    menu_bar::prepare(main, &app);
    listen(main);
    LISTENER.with(|listener| {
        let listener = listener.get_or_init(|| ProcessListener::new(main));
        if app.delegate().is_none() {
            app.setDelegate(Some(ProtocolObject::from_ref(&**listener)));
        }
    });
}

/// Learns from now on which menu is open. It changes nothing in the process.
pub(crate) fn listen(main: MainThreadMarker) {
    LISTENER.with(|listener| {
        listener.get_or_init(|| ProcessListener::new(main));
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

/// Shows something as a sheet of a window, or of a sheet over that: `begin` does it. It gets
/// the keyboard if the window has it. Returns when it has moved into its place.
pub(crate) fn show_sheet(window: &NSWindow, begin: impl FnOnce()) {
    if is_in_background() {
        // AppKit brings the window to the front of its level for a sheet, which gets the
        // same one.
        window.setLevel(NSNormalWindowLevel - 1);
    }
    begin();
}

/// A window has no sheet any more. It gets the level that it had, and stays behind.
pub(crate) fn sheets_gone(window: &NSWindow) {
    if is_in_background() && window.attachedSheet().is_none() {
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
            let is_window = shared.with_node(node, |entry| entry.kind) == Some(WidgetKind::Window);
            // That around an embedded one is the business of the program.
            if !is_window || shared.is_embedded(node) {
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
