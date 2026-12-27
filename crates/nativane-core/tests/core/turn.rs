//! The turn loop, handlers, closing and errors.

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, ApplicationGone, BackendError, EventKind, InputError, InputEvent, Moment,
    NodeId, Op, PropertyId, TurnError, UsageError, WidgetKind,
};

use crate::recording::{Harness, apply_error};

/// A window, a column and a button in it.
fn with_button() -> (Harness, NodeId, NodeId, NodeId) {
    let harness = Harness::new();
    let (window, column) = harness.window();
    let button = harness.child(column, WidgetKind::Button);
    harness.turn();
    (harness, window, column, button)
}

#[test]
fn a_handler_can_destroy_its_node_its_parent_and_its_window() {
    for level in 0..3 {
        let (harness, window, column, button) = with_button();
        let target = [button, column, window][level];
        let app = harness.app.clone();
        harness.on(button, EventKind::Click, move |_| {
            app.destroy(target).unwrap();
            assert!(app.kind(target).is_err());
        });
        harness.platform.click(button);
        // For a node that is gone when its turn comes.
        harness.platform.click(button);
        assert_eq!(harness.turn().len(), level + 1);
        assert_eq!(harness.platform.len(), 2 - level);
        assert_eq!(harness.app.is_finished(), target == window);
    }
}

#[test]
fn a_handler_can_create_nodes_with_handlers() {
    let (harness, _, column, button) = with_button();
    let clicks = Rc::new(Cell::new(0));
    let (app, count) = (harness.app.clone(), Rc::clone(&clicks));
    harness.on(button, EventKind::Click, move |_| {
        let new = app.create(WidgetKind::Button).unwrap();
        app.append(column, new).unwrap();
        let count = Rc::clone(&count);
        app.set_handler(new, EventKind::Click, move |_| count.set(count.get() + 1))
            .unwrap();
    });
    harness.platform.click(button);
    harness.turn();
    let new = harness.app.children(column).unwrap()[1];
    harness.platform.click(new);
    harness.turn();
    assert_eq!(clicks.get(), 1);
}

#[test]
fn a_handler_can_replace_and_remove_itself() {
    let (harness, _, _, button) = with_button();
    let log = Rc::new(RefCell::new(Vec::new()));
    let (app, first_log) = (harness.app.clone(), Rc::clone(&log));
    harness.on(button, EventKind::Click, move |_| {
        let (second_app, second_log) = (app.clone(), Rc::clone(&first_log));
        let second = move |_: &_| {
            second_app.remove_handler(button, EventKind::Click).unwrap();
            second_log.borrow_mut().push("second");
        };
        app.set_handler(button, EventKind::Click, second).unwrap();
        // What the closure captured is still there.
        first_log.borrow_mut().push("first");
    });
    for _ in 0..3 {
        harness.platform.click(button);
    }
    harness.turn();
    assert_eq!(*log.borrow(), ["first", "second"]);
    let has_handler = harness.app.has_handler(button, EventKind::Click);
    assert_eq!(has_handler, Ok(false));
}

#[test]
fn a_handler_is_not_entered_again_while_it_runs() {
    let (harness, _, _, button) = with_button();
    let (depth, runs) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (app, inner_depth, count) = (harness.app.clone(), depth, Rc::clone(&runs));
    harness.on(button, EventKind::Click, move |_| {
        assert_eq!(inner_depth.replace(1), 0);
        count.set(count.get() + 1);
        if count.get() < 3 {
            app.perform(button, &Action::Click).unwrap();
            assert_eq!(app.run_turn(), Err(TurnError::Reentrant));
        }
        inner_depth.set(0);
    });
    harness.platform.click(button);
    harness.turn();
    assert_eq!(runs.get(), 3);
}

