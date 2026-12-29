//! Copying a text and reading one.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane_core::{Action, EventKind, NodeId, TurnError, UsageError, WidgetKind};

use crate::support::Ui;

type Log = Rc<RefCell<Vec<String>>>;

struct Scene {
    ui: Ui,
    window: NodeId,
    log: Log,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(400., 300.);
        ui.run();
        let log = Log::default();
        Scene { ui, window, log }
    }

    fn copy(&self, text: &str) {
        self.ui.app.copy_text(text).unwrap();
    }

    fn paste(&self) {
        self.ui.app.paste_text(note(&self.log)).unwrap();
    }

    fn taken(&self) -> Vec<String> {
        self.log.take()
    }

    fn error(&self) -> TurnError {
        self.ui.headless.run().unwrap_err()
    }
}

fn note(log: &Log) -> impl FnOnce(String) + 'static {
    let log = Rc::clone(log);
    move |text| log.borrow_mut().push(text)
}

/// Counts when it is dropped.
struct Dropped(Rc<Cell<usize>>);

impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn what_is_copied_is_what_a_paste_after_it_gets() {
    let scene = Scene::new();
    scene.ui.headless.set_clipboard("of another program");
    scene.copy("a");
    scene.paste();
    scene.copy("b");
    scene.copy("c");
    scene.paste();
    assert_eq!(scene.taken(), [""; 0]);
    scene.ui.run();
    // Here the platform answers at once.
    assert_eq!(scene.taken(), ["a", "c"]);
    assert_eq!(scene.ui.headless.clipboard(), "c");
    scene.ui.run();
    assert_eq!(scene.taken(), [""; 0]);
}

#[test]
fn the_interface_can_copy_before_the_first_turn() {
    let ui = Ui::new();
    ui.app.copy_text("a").unwrap();
    let log = Log::default();
    ui.app.paste_text(note(&log)).unwrap();
    ui.window(400., 300.);
    ui.run();
    assert_eq!(*log.borrow(), ["a"]);
}

#[test]
fn the_answer_comes_after_the_handler_and_the_turn_that_asks() {
    let scene = Scene::new();
    let (ui, log) = (&scene.ui, &scene.log);
    let button = ui.add(scene.window, WidgetKind::Button, &[]);
    let (app, clicked) = (ui.app.downgrade(), Rc::clone(log));
    ui.app
        .set_handler(button, EventKind::Click, move |_| {
            let app = app.upgrade().unwrap();
            app.copy_text("a").unwrap();
            app.paste_text(note(&clicked)).unwrap();
            clicked.borrow_mut().push("clicked".to_owned());
        })
        .unwrap();
    ui.run();
    ui.app.perform(button, &Action::Click).unwrap();
    ui.app.run_turn().unwrap();
    assert_eq!(scene.taken(), ["clicked"]);
    assert!(ui.app.is_turn_requested());
    ui.app.run_turn().unwrap();
    assert_eq!(scene.taken(), ["a"]);
}

#[test]
fn a_program_may_look_again_in_each_answer() {
    fn look(app: &nativane_core::Application, left: usize) {
        let weak = app.downgrade();
        app.paste_text(move |_| {
            if left > 0 {
                look(&weak.upgrade().unwrap(), left - 1);
            }
        })
        .unwrap();
    }
    let scene = Scene::new();
    // Each has a turn of its own, or this would be more than a turn allows.
    look(&scene.ui.app, 300);
    for _ in 0..=301 {
        assert_eq!(scene.ui.app.run_turn(), Ok(()));
    }
    assert!(!scene.ui.app.is_turn_requested());
}

#[test]
fn a_text_has_one_kind_of_line_break_and_no_nul() {
    let scene = Scene::new();
    scene.copy("a\r\nb\rc\nd\0e\u{1F600}\n");
    scene.ui.run();
    assert_eq!(scene.ui.headless.clipboard(), "a\nb\nc\nde\u{1F600}\n");
    scene.ui.headless.set_clipboard("\r\nx\ry\n\0");
    scene.paste();
    scene.ui.run();
    assert_eq!(scene.taken(), ["\nx\ny\n"]);
}

