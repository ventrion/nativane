//! The typed signals through their public interface.

#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane::core::{Application, PropertyId, Value};
use nativane::{State, TurnError, UsageError, WidgetKind};

use crate::recording::Harness;

#[path = "../../nativane-core/tests/core/recording.rs"]
#[allow(dead_code)]
mod recording;

#[path = "signals/random.rs"]
mod random;

/// A shared log of what was seen.
type Log<T> = Rc<RefCell<Vec<T>>>;

#[test]
fn a_property_follows_a_signal() {
    let harness = Harness::new();
    let (app, (_, column)) = (&harness.app, harness.window());
    let label = harness.child(column, WidgetKind::Label);
    let count = State::new(app, 1).unwrap();
    let text = count.map(|n| format!("{n} items")).unwrap();
    text.effect(label, move |app, text| {
        app.set(label, PropertyId::Text, text.as_str()).unwrap();
    })
    .unwrap();
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), "1 items".into());

    count.update(|n| *n += 1).unwrap();
    harness.turn();
    assert_eq!(
        harness.value(label, PropertyId::Text),
        Value::from("2 items")
    );
}

#[test]
fn an_effect_never_sees_old_and_new_state_at_once() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = State::new(app, 1).unwrap();
    let left = source.map(|n| n * 10).unwrap();
    let right = source.map(|n| n * 100).unwrap();
    let both = left.combine(&right, |a, b| (*a, *b)).unwrap();
    let seen: Log<(i32, i32)> = Rc::default();
    let log = Rc::clone(&seen);
    both.effect(window, move |_, pair| log.borrow_mut().push(*pair))
        .unwrap();
    harness.turn();
    source.set(2).unwrap();
    harness.turn();
    assert_eq!(*seen.borrow(), [(10, 100), (20, 200)]);
}

#[test]
fn an_equal_value_does_nothing_and_stops_the_propagation() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = State::new(app, 1).unwrap();
    let runs = Rc::new(Cell::new(0));
    let count = Rc::clone(&runs);
    let parity = source.map(|n| n % 2).unwrap();
    parity
        .effect(window, move |_, _| count.set(count.get() + 1))
        .unwrap();
    harness.turn();
    harness.platform.take_turn_requests();

    source.set(1).unwrap();
    assert_eq!(harness.platform.take_turn_requests(), 0);
    source.set(3).unwrap();
    harness.turn();
    assert_eq!(runs.get(), 1);
}

#[test]
fn reading_is_current_and_computes_once() {
    let harness = Harness::new();
    let app = &harness.app;
    let source = State::new(app, 1).unwrap();
    let runs = Rc::new(Cell::new(0));
    let count = Rc::clone(&runs);
    let double = source
        .map(move |n| {
            count.set(count.get() + 1);
            n * 2
        })
        .unwrap();
    let more = double.map(|n| n + 1).unwrap();
    assert_eq!(runs.get(), 1);
    source.set(5).unwrap();
    assert_eq!(more.get(), 11);
    assert_eq!(double.get(), 10);
    harness.turn();
    assert_eq!(runs.get(), 2);
}

#[test]
fn an_effect_that_sets_its_source_settles_or_ends_with_the_error() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = State::new(app, 0).unwrap();
    let limit = Rc::new(Cell::new(10));
    let (state, end) = (source.clone(), Rc::clone(&limit));
    source
        .effect(window, move |_, n| {
            state.set((n + 1).min(end.get())).unwrap()
        })
        .unwrap();
    harness.turn();
    assert_eq!(source.get(), 10);
    limit.set(i32::MAX);
    source.set(20).unwrap();
    assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
}

