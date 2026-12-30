//! `follow` of a NativeHost: the contract in section 10 of the architecture document.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use nativane::{App, NativeHost, Signal, TurnError, UsageError};

use crate::{Harness, Log};

/// A host in the window of the harness.
fn host(harness: &Harness) -> NativeHost {
    let host = harness.ui.native_host();
    harness.column.child(host);
    host
}

/// A function for `follow` that logs the values, and the log.
fn logging<T: Clone + 'static>() -> (Log<T>, impl FnMut(&T) + 'static) {
    let seen: Log<T> = Rc::default();
    let log = Rc::clone(&seen);
    (seen, move |value: &T| log.borrow_mut().push(value.clone()))
}

#[test]
fn it_runs_once_the_interface_is_built_with_the_value_of_then() {
    let (seen, show) = logging();
    let log = Rc::clone(&seen);
    let (_app, headless) = App::new("dev.nativane.Test")
        .start_headless(move |ui| {
            let level = ui.state(1);
            ui.window().child(ui.native_host().follow(level, show));
            level.set(2);
            level.set(3);
            assert_eq!(*log.borrow(), [0; 0], "not inside a call");
        })
        .unwrap();
    headless.run().unwrap();
    assert_eq!(*seen.borrow(), [3]);
}

#[test]
fn it_runs_once_for_a_handler_however_often_that_sets_the_state() {
    let harness = Harness::new();
    let level = harness.ui.state(0);
    let (seen, show) = logging();
    host(&harness).follow(level, show);
    harness.turn();
    let sender = harness.ui.sender(move |values: [i32; 3]| {
        for value in values {
            level.set(value);
        }
    });
    sender.send([1, 2, 3]).unwrap();
    harness.turn();
    assert_eq!(*seen.borrow(), [0, 3]);

    // Two in one turn: whatever runs in between finds the widget up to date.
    sender.send([4, 5, 6]).unwrap();
    sender.send([7, 8, 9]).unwrap();
    harness.app.run_turn().unwrap();
    assert_eq!(*seen.borrow(), [0, 3, 6, 9]);

    // Of a state it is a change, also if it ends where it was.
    sender.send([1, 2, 9]).unwrap();
    harness.turn();
    assert_eq!(*seen.borrow(), [0, 3, 6, 9, 9]);
    harness.turn();
    assert_eq!(seen.borrow().len(), 5);
}

#[test]
#[allow(clippy::needless_borrows_for_generic_args)] // Both forms are to work.
fn it_takes_states_and_signals_and_an_equal_value_is_no_change() {
    let harness = Harness::new();
    let level = harness.ui.state(1);
    let parity: Signal<bool> = level.map(|level| level % 2 == 0);
    let seen: Log<String> = Rc::default();
    let write = |name: &'static str| {
        let log = Rc::clone(&seen);
        move |value: String| log.borrow_mut().push(name.to_owned() + &value)
    };
    let [a, b, c, d] = ["a", "b", "c", "d"].map(write);
    host(&harness)
        .follow(level, move |level| a(level.to_string()))
        .follow(&level, move |level| b(level.to_string()))
        .follow(&parity, move |is_even| c(is_even.to_string()))
        .follow(parity, move |is_even| d(is_even.to_string()));
    harness.turn();
    assert_eq!(seen.take(), ["a1", "b1", "cfalse", "dfalse"]);
    level.set(3);
    harness.turn();
    assert_eq!(seen.take(), ["a3", "b3"]);
    level.set(4);
    harness.turn();
    assert_eq!(seen.take(), ["a4", "b4", "ctrue", "dtrue"]);
}

#[test]
fn it_may_set_states_and_reads_others_without_following_them() {
    let harness = Harness::new();
    let ui = harness.ui;
    let [level, limit, copy] = [0, 10, 0].map(|value| ui.state(value));
    let (seen, mut show) = logging();
    let host = host(&harness).follow(level, move |value| {
        show(value);
        copy.set(*value);
        level.set((*value + 4).min(limit.get()));
    });
    harness.app.run_turn().unwrap();
    assert_eq!(*seen.borrow(), [0, 4, 8, 10], "in one turn");
    assert_eq!(copy.get(), 10);
    limit.set(20);
    harness.turn();
    assert_eq!(seen.borrow().len(), 4);

    // What it makes is there in the same turn, and one that never rests ends it.
    let (inner, show) = logging();
    let mut show = Some(show);
    let made = ui.state(1);
    host.follow(made, move |_| {
        if let Some(show) = show.take() {
            host.follow(copy, show);
        }
    });
    harness.app.run_turn().unwrap();
    assert_eq!(*inner.borrow(), [10]);
    host.follow(made, move |n| made.set(n + 1));
    assert_eq!(harness.app.run_turn(), Err(TurnError::Unsettled));
    assert_eq!(harness.errors(), [""; 0]);
}

#[test]
fn it_goes_on_without_a_window_and_ends_with_the_node() {
    let harness = Harness::new();
    let level = harness.ui.state(0);
    let guard = Rc::new(());
    let (seen, mut show) = logging();
    let held = Rc::clone(&guard);
    // Never in a window so far.
    let host = harness.ui.native_host().follow(level, move |value| {
        let _ = &held;
        show(value);
    });
    harness.turn();
    harness.column.child(host.visible(false).enabled(false));
    level.set(1);
    harness.turn();
    host.detach();
    level.set(2);
    harness.turn();
    assert_eq!(*seen.borrow(), [0, 1, 2]);
    level.set(3);
    host.destroy();
    assert_eq!(Rc::strong_count(&guard), 1);
    harness.turn();
    assert_eq!(*seen.borrow(), [0, 1, 2], "a change that it had not seen");
}

