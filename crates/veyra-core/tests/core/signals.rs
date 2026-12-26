//! The signal graph without values: the host's side is kept in cells here.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use veyra_core::{
    ActionError, Application, BindingId, NodeId, PropertyId, SignalId, TurnError, UsageError,
    Value, WidgetKind,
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

fn counting_binding(app: &Application, node: NodeId, deps: &[SignalId], runs: &Count) -> BindingId {
    let runs = Rc::clone(runs);
    app.bind(node, deps, move |_| bump(&runs)).unwrap()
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
    app.bind(window, &[bottom, left, source], move |_| {
        ran.borrow_mut().push("bind");
    })
    .unwrap();
    harness.turn();
    log.borrow_mut().clear();

    app.source_changed(source).unwrap();
    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!(*log.borrow(), ["left", "right", "bottom", "bind"]);
}

#[test]
fn an_unchanged_derived_signal_stops_the_propagation() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let [first, second, third]: [Count; 3] = Default::default();
    let same = derived(app, &[source], false, &first);
    let after = derived(app, &[same], true, &second);
    counting_binding(app, window, &[after], &third);
    harness.turn();

    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!((first.get(), second.get(), third.get()), (2, 1, 1));
}

#[test]
fn a_binding_that_changes_a_source_settles_in_the_same_turn() {
    let harness = Harness::new();
    let (app, (_, column)) = (&harness.app, harness.window());
    let label = harness.child(column, WidgetKind::Label);
    let source = app.create_source().unwrap();
    let value = Rc::new(Cell::new(0));
    let read = Rc::clone(&value);
    app.bind(label, &[source], move |app| {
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
    let binding = app
        .bind(window, &[source], move |app| {
            bump(&count);
            app.source_changed(source).unwrap();
        })
        .unwrap();
    harness.platform.take_turn_requests();
    assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
    assert_eq!(runs.get(), 100);
    assert_eq!(harness.platform.take_turn_requests(), 0);
    assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
    app.release_binding(binding).unwrap();
    harness.turn();
}

#[test]
fn an_endless_chain_of_new_bindings_ends_too() {
    fn again(app: &Application, node: NodeId, source: SignalId) {
        app.bind(node, &[source], move |app| {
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
fn a_binding_that_is_created_by_a_binding_runs_before_its_node_is_sent() {
    let harness = Harness::new();
    let (app, (window, column)) = (&harness.app, harness.window());
    let source = app.create_source().unwrap();
    let label = Rc::new(Cell::new(None));
    let created = Rc::clone(&label);
    app.bind(window, &[source], move |app| {
        let node = app.create(WidgetKind::Label).unwrap();
        app.append(column, node).unwrap();
        app.bind(node, &[source], move |app| {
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
    counting_binding(app, window, &[source], &Count::default());
    assert_eq!(harness.platform.take_turn_requests(), 1);
    assert_eq!(
        app.perform(window, &veyra_core::Action::Click),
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
    counting_binding(app, window, &[b], &ran);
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
    assert_eq!(app.bind(window, &[gone], |_| {}).map(drop), stale);

    let next = derived(app, &[source], true, &Count::default());
    assert_eq!(app.source_changed(next), Err(UsageError::NotASource(next)));

    let binding = app.bind(column, &[source], |_| {}).unwrap();
    app.destroy(column).unwrap();
    assert_eq!(
        app.release_binding(binding),
        Err(UsageError::StaleBinding(binding))
    );
    assert_eq!(
        app.bind(column, &[source], |_| {}).map(drop),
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
    let binding = counting_binding(app, window, &[next], &ran);
    app.release_signal(next).unwrap();
    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!((computed.get(), ran.get()), (2, 1));
    assert_eq!(Rc::strong_count(&computed), 2);
    app.release_binding(binding).unwrap();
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
        app.bind(node, &[next], |_| {}).unwrap();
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

fn guarded_binding(
    app: &Application,
    node: NodeId,
    deps: &[SignalId],
    drops: &Count,
) -> Option<BindingId> {
    let guard = guard(app, drops);
    app.bind(node, deps, move |_| {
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
    assert_eq!(guarded_binding(app, window, &[gone], &drops), None);
    assert_eq!(drops.get(), 2);

    // A released chain that a binding holds.
    let first = guarded_derived(app, &[source], &drops).unwrap();
    let second = guarded_derived(app, &[first], &drops).unwrap();
    let binding = guarded_binding(app, window, &[second], &drops).unwrap();
    app.release_signal(first).unwrap();
    app.release_signal(second).unwrap();
    assert_eq!(drops.get(), 2);
    app.release_binding(binding).unwrap();
    assert_eq!(drops.get(), 5);

    // Released by the handle, then by the destruction of a node.
    let third = guarded_derived(app, &[source], &drops).unwrap();
    app.release_signal(third).unwrap();
    assert_eq!(drops.get(), 6);
    let fourth = guarded_derived(app, &[source], &drops).unwrap();
    guarded_binding(app, column, &[fourth], &drops).unwrap();
    app.release_signal(fourth).unwrap();
    app.destroy(window).unwrap();
    assert_eq!(drops.get(), 8);

    // With the application.
    let (window, _) = harness.window();
    guarded_binding(app, window, &[source], &drops).unwrap();
    guarded_derived(app, &[source], &drops).unwrap();
    drop(harness);
    assert_eq!(drops.get(), 10);
}

#[test]
fn a_binding_that_ends_itself_is_dropped_after_it_returns() {
    for destroys in [false, true] {
        let harness = Harness::new();
        let (app, (window, _)) = (&harness.app, harness.window());
        let drops = Count::default();
        let source = app.create_source().unwrap();
        let this = Rc::new(Cell::new(None::<BindingId>));
        let (me, seen, guard) = (Rc::clone(&this), Rc::clone(&drops), guard(app, &drops));
        let binding = app.bind(window, &[source], move |app| {
            let _ = &guard;
            if destroys {
                app.destroy(window).unwrap();
            } else {
                app.release_binding(me.get().unwrap()).unwrap();
            }
            assert_eq!(seen.get(), 0, "dropped while it runs");
        });
        this.set(Some(binding.unwrap()));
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

/// A recomputation may change what has been recomputed already. Nothing may
/// then see the new state of one signal and the old state of another.
#[test]
fn a_recomputation_that_changes_a_source() {
    let harness = Harness::new();
    let (app, (window, _)) = (&harness.app, harness.window());
    let [source, other]: [SignalId; 2] = std::array::from_fn(|_| app.create_source().unwrap());
    let [copies, ran]: [Count; 2] = Default::default();
    let copy = derived(app, &[other], true, &copies);
    let writes = Rc::new(Cell::new(false));
    let write = Rc::clone(&writes);
    let writer = app
        .create_derived(&[source], move |app| {
            if write.replace(false) {
                app.source_changed(other).unwrap();
            }
            true
        })
        .unwrap();
    counting_binding(app, window, &[copy, writer], &ran);
    harness.turn();

    writes.set(true);
    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!((copies.get(), ran.get()), (2, 2));
}
