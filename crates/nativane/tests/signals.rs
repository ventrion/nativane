//! The typed signals through their public interface.

#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::headless::Headless;
use nativane::untyped::{Application, WidgetKind};
use nativane::{App, Column, Error, Signal, State, TurnError, Ui, UsageError, Window};

#[path = "signals/follow.rs"]
mod follow;
mod printed;
#[path = "signals/random.rs"]
mod random;

/// A shared log of what was seen.
type Log<T> = Rc<RefCell<Vec<T>>>;

/// A running application whose window has an empty column.
struct Harness {
    ui: Ui,
    app: Application,
    headless: Headless,
    window: Window,
    column: Column,
    errors: Log<Error>,
}

impl Harness {
    fn new() -> Harness {
        let errors: Log<Error> = Rc::default();
        let log = Rc::clone(&errors);
        let mut parts = None;
        let (app, headless) = App::new("dev.nativane.Test")
            .on_error(move |error| log.borrow_mut().push(error.clone()))
            .start_headless(|ui| {
                let column = ui.column();
                parts = Some((ui, ui.window().child(column), column));
            })
            .unwrap();
        let (ui, window, column) = parts.unwrap();
        let harness = Harness {
            ui,
            app,
            headless,
            window,
            column,
            errors,
        };
        harness.turn();
        harness
    }

    /// Runs the turns that were requested, which have to settle.
    fn turn(&self) {
        self.headless.run().unwrap();
    }

    /// Runs `apply` with the value whenever it has changed, as long as the
    /// window is there.
    fn effect<T: Clone + PartialEq + 'static>(
        &self,
        signal: &Signal<T>,
        mut apply: impl FnMut(T) + 'static,
    ) {
        let node = self.window.node_id().unwrap();
        let (id, signal) = (signal.signal_id().unwrap(), signal.clone());
        self.app
            .create_effect(node, &[id], move |_| apply(signal.get()))
            .unwrap();
    }

    /// The errors since the last call, without the place, which is in this
    /// file or a module of it.
    fn errors(&self) -> Vec<String> {
        let errors = self.errors.take();
        let texts = errors.iter().map(|error| {
            let file = error.location.file();
            assert!(file.starts_with(file!().trim_end_matches(".rs")), "{file}");
            format!("{}.{}: {}", error.receiver, error.method, error.source)
        });
        texts.collect()
    }
}

#[test]
fn an_effect_never_sees_old_and_new_state_at_once() {
    let harness = Harness::new();
    let source = harness.ui.state(1);
    let left = source.map(|n| n * 10);
    let right = source.map(|n| n * 100);
    let both = left.combine(&right, |a, b| (*a, *b));
    let seen: Log<(i32, i32)> = Rc::default();
    let log = Rc::clone(&seen);
    harness.effect(&both, move |pair| log.borrow_mut().push(pair));
    harness.turn();
    source.set(2);
    harness.turn();
    assert_eq!(*seen.borrow(), [(10, 100), (20, 200)]);
}

#[test]
fn an_equal_value_does_nothing_and_stops_the_propagation() {
    let harness = Harness::new();
    let source = harness.ui.state(1);
    let runs = Rc::new(Cell::new(0));
    let count = Rc::clone(&runs);
    let parity = source.map(|n| n % 2);
    harness.effect(&parity, move |_| count.set(count.get() + 1));
    harness.turn();

    source.set(1);
    assert!(!harness.app.is_turn_requested());
    source.set(3);
    harness.turn();
    assert_eq!(runs.get(), 1);
}

#[test]
fn reading_is_current_and_computes_once() {
    let harness = Harness::new();
    let source = harness.ui.state(1);
    let runs = Rc::new(Cell::new(0));
    let count = Rc::clone(&runs);
    let double = source.map(move |n| {
        count.set(count.get() + 1);
        n * 2
    });
    let more = double.map(|n| n + 1);
    assert_eq!(runs.get(), 1);
    source.set(5);
    assert_eq!(more.get(), 11);
    assert_eq!(double.get(), 10);
    harness.turn();
    assert_eq!(runs.get(), 2);
}

#[test]
fn an_effect_that_sets_its_source_settles_or_ends_with_the_error() {
    let harness = Harness::new();
    let source = harness.ui.state(0);
    let limit = Rc::new(Cell::new(10));
    let end = Rc::clone(&limit);
    harness.effect(&source, move |n| source.set((n + 1).min(end.get())));
    harness.turn();
    assert_eq!(source.get(), 10);
    limit.set(i32::MAX);
    source.set(20);
    assert_eq!(harness.app.run_turn(), Err(TurnError::Unsettled));
}