#[test]
fn a_turn_that_does_not_settle_ends_with_an_error() {
    let (harness, _, _, button) = with_button();
    let runs = Rc::new(Cell::new(0));
    let (app, count) = (harness.app.clone(), Rc::clone(&runs));
    harness.on(button, EventKind::Click, move |event| {
        count.set(count.get() + 1);
        let text = count.get().to_string();
        app.perform(event.node, &Action::Click).unwrap();
        app.set(event.node, PropertyId::Text, text).unwrap();
    });
    harness.platform.click(button);
    harness.platform.take_turn_requests();
    assert_eq!(harness.app.run_turn(), Err(TurnError::Unsettled));
    assert_eq!(runs.get(), 101, "the click that waited and 100 more");
    harness.check_mirror();
    assert_eq!(harness.platform.take_turn_requests(), 0);

    // The application is still usable, and the chain can be broken.
    harness
        .app
        .remove_handler(button, EventKind::Click)
        .unwrap();
    harness.turn();
}

#[test]
fn waiting_input_does_not_count_as_unsettled() {
    let (harness, _, _, button) = with_button();
    let clicks = harness.record(button, EventKind::Click);
    for _ in 0..1000 {
        harness.platform.click(button);
    }
    harness.turn();
    assert_eq!(clicks.borrow().len(), 1000);
}

#[test]
fn each_round_sends_its_changes_as_one_batch() {
    let (harness, _, _, button) = with_button();
    let app = harness.app.clone();
    harness.on(button, EventKind::Click, move |event| {
        app.set(event.node, PropertyId::Text, "pressed").unwrap();
        app.set(event.node, PropertyId::Enabled, false).unwrap();
    });
    harness.platform.take_batches();
    harness.platform.click(button);
    harness.app.run_turn().unwrap();
    let batches = harness.platform.take_batches();
    assert_eq!(batches.iter().map(Vec::len).collect::<Vec<_>>(), [2]);
}

#[test]
fn requests_for_a_turn_are_coalesced() {
    let (harness, window, _, button) = with_button();
    let (app, platform) = (&harness.app, &harness.platform);
    platform.take_turn_requests();

    app.set(window, PropertyId::Title, "a").unwrap();
    app.set(window, PropertyId::Title, "b").unwrap();
    platform.click(button);
    app.poster().post(|_| {}).unwrap();
    assert_eq!(platform.take_turn_requests(), 1);

    // A handler's changes belong to the turn it runs in.
    let handler_app = app.clone();
    harness.on(button, EventKind::Click, move |_| {
        handler_app.set(window, PropertyId::Title, "c").unwrap();
    });
    harness.turn();
    assert_eq!(platform.take_turn_requests(), 0);

    app.set(window, PropertyId::Title, "d").unwrap();
    assert_eq!(platform.take_turn_requests(), 1);
}

#[test]
fn a_turn_the_platform_asks_for_inside_a_turn_is_not_lost() {
    let (harness, _, _, button) = with_button();
    let sink = harness.platform.sink.clone();
    let poster = harness.app.poster();
    harness.on(button, EventKind::Click, move |_| {
        // A modal dialog runs the platform's loop, which gets a request.
        poster.post(|_| {}).unwrap();
        assert_eq!(sink.run_turn(), Err(TurnError::Reentrant));
    });
    harness.platform.click(button);
    harness.platform.take_turn_requests();
    harness.turn();
    assert_eq!(harness.platform.take_turn_requests(), 2);
}

/// The same for a call to the backend that is not part of a turn.
#[test]
fn a_turn_the_platform_asks_for_inside_an_action_is_not_lost() {
    let (harness, _, _, button) = with_button();
    let clicks = harness.record(button, EventKind::Click);
    let sink = harness.platform.sink.clone();
    let hook = move || {
        sink.push(InputEvent::Click { node: button });
        assert_eq!(sink.run_turn(), Err(TurnError::Reentrant));
    };
    *harness.platform.during_call.borrow_mut() = Some(Box::new(hook));
    harness.platform.take_turn_requests();
    harness.app.perform(button, &Action::Click).unwrap();
    assert_eq!(harness.platform.take_turn_requests(), 2);
    harness.turn();
    assert_eq!(clicks.borrow().len(), 2);
}

