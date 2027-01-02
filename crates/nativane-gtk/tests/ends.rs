//! A program that runs an application with [`nativane_gtk::start`] ends cleanly, in
//! whatever order the thread has first used what it keeps for itself. That shows after
//! `main`, so this program starts itself once for each order and looks at how it ended.
//! A fork of it leaves an application as it is.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::process::Command;

use gtk4::glib;
use gtk4::prelude::*;
use nativane_core::{Application, PropertyId, WidgetKind};
use nativane_gtk::{GtkBackend, Running, Steps};

/// Names what a started program is to do.
const ORDER: &str = "NATIVANE_TEST_END";

/// The program ends its loop itself while a page is open that it has opened before.
const OPENED_AGAIN: &str = "opened again";
/// The program keeps the application for itself in a thread-local that it has used first,
/// so that this is the last to be torn down.
const KEPT: &str = "kept";
/// The program drops an application in a process that it has forked.
const FORKED: &str = "forked";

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
        Err(_) => [OPENED_AGAIN, KEPT, FORKED].into_iter().for_each(check),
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
    if order == FORKED {
        return drop_in_a_fork();
    }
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

/// A fork has copies of the windows and of the connections of its parent, but none of the
/// threads that hold their locks, so it must not give any of it back.
#[allow(unsafe_code)]
fn drop_in_a_fork() {
    // After a loop of `run_application`, the next application is taken apart at once and
    // not when a loop comes round, so the fork would see it.
    let platform = nativane_gtk::platform("dev.nativane.test.Ends").unwrap();
    let (first, gtk) = nativane_gtk::application().unwrap();
    Steps::begin(&platform, &first, &gtk)
        .unwrap()
        .end()
        .unwrap();
    let mut gtk = None;
    let app = Application::new(|sink| {
        let backend = GtkBackend::new(sink)?;
        gtk = Some(backend.handle());
        Ok(backend)
    })
    .unwrap();
    let gtk = gtk.unwrap();
    let window = app.create(WidgetKind::Window).unwrap();
    app.run_turn().unwrap();
    // SAFETY: the child only drops what this thread has made, and ends with `_exit`.
    let child = unsafe { libc::fork() };
    assert!(child >= 0, "cannot fork");
    if child == 0 {
        drop(app);
        let is_left = gtk.widget(window).is_some();
        // SAFETY: ends the process at once, which is all that is left to do.
        unsafe { libc::_exit(i32::from(!is_left)) }
    }
    let mut status = 0;
    // SAFETY: `status` is a place for the status of the child made above.
    assert_eq!(unsafe { libc::waitpid(child, &mut status, 0) }, child);
    assert_eq!(status, 0, "the fork has taken the application apart");
    drop(app);
    while glib::MainContext::default().iteration(false) {}
    assert!(gtk.widget(window).is_none());
    println!("done");
}