#[test]
fn a_signal_lives_as_long_as_it_is_needed() {
    let harness = Harness::new();
    let marker = Rc::new(());
    let source = harness.ui.state(1);
    let held = Rc::clone(&marker);
    let derived = source.map(move |n| {
        let _ = &held;
        *n
    });
    let label = harness.ui.label().grow(&derived);
    harness.column.child(label);
    let held = Rc::clone(&marker);
    // The effect holds a handle to what it depends on: no cycle, because the
    // node ends both.
    harness.effect(&derived, move |_| {
        let _ = &held;
    });
    drop(derived);
    source.set(2);
    harness.turn();
    assert_eq!(Rc::strong_count(&marker), 3);
    harness
        .app
        .destroy(harness.window.node_id().unwrap())
        .unwrap();
    assert_eq!(Rc::strong_count(&marker), 1);
}

#[test]
fn signals_do_not_keep_the_application_alive() {
    let harness = Harness::new();
    let source = harness.ui.state(1);
    let marker = Rc::new(());
    let held = Rc::clone(&marker);
    let derived = source.map(move |n| {
        let _ = (source, &held);
        *n
    });
    let held = Rc::clone(&marker);
    harness.effect(&derived, move |_| {
        let _ = &held;
    });
    let Harness { ui, app, .. } = harness;
    drop(app);
    assert!(ui.application().is_none());
    assert_eq!(Rc::strong_count(&marker), 1);
    assert_eq!((source.get(), derived.get()), (1, 1));
}

/// Each wrong call is one error, however much is done with what it returns.
#[test]
fn signals_of_an_application_that_has_ended_stay_as_they_are() {
    const NAME: &str = "signals_of_an_application_that_has_ended_stay_as_they_are";
    // The error handler is gone too.
    let printed = printed::printed_by(NAME, || {
        let Harness {
            ui, column, app, ..
        } = Harness::new();
        let source = ui.state(1);
        drop(app);

        source.set(2);
        source.update(|n| *n += 1);
        assert_eq!(source.get(), 1);

        let runs = Rc::new(Cell::new(0));
        let count = Rc::clone(&runs);
        let next = source.map(move |n| {
            count.set(count.get() + 1);
            n + 1
        });
        assert_eq!(next.signal_id(), None);
        let last = next.map(|n| n * 10).combine(&source, |a, b| a + b);
        assert_eq!((next.get(), last.get(), runs.get()), (2, 21, 1));

        let late = ui.state(5);
        late.set(6);
        late.update(|n| *n += 1);
        assert_eq!(late.map(|n| n + 1).get(), 6);
        column.gap(late);
    });
    let gone = UsageError::ApplicationGone;
    let calls = ["State.set", "State.update", "Signal.map", "Ui.state"];
    assert_eq!(printed, calls.map(|call| format!("{call}: {gone}")));
}

/// Otherwise each change of the state would take longer than the last one.
#[test]
fn rows_that_come_and_go_leave_nothing_behind_that_follows_a_state() {
    let harness = Harness::new();
    let (ui, column) = (harness.ui, harness.column);
    let selected = ui.state(0);
    let runs = Rc::new(Cell::new(0));
    let add_rows = || {
        for row in 0..10 {
            let own = ui.state(row);
            let count = Rc::clone(&runs);
            let is_selected = selected.combine(&own, move |selected, own| {
                count.set(count.get() + 1);
                selected == own
            });
            let mark = is_selected.map(|is_selected| if *is_selected { "*" } else { "" });
            let button = ui.button().text(mark).enabled(&is_selected);
            column.child(button.on_click(move || selected.set(i32::from(is_selected.get()))));
        }
        harness.turn();
    };
    for _ in 0..5 {
        add_rows();
        column.clear();
        harness.turn();
    }
    assert_eq!(Rc::strong_count(&runs), 1);
    runs.set(0);
    selected.set(1);
    assert!(!harness.app.is_turn_requested(), "nothing follows it");
    add_rows();
    runs.set(0);
    selected.set(2);
    harness.turn();
    assert_eq!(runs.get(), 10);
}

