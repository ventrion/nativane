//! Every place where the core drops something that belongs to the application:
//! a handler, a posted callback or the backend. What it has captured may use
//! the application in its `Drop`, so nothing may be borrowed or locked then.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nativane_core::{
    Application, ApplicationGone, EventKind, InputEvent, InputSink, NodeId, Poster, TurnError,
    UsageError, WidgetKind,
};

use crate::recording::Harness;

const CLICK: EventKind = EventKind::Click;

/// Runs a closure when it is dropped.
struct AtDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for AtDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// A button in a window, and a count of the handlers that were dropped.
struct Fixture {
    harness: Harness,
    window: NodeId,
    column: NodeId,
    button: NodeId,
    drops: Rc<Cell<usize>>,
}

impl Fixture {
    fn new() -> Fixture {
        let harness = Harness::new();
        let (window, column) = harness.window();
        let button = harness.child(column, WidgetKind::Button);
        harness.turn();
        Fixture {
            harness,
            window,
            column,
            button,
            drops: Rc::default(),
        }
    }

    /// Something to capture whose `Drop` reads and changes the tree and the
    /// queue.
    fn guard(&self) -> impl Sized + use<> {
        let (app, sink) = (self.harness.app.clone(), self.harness.platform.sink.clone());
        let drops = Rc::clone(&self.drops);
        AtDrop(move || {
            let node = app.create(WidgetKind::Button).unwrap();
            app.set_handler(node, CLICK, |_| {}).unwrap();
            sink.push(InputEvent::Click { node });
            app.destroy(node).unwrap();
            drops.set(drops.get() + 1);
        })
    }

    fn set_guarded(&self, node: NodeId, event: EventKind) -> Result<(), UsageError> {
        let guard = self.guard();
        let app = &self.harness.app;
        app.set_handler(node, event, move |_| {
            let _ = &guard;
        })
    }
}

#[test]
fn a_refused_handler() {
    let fixture = Fixture::new();
    let stale = fixture.harness.create(WidgetKind::Button);
    fixture.harness.app.destroy(stale).unwrap();
    let error = fixture.set_guarded(stale, CLICK);
    assert_eq!(error, Err(UsageError::StaleNode(stale)));
    assert_eq!(fixture.drops.get(), 1);

    let (kind, event) = (WidgetKind::Column, CLICK);
    let error = fixture.set_guarded(fixture.column, event);
    assert_eq!(error, Err(UsageError::NoSuchEvent { kind, event }));
    assert_eq!(fixture.drops.get(), 2);
}

#[test]
fn a_replaced_or_removed_handler() {
    let fixture = Fixture::new();
    let (app, button) = (&fixture.harness.app, fixture.button);
    fixture.set_guarded(button, CLICK).unwrap();
    fixture.set_guarded(button, CLICK).unwrap();
    assert_eq!(fixture.drops.get(), 1);
    app.remove_handler(button, CLICK).unwrap();
    assert_eq!(fixture.drops.get(), 2);
}

#[test]
fn the_handlers_of_a_destroyed_node_and_subtree() {
    let fixture = Fixture::new();
    let (harness, column) = (&fixture.harness, fixture.column);
    let other = harness.child(column, WidgetKind::Button);
    let input = harness.child(column, WidgetKind::TextInput);
    fixture.set_guarded(other, CLICK).unwrap();
    harness.app.destroy(other).unwrap();
    assert_eq!(fixture.drops.get(), 1);

    fixture.set_guarded(fixture.button, CLICK).unwrap();
    fixture.set_guarded(input, EventKind::Change).unwrap();
    fixture.set_guarded(input, EventKind::Submit).unwrap();
    harness.app.destroy(column).unwrap();
    assert_eq!(fixture.drops.get(), 4);
    harness.turn();
}

/// What a handler drops may save a node from `clear`, or destroy it.
#[test]
fn the_handlers_of_a_cleared_node() {
    let fixture = Fixture::new();
    let (app, column, button) = (&fixture.harness.app, fixture.column, fixture.button);
    let moved = fixture.harness.child(column, WidgetKind::Label);
    let gone = fixture.harness.child(column, WidgetKind::Label);
    let last = fixture.harness.child(column, WidgetKind::Label);
    let row = app.create(WidgetKind::Row).unwrap();
    let weak = app.downgrade();
    let guard = AtDrop(move || {
        let app = weak.upgrade().unwrap();
        app.append(row, moved).unwrap();
        app.destroy(gone).unwrap();
    });
    let handler = move |_: &nativane_core::Event| {
        let _ = &guard;
    };
    app.set_handler(button, CLICK, handler).unwrap();
    app.clear(column).unwrap();
    assert_eq!(app.children(column).unwrap(), []);
    assert_eq!(app.children(row).unwrap(), [moved]);
    assert!(app.kind(gone).is_err() && app.kind(last).is_err());
    fixture.harness.turn();
}

