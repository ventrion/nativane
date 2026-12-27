//! Values from other threads, through the public interface of the binding.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;
use std::thread;

use nativane::headless::Headless;
use nativane::untyped::{Application, PropertyId};
use nativane::{App, ApplicationGone, Sender, Ui};

/// An application with a window, and what `build` returns.
fn start<R>(build: impl FnOnce(Ui) -> R) -> (Application, Headless, R) {
    let mut made = None;
    let (app, headless) = App::new("org.example.Test")
        .start_headless(|ui| {
            ui.window();
            made = Some(build(ui));
        })
        .unwrap();
    (app, headless, made.unwrap())
}

/// What the handlers of a test have got, in order.
type Got<T> = Rc<RefCell<Vec<T>>>;

/// A sender that collects what it gets.
fn collector<T: Send + 'static>(ui: Ui, got: &Got<T>) -> Sender<T> {
    let got = Rc::clone(got);
    ui.sender(move |value| got.borrow_mut().push(value))
}

#[test]
fn values_from_other_threads_arrive_in_the_order_of_the_calls() {
    let got: Got<u32> = Rc::default();
    let (_app, headless, (one, two)) = start(|ui| (collector(ui, &got), collector(ui, &got)));
    let other = one.clone();
    thread::spawn(move || {
        one.send(1).unwrap();
        two.send(2).unwrap();
        other.send(3).unwrap();
        thread::spawn(move || one.send(4).unwrap()).join().unwrap();
        two.send(5).unwrap();
    })
    .join()
    .unwrap();
    assert!(got.borrow().is_empty(), "the handler runs on the UI thread");
    headless.run().unwrap();
    assert_eq!(*got.borrow(), [1, 2, 3, 4, 5]);
}

#[test]
fn what_is_sent_before_the_interface_is_shown_arrives_after_the_start() {
    let got: Got<&str> = Rc::default();
    let (_app, headless, _sender) = start(|ui| {
        let sender = collector(ui, &got);
        sender.send("early").unwrap();
        assert!(got.borrow().is_empty());
        sender
    });
    headless.run().unwrap();
    assert_eq!(*got.borrow(), ["early"]);
}

#[test]
fn what_a_handler_sends_on_the_ui_thread_arrives_in_the_next_turn() {
    let got: Got<u32> = Rc::default();
    let (app, headless, sender) = start(|ui| {
        let again: Rc<RefCell<Option<Sender<u32>>>> = Rc::default();
        let (got, slot) = (Rc::clone(&got), Rc::clone(&again));
        let sender = ui.sender(move |value| {
            got.borrow_mut().push(value);
            if let Some(sender) = slot.borrow().as_ref().filter(|_| value < 2) {
                sender.send(value + 1).unwrap();
            }
        });
        again.replace(Some(sender.clone()));
        sender
    });
    headless.run().unwrap();
    sender.send(0).unwrap();
    for turn in 1..=3 {
        app.run_turn().unwrap();
        assert_eq!(got.borrow().len(), turn);
    }
}

#[test]
fn the_handler_uses_states_and_nodes() {
    let (app, headless, (sender, label)) = start(|ui| {
        let text = ui.state(String::new());
        let label = ui.label().text(text);
        let sender = ui.sender(move |new: String| text.set(new));
        (sender, label.node_id().unwrap())
    });
    thread::spawn(move || sender.send("done".into()).unwrap())
        .join()
        .unwrap();
    headless.run().unwrap();
    let text = app.property(label, PropertyId::Text).unwrap();
    assert_eq!(text, "done".into());
}

#[test]
fn the_handler_is_released_with_the_last_sender_after_what_it_has_sent() {
    let got: Got<u32> = Rc::default();
    let (_app, headless, sender) = start(|ui| collector(ui, &got));
    let other = sender.clone();
    drop(sender);
    headless.run().unwrap();
    assert_eq!(Rc::strong_count(&got), 2, "a sender is left");
    thread::spawn(move || {
        other.send(1).unwrap();
        other.send(2).unwrap();
    })
    .join()
    .unwrap();
    assert_eq!(Rc::strong_count(&got), 2, "released on the UI thread only");
    headless.run().unwrap();
    assert_eq!(*got.borrow(), [1, 2]);
    assert_eq!(Rc::strong_count(&got), 1);
}

#[test]
fn the_handler_is_not_released_while_it_runs() {
    let held = Rc::new(());
    let slot: Rc<RefCell<Option<Sender<()>>>> = Rc::default();
    let counts: Got<usize> = Rc::default();
    let (_app, headless, ()) = start(|ui| {
        let (held, last, counts) = (Rc::clone(&held), Rc::clone(&slot), Rc::clone(&counts));
        let sender = ui.sender(move |()| {
            last.take();
            counts.borrow_mut().push(Rc::strong_count(&held));
        });
        sender.send(()).unwrap();
        slot.replace(Some(sender));
    });
    headless.run().unwrap();
    assert_eq!(*counts.borrow(), [2]);
    assert_eq!(Rc::strong_count(&held), 1);
}

#[test]
fn the_end_of_the_application_releases_the_handler_and_fails_the_sender() {
    let got: Got<Rc<()>> = Rc::default();
    let held = Rc::new(());
    let (app, headless, (sender, itself)) = start(|ui| {
        let got = Rc::clone(&got);
        let sender: Sender<u32> = ui.sender(move |_| drop(got.borrow()));
        // A cycle, which only the end of the application breaks.
        let slot: Rc<RefCell<Option<Sender<u32>>>> = Rc::default();
        let (held, own) = (Rc::clone(&held), Rc::clone(&slot));
        let itself = ui.sender(move |_| drop((held.clone(), own.borrow())));
        slot.replace(Some(itself));
        (sender, Rc::downgrade(&slot))
    });
    assert!(itself.upgrade().is_some());
    assert_eq!((Rc::strong_count(&got), Rc::strong_count(&held)), (2, 2));
    sender.send(1).unwrap();
    drop((app, headless));
    assert_eq!((Rc::strong_count(&got), Rc::strong_count(&held)), (1, 1));
    assert!(itself.upgrade().is_none());
    assert_eq!(sender.send(2), Err(ApplicationGone));
    let elsewhere = sender.clone();
    let sent = thread::spawn(move || elsewhere.send(3)).join().unwrap();
    assert_eq!(sent, Err(ApplicationGone));
}

#[test]
fn a_sender_made_after_the_end_fails() {
    let (app, headless, ui) = start(|ui| ui);
    drop((app, headless));
    let sender = ui.sender(|()| {});
    assert_eq!(sender.send(()), Err(ApplicationGone));
}

#[test]
fn a_wrong_call_of_the_handler_is_reported_with_its_line() {
    let errors: Got<String> = Rc::default();
    let seen = Rc::clone(&errors);
    let mut sender = None;
    // The line of `gap` below.
    let line = line!() + 7;
    let (_app, headless) = App::new("org.example.Test")
        .on_error(move |error| seen.borrow_mut().push(error.to_string()))
        .start_headless(|ui| {
            let row = ui.row();
            ui.window().child(row);
            sender = Some(ui.sender(move |gap: i32| {
                row.gap(gap);
            }));
        })
        .unwrap();
    sender.unwrap().send(-8).unwrap();
    headless.run().unwrap();
    let errors = errors.borrow();
    let [error] = &errors[..] else {
        panic!("{errors:?}");
    };
    assert!(
        error.contains(&format!("sender.rs:{line}:")) && error.contains("Row.gap"),
        "{error}"
    );
}