#[test]
fn a_turn_inside_a_call_to_the_backend_is_refused() {
    let (harness, window, _, _) = with_button();
    let sink = harness.platform.sink.clone();
    let result = Rc::new(Cell::new(None));
    let seen = Rc::clone(&result);
    let hook = move || seen.set(Some(sink.run_turn()));
    *harness.platform.during_call.borrow_mut() = Some(Box::new(hook));
    harness.app.set(window, PropertyId::Title, "a").unwrap();
    harness.turn();
    assert_eq!(result.take(), Some(Err(TurnError::Reentrant)));
}

#[test]
fn a_callback_posted_during_a_turn_waits_for_the_next() {
    let harness = Harness::new();
    let poster = harness.app.poster();
    let (sender, receiver) = std::sync::mpsc::channel();
    let (again, outer) = (poster.clone(), sender.clone());
    poster
        .post(move |_| {
            outer.send(1).unwrap();
            again.post(move |_| sender.send(2).unwrap()).unwrap();
        })
        .unwrap();
    harness.platform.take_turn_requests();
    harness.turn();
    assert_eq!(receiver.try_iter().collect::<Vec<_>>(), [1]);
    assert_eq!(harness.platform.take_turn_requests(), 1);
    harness.turn();
    assert_eq!(receiver.try_iter().collect::<Vec<_>>(), [2]);
}

#[test]
fn posting_to_an_application_that_is_gone_fails() {
    let harness = Harness::new();
    let poster = harness.app.poster();
    let sink = harness.platform.sink.clone();
    let node = harness.create(WidgetKind::Button);
    // Dropping a callback may post too.
    struct Posts(nativane_core::Poster);
    impl Drop for Posts {
        fn drop(&mut self) {
            assert_eq!(self.0.post(|_| {}), Err(ApplicationGone));
        }
    }
    let guard = Posts(poster.clone());
    poster.post(move |_| drop(guard)).unwrap();
    drop(harness);
    assert_eq!(poster.post(|_| {}), Err(ApplicationGone));
    sink.push(InputEvent::Click { node });
    assert_eq!(sink.run_turn(), Ok(()));
    assert!(sink.is_finished());
}

#[test]
fn a_window_closes_unless_a_handler_decides() {
    let (harness, window, ..) = with_button();
    let requests = harness.record(window, EventKind::CloseRequested);
    let request = || {
        let event = InputEvent::CloseRequested { node: window };
        harness.platform.sink.push(event);
        harness.turn();
    };
    request();
    assert_eq!(requests.borrow().len(), 1);
    assert!(harness.is_alive(window));

    let event = EventKind::CloseRequested;
    harness.app.remove_handler(window, event).unwrap();
    request();
    assert!(!harness.is_alive(window));
    assert!(harness.platform.sink.is_finished());
    assert_eq!(harness.platform.len(), 0);
}

#[test]
fn closed_runs_once_and_before_the_window_goes() {
    let (harness, window, column, button) = with_button();
    let runs = Rc::new(Cell::new(0));
    let (app, count) = (harness.app.clone(), Rc::clone(&runs));
    harness.on(window, EventKind::Closed, move |event| {
        count.set(count.get() + 1);
        assert_eq!(app.children(event.node), Ok(vec![column]));
        app.close(event.node).unwrap();
        // The last chance to keep something.
        app.detach(button).unwrap();
        app.create(WidgetKind::Window).unwrap();
    });
    let app = harness.app.clone();
    harness.on(button, EventKind::Click, move |_| {
        app.close(window).unwrap();
        app.close(window).unwrap();
        assert!(app.kind(window).is_ok());
    });
    harness.platform.click(button);
    harness.turn();
    assert_eq!(runs.get(), 1);
    assert!(!harness.is_alive(window));
    assert!(harness.is_alive(button));
    assert!(!harness.app.is_finished(), "there is a new window");
}

