//! A program that runs an application with [`nativane_gtk::start`] ends cleanly, in
//! whatever order the thread has first used what it keeps for itself. That shows after
//! `main`, so this program starts itself once for each order and looks at how it ended.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::process::Command;

use gtk4::prelude::*;
use nativane_core::{Application, PropertyId, WidgetKind};
use nativane_gtk::Running;

/// Names what a started program is to do.
const ORDER: &str = "NATIVANE_TEST_END";

/// The program ends its loop itself while a page is open that it has opened before.
const OPENED_AGAIN: &str = "opened again";
/// The program keeps the application for itself in a thread-local that it has used first,
/// so that this is the last to be torn down.
const KEPT: &str = "kept";

type BoxError = Box<dyn std::error::Error + Send + Sync>;

struct Kept {
    _app: Application,
    running: Running,
}

impl Drop for Kept {
    fn drop(&mut self) {
        // Nothing of the application is left to ask by now, but asking is allowed.
        let _ = self.running.is_running();
        self.running.at_end(|| {});
        self.running.quit();
    }
}

thread_local! {
    static KEEPS: RefCell<Option<Kept>> = const { RefCell::new(None) };
}

fn main() {
    match std::env::var(ORDER) {
        Ok(order) => run(&order),
        Err(_) => [OPENED_AGAIN, KEPT].into_iter().for_each(check),
    }
}

fn check(order: &str) {
    let program = std::env::current_exe().unwrap();
    let output = Command::new(program).env(ORDER, order).output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && !said.contains("panicked"),
        "{order}: {}\n{said}",
        output.status
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "done\n", "{order}");
}

fn run(order: &str) {
    if order == KEPT {
        // The first use, before any of Nativane.
        KEEPS.with_borrow(|kept| assert!(kept.is_none()));
    }
    let platform = nativane_gtk::platform("dev.nativane.test.Ends").unwrap();
    let kept = order == KEPT;
    platform.connect_activate(move |platform| {
        let window = gtk4::Window::new();
        let place = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        window.set_child(Some(&place));
        if kept {
            let (app, running) = open(&place);
            KEEPS.set(Some(Kept { _app: app, running }));
        } else {
            let (_, first) = open(&place);
            first.quit();
            open(&place);
        }
        window.present();
        platform.quit();
    });
    let _hold = platform.hold();
    platform.run_with_args::<&str>(&[]);
    println!("done");
}

/// Adds a page of Nativane to a box.
fn open(place: &gtk4::Box) -> (Application, Running) {
    let mut made = None;
    let running = nativane_gtk::start(|app| {
        let window = app.create(WidgetKind::Window)?;
        let label = app.create(WidgetKind::Label)?;
        app.set(label, PropertyId::Text, "Hello")?;
        app.append(window, label)?;
        place.append(&nativane_gtk::widget(app, window)?);
        made = Some(app.clone());
        Ok::<_, BoxError>(())
    })
    .unwrap();
    (made.unwrap(), running)
}
