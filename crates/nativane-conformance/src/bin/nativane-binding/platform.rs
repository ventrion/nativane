//! What comes from outside the binding: widgets of the platform, and work from
//! another thread.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use nativane::Ui;
use nativane_conformance::Log;

use crate::scenarios::button;

/// A GTK widget in a NativeHost, replaced, given the focus and taken out. Only
/// on a platform with the capability `native_host`.
#[cfg(all(target_os = "linux", feature = "gtk"))]
pub(crate) fn content(ui: Ui) {
    use nativane::gtk::HostContent;
    use nativane::gtk::gtk4::{DrawingArea, Entry};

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

/// `start` has another thread hand two texts to that of the application, which
/// appends each to the state that `done` shows. The thread of another language
/// does it with `ui.post`, that of Rust with a sender.
pub(crate) fn post(ui: Ui) {
    let log = Log::new(ui);
    let done = ui.state(String::new());
    let sender = ui.sender(move |part: &str| done.update(|all| all.push_str(part)));
    let start = ui.button().id("start").text("start").on_click(move || {
        log.event("start", "click");
        let sender = sender.clone();
        std::thread::spawn(move || {
            for part in ["one ", "two"] {
                // Fails only if the application has ended.
                let _ = sender.send(part);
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

/// `some` hands over work 500 times, as in `post`. Each piece keeps the application
/// busy for 100 microseconds and adds one to the number that `done` shows.
///
/// `start` has four threads hand over such pieces without a pause until the
/// application ends, so there is always more than it gets done. A thread only waits
/// while 20,000 pieces are waiting, which is work for two seconds, because of the
/// memory. The handler returns when 1,100 are waiting, so that the application does
/// not settle before the end, and the 1,000th that runs ends it. The end of the
/// program ends the threads.
pub(crate) fn flood(ui: Ui) {
    const SOME: u32 = 500;
    const LAST: u32 = 1000;
    const FLOOD: usize = 1100;
    const MOST: usize = 20_000;
    let log = Log::new(ui);
    let done = ui.state(0_u32);
    let some = ui.sender(move |()| {
        work();
        done.update(|number| *number += 1);
    });
    let waiting = Arc::new(AtomicUsize::new(0));
    let (ran, less) = (Cell::new(0), Arc::clone(&waiting));
    let sender = ui.sender(move |()| {
        work();
        less.fetch_sub(1, Ordering::Relaxed);
        ran.set(ran.get() + 1);
        if ran.get() == LAST {
            ui.quit();
        }
    });
    let flood = Arc::clone(&waiting);
    let buttons = [
        button(ui, log, "some", move || {
            for _ in 0..SOME {
                // Fails only if the application has ended.
                let _ = some.send(());
            }
        }),
        button(ui, log, "start", move || {
            for _ in 0..4 {
                let (sender, waiting) = (sender.clone(), Arc::clone(&waiting));
                std::thread::spawn(move || {
                    loop {
                        if waiting.load(Ordering::Relaxed) >= MOST {
                            std::thread::yield_now();
                            continue;
                        }
                        waiting.fetch_add(1, Ordering::Relaxed);
                        if sender.send(()).is_err() {
                            return;
                        }
                    }
                });
            }
            while flood.load(Ordering::Relaxed) < FLOOD {
                std::thread::yield_now();
            }
        }),
    ];
    let shown = ui.label().id("done").text(done.map(u32::to_string));
    ui.window().id("main").child(
        ui.column()
            .children(buttons)
            .child(shown)
            .child(log.label()),
    );
}

/// Keeps the application busy for a moment.
fn work() {
    let start = Instant::now();
    while start.elapsed() < Duration::from_micros(100) {
        std::hint::spin_loop();
    }
}