#[test]
fn the_handlers_of_a_closed_window() {
    let fixture = Fixture::new();
    let (harness, window) = (&fixture.harness, fixture.window);
    fixture.set_guarded(fixture.button, CLICK).unwrap();
    fixture.set_guarded(window, EventKind::Closed).unwrap();
    harness.app.close(window).unwrap();
    assert_eq!(fixture.drops.get(), 0);
    harness.turn();
    assert_eq!(fixture.drops.get(), 2);
}

/// The turn holds the last reference while such a handler runs.
#[test]
fn a_handler_that_ends_itself() {
    type End = fn(&Application, NodeId) -> Result<(), UsageError>;
    let ways: [End; 3] = [
        |app, node| app.remove_handler(node, CLICK),
        |app, node| app.set_handler(node, CLICK, |_| {}),
        |app, node| app.destroy(node),
    ];
    for end in ways {
        let fixture = Fixture::new();
        let (harness, button) = (&fixture.harness, fixture.button);
        let (app, guard) = (harness.app.clone(), fixture.guard());
        let drops = Rc::clone(&fixture.drops);
        harness.on(button, CLICK, move |_| {
            end(&app, button).unwrap();
            assert_eq!(drops.get(), 0, "dropped while it runs");
            let _ = &guard;
        });
        harness.platform.click(button);
        harness.turn();
        assert_eq!(fixture.drops.get(), 1);
    }
}

thread_local! {
    /// How the `Drop` of a posted callback, which is `Send`, gets at the
    /// application.
    static SINK: RefCell<Option<InputSink>> = const { RefCell::new(None) };
}

/// Something for a callback to capture whose `Drop` uses the queue, the tree
/// and the list of posted callbacks.
fn send_guard(poster: &Poster, drops: &Arc<AtomicUsize>) -> impl Send + use<> {
    let (poster, drops) = (poster.clone(), Arc::clone(drops));
    AtDrop(move || {
        let sink = SINK.with_borrow(Option::clone).unwrap();
        let node = NodeId::new(99, 1).unwrap();
        sink.push(InputEvent::Click { node });
        let _ = (sink.is_finished(), poster.post(|_| {}));
        drops.fetch_add(1, Ordering::SeqCst);
    })
}

fn post_guarded(poster: &Poster, drops: &Arc<AtomicUsize>) -> Result<(), ApplicationGone> {
    let guard = send_guard(poster, drops);
    poster.post(move |_| drop(guard))
}

#[test]
fn a_posted_callback_that_ran_or_was_refused() {
    let harness = Harness::new();
    SINK.set(Some(harness.platform.sink.clone()));
    let (poster, drops) = (harness.app.poster(), Arc::default());
    // One that does not use what it has captured drops it when it returns.
    let guard = send_guard(&poster, &drops);
    let callback = move |_: &Application| {
        let _ = &guard;
    };
    poster.post(callback).unwrap();
    harness.turn();
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    drop(harness);
    assert_eq!(post_guarded(&poster, &drops), Err(ApplicationGone));
    assert_eq!(drops.load(Ordering::SeqCst), 2);
}

/// An aborted turn keeps what it has not handled, so callbacks can wait in two
/// places: taken by a turn, and only posted.
#[test]
fn everything_that_is_left_when_the_application_goes() {
    let harness = Harness::new();
    let (_, column) = harness.window();
    let (sink, poster) = (harness.platform.sink.clone(), harness.app.poster());
    SINK.set(Some(sink.clone()));
    let drops = Arc::default();
    sink.push(InputEvent::Click { node: column });
    post_guarded(&poster, &drops).unwrap();
    let result = harness.app.run_turn();
    assert!(matches!(result, Err(TurnError::Input(_))), "{result:?}");
    post_guarded(&poster, &drops).unwrap();
    assert_eq!(drops.load(Ordering::SeqCst), 0, "still to be run");

    let guard = send_guard(&poster, &drops);
    let button = harness.child(column, WidgetKind::Button);
    harness.on(button, CLICK, move |_| {
        let _ = &guard;
    });
    let platform = Rc::clone(&harness.platform);
    drop(harness);
    assert_eq!(drops.load(Ordering::SeqCst), 3);
    assert!(platform.is_backend_dropped.get());
}

/// The sink's own handle is then the last one, and goes when the turn is over.
#[test]
fn an_application_whose_last_handle_goes_during_a_turn() {
    let Harness { app, platform } = Harness::new();
    let button = app.create(WidgetKind::Button).unwrap();
    app.add_root(button).unwrap();
    let last = Rc::new(RefCell::new(None));
    let (taken, inside) = (Rc::clone(&last), Rc::clone(&platform));
    app.set_handler(button, CLICK, move |_| {
        let app: Option<Application> = taken.take();
        drop(app);
        assert!(!inside.is_backend_dropped.get());
    })
    .unwrap();
    last.replace(Some(app));
    platform.click(button);
    assert_eq!(platform.sink.run_turn(), Ok(()));
    assert!(platform.is_backend_dropped.get());
}
