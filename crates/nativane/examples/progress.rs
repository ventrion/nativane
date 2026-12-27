//! Work that takes time: a thread does it and says how far it is, so that the
//! window stays usable and the work can be cancelled. In a browser, which has
//! no threads, a future does it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nativane::{Align, App, RunError, Sender, Ui};

/// The work is done in pieces, each of which takes a while.
const PIECES: u32 = 20;
const PIECE: Duration = Duration::from_millis(100);

/// What the work tells the interface.
enum Report {
    Percent(u32),
    Ended(&'static str),
}

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Progress").run(build)
}

fn build(ui: Ui) {
    let status = ui.state(String::from("Ready"));
    let is_working = ui.state(false);
    // The work looks at it between two pieces.
    let is_cancelled = Arc::new(AtomicBool::new(false));

    // What the work sends arrives here, on the thread of the interface.
    let sender = ui.sender(move |report| match report {
        Report::Percent(done) => status.set(format!("{done} %")),
        Report::Ended(how) => {
            status.set(how.into());
            is_working.set(false);
        }
    });
    let cancel = Arc::clone(&is_cancelled);
    let start = move || {
        is_cancelled.store(false, Ordering::Relaxed);
        is_working.set(true);
        status.set("0 %".into());
        work(sender.clone(), Arc::clone(&is_cancelled));
    };

    ui.window().id("main").title("Progress").width(280).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(ui.label().id("status").text(status))
            .child(
                ui.row()
                    .gap(12)
                    .child(
                        ui.button()
                            .id("start")
                            .text("Start")
                            .enabled(is_working.map(|is_working| !is_working))
                            .on_click(start),
                    )
                    .child(
                        ui.button()
                            .id("cancel")
                            .text("Cancel")
                            .enabled(is_working)
                            .on_click(move || cancel.store(true, Ordering::Relaxed)),
                    ),
            ),
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn work(sender: Sender<Report>, is_cancelled: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        for piece in 1..=PIECES {
            // Stands for a piece of the work.
            std::thread::sleep(PIECE);
            if !report(&sender, &is_cancelled, piece) {
                break;
            }
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn work(sender: Sender<Report>, is_cancelled: Arc<AtomicBool>) {
    wasm_bindgen_futures::spawn_local(async move {
        for piece in 1..=PIECES {
            pause().await;
            if !report(&sender, &is_cancelled, piece) {
                break;
            }
        }
    });
}

/// Waits for as long as a piece takes, without holding up the page.
#[cfg(target_arch = "wasm32")]
async fn pause() {
    let time = i32::try_from(PIECE.as_millis()).unwrap_or(i32::MAX);
    let timeout = js_sys::Promise::new(&mut |done, _| {
        if let Some(window) = nativane::web::web_sys::window() {
            // Cannot fail with a function and a number.
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, time);
        }
    });
    // Cannot fail, it is never rejected.
    let _ = wasm_bindgen_futures::JsFuture::from(timeout).await;
}

/// Says how far the work is after `piece`, and returns whether to go on.
fn report(sender: &Sender<Report>, is_cancelled: &AtomicBool, piece: u32) -> bool {
    let is_cancelled = is_cancelled.load(Ordering::Relaxed);
    let report = if is_cancelled {
        Report::Ended("Cancelled")
    } else if piece == PIECES {
        Report::Ended("Done")
    } else {
        Report::Percent(piece * 100 / PIECES)
    };
    // Fails only if the application has ended: then nobody waits for the rest.
    sender.send(report).is_ok() && !is_cancelled
}
