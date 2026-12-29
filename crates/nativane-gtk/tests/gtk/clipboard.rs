//! Copying a text for other programs and reading theirs. A second connection to the
//! display stands for another program: what it has goes through the display.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use nativane_core::WidgetKind;

use crate::support::{Ui, gtk_test, wait_until};

struct Scene {
    ui: Ui,
    other: gdk::Clipboard,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(200., 100.);
        ui.add(window, WidgetKind::Button, &[]);
        ui.settle();
        Scene::around(ui)
    }

    fn around(ui: Ui) -> Scene {
        // Has the name of the display that GTK runs on.
        let own = gdk::Display::default().unwrap();
        let other = gdk::Display::open(Some(own.name().as_str())).unwrap();
        assert_ne!(own, other);
        Scene {
            ui,
            other: other.clipboard(),
        }
    }

    fn paste(&self) -> String {
        let pasted: Rc<RefCell<Vec<String>>> = Rc::default();
        let note = Rc::clone(&pasted);
        let paste = move |text| note.borrow_mut().push(text);
        self.ui.app.paste_text(paste).unwrap();
        wait_until("the answer", || !pasted.borrow().is_empty());
        assert_eq!(self.ui.gtk.take_errors(), []);
        let mut pasted = pasted.take();
        assert_eq!(pasted.len(), 1);
        pasted.remove(0)
    }

    /// What the other program reads.
    fn read(&self) -> Option<String> {
        let found: Rc<RefCell<Option<Option<glib::GString>>>> = Rc::default();
        let note = Rc::clone(&found);
        self.other
            .read_text_async(gio::Cancellable::NONE, move |text| {
                *note.borrow_mut() = Some(text.ok().flatten());
            });
        wait_until("the other program", || found.borrow().is_some());
        found.take().flatten().map(String::from)
    }

    /// The other program puts something there, and this one hears of it.
    fn give(&self, content: Option<&gdk::ContentProvider>) {
        let own = gdk::Display::default().unwrap().clipboard();
        self.other.set_content(content).unwrap();
        wait_until("the news", || !own.is_local());
    }

    fn give_text(&self, text: &str) {
        self.give(Some(&gdk::ContentProvider::for_value(&text.to_value())));
    }
}

#[test]
fn another_program_gets_what_was_copied() {
    gtk_test(|| {
        let scene = Scene::new();
        for text in ["https://example.org/?a=1", "a\nb\u{1F600}\n"] {
            scene.ui.app.copy_text(text).unwrap();
            assert!(scene.paste() == text, "in the application");
            let read = scene.read();
            assert!(read.as_deref() == Some(text), "in the other program");
        }
        scene.ui.app.copy_text("").unwrap();
        assert_eq!(scene.paste(), "");
    });
}

#[test]
fn the_text_of_another_program_is_pasted() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.give_text("a\r\nb\rc\n\u{1F600}");
        assert_eq!(scene.paste(), "a\nb\nc\n\u{1F600}");
    });
}

#[test]
fn something_else_or_nothing_is_an_empty_text() {
    gtk_test(|| {
        let scene = Scene::new();
        scene.give_text("a text");
        let picture = glib::Bytes::from_static(b"no text");
        let picture = gdk::ContentProvider::for_bytes("image/png", &picture);
        scene.give(Some(&picture));
        let own = gdk::Display::default().unwrap().clipboard();
        wait_until("the picture", || {
            own.formats().contain_mime_type("image/png")
        });
        assert_eq!(scene.paste(), "");
        scene.ui.app.copy_text("a text").unwrap();
        assert_eq!(scene.paste(), "a text");
        own.set_content(gdk::ContentProvider::NONE).unwrap();
        assert_eq!(scene.paste(), "");
    });
}

#[test]
fn an_application_that_ends_leaves_an_answer_alone() {
    gtk_test(|| {
        let pasted = Rc::new(RefCell::new(Vec::new()));
        let own = gdk::Display::default().unwrap().clipboard();
        {
            let scene = Scene::new();
            scene.give_text("a text");
            let note = Rc::clone(&pasted);
            let paste = move |text: String| note.borrow_mut().push(text);
            scene.ui.app.paste_text(paste).unwrap();
            scene.ui.app.run_turn().unwrap();
            scene.ui.app.quit();
        }
        assert_eq!(Rc::strong_count(&pasted), 1, "the handler is released");
        let read = Rc::new(RefCell::new(false));
        let note = Rc::clone(&read);
        own.read_text_async(gio::Cancellable::NONE, move |_| *note.borrow_mut() = true);
        wait_until("a later question", || *read.borrow());
        assert_eq!(*pasted.borrow(), [""; 0]);
    });
}

/// What [`the_other_program`] is to do, and the file that it writes when it is done.
const JOB: &str = "NATIVANE_TEST_CLIPBOARD";

fn long() -> String {
    "0123456789 \u{e4}\u{1F600}\n".repeat(600_000)
}

/// Runs [`the_other_program`]. On X11 GDK gives a long text in parts and waits for each to be
/// read, so the two cannot be one process.
fn other_program(job: &str) -> std::process::Child {
    let program = std::env::current_exe().unwrap();
    std::process::Command::new(program)
        .args(["--ignored", "--exact", "clipboard::the_other_program"])
        .env(JOB, job)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

/// Not a test of its own.
#[test]
#[ignore = "the program that other tests start"]
fn the_other_program() {
    let Ok(job) = std::env::var(JOB) else {
        return;
    };
    gtk_test(move || {
        let clipboard = gdk::Display::default().unwrap().clipboard();
        if job == "give" {
            // Not `set_text`, with which GTK 4.18 hangs on X11 when it gives a long text.
            let text = glib::Bytes::from_owned(long().into_bytes());
            let text = gdk::ContentProvider::for_bytes("text/plain;charset=utf-8", &text);
            clipboard.set_content(Some(&text)).unwrap();
            // Until the test puts something else there.
            wait_until("the end", || !clipboard.is_local());
            return;
        }
        // It learns of what is there soon after its start.
        wait_until("the kinds", || {
            clipboard.formats().contains_type(glib::Type::STRING)
        });
        let found: Rc<RefCell<Option<bool>>> = Rc::default();
        let note = Rc::clone(&found);
        clipboard.read_text_async(gio::Cancellable::NONE, move |text| {
            *note.borrow_mut() = Some(text.unwrap().unwrap() == long().as_str());
        });
        wait_until("the text", || found.borrow().is_some());
        assert_eq!(found.take(), Some(true), "it is another text");
    });
}

#[test]
fn a_long_text_goes_to_another_program_and_comes_from_one() {
    gtk_test(|| {
        let ui = Ui::new();
        ui.window(200., 100.);
        ui.settle();
        let scene = Scene::around(ui);
        scene.ui.app.copy_text(long()).unwrap();
        assert!(scene.paste() == long(), "in the application");
        let mut reader = other_program("read");
        let mut status = None;
        wait_until("the reader", || {
            status = reader.try_wait().unwrap();
            status.is_some()
        });
        assert!(status.unwrap().success());

        let mut giver = other_program("give");
        let own = gdk::Display::default().unwrap().clipboard();
        wait_until("the text of the other", || {
            !own.is_local() && own.formats().contains_type(glib::Type::STRING)
        });
        assert!(scene.paste() == long(), "from another program");
        scene.ui.app.copy_text("").unwrap();
        wait_until("the giver", || giver.try_wait().unwrap().is_some());
        assert!(giver.wait().unwrap().success());
    });
}
