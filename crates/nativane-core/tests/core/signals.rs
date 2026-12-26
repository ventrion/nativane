//! The signal graph without values: the host's side is kept in cells here.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane_core::{
    ActionError, Application, EffectId, NodeId, PropertyId, SignalId, TurnError, UsageError, Value,
    WidgetKind,
};

use crate::recording::Harness;

/// A number that counts how often it happened.
type Count = Rc<Cell<usize>>;

fn bump(count: &Count) {
    count.set(count.get() + 1);
}

/// A derived signal that always reports a change, or never.
fn derived(app: &Application, deps: &[SignalId], changes: bool, runs: &Count) -> SignalId {
    let runs = Rc::clone(runs);
    let recompute = move |_: &Application| {
        bump(&runs);
        changes
    };
    app.create_derived(deps, recompute).unwrap()
}

fn counting_effect(app: &Application, node: NodeId, deps: &[SignalId], runs: &Count) -> EffectId {
    let runs = Rc::clone(runs);
    app.create_effect(node, deps, move |_| bump(&runs)).unwrap()
}

#[test]
fn a_diamond_is_recomputed_once_in_dependency_order() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let node = |name: &'static str, deps: &[SignalId]| {
        let log = Rc::clone(&log);
        app.create_derived(deps, move |_| {
            log.borrow_mut().push(name);
            true
        })
        .unwrap()
    };
    let left = node("left", &[source]);
    let right = node("right", &[source]);
    let bottom = node("bottom", &[left, right]);
    let ran = Rc::clone(&log);
    app.create_effect(window, &[bottom, left, source], move |_| {
        ran.borrow_mut().push("effect");
    })
    .unwrap();
    harness.turn();
    log.borrow_mut().clear();

    app.source_changed(source).unwrap();
    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!(*log.borrow(), ["left", "right", "bottom", "effect"]);
}

#[test]
fn an_unchanged_derived_signal_stops_the_propagation() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let [first, second, third]: [Count; 3] = Default::default();
    let same = derived(app, &[source], false, &first);
    let after = derived(app, &[same], true, &second);
    counting_effect(app, window, &[after], &third);
    harness.turn();

    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!((first.get(), second.get(), third.get()), (2, 1, 1));
}

#[test]
fn an_effect_that_changes_a_source_settles_in_the_same_turn() {
    let harness = Harness::new();
    let (app, (_, column)) = (&harness.app, harness.window());
    let label = harness.child(column, WidgetKind::Label);
    let source = app.create_source().unwrap();
    let value = Rc::new(Cell::new(0));
    let read = Rc::clone(&value);
    app.create_effect(label, &[source], move |app| {
        let number = read.get();
        app.set(label, PropertyId::Text, number.to_string())
            .unwrap();
        if number < 3 {
            read.set(number + 1);
            app.source_changed(source).unwrap();
        }
    })
    .unwrap();
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), Value::from("3"));
}

#[test]
fn an_endless_chain_ends_with_the_error_of_the_turn() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let runs = Count::default();
    let count = Rc::clone(&runs);
    let effect = app
        .create_effect(window, &[source], move |app| {
            bump(&count);
            app.source_changed(source).unwrap();
        })
        .unwrap();
    harness.platform.take_turn_requests();
    assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
    assert_eq!(runs.get(), 100);
    assert_eq!(harness.platform.take_turn_requests(), 0);
    assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
    app.release_effect(effect).unwrap();
    harness.turn();
}

#[test]
fn an_endless_chain_of_new_effects_ends_too() {
    fn again(app: &Application, node: NodeId, source: SignalId) {
        app.create_effect(node, &[source], move |app| {
            app.set(node, PropertyId::Title, "more").unwrap();
            again(app, node, source);
        })
        .unwrap();
    }
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    again(app, window, app.create_source().unwrap());
    assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
    harness.check_mirror();
}

