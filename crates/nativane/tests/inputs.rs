//! A signal is computed from its inputs alone: what its function reads besides is
//! reported, as the signal would not follow it (section 10 of the architecture document,
//! ADR 0036).

#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::{Action, Application};
use nativane::{App, Button, Error, Records, RunError, Signal, State, Ui, UsageError};

const STATE: &str = "this state is read but is no input: name it with `combine`";
const SIGNAL: &str = "this signal is read but is no input: name it with `combine`";
const RECORDS: &str = "these records are read but are no input: name what `selected` or `map` \
                       makes of them with `combine`";

/// The errors of an interface, each with the line below that of `here`.
fn errors(here: u32, build: impl FnOnce(Ui)) -> Vec<(String, u32, String)> {
    let result = App::new("dev.nativane.Test").start_headless(|ui| {
        build(ui);
        ui.window().child(ui.label().text("Shown"));
    });
    match result {
        Ok(_) => Vec::new(),
        Err(RunError::Interface { errors, .. }) => errors.iter().map(|e| told(here, e)).collect(),
        Err(other) => panic!("{other}"),
    }
}

fn told(here: u32, error: &Error) -> (String, u32, String) {
    assert_eq!(error.location.file(), file!());
    let method = format!("{}.{}", error.receiver, error.method);
    (
        method,
        error.location.line() - here,
        error.source.to_string(),
    )
}

fn one(method: &str, line: u32, text: &str) -> Vec<(String, u32, String)> {
    vec![(method.into(), line, text.into())]
}

fn names(ui: Ui) -> Records<String> {
    ui.records(["Ada".to_owned(), "Bob".to_owned()], String::clone)
}

#[test]
fn what_is_read_and_is_no_input_is_told_with_the_line_of_the_signal() {
    let line = line!();
    let told = errors(line, |ui| {
        let (amount, tip) = (ui.state(100), ui.state(10));
        let share = amount.map(move |amount| amount + tip.get());
        // The value is the one computed.
        assert_eq!(share.get(), 110);
    });
    assert_eq!(told, one("Signal.map", 3, STATE));

    let line = line!();
    let told = errors(line, |ui| {
        let (a, b, c) = (ui.state(1), ui.state(2), ui.state(3));
        let twice = c.map(|c| c * 2);
        let _sum = a.combine(&b, move |a, b| a + b + twice.get());
    });
    assert_eq!(told, one("Signal.combine", 4, SIGNAL));

    let line = line!();
    let told = errors(line, |ui| {
        let (names, limit) = (names(ui), ui.state(1));
        let _some = names.map(move |names| names.len() > limit.get());
    });
    assert_eq!(told, one("Records.map", 3, STATE));
}

#[test]
fn records_that_are_read_are_told_too() {
    let line = line!();
    let told = errors(line, |ui| {
        let (names, chosen) = (names(ui), ui.state("Ada".to_owned()));
        let name = chosen.map(move |key| names.get(key));
        assert_eq!(name.get().as_deref(), Some("Ada"));
        let count = chosen.map(move |_| names.all().len());
        assert_eq!(count.get(), 2);
        // Its own.
        let _own = names.map(move |all| all.len() == names.all().len());
    });
    let expected = [one("Signal.map", 3, RECORDS), one("Signal.map", 5, RECORDS)];
    assert_eq!(told, expected.concat());
}

#[test]
fn a_line_is_told_of_once_however_many_signals_it_makes() {
    let line = line!();
    let told = errors(line, |ui| {
        let (amount, tip) = (ui.state(100), ui.state(10));
        for part in 1..4 {
            let _ = amount.map(move |amount| (amount + tip.get() + tip.get()) / part);
        }
        let _ = amount.map(move |amount| amount - tip.get());
    });
    let expected = [one("Signal.map", 4, STATE), one("Signal.map", 6, STATE)];
    assert_eq!(told, expected.concat());
}

#[test]
fn a_function_may_read_its_inputs_and_compute_within_it() {
    let told = errors(line!(), |ui| {
        let (a, b) = (ui.state(1), ui.state(2));
        let twice = b.map(move |n| n + b.get());
        let inputs = twice.clone();
        let sum = a.combine(&twice, move |_, _| a.get() + inputs.get());
        assert_eq!(sum.get(), 5);
        // `get` computes `twice` here, whose function reads its own input.
        b.set(3);
        assert_eq!(sum.get(), 7);
        // A signal that is made within a function has inputs of its own.
        let nested = a.map(move |_| b.map(move |n| n + b.get()).signal_id().is_some());
        assert!(nested.get());
    });
    assert_eq!(told, []);
}

#[test]
fn a_signal_that_is_made_and_read_within_a_function_hides_an_input() {
    let line = line!();
    let told = errors(line, |ui| {
        let (a, b) = (ui.state(1), ui.state(2));
        let sum = a.map(move |a| a + b.map(|b| b * 2).get());
        assert_eq!(sum.get(), 5);
    });
    assert_eq!(told, one("Signal.map", 3, SIGNAL));
}

struct Running {
    app: Application,
    headless: Headless,
    button: Button,
    errors: Rc<RefCell<Vec<Error>>>,
}