#[test]
fn an_application_is_finished_when_the_last_root_is_gone() {
    let harness = Harness::new();
    assert!(!harness.app.is_finished());
    harness.create(WidgetKind::Column);
    harness.turn();
    assert!(!harness.app.is_finished(), "never had a root");
    let windows = [(); 2].map(|()| harness.create(WidgetKind::Window));
    harness.app.close(windows[0]).unwrap();
    harness.turn();
    assert!(!harness.app.is_finished());
    harness.app.close(windows[1]).unwrap();
    harness.turn();
    assert!(harness.app.is_finished());
}

#[test]
fn quit_closes_every_window_and_nothing_that_opens_then_is_shown() {
    // More windows than a turn has rounds.
    const WINDOWS: usize = 150;
    let harness = Harness::new();
    let closed = Rc::new(RefCell::new(Vec::new()));
    let windows: Vec<_> = (0..WINDOWS)
        .map(|_| harness.create(WidgetKind::Window))
        .collect();
    let app = &harness.app;
    let source = app.create_source().unwrap();
    for &window in &windows {
        let (app, closed) = (harness.app.clone(), Rc::clone(&closed));
        let all = windows.clone();
        harness.on(window, EventKind::Closed, move |event| {
            closed.borrow_mut().push(event.node);
            // Its own and those that come after it are there.
            let index = all.iter().position(|other| *other == window).unwrap();
            let alive: Vec<_> = all.iter().map(|other| app.kind(*other).is_ok()).collect();
            assert!((0..WINDOWS).all(|other| alive[other] == (other >= index)));
            all.iter().skip(index).for_each(|w| app.close(*w).unwrap());
            app.quit();
            let next = app.create(WidgetKind::Window).unwrap();
            let runs = Rc::clone(&closed);
            app.set_handler(next, EventKind::Closed, move |event| {
                runs.borrow_mut().push(event.node);
            })
            .unwrap();
            app.source_changed(source).unwrap();
        });
        harness.on(window, EventKind::CloseRequested, |_| panic!("not asked"));
    }
    let detached = harness.create(WidgetKind::Label);
    app.create_effect(detached, &[source], |app| {
        app.create(WidgetKind::Window).unwrap();
    })
    .unwrap();
    // The effect has opened one more.
    harness.turn();
    assert_eq!(app.roots().len(), WINDOWS + 1);

    app.quit();
    app.quit();
    assert!(!app.is_finished());
    let ops = harness.turn();
    assert!(!ops.iter().any(|op| matches!(op, Op::Create { .. })));
    assert_eq!(*closed.borrow(), windows);
    assert!(app.is_finished() && app.roots().is_empty());
    // Neither does anything after that bring it back.
    app.create(WidgetKind::Window).unwrap();
    assert!(app.is_finished());
    app.quit();
    harness.turn();
    assert!(app.roots().is_empty());
}

#[test]
fn once_quit_is_done_nothing_is_created_on_the_platform() {
    /// Runs when the handler that holds it is released.
    struct OnRelease<F: FnMut()>(F);
    impl<F: FnMut()> Drop for OnRelease<F> {
        fn drop(&mut self) {
            (self.0)();
        }
    }

    let harness = Harness::new();
    let (window, column) = harness.window();
    let detached = harness.create(WidgetKind::Column);
    harness.turn();
    let app = harness.app.clone();
    harness.on(window, EventKind::Closed, move |_| {
        // A detached tree that is not shown, and a window.
        let label = app.create(WidgetKind::Label).unwrap();
        app.append(detached, label).unwrap();
        let next = app.create(WidgetKind::Window).unwrap();
        let other = app.clone();
        let release = OnRelease(move || {
            let last = other.create(WidgetKind::Window).unwrap();
            let third = other.clone();
            let release = OnRelease(move || {
                third.create(WidgetKind::Window).unwrap();
            });
            other
                .set_handler(last, EventKind::Closed, move |_| {
                    let _ = &release;
                })
                .unwrap();
        });
        app.set_handler(next, EventKind::Closed, move |_| {
            let _ = &release;
        })
        .unwrap();
    });
    harness.app.quit();
    harness.app.run_turn().unwrap();
    let ops = harness.platform.take_ops();
    assert!(
        !ops.iter()
            .any(|op| matches!(op, Op::Create { .. } | Op::Insert { .. })),
        "{ops:?}"
    );
    assert!(ops.contains(&Op::Destroy { node: column }));
    assert!(harness.app.roots().is_empty());

    // Nor later, and what the platform never had is not taken from it.
    let label = harness.app.children(detached).unwrap()[0];
    harness.app.destroy(label).unwrap();
    harness.app.create(WidgetKind::Label).unwrap();
    harness.app.run_turn().unwrap();
    assert_eq!(harness.platform.take_ops(), []);
}