#[test]
fn an_effect_that_is_created_by_an_effect_runs_before_its_node_is_sent() {
    let harness = Harness::new();
    let (app, (window, column)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let label = Rc::new(Cell::new(None));
    let created = Rc::clone(&label);
    app.create_effect(window, &[source], move |app| {
        let node = app.create(WidgetKind::Label).unwrap();
        app.append(column, node).unwrap();
        app.create_effect(node, &[source], move |app| {
            app.set(node, PropertyId::Text, "first").unwrap();
        })
        .unwrap();
        created.set(Some(node));
    })
    .unwrap();
    app.run_turn().unwrap();
    let batches = harness.platform.take_batches();
    assert_eq!(batches.len(), 1, "{batches:?}");
    let node = label.get().unwrap();
    assert_eq!(harness.value(node, PropertyId::Text), Value::from("first"));
}

#[test]
fn a_change_outside_a_turn_requests_one() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    harness.platform.take_turn_requests();
    app.source_changed(source).unwrap();
    assert_eq!(harness.platform.take_turn_requests(), 0, "nothing to do");
    counting_effect(app, window, &[source], &Count::default());
    assert_eq!(harness.platform.take_turn_requests(), 1);
    assert_eq!(
        app.perform(window, &nativane_core::Action::Click),
        Err(ActionError::NotReady)
    );
    harness.turn();
    app.source_changed(source).unwrap();
    assert_eq!(harness.platform.take_turn_requests(), 1);
}

#[test]
fn a_refreshed_signal_is_not_recomputed_again() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let [first, second, ran]: [Count; 3] = Default::default();
    let a = derived(app, &[source], true, &first);
    let b = derived(app, &[a], true, &second);
    counting_effect(app, window, &[b], &ran);
    harness.turn();

    app.source_changed(source).unwrap();
    app.refresh(b).unwrap();
    app.refresh(b).unwrap();
    assert_eq!((first.get(), second.get(), ran.get()), (2, 2, 1));
    harness.turn();
    assert_eq!((first.get(), second.get(), ran.get()), (2, 2, 2));
}

#[test]
fn a_long_chain_does_not_overflow_the_stack() {
    let harness = Harness::new();
    let app = &harness.app;
    let source = app.create_source().unwrap();
    let runs = Count::default();
    let mut last = source;
    for _ in 0..10_000 {
        last = derived(app, &[last], true, &runs);
    }
    app.source_changed(source).unwrap();
    app.refresh(last).unwrap();
    assert_eq!(runs.get(), 20_000);
    app.release_signal(source).unwrap();
}

#[test]
fn stale_handles_are_errors() {
    let harness = Harness::new();
    let (app, (window, column)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let gone = app.create_source().unwrap();
    app.release_signal(gone).unwrap();
    let stale = Err(UsageError::StaleSignal(gone));
    assert_eq!(app.release_signal(gone), stale);
    assert_eq!(app.refresh(gone), stale);
    assert_eq!(app.source_changed(gone), stale);
    assert_eq!(app.create_derived(&[gone], |_| true).map(drop), stale);
    assert_eq!(app.create_effect(window, &[gone], |_| {}).map(drop), stale);

    let next = derived(app, &[source], true, &Count::default());
    assert_eq!(app.source_changed(next), Err(UsageError::NotASource(next)));

    let effect = app.create_effect(column, &[source], |_| {}).unwrap();
    app.destroy(column).unwrap();
    assert_eq!(
        app.release_effect(effect),
        Err(UsageError::StaleEffect(effect))
    );
    assert_eq!(
        app.create_effect(column, &[source], |_| {}).map(drop),
        Err(UsageError::StaleNode(column))
    );
    harness.turn();
}

#[test]
fn a_released_signal_lives_while_something_depends_on_it() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let [computed, ran]: [Count; 2] = Default::default();
    let next = derived(app, &[source], true, &computed);
    let effect = counting_effect(app, window, &[next], &ran);
    app.release_signal(next).unwrap();
    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!((computed.get(), ran.get()), (2, 1));
    assert_eq!(Rc::strong_count(&computed), 2);
    app.release_effect(effect).unwrap();
    assert_eq!(Rc::strong_count(&computed), 1);
    assert_eq!(Rc::strong_count(&ran), 1);
}

