//! What comes from outside the binding: widgets of the platform, and work from
//! another thread.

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

/// `start` has four threads hand over work without a pause until the application
/// ends, as in `post`. Each piece keeps the application busy for 100 microseconds,
/// so there is always more than it gets done. A thread only waits while 20,000
/// pieces are waiting, which is work for two seconds, because of the memory. The
/// end of the program ends the threads. `more` only writes its click to the log, and
/// `quit` ends the application.
pub(crate) fn flood(ui: Ui) {
    const PIECE: Duration = Duration::from_micros(100);
    const MOST: usize = 20_000;
    let log = Log::new(ui);
    let waiting = Arc::new(AtomicUsize::new(0));
    let done = Arc::clone(&waiting);
    let sender = ui.sender(move |()| {
        let start = Instant::now();
        while start.elapsed() < PIECE {
            std::hint::spin_loop();
        }
        done.fetch_sub(1, Ordering::Relaxed);
    });
    let buttons = [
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
        }),
        button(ui, log, "more", || {}),
        button(ui, log, "quit", move || ui.quit()),
    ];
    ui.window()
        .id("main")
        .child(ui.column().children(buttons).child(log.label()));
}