#[test]
fn quit_ends_an_application_whatever_its_handlers_do() {
    // From the handler of `closed`, after which the window goes only once.
    let harness = Harness::new();
    let windows = [(); 2].map(|()| harness.create(WidgetKind::Window));
    let runs = windows.map(|window| harness.record(window, EventKind::Closed));
    let app = harness.app.clone();
    let last = harness.create(WidgetKind::Window);
    harness.on(last, EventKind::Closed, move |_| app.quit());
    harness.app.close(last).unwrap();
    harness.turn();
    assert!(harness.app.is_finished());
    assert_eq!(runs.map(|runs| runs.borrow().len()), [1, 1]);

    // One handler destroys the window of another, whose handler then does not run.
    let harness = Harness::new();
    let windows = [(); 2].map(|()| harness.create(WidgetKind::Window));
    let app = harness.app.clone();
    harness.on(windows[0], EventKind::Closed, move |_| {
        app.destroy(windows[1]).unwrap();
    });
    let runs = harness.record(windows[1], EventKind::Closed);
    harness.app.quit();
    harness.turn();
    assert!(harness.app.is_finished() && runs.borrow().is_empty());

    // A root that is no window goes too, and no event tells of it.
    let harness = Harness::new();
    let column = harness.create(WidgetKind::Column);
    harness.app.add_root(column).unwrap();
    harness.app.quit();
    harness.turn();
    assert!(harness.app.is_finished() && !harness.is_alive(column));

    // One that panics does not leave it running.
    let harness = Harness::new();
    let window = harness.create(WidgetKind::Window);
    harness.on(window, EventKind::Closed, |_| {
        panic!("as the test wants it")
    });
    harness.app.quit();
    let turn = std::panic::AssertUnwindSafe(|| harness.app.run_turn());
    assert!(std::panic::catch_unwind(turn).is_err());
    assert!(harness.app.is_finished());
}

#[test]
fn input_that_no_longer_applies_is_dropped_but_edits_are_kept() {
    let (harness, _, column, button) = with_button();
    let app = &harness.app;
    let input = harness.child(column, WidgetKind::TextInput);
    harness.turn();
    let clicks = harness.record(button, EventKind::Click);
    let submits = harness.record(input, EventKind::Submit);
    let changes = harness.record(input, EventKind::Change);
    let user = |text: &str| {
        harness.platform.click(button);
        harness.platform.edit(input, text);
        harness
            .platform
            .sink
            .push(InputEvent::Submit { node: input });
    };

    // On the node itself, on an ancestor, and without a root.
    user("a");
    for node in [button, input] {
        app.set(node, PropertyId::Enabled, false).unwrap();
    }
    harness.turn();
    for node in [button, input] {
        app.set(node, PropertyId::Enabled, true).unwrap();
    }
    user("b");
    app.set(column, PropertyId::Visible, false).unwrap();
    harness.turn();
    app.set(column, PropertyId::Visible, true).unwrap();
    user("c");
    app.detach(column).unwrap();
    harness.turn();

    assert_eq!((clicks.borrow().len(), submits.borrow().len()), (0, 0));
    let expected = ["a", "b", "c"].map(|text| Some(text.into()));
    assert_eq!(*changes.borrow(), expected);
}