/// Runs a closure when it is dropped.
struct AtDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for AtDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Something for a callback to capture whose `Drop` changes the tree and the
/// graph, which fails if either is borrowed.
fn guard(app: &Application, drops: &Count) -> impl Sized + use<> {
    let (app, drops) = (app.downgrade(), Rc::clone(drops));
    AtDrop(move || {
        bump(&drops);
        let Some(app) = app.upgrade() else {
            return;
        };
        let node = app.create(WidgetKind::Window).unwrap();
        let source = app.create_source().unwrap();
        let next = app.create_derived(&[source], |_| true).unwrap();
        app.create_effect(node, &[next], |_| {}).unwrap();
        app.source_changed(source).unwrap();
        app.release_signal(source).unwrap();
        app.release_signal(next).unwrap();
        app.destroy(node).unwrap();
    })
}

fn guarded_derived(app: &Application, deps: &[SignalId], drops: &Count) -> Option<SignalId> {
    let guard = guard(app, drops);
    let recompute = move |_: &Application| {
        let _ = &guard;
        true
    };
    app.create_derived(deps, recompute).ok()
}

fn guarded_effect(
    app: &Application,
    node: NodeId,
    deps: &[SignalId],
    drops: &Count,
) -> Option<EffectId> {
    let guard = guard(app, drops);
    app.create_effect(node, deps, move |_| {
        let _ = &guard;
    })
    .ok()
}

#[test]
fn every_callback_is_dropped_with_nothing_borrowed() {
    let harness = Harness::new();
    let (app, (window, column)) = (&harness.app, harness.window());
    let drops = Count::default();
    let source = app.create_source().unwrap();
    let gone = app.create_source().unwrap();
    app.release_signal(gone).unwrap();

    // Refused.
    assert_eq!(guarded_derived(app, &[gone], &drops), None);
    assert_eq!(guarded_effect(app, window, &[gone], &drops), None);
    assert_eq!(drops.get(), 2);

    // A released chain that an effect holds.
    let first = guarded_derived(app, &[source], &drops).unwrap();
    let second = guarded_derived(app, &[first], &drops).unwrap();
    let effect = guarded_effect(app, window, &[second], &drops).unwrap();
    app.release_signal(first).unwrap();
    app.release_signal(second).unwrap();
    assert_eq!(drops.get(), 2);
    app.release_effect(effect).unwrap();
    assert_eq!(drops.get(), 5);

    // Released by the handle, then by the destruction of a node.
    let third = guarded_derived(app, &[source], &drops).unwrap();
    app.release_signal(third).unwrap();
    assert_eq!(drops.get(), 6);
    let fourth = guarded_derived(app, &[source], &drops).unwrap();
    guarded_effect(app, column, &[fourth], &drops).unwrap();
    app.release_signal(fourth).unwrap();
    app.destroy(window).unwrap();
    assert_eq!(drops.get(), 8);

    // With the application.
    let (window, _) = harness.window();
    guarded_effect(app, window, &[source], &drops).unwrap();
    guarded_derived(app, &[source], &drops).unwrap();
    drop(harness);
    assert_eq!(drops.get(), 10);
}

#[test]
fn an_effect_that_ends_itself_is_dropped_after_it_returns() {
    for destroys in [false, true] {
        let harness = Harness::new();
        let (app, (window, _)) = (&harness.app, harness.window());
        let drops = Count::default();
        let source = app.create_source().unwrap();
        let this = Rc::new(Cell::new(None::<EffectId>));
        let (me, seen, guard) = (Rc::clone(&this), Rc::clone(&drops), guard(app, &drops));
        let effect = app.create_effect(window, &[source], move |app| {
            let _ = &guard;
            if destroys {
                app.destroy(window).unwrap();
            } else {
                app.release_effect(me.get().unwrap()).unwrap();
            }
            assert_eq!(seen.get(), 0, "dropped while it runs");
        });
        this.set(Some(effect.unwrap()));
        app.run_turn().unwrap();
        assert_eq!(drops.get(), 1);
    }
}

#[test]
fn a_recomputation_that_releases_its_own_signal() {
    let harness = Harness::new();
    let app = &harness.app;
    let drops = Count::default();
    let source = app.create_source().unwrap();
    let this = Rc::new(Cell::new(None::<SignalId>));
    let (me, seen, guard) = (Rc::clone(&this), Rc::clone(&drops), guard(app, &drops));
    let signal = app
        .create_derived(&[source], move |app| {
            let _ = &guard;
            if let Some(me) = me.get() {
                app.release_signal(me).unwrap();
                assert_eq!(seen.get(), 0, "dropped while it runs");
            }
            true
        })
        .unwrap();
    this.set(Some(signal));
    app.source_changed(source).unwrap();
    app.run_turn().unwrap();
    assert_eq!(drops.get(), 1);
}