/// `build` returns what the button does.
fn start<F: FnMut() + 'static>(build: impl FnOnce(Ui) -> F) -> Running {
    let errors: Rc<RefCell<Vec<Error>>> = Rc::default();
    let log = Rc::clone(&errors);
    let mut made = None;
    let (app, headless) = App::new("dev.nativane.Test")
        .on_error(move |error| log.borrow_mut().push(error.clone()))
        .start_headless(|ui| {
            let button = ui.button().on_click(build(ui));
            ui.window().child(button);
            made = Some(button);
        })
        .unwrap();
    headless.run().unwrap();
    let button = made.unwrap();
    Running {
        app,
        headless,
        button,
        errors,
    }
}

impl Running {
    fn click(&self) {
        let button = self.button.node_id().unwrap();
        self.app.perform(button, &Action::Click).unwrap();
        self.headless.run().unwrap();
    }
}

#[test]
fn it_is_told_once_and_not_at_each_change() {
    let line = line!() + 5;
    let mut parts = None;
    let running = start(|ui| {
        let (amount, tip, is_on) = (ui.state(100), ui.state(10), ui.state(false));
        // Nothing is read while the interface is built.
        let share = amount.map(move |n| n + if is_on.get_if(*n > 100) { tip.get() } else { 0 });
        let label = ui.label().text(share.map(|n| n.to_string()));
        ui.window().child(label);
        parts = Some(share);
        move || {
            is_on.set(true);
            amount.update(|n| *n += 1);
        }
    });
    assert_eq!(*running.errors.borrow(), []);
    for _ in 0..3 {
        running.click();
    }
    assert_eq!(parts.unwrap().get(), 113);
    let errors = running.errors.borrow();
    let [error] = &errors[..] else {
        panic!("{errors:?}");
    };
    assert_eq!(error.location.line(), line);
    assert!(matches!(error.source, UsageError::UnnamedInput(_)));
}

#[test]
fn a_signal_in_a_row_is_told_of_once_for_all_rows() {
    let line = line!() + 5;
    let running = start(|ui| {
        let (names, unit) = (names(ui), ui.state("kB".to_owned()));
        let list = ui.list().records(names, move |name: Signal<String>| {
            ui.label()
                .text(name.map(move |name| format!("{name} {}", unit.get())))
        });
        ui.window().child(list);
        move || names.put("Cleo".to_owned())
    });
    running.click();
    let errors = running.errors.borrow();
    let [error] = &errors[..] else {
        panic!("{errors:?}");
    };
    assert_eq!(told(line, error), ("Signal.map".into(), 0, STATE.into()));
}

/// So that a function reads nothing before.
trait GetIf {
    fn get_if(&self, reads: bool) -> bool;
}

impl GetIf for State<bool> {
    fn get_if(&self, reads: bool) -> bool {
        reads && self.get()
    }
}

#[test]
fn everything_that_does_not_compute_a_signal_reads_what_it_likes() {
    let seen: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&seen);
    let running = start(move |ui| {
        let (names, unit) = (names(ui), ui.state("kB".to_owned()));
        let upper = unit.map(|unit| unit.to_uppercase());
        let see = move |what: &str| {
            let text = format!("{what} {}{}{}", unit.get(), upper.get(), names.all().len());
            log.borrow_mut().push(text);
        };
        // While the interface is built.
        see("build");
        let (row, cells, follow, sent) = (see.clone(), see.clone(), see.clone(), see.clone());
        ui.window()
            .child(ui.list().records(names, move |name: Signal<String>| {
                row("row");
                let _ = name.get();
                ui.label().text(name)
            }));
        let table = ui.table().child(ui.table_column().text("Name"));
        ui.window().child(table.records(names, move |name| {
            cells("cells");
            [name.clone()]
        }));
        let shown = ui.state(0);
        ui.window()
            .child(ui.native_host().follow(shown, move |_| follow("follow")));
        let sender = ui.sender(move |()| sent("sent"));
        move || {
            see("handler");
            sender.send(()).unwrap();
            names.sort_by(|a, b| {
                see("order");
                b.cmp(a)
            });
            // A function that computes, called from here.
            assert_eq!(unit.map(|unit| unit.len()).get(), 2);
        }
    });
    running.click();
    assert_eq!(*running.errors.borrow(), []);
    for what in [
        "build", "row", "cells", "follow", "handler", "sent", "order",
    ] {
        let text = format!("{what} kBKB2");
        assert!(seen.borrow().contains(&text), "{text}: {:?}", seen.borrow());
    }
}

#[test]
fn a_change_within_a_function_is_one_error() {
    let line = line!();
    let told = errors(line, |ui| {
        let (a, b) = (ui.state(1), ui.state(2));
        let _ = a.map(move |_| b.update(|b| *b += 1));
    });
    let text = UsageError::Recomputing.to_string();
    assert_eq!(told, one("State.update", 3, &text));
}

#[test]
fn a_function_that_panics_leaves_no_trace() {
    let told = errors(line!(), |ui| {
        let (a, b) = (ui.state(1), ui.state(2));
        let compute = move || a.map(|_| -> i32 { panic!("on purpose") });
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(compute));
        assert!(failed.is_err());
        assert_eq!(b.get(), 2);
    });
    assert_eq!(told, []);
}