#[test]
fn a_text_may_be_empty_or_long() {
    let scene = Scene::new();
    let long = "0123456789 \u{e4}\u{1F600}\n".repeat(600_000);
    assert!(long.len() > 10_000_000);
    scene.copy(&long);
    scene.paste();
    scene.copy("");
    scene.paste();
    scene.ui.run();
    let taken = scene.taken();
    assert_eq!(taken.len(), 2);
    // Without a message of 10 MB.
    assert!(taken[0] == long);
    assert_eq!(taken[1], "");
}

#[test]
fn a_late_answer_is_given_once_and_a_copy_does_not_wait_for_it() {
    let scene = Scene::new();
    scene.ui.headless.delay_clipboard(true);
    scene.copy("a");
    scene.paste();
    scene.copy("b");
    scene.ui.run();
    assert_eq!(scene.taken(), [""; 0]);
    assert_eq!(scene.ui.headless.clipboard(), "b");
    scene.ui.headless.delay_clipboard(false);
    assert_eq!(scene.taken(), [""; 0], "outside of a turn");
    scene.ui.run();
    assert_eq!(scene.taken(), ["b"]);
}

#[test]
fn a_refusal_is_an_empty_text_and_an_error_without_the_text() {
    let scene = Scene::new();
    scene.ui.headless.set_clipboard("secret");
    scene
        .ui
        .headless
        .refuse_clipboard(Some("another program has it"));
    scene.paste();
    let error = scene.error();
    assert_eq!(scene.taken(), [""]);
    assert_eq!(
        error.to_string(),
        "no text was read from the clipboard: another program has it"
    );
    scene.copy("mine");
    let error = scene.error();
    assert_eq!(
        error.to_string(),
        "the text was not copied to the clipboard: another program has it"
    );
    assert_eq!(scene.ui.headless.clipboard(), "secret");
    // The application goes on.
    scene.ui.headless.refuse_clipboard(None);
    scene.paste();
    scene.ui.run();
    assert_eq!(scene.taken(), ["secret"]);
}

#[test]
fn an_application_that_ends_gets_no_answer() {
    for quits in [true, false] {
        let scene = Scene::new();
        let drops = Rc::new(Cell::new(0));
        scene.ui.headless.delay_clipboard(true);
        // A handler that holds the application would keep it for ever.
        let held = (Dropped(Rc::clone(&drops)), scene.ui.app.clone());
        let log = Rc::clone(&scene.log);
        let handler = move |text| {
            let _ = &held;
            log.borrow_mut().push(text);
        };
        scene.ui.app.paste_text(handler).unwrap();
        scene.ui.run();
        assert_eq!(drops.get(), 0);
        match quits {
            true => scene.ui.app.quit(),
            false => scene.ui.app.close(scene.window).unwrap(),
        }
        scene.ui.run();
        assert_eq!(drops.get(), 1);
        scene.ui.headless.delay_clipboard(false);
        scene.ui.run();
        assert_eq!(scene.taken(), [""; 0]);
    }
}

#[test]
fn a_text_that_is_copied_right_before_the_end_stays() {
    let scene = Scene::new();
    let app = scene.ui.app.downgrade();
    let copy = move |_: &_| app.upgrade().unwrap().copy_text("of the end").unwrap();
    scene
        .ui
        .app
        .set_handler(scene.window, EventKind::Closed, copy)
        .unwrap();
    scene.ui.app.quit();
    scene.ui.run();
    assert_eq!(scene.ui.headless.clipboard(), "of the end");
}

#[test]
fn what_only_computes_uses_no_clipboard() {
    let scene = Scene::new();
    let app = scene.ui.app.clone();
    let log = Rc::clone(&scene.log);
    let refused = scene.ui.app.compute(move || {
        let copied = app.copy_text("a");
        (copied, app.paste_text(note(&log)))
    });
    let error = || Err(UsageError::Recomputing);
    assert_eq!(refused, (error(), error()));
    scene.ui.run();
    assert_eq!(scene.taken(), [""; 0]);
    assert_eq!(scene.ui.headless.clipboard(), "");
}