#[test]
fn a_derived_closure_sets_nothing() {
    let harness = Harness::new();
    let [source, other] = [1, 1].map(|n| harness.ui.state(n));
    let line = line!() + 2;
    let derived = source.map(move |n| {
        other.set(n + 10);
        other.update(|value| *value += 1);
        *n
    });
    // The handler hears of them in the next turn, see `handler.rs`.
    assert_eq!(harness.errors(), [""; 0]);
    harness.turn();
    let lines: Vec<_> = harness
        .errors
        .borrow()
        .iter()
        .map(|e| e.location.line())
        .collect();
    assert_eq!(lines, [line, line + 1]);
    let refused = UsageError::Recomputing;
    let expected = ["State.set", "State.update"].map(|call| format!("{call}: {refused}"));
    assert_eq!(harness.errors(), expected);
    source.set(2);
    assert_eq!((derived.get(), other.get()), (2, 1));
    harness.turn();
    assert_eq!(harness.errors(), expected);
    other.set(5);
    assert_eq!(other.get(), 5);
    assert_eq!(harness.errors(), [""; 0]);
}

#[test]
fn signals_of_two_applications_are_not_combined() {
    let [first, second] = [(); 2].map(|()| Harness::new());
    let (a, b) = (first.ui.state(1), second.ui.state(2));
    let line = line!() + 1;
    let sum = a.combine(&b.map(|b| b * 10), move |_, b| a.get() + b);
    assert_eq!(first.errors.borrow()[0].location.line(), line);
    let message = UsageError::OtherApplication;
    assert_eq!(first.errors(), [format!("Signal.combine: {message}")]);

    // It has the value of that moment, and can be used.
    let double = sum.map(|n| n * 2);
    first.column.gap(&double);
    first.turn();
    assert_eq!((sum.get(), double.get()), (21, 42));
    a.set(5);
    b.set(5);
    first.turn();
    second.turn();
    assert_eq!((sum.get(), double.get()), (21, 42));
    assert_eq!((first.errors(), second.errors()), (vec![], vec![]));
}

#[test]
fn a_signal_of_an_ended_application_and_one_of_another_are_one_error() {
    const NAME: &str = "a_signal_of_an_ended_application_and_one_of_another_are_one_error";
    let printed = printed::printed_by(NAME, || {
        let [first, second] = [(); 2].map(|()| Harness::new());
        let (a, b) = (first.ui.state(1), second.ui.state(2));
        let Harness { app, .. } = first;
        drop(app);
        assert_eq!(a.combine(&b, |a, b| a + b).get(), 3);
    });
    let message = UsageError::OtherApplication;
    assert_eq!(printed, [format!("Signal.combine: {message}")]);
}

thread_local! {
    /// What the drop of a value and its comparison use.
    static PROBE: RefCell<Option<State<i32>>> = const { RefCell::new(None) };
}

#[test]
fn values_are_compared_cloned_and_dropped_with_nothing_borrowed() {
    let harness = Harness::new();
    PROBE.set(Some(harness.ui.state(0)));
    let drops = Rc::new(Cell::new(0));
    let value = |number| Probe {
        number,
        app: harness.app.clone(),
        drops: Rc::clone(&drops),
    };
    let source = harness.ui.state(value(1));
    let derived = source.map(Probe::clone);
    harness.effect(&derived, |_| {});
    harness.turn();

    let before = drops.get();
    source.set(value(1));
    assert!(drops.get() > before, "the equal value is dropped");
    source.set(value(2));
    assert_eq!(derived.get().number, 2);
    source.update(|probe| probe.number = 3);
    harness.turn();
    drop(derived);
    harness
        .app
        .destroy(harness.window.node_id().unwrap())
        .unwrap();
    PROBE.set(None);
    // The clone in the function of `derived` changes and reads a state, which it may not.
    let expected = [
        format!("Signal.map: {}", UsageError::UnnamedInput("signal")),
        format!("State.update: {}", UsageError::Recomputing),
    ];
    assert!(
        harness
            .errors()
            .iter()
            .all(|error| expected.contains(error))
    );
}

/// A value whose `PartialEq`, `Clone` and `Drop` use signals and the tree.
struct Probe {
    number: i32,
    app: Application,
    drops: Rc<Cell<usize>>,
}

impl Probe {
    fn disturb(&self) {
        let node = self.app.create(WidgetKind::Label).unwrap();
        self.app.destroy(node).unwrap();
        let Some(probe) = PROBE.with_borrow(|probe| *probe) else {
            return;
        };
        // Refused while a derived signal is computed.
        probe.update(|n| *n += 1);
        let next = probe.map(|n| *n);
        assert_eq!(next.get(), probe.get());
    }
}

impl PartialEq for Probe {
    fn eq(&self, other: &Probe) -> bool {
        self.disturb();
        self.number == other.number
    }
}

impl Clone for Probe {
    fn clone(&self) -> Probe {
        self.disturb();
        Probe {
            number: self.number,
            app: self.app.clone(),
            drops: Rc::clone(&self.drops),
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.disturb();
        self.drops.set(self.drops.get() + 1);
    }
}