#[test]
fn it_may_destroy_the_node_itself() {
    let harness = Harness::new();
    let level = harness.ui.state(0);
    let host = host(&harness);
    let guard = Rc::new(());
    let (seen, mut show) = logging();
    let (held, end) = (Rc::clone(&guard), Rc::new(Cell::new(0)));
    let ended = Rc::clone(&end);
    host.follow(level, move |value| {
        show(value);
        if *value == 1 {
            harness.column.clear();
            level.set(2);
            ended.set(Rc::strong_count(&held));
        }
    });
    harness.headless.run().unwrap();
    level.set(1);
    harness.headless.run().unwrap();
    assert_eq!(*seen.borrow(), [0, 1]);
    assert_eq!(end.get(), 2, "it is there until it returns");
    assert_eq!(Rc::strong_count(&guard), 1);
}

#[test]
fn it_follows_the_record_of_a_row_and_ends_with_the_row() {
    let harness = Harness::new();
    let ui = harness.ui;
    let levels = ui.records([("a", 1), ("b", 2)], |(name, _)| (*name).to_owned());
    let seen: Log<String> = Rc::default();
    let log = Rc::clone(&seen);
    harness
        .column
        .child(ui.list().height(100).records(levels, move |record| {
            let log = Rc::clone(&log);
            ui.native_host()
                .height(20)
                .follow(record, move |(name, level)| {
                    log.borrow_mut().push(format!("{name}{level}"))
                })
        }));
    harness.turn();
    assert_eq!(seen.take(), ["a1", "b2"]);
    levels.put(("b", 3));
    harness.turn();
    assert_eq!(seen.take(), ["b3"]);
    levels.remove("a");
    harness.turn();
    // The signal of a record changes with every change of the list.
    assert_eq!(seen.take(), ["b3"]);
    assert_eq!(Rc::strong_count(&seen), 3, "the builder and the row of b");
    assert_eq!(harness.errors(), [""; 0]);
}

#[test]
fn a_wrong_call_is_an_error_and_does_nothing() {
    let [first, second] = [(); 2].map(|()| Harness::new());
    let (seen, show) = logging();
    let host = host(&first);
    host.follow(second.ui.state(1), show);
    let (_, show) = logging();
    host.destroy();
    let line = line!() + 1;
    host.follow(first.ui.state(1), show);
    assert_eq!(first.errors.borrow()[1].location.line(), line);
    first.turn();
    second.turn();
    let errors = first.errors();
    assert_eq!(
        errors[0],
        format!("NativeHost.follow: {}", UsageError::OtherApplication)
    );
    assert!(
        errors[1].starts_with("NativeHost.follow: node"),
        "{errors:?}"
    );
    assert_eq!((errors.len(), second.errors().len()), (2, 0));
    assert_eq!(*seen.borrow(), [0; 0]);
}

#[test]
fn a_signal_that_could_not_be_made_is_shown_once() {
    let [first, second] = [(); 2].map(|()| Harness::new());
    let (a, b) = (first.ui.state(1), second.ui.state(2));
    let sum = a.combine(&b, |a, b| a + b).map(|sum| sum * 10);
    assert_eq!(first.errors().len(), 1);
    let (seen, show) = logging();
    host(&first).follow(sum, show);
    first.turn();
    a.set(2);
    first.turn();
    assert_eq!(*seen.borrow(), [30]);
    assert_eq!(first.errors(), [""; 0]);
}

/// Wrong calls within it are errors like those of a handler, also in the first turn,
/// and so is its panic.
#[test]
fn what_goes_wrong_in_it_goes_where_that_of_a_handler_goes() {
    let harness = Harness::new();
    let level = harness.ui.state(-1);
    let column = harness.column;
    let (seen, mut show) = logging();
    host(&harness).follow(level, move |value| {
        show(value);
        column.gap(*value);
        assert_ne!(*value, 1, "as the test wants");
    });
    harness.turn();
    let errors = harness.errors();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("Column.gap: "), "{errors:?}");

    level.set(1);
    let result = catch_unwind(AssertUnwindSafe(|| harness.headless.run()));
    assert!(result.is_err());
    harness.turn();
    assert_eq!(*seen.borrow(), [-1, 1], "not repeated");
    level.set(2);
    harness.turn();
    assert_eq!(*seen.borrow(), [-1, 1, 2]);
    assert_eq!(harness.errors(), [""; 0]);
}

#[test]
fn it_does_not_keep_the_application_alive() {
    let harness = Harness::new();
    let level = harness.ui.state(0);
    let guard = Rc::new(RefCell::new(()));
    let held = Rc::clone(&guard);
    let host = host(&harness);
    host.follow(level.map(|level| *level), move |_| {
        let _ = (&held, host);
    });
    harness.turn();
    let Harness { ui, app, .. } = harness;
    drop(app);
    assert!(ui.application().is_none());
    assert_eq!(Rc::strong_count(&guard), 1);
}