#[test]
fn a_signal_lives_as_long_as_it_is_needed() {
    let harness = Harness::new();
    let (app, (window, column)) = (&harness.app, harness.window());
    let marker = Rc::new(());
    let source = State::new(app, 1).unwrap();
    let held = Rc::clone(&marker);
    let derived = source
        .map(move |n| {
            let _ = &held;
            *n
        })
        .unwrap();
    let held = Rc::clone(&marker);
    // The effect holds a handle to what it depends on: no cycle, because the
    // node ends both.
    let again = derived.clone();
    derived
        .effect(column, move |_, _| {
            let _ = (&held, &again);
        })
        .unwrap();
    drop(derived);
    source.set(2).unwrap();
    harness.turn();
    assert_eq!(Rc::strong_count(&marker), 3);
    app.destroy(window).unwrap();
    assert_eq!(Rc::strong_count(&marker), 1);
}

#[test]
fn signals_do_not_keep_the_application_alive() {
    let harness = Harness::new();
    let (window, _) = harness.window();
    let source = State::new(&harness.app, 1).unwrap();
    let marker = Rc::new(());
    let (state, held) = (source.clone(), Rc::clone(&marker));
    let derived = source
        .map(move |n| {
            let _ = (&state, &held);
            *n
        })
        .unwrap();
    let (state, held) = (derived.clone(), Rc::clone(&marker));
    derived
        .effect(window, move |_, _| {
            let _ = (&state, &held);
        })
        .unwrap();
    drop(derived);
    let platform = Rc::clone(&harness.platform);
    drop(harness);
    assert!(platform.is_backend_dropped.get());
    assert_eq!(Rc::strong_count(&marker), 1);

    assert_eq!(source.set(2), Err(UsageError::ApplicationGone));
    assert_eq!(source.get(), 1);
    assert_eq!(
        source.map(|n| *n).map(drop),
        Err(UsageError::ApplicationGone)
    );
}

#[test]
fn a_derived_closure_sets_nothing() {
    let harness = Harness::new();
    let app = &harness.app;
    let [source, other]: [State<i32>; 2] = [1, 1].map(|n| State::new(app, n).unwrap());
    let results: Log<Result<(), UsageError>> = Rc::default();
    let (log, state) = (Rc::clone(&results), other.clone());
    let derived = source
        .map(move |n| {
            log.borrow_mut().push(state.set(n + 10));
            log.borrow_mut().push(state.update(|value| *value += 1));
            *n
        })
        .unwrap();
    assert_eq!(
        *results.borrow(),
        [const { Err(UsageError::Recomputing) }; 2]
    );
    source.set(2).unwrap();
    assert_eq!((derived.get(), other.get()), (2, 1));
    other.set(5).unwrap();
}

#[test]
fn signals_of_two_applications_are_not_combined() {
    let (first, second) = (Harness::new(), Harness::new());
    let a = State::new(&first.app, 1).unwrap();
    let b = State::new(&second.app, 2).unwrap();
    let combined = a.combine(&b, |a, b| a + b);
    assert_eq!(combined.map(drop), Err(UsageError::OtherApplication));
}

thread_local! {
    /// What the drop of a value and its comparison use.
    static PROBE: RefCell<Option<State<i32>>> = const { RefCell::new(None) };
}

#[test]
fn values_are_compared_cloned_and_dropped_with_nothing_borrowed() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    PROBE.set(Some(State::new(app, 0).unwrap()));
    let drops = Rc::new(Cell::new(0));
    let value = |number| Probe {
        number,
        app: app.clone(),
        drops: Rc::clone(&drops),
    };
    let source = State::new(app, value(1)).unwrap();
    let derived = source.map(Probe::clone).unwrap();
    derived.effect(window, |_, _| {}).unwrap();
    harness.turn();

    let before = drops.get();
    source.set(value(1)).unwrap();
    assert!(drops.get() > before, "the equal value is dropped");
    source.set(value(2)).unwrap();
    assert_eq!(derived.get().number, 2);
    source.update(|probe| probe.number = 3).unwrap();
    harness.turn();
    drop((source, derived));
    app.destroy(window).unwrap();
    PROBE.set(None);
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
        let Some(probe) = PROBE.with_borrow(Clone::clone) else {
            return;
        };
        // Refused while a derived signal is computed.
        let updated = probe.update(|n| *n += 1);
        assert!(matches!(updated, Ok(()) | Err(UsageError::Recomputing)));
        let next = probe.map(|n| *n).unwrap();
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
