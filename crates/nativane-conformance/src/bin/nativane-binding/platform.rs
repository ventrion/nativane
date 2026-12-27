//! What comes from outside the binding: widgets of the platform, and work from
//! another thread.

use std::cell::Cell;

use nativane::{State, Ui};
use nativane_conformance::Log;

/// A GTK widget in a NativeHost, replaced, given the focus and taken out. Only
/// on a platform with the capability `native_host`.
#[cfg(all(target_os = "linux", feature = "gtk"))]
pub(crate) fn content(ui: Ui) {
    use nativane::gtk::HostContent;
    use nativane::gtk::gtk4::{DrawingArea, Entry};

    use crate::scenarios::button;

    let log = Log::new(ui);
    let host = ui.native_host().id("host").content(&DrawingArea::new());
    let buttons = [
        button(ui, log, "replace", move || {
            host.content(&Entry::new());
        }),
        button(ui, log, "focus", move || {
            host.focus();
        }),
        button(ui, log, "remove", move || host.remove_content()),
    ];
    ui.window()
        .id("main")
        .child(ui.column().child(host).children(buttons).child(log.label()));
}

/// The suite does not run it without the capability.
#[cfg(not(all(target_os = "linux", feature = "gtk")))]
pub(crate) fn content(ui: Ui) {
    ui.window();
}

thread_local! {
    /// What another thread cannot take with it, for the work that it hands to
    /// this one.
    static DONE: Cell<Option<State<String>>> = const { Cell::new(None) };
}

/// Another thread hands work to that of the application, which sets a state.
/// The binding of Rust has no `post` of its own, so it goes through the core.
pub(crate) fn post(ui: Ui) {
    let log = Log::new(ui);
    let done = ui.state(String::new());
    DONE.set(Some(done));
    let start = ui.button().id("start").text("start").on_click(move || {
        log.event("start", "click");
        let Some(app) = ui.application() else {
            return;
        };
        let poster = app.poster();
        std::thread::spawn(move || {
            for part in ["one ", "two"] {
                // Fails only if the application has ended.
                let _ = poster.post(move |_| {
                    if let Some(done) = DONE.get() {
                        done.update(|all| all.push_str(part));
                    }
                });
            }
        });
    });
    ui.window().id("main").child(
        ui.column()
            .child(start)
            .child(ui.label().id("done").text(done))
            .child(log.label()),
    );
}
