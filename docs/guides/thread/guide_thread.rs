//! The program of the guide "Work that takes long": it sends off 100 parcels.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use nativane::{Align, App, RunError, Sender, Ui};

const PARCELS: u32 = 100;

// snippet: report
/// What the thread tells the application.
enum Report {
    Sent(u32),
    Done,
    Cancelled,
    Failed(String),
}

/// The thread at work. It stops as soon as `stop` is dropped.
struct Job {
    stop: Option<mpsc::Sender<()>>,
    thread: JoinHandle<()>,
}
// end: report

// snippet: work
/// Runs in the thread. It touches no node and no state.
fn work(is_broken: bool, stop: &Receiver<()>, report: &Sender<Report>) -> Report {
    for parcel in 1..=PARCELS {
        // Stands for the real work. Dropping `stop` ends the wait at once.
        let waited = stop.recv_timeout(Duration::from_millis(50));
        if waited != Err(RecvTimeoutError::Timeout) {
            return Report::Cancelled;
        }
        if is_broken && parcel == 30 {
            return Report::Failed("parcel 30 has no address".to_owned());
        }
        // Fails once the application has ended.
        if report.send(Report::Sent(parcel)).is_err() {
            return Report::Cancelled;
        }
    }
    Report::Done
}
// end: work

fn main() -> Result<(), RunError> {
    // snippet: main
    let job = Rc::new(RefCell::new(None::<Job>));
    let running = job.clone();
    App::new("dev.nativane.GuideThread").run(move |ui| build(ui, running))?;
    // The window is closed. Tell the thread to stop, and wait for it.
    if let Some(Job { stop, thread }) = job.borrow_mut().take() {
        drop(stop);
        // An error here is a panic of the thread, which has printed it.
        let _ = thread.join();
    }
    Ok(())
    // end: main
}

fn build(ui: Ui, job: Rc<RefCell<Option<Job>>>) {
    // snippet: state
    let sent = ui.state(0.0);
    let status = ui.state("Ready".to_owned());
    let is_running = ui.state(false);
    let is_broken = ui.state(false);
    // end: state

    // snippet: start
    let running = job.clone();
    let start = ui
        .button()
        .id("start")
        .text("Send parcels")
        .primary(true)
        .enabled(is_running.map(|is_running| !is_running))
        .on_click(move || {
            sent.set(0.0);
            status.set("Sending".to_owned());
            is_running.set(true);
            // The handler of the sender runs on the thread of the application.
            let report = ui.sender(move |report| match report {
                Report::Sent(parcel) => sent.set(f64::from(parcel)),
                end => {
                    is_running.set(false);
                    status.set(match end {
                        Report::Failed(why) => format!("Failed: {why}"),
                        Report::Cancelled => "Cancelled".to_owned(),
                        _ => "All parcels are sent".to_owned(),
                    });
                }
            });
            let (stop, stopped) = mpsc::channel();
            let is_broken = is_broken.get();
            let thread = thread::spawn(move || {
                let end = work(is_broken, &stopped, &report);
                // Nobody is left to tell once the application has ended.
                let _ = report.send(end);
            });
            let stop = Some(stop);
            *running.borrow_mut() = Some(Job { stop, thread });
        });
    // end: start

    // snippet: cancel
    let cancel = ui
        .button()
        .id("cancel")
        .text("Cancel")
        .enabled(is_running)
        .on_click(move || {
            if let Some(job) = job.borrow_mut().as_mut() {
                // Only asks: the thread reports when it has stopped.
                job.stop = None;
            }
        });
    // end: cancel

    // snippet: window
    let bar = ui
        .progress_bar()
        .id("progress")
        .accessible_label("Parcels sent")
        .maximum(f64::from(PARCELS))
        .value(sent);
    let broken = ui
        .checkbox()
        .id("broken")
        .text("Lose an address")
        .checked(is_broken)
        .on_change(move |is_on| is_broken.set(is_on));
    ui.window().id("main").title("Parcels").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(broken)
            .child(bar)
            .child(ui.label().id("status").text(status))
            .child(ui.row().gap(8).child(start).child(cancel)),
    );
    // end: window
}