#[test]
fn impossible_input_is_reported_and_changes_nothing() {
    let (harness, _, column, button) = with_button();
    let sink = &harness.platform.sink;
    let input = harness.child(column, WidgetKind::TextInput);
    harness.turn();
    let clicks = harness.record(button, EventKind::Click);
    let edit = |node| InputEvent::Edit {
        node,
        value: true.into(),
    };

    let bad_value = edit(input);
    sink.push(bad_value.clone());
    sink.push(edit(button));
    sink.push(InputEvent::Click { node: column });
    sink.push(InputEvent::Click { node: button });
    harness.platform.take_turn_requests();

    match harness.app.run_turn() {
        Err(TurnError::Input(InputError::InvalidValue { event, .. })) => {
            assert_eq!(event, bad_value);
        }
        other => panic!("{other:?}"),
    }
    let value = harness.value(input, PropertyId::Value);
    assert_eq!(value, "".into());
    for kind in [WidgetKind::Button, WidgetKind::Column] {
        // Each error leaves the rest for another turn, which it requests.
        assert_eq!(harness.platform.take_turn_requests(), 1);
        match harness.app.run_turn() {
            Err(TurnError::Input(InputError::WrongKind { kind: found, .. })) => {
                assert_eq!(found, kind);
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(harness.turn(), []);
    assert_eq!(clicks.borrow().len(), 1);
}

#[test]
fn a_failed_apply_ends_the_turn_and_is_not_repeated() {
    let (harness, window, _, button) = with_button();
    let app = harness.app.clone();
    harness.on(button, EventKind::Click, move |_| {
        app.set(window, PropertyId::Title, "lost").unwrap();
    });
    let clicks = Rc::new(Cell::new(0));
    harness.platform.fails.set(true);
    harness.platform.click(button);
    harness.platform.click(button);
    harness.platform.take_batches();
    harness.platform.take_turn_requests();

    let error = apply_error(harness.app.run_turn());
    assert_eq!(error, BackendError::new("out of controls"));
    let title = harness.value(window, PropertyId::Title);
    assert_eq!(title, "lost".into(), "the tree has it");
    assert_eq!(harness.platform.take_turn_requests(), 1, "a click is left");

    let count = Rc::clone(&clicks);
    harness.on(button, EventKind::Click, move |_| {
        count.set(count.get() + 1);
    });
    harness.app.set(button, PropertyId::Text, "new").unwrap();
    harness.platform.take_batches();
    harness.app.run_turn().unwrap();
    assert_eq!(clicks.get(), 1);
    let property = PropertyId::Text;
    let value = "new".into();
    let node = button;
    assert_eq!(
        harness.platform.take_ops(),
        [Op::Set {
            node,
            property,
            value
        }]
    );
}

#[test]
fn an_action_goes_through_the_control_and_must_be_possible() {
    let (harness, _, column, button) = with_button();
    let app = &harness.app;
    let input = harness.child(column, WidgetKind::TextInput);
    let set = Action::SetValue("typed".into());
    assert_eq!(app.perform(input, &set), Err(ActionError::NotReady));
    assert_eq!(app.observe(input), Ok(None));
    harness.turn();
    assert!(app.observe(input).unwrap().is_some());

    let changes = harness.record(input, EventKind::Change);
    app.perform(input, &set).unwrap();
    harness.turn();
    assert_eq!(*changes.borrow(), [Some("typed".into())]);

    let click = |node| app.perform(node, &Action::Click);
    app.set(button, PropertyId::Enabled, false).unwrap();
    assert_eq!(click(button), Err(ActionError::Disabled));
    app.set(column, PropertyId::Visible, false).unwrap();
    assert_eq!(click(button), Err(ActionError::Hidden));
    app.destroy(button).unwrap();
    assert_eq!(click(button), Err(ActionError::StaleNode(button)));
}

/// The control still has the old state, so the action would test the wrong
/// thing or have no effect.
#[test]
fn an_action_waits_until_the_control_is_up_to_date() {
    let (harness, _, column, button) = with_button();
    let app = &harness.app;
    let clicks = harness.record(button, EventKind::Click);
    let click = || app.perform(button, &Action::Click);
    for node in [button, column] {
        app.set(node, PropertyId::Enabled, false).unwrap();
        harness.turn();
        app.set(node, PropertyId::Enabled, true).unwrap();
        assert_eq!(click(), Err(ActionError::NotReady));
        harness.turn();
        assert_eq!(click(), Ok(()));
        harness.turn();
    }
    assert_eq!(clicks.borrow().len(), 2);
}

#[test]
fn a_callback_after_a_turn_runs_turns_and_passes_their_errors_on() {
    let (harness, window, _, button) = with_button();
    let poster = harness.app.poster();
    let (sender, seen) = std::sync::mpsc::channel();
    for title in ["one", "two"] {
        let sender = sender.clone();
        let callback = move |app: &nativane_core::Application| {
            assert!(!app.is_turn_requested());
            app.set(window, PropertyId::Title, title).unwrap();
            assert!(app.is_turn_requested());
            let result = app.run_turn();
            sender.send((title, app.is_turn_requested())).unwrap();
            result
        };
        poster.post_after_turn(callback).unwrap();
    }
    // One for each turn, and the turns that it runs do not count.
    harness.turn();
    assert_eq!(seen.try_iter().collect::<Vec<_>>(), [("one", false)]);
    assert!(harness.app.is_turn_requested());
    harness.platform.fails.set(true);
    apply_error(harness.app.run_turn());
    harness.platform.fails.set(false);
    assert_eq!(seen.try_iter().count(), 1);
    assert!(!harness.app.is_turn_requested());

    // The turn's own error comes first, and does not keep the callback back.
    let edit = InputEvent::Edit {
        node: button,
        value: "a Button has no edits".into(),
    };
    harness.platform.sink.push(edit);
    let callback = move |_: &_| {
        sender.send(("three", true)).unwrap();
        Err(TurnError::Unsettled)
    };
    poster.post_after_turn(callback).unwrap();
    assert!(matches!(harness.app.run_turn(), Err(TurnError::Input(_))));
    assert_eq!(seen.try_iter().count(), 1);

    poster
        .post_after_turn(|_| Err(TurnError::Unsettled))
        .unwrap();
    assert_eq!(harness.app.run_turn(), Err(TurnError::Unsettled));
    drop(harness);
    assert_eq!(poster.post_after_turn(|_| Ok(())), Err(ApplicationGone));
}

#[test]
fn a_callback_that_follows_turns_keeps_its_place() {
    use std::ops::ControlFlow::{Break, Continue};
    let (harness, _, _, button) = with_button();
    let app = &harness.app;
    let poster = app.poster();
    let (sender, seen) = std::sync::mpsc::channel();
    let mut count = 0;
    let says = sender.clone();
    let others = poster.clone();
    let follow = move |app: &nativane_core::Application, turn: &Result<(), TurnError>| {
        count += 1;
        assert!(!app.is_turn_requested());
        says.send((count, turn.is_ok())).unwrap();
        match count {
            1 => Continue(Ok(())),
            2 => {
                // Asks for no turn, also while the first waits.
                let says = says.clone();
                let last = move |_: &_| {
                    says.send((11, true)).unwrap();
                    Ok(())
                };
                others.post_after_turn(last).unwrap();
                Continue(Err(TurnError::Unsettled))
            }
            _ => Break(Err(TurnError::Unsettled)),
        }
    };
    poster.follow_turns(follow).unwrap();
    let second = move |_: &_| {
        sender.send((10, true)).unwrap();
        Ok(())
    };
    poster.post_after_turn(second).unwrap();
    assert_eq!(app.run_turn(), Ok(()));
    assert!(app.is_turn_requested());
    assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
    assert!(app.is_turn_requested());
    // It hears of the error of the turn, which goes to the loop.
    let edit = InputEvent::Edit {
        node: button,
        value: "a Button has no edits".into(),
    };
    harness.platform.sink.push(edit);
    assert!(matches!(app.run_turn(), Err(TurnError::Input(_))));
    for _ in 0..2 {
        assert!(app.is_turn_requested());
        harness.turn();
    }
    assert!(!app.is_turn_requested());
    let seen: Vec<_> = seen.try_iter().collect();
    assert_eq!(
        seen,
        [(1, true), (2, true), (3, false), (10, true), (11, true)]
    );
}

/// Otherwise a tool that waits for the application to settle would take the
/// requests of others for the application's own.
#[test]
fn a_callback_that_waits_for_another_does_not_ask_for_a_turn() {
    let (harness, ..) = with_button();
    let app = &harness.app;
    let poster = app.poster();
    let (sender, seen) = std::sync::mpsc::channel();
    let others = poster.clone();
    let callback = move |app: &nativane_core::Application| {
        for _ in 0..2 {
            let sender = sender.clone();
            let other = move |_: &_| {
                sender.send(()).unwrap();
                Ok(())
            };
            others.post_after_turn(other).unwrap();
            assert!(!app.is_turn_requested());
            assert_eq!(app.run_turn(), Ok(()));
            assert!(!app.is_turn_requested());
        }
        Ok(())
    };
    poster.post_after_turn(callback).unwrap();
    // The others are not forgotten.
    for (count, is_left) in [(0, true), (1, true), (1, false)] {
        harness.turn();
        assert_eq!(seen.try_iter().count(), count);
        assert_eq!(app.is_turn_requested(), is_left);
    }
}

#[test]
fn whoever_watches_hears_of_turns_and_of_what_the_platform_has_drawn() {
    let (harness, _, _, button) = with_button();
    let app = &harness.app;
    let platform = &harness.platform;
    let moments = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&moments);
    app.watch(move |app, moment| {
        // May look at the tree and the platform, and start to watch.
        assert!(app.observe(app.roots()[0]).unwrap().is_some());
        seen.borrow_mut().push(moment);
        let seen = Rc::clone(&seen);
        app.watch(move |_, moment| {
            seen.borrow_mut().push(moment);
            ControlFlow::Break(())
        });
        ControlFlow::Break(())
    });
    platform.sink.drawn();
    assert_eq!(moments.take(), [Moment::Drawn]);
    harness.turn();
    platform.sink.drawn();
    assert_eq!(moments.take(), [Moment::Turn]);

    // Also after a turn that has failed. In a turn, or in a call to the
    // backend, nobody hears of a drawing.
    let seen = Rc::clone(&moments);
    app.watch(move |_, moment| {
        seen.borrow_mut().push(moment);
        ControlFlow::Continue(())
    });
    let sink = platform.sink.clone();
    harness.on(button, EventKind::Click, move |_| sink.drawn());
    platform.click(button);
    app.set(button, PropertyId::Text, "new").unwrap();
    let sink = platform.sink.clone();
    *platform.during_call.borrow_mut() = Some(Box::new(move || sink.drawn()));
    platform.fails.set(true);
    assert!(app.run_turn().is_err());
    assert_eq!(moments.take(), [Moment::Turn]);
}

#[test]
fn the_backend_says_whether_a_root_is_drawn() {
    let harness = Harness::new();
    let app = &harness.app;
    let window = app.create(WidgetKind::Window).unwrap();
    harness.platform.is_current.set(false);
    // The backend does not know it yet, so there is nothing to draw.
    assert_eq!(app.is_current(window), Ok(true));
    app.request_drawing(window).unwrap();
    assert_eq!(harness.platform.wanted.take(), []);
    harness.turn();
    assert_eq!(app.is_current(window), Ok(false));
    app.request_drawing(window).unwrap();
    assert_eq!(harness.platform.wanted.take(), [window]);
    app.destroy(window).unwrap();
    let gone = Err(UsageError::StaleNode(window));
    assert_eq!(app.is_current(window), gone);
    assert_eq!(app.request_drawing(window).err(), gone.err());
}