#[test]
fn a_recomputation_changes_no_source() {
    let harness = Harness::new();
    let app = &harness.app;
    let [source, other]: [SignalId; 2] = std::array::from_fn(|_| app.create_source().unwrap());
    let results = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&results);
    let outer = app
        .create_derived(&[source], move |app| {
            // Nested: the refusal lasts until the outer one has returned.
            let inner = app.create_derived(&[source], move |app| {
                assert_eq!(app.source_changed(other), Err(UsageError::Recomputing));
                true
            });
            app.release_signal(inner.unwrap()).unwrap();
            log.borrow_mut().push(app.source_changed(other));
            assert_eq!(app.run_turn(), Err(TurnError::Reentrant));
            true
        })
        .unwrap();
    assert_eq!(*results.borrow(), [Err(UsageError::Recomputing)]);
    app.source_changed(other).unwrap();
    app.release_signal(outer).unwrap();
}

/// Whether the closure panicked.
fn panics(run: impl FnOnce()) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_err()
}

#[test]
fn a_recomputation_that_panicked_is_repeated() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let fails = Rc::new(Cell::new(false));
    let [computed, ran]: [Count; 2] = Default::default();
    let (fail, count) = (Rc::clone(&fails), Rc::clone(&computed));
    let first = app
        .create_derived(&[source], move |_| {
            assert!(!fail.replace(false), "as the test wants");
            bump(&count);
            true
        })
        .unwrap();
    let next = derived(app, &[first], true, &Count::default());
    counting_effect(app, window, &[next], &ran);
    harness.turn();

    fails.set(true);
    app.source_changed(source).unwrap();
    assert!(panics(|| app.refresh(next).unwrap()));
    // The refusal has ended with the panic.
    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!((computed.get(), ran.get()), (2, 2));

    fails.set(true);
    app.source_changed(source).unwrap();
    assert!(panics(|| drop(app.run_turn())));
    harness.turn();
    assert_eq!((computed.get(), ran.get()), (3, 3));
}

#[test]
fn a_first_computation_that_panics_creates_no_signal() {
    let harness = Harness::new();
    let app = &harness.app;
    let source = app.create_source().unwrap();
    let marker = Rc::new(());
    let held = Rc::clone(&marker);
    assert!(panics(|| {
        let _ = app.create_derived(&[source], move |_| {
            let _ = &held;
            panic!("as the test wants")
        });
    }));
    assert_eq!(Rc::strong_count(&marker), 1);
    app.source_changed(source).unwrap();
}

#[test]
fn an_effect_that_panicked_waits_for_the_next_change() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let [failed, ran]: [Count; 2] = Default::default();
    let count = Rc::clone(&failed);
    app.create_effect(window, &[source], move |_| {
        bump(&count);
        panic!("as the test wants");
    })
    .unwrap();
    counting_effect(app, window, &[source], &ran);
    assert!(panics(|| drop(app.run_turn())));
    assert_eq!((failed.get(), ran.get()), (1, 0));
    harness.turn();
    assert_eq!((failed.get(), ran.get()), (1, 1));
    app.source_changed(source).unwrap();
    assert!(panics(|| drop(app.run_turn())));
    assert_eq!(failed.get(), 2);
}

/// An effect changes what a later one of the same step reads.
#[test]
fn a_later_effect_of_the_step_sees_the_new_state_throughout() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let [source, other]: [SignalId; 2] = std::array::from_fn(|_| app.create_source().unwrap());
    let computed = Count::default();
    let both = derived(app, &[source, other], true, &computed);
    app.create_effect(window, &[source], move |app| {
        app.source_changed(other).unwrap();
    })
    .unwrap();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (log, count) = (Rc::clone(&seen), Rc::clone(&computed));
    app.create_effect(window, &[both, other], move |_| {
        log.borrow_mut().push(count.get());
    })
    .unwrap();
    harness.turn();
    // At creation, and again after the first effect has changed `other`.
    assert_eq!(*seen.borrow(), [2]);
}
