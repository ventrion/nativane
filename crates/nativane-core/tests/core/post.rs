//! Posted work, when there is more of it than a turn has time for, and `quit`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Instant;

use nativane_core::{
    Action, Application, ApplicationGone, EventKind, InputEvent, NodeId, Op, POST_BUDGET, Poster,
    PropertyId, TurnError, Value, WidgetKind,
};

use crate::recording::Harness;

/// Uses up the time that posted callbacks have in one turn.
fn use_up_the_budget() {
    let start = Instant::now();
    while start.elapsed() < POST_BUDGET {
        std::hint::spin_loop();
    }
}

/// A window with a button, and what callbacks and handlers say.
struct Flood {
    harness: Harness,
    window: NodeId,
    button: NodeId,
    poster: Poster,
    sender: Sender<&'static str>,
    said: Receiver<&'static str>,
}

impl Flood {
    fn new() -> Flood {
        let harness = Harness::new();
        let (window, column) = harness.window();
        let button = harness.child(column, WidgetKind::Button);
        harness.turn();
        let (sender, said) = channel();
        for (node, event, word) in [
            (button, EventKind::Click, "click"),
            (window, EventKind::Closed, "closed"),
        ] {
            let sender = sender.clone();
            harness.on(node, event, move |_| sender.send(word).unwrap());
        }
        let poster = harness.app.poster();
        Flood {
            harness,
            window,
            button,
            poster,
            sender,
            said,
        }
    }

    /// Posts a callback that says a word, does `work`, and leaves no time for
    /// another one in its turn.
    fn post(&self, word: &'static str, work: impl FnOnce(&Application) + Send + 'static) {
        let sender = self.sender.clone();
        let callback = move |app: &Application| {
            sender.send(word).unwrap();
            work(app);
            use_up_the_budget();
        };
        self.poster.post(callback).unwrap();
    }

    fn turn(&self) -> Vec<&'static str> {
        self.harness.turn();
        self.said()
    }

    /// As many turns as the callbacks need, which is a matter of time.
    fn turns(&self) -> Vec<&'static str> {
        let mut said = self.turn();
        while self.harness.app.is_behind() {
            said.extend(self.turn());
        }
        said
    }

    /// What the control of the button has.
    fn shown(&self, property: PropertyId) -> Value {
        let platform = &self.harness.platform;
        platform.control(self.button, |c| c.properties[&property].clone())
    }

    fn said(&self) -> Vec<&'static str> {
        self.said.try_iter().collect()
    }
}

/// Says which thread drops it.
struct Released(Sender<thread::ThreadId>);

impl Drop for Released {
    fn drop(&mut self) {
        self.0.send(thread::current().id()).unwrap();
    }
}

#[test]
fn what_a_turn_has_no_time_for_has_the_next_in_its_order() {
    let flood = Flood::new();
    let (poster, sender) = (flood.poster.clone(), flood.sender.clone());
    flood.post("first", move |_| {
        poster.post(move |_| sender.send("later").unwrap()).unwrap();
    });
    flood.post("second", |_| {});
    flood.post("third", |_| {});
    let platform = &flood.harness.platform;
    platform.take_turn_requests();
    for word in ["first", "second", "third"] {
        assert_eq!(flood.turn(), [word]);
        assert_eq!(platform.take_turn_requests(), 1);
        // Also after the third, as what the first has posted waits by then.
        assert!(flood.harness.app.is_behind());
    }
    assert_eq!(flood.turn(), ["later"]);
    assert!(!flood.harness.app.is_behind());
    assert_eq!(platform.take_turn_requests(), 0);
    assert!(!flood.harness.app.is_turn_requested());
}

#[test]
fn a_turn_goes_on_with_posted_callbacks_until_the_time_is_over() {
    const CALLBACKS: usize = 1000;
    let flood = Flood::new();
    let (sender, runs) = channel();
    for _ in 0..CALLBACKS {
        let sender = sender.clone();
        let run = move |_: &Application| sender.send(Instant::now()).unwrap();
        flood.poster.post(run).unwrap();
    }
    let mut count = 0;
    // More than one only if something else has kept this thread from running.
    while count < CALLBACKS {
        flood.harness.turn();
        let end = Instant::now();
        let runs: Vec<_> = runs.try_iter().collect();
        count += runs.len();
        assert!(count == CALLBACKS || end - runs[0] >= POST_BUDGET);
    }
}

#[test]
fn input_and_windows_that_close_do_not_wait_for_posted_callbacks() {
    let flood = Flood::new();
    let (window, button) = (flood.window, flood.button);
    let other = flood.harness.create(WidgetKind::Window);
    flood.post("first", |_| {});
    flood.post("second", move |app| app.close(window).unwrap());
    flood.post("third", |_| {});
    assert_eq!(flood.turn(), ["first"]);
    for _ in 0..2 {
        flood.harness.platform.click(button);
    }
    // What waits goes first, and what the callback causes is not left either.
    assert_eq!(flood.turn(), ["click", "click", "second", "closed"]);
    assert!(!flood.harness.is_alive(window));
    let request = InputEvent::CloseRequested { node: other };
    flood.harness.platform.sink.push(request);
    // The last window is gone only when the turn is over.
    assert_eq!(flood.turn(), ["third"]);
    assert!(flood.harness.app.is_finished());
}

#[test]
fn a_change_by_a_posted_callback_is_shown_although_others_wait() {
    let flood = Flood::new();
    let window = flood.window;
    flood.post("first", move |app| {
        app.set(window, PropertyId::Title, "changed").unwrap();
        app.focus(app.children(app.children(window).unwrap()[0]).unwrap()[0])
            .unwrap();
    });
    flood.post("second", |_| {});
    assert_eq!(flood.turn(), ["first"]);
    let platform = &flood.harness.platform;
    let title = platform.control(window, |c| c.properties[&PropertyId::Title].clone());
    assert_eq!(title, "changed".into());
    assert_eq!(platform.focus.get(), Some(flood.button));
}

/// Only the last text of a turn is ever drawn.
#[test]
fn posted_callbacks_that_follow_each_other_share_a_batch() {
    const CALLBACKS: usize = 500;
    let flood = Flood::new();
    let button = flood.button;
    let (ran, runs) = channel();
    for number in 0..CALLBACKS {
        let ran = ran.clone();
        let change = move |app: &Application| {
            app.set(button, PropertyId::Text, number.to_string())
                .unwrap();
            ran.send(number.to_string()).unwrap();
        };
        flood.poster.post(change).unwrap();
    }
    let platform = &flood.harness.platform;
    platform.take_batches();
    let mut count = 0;
    while count < CALLBACKS {
        flood.harness.app.run_turn().unwrap();
        // How many there are is a matter of time.
        let texts: Vec<_> = runs.try_iter().collect();
        count += texts.len();
        let op = Op::Set {
            node: button,
            property: PropertyId::Text,
            value: texts.last().unwrap().as_str().into(),
        };
        assert_eq!(platform.take_batches(), [[op]]);
    }
}

/// A window that gets much to show goes on to react meanwhile.
#[test]
fn a_batch_of_posted_callbacks_has_a_bound() {
    const CALLBACKS: usize = 1000;
    /// More than the core lets wait, and far fewer than all of them are.
    const BOUND: usize = 200;
    fn add_row(app: &Application, column: NodeId) {
        let row = app.create(WidgetKind::Row).unwrap();
        for _ in 0..2 {
            let label = app.create(WidgetKind::Label).unwrap();
            app.append(row, label).unwrap();
        }
        app.append(column, row).unwrap();
    }
    fn add_row_later(app: &Application, column: NodeId) {
        app.create_effect(column, &[], move |app| {
            app.create_effect(column, &[], move |app| add_row(app, column))
                .unwrap();
        })
        .unwrap();
    }
    fn remove_row(app: &Application, column: NodeId) {
        app.destroy(app.children(column).unwrap()[0]).unwrap();
    }
    type Change = fn(&Application, NodeId);
    let changes: [(Change, usize); 3] = [
        (add_row, CALLBACKS),
        (remove_row, 0),
        (add_row_later, CALLBACKS),
    ];
    let harness = Harness::new();
    let (_, column) = harness.window();
    for (change, rows) in changes {
        for _ in 0..CALLBACKS {
            let change = move |app: &Application| change(app, column);
            harness.app.poster().post(change).unwrap();
        }
        while harness.app.is_turn_requested() {
            harness.app.run_turn().unwrap();
            for batch in harness.platform.take_batches() {
                let is_node = |op: &&Op| matches!(op, Op::Create { .. } | Op::Destroy { .. });
                let nodes = batch.iter().filter(is_node).count();
                assert!(nodes <= BOUND, "{nodes} nodes in a batch");
            }
        }
        harness.check_mirror();
        assert_eq!(harness.app.children(column).unwrap().len(), rows);
    }
}

#[test]
fn the_batch_uses_the_time_of_posted_callbacks() {
    let flood = Flood::new();
    let window = flood.window;
    let fill = move |app: &Application| {
        let column = app.children(window).unwrap()[0];
        for _ in 0..200 {
            let label = app.create(WidgetKind::Label).unwrap();
            app.append(column, label).unwrap();
        }
    };
    flood.poster.post(fill).unwrap();
    let sender = flood.sender.clone();
    let next = move |_: &Application| sender.send("next").unwrap();
    flood.poster.post(next).unwrap();
    let platform = &flood.harness.platform;
    let hook: Box<dyn FnOnce()> = Box::new(use_up_the_budget);
    *platform.during_call.borrow_mut() = Some(hook);
    assert_eq!(flood.turn(), [""; 0]);
    assert!(flood.harness.app.is_behind());
    assert_eq!(flood.turn(), ["next"]);
}

/// Effects may count on seeing every change, unlike the backend.
#[test]
fn signals_settle_after_each_posted_callback() {
    let flood = Flood::new();
    let app = &flood.harness.app;
    let source = app.create_source().unwrap();
    let (sender, button) = (flood.sender.clone(), flood.button);
    let own = app.clone();
    app.create_effect(button, &[source], move |_| {
        sender.send("effect").unwrap();
        let text = own.property(button, PropertyId::Text).unwrap();
        own.set(button, PropertyId::AccessibleLabel, text).unwrap();
    })
    .unwrap();
    flood.turn();
    for word in ["one", "two"] {
        let sender = flood.sender.clone();
        let change = move |app: &Application| {
            sender.send(word).unwrap();
            app.set(button, PropertyId::Text, word).unwrap();
            app.source_changed(source).unwrap();
        };
        flood.poster.post(change).unwrap();
    }
    assert_eq!(flood.turns(), ["one", "effect", "two", "effect"]);
    assert_eq!(flood.shown(PropertyId::AccessibleLabel), "two".into());
}

/// Whatever comes after posted callbacks finds their changes in the controls.
#[test]
fn handlers_find_what_posted_callbacks_have_changed() {
    type Cause = fn(&Application, NodeId, NodeId);
    let causes: [(EventKind, Cause); 2] = [
        (EventKind::Closed, |app, window, _| {
            app.close(window).unwrap();
        }),
        (EventKind::Click, |app, _, button| {
            app.perform(button, &Action::Click).unwrap();
        }),
    ];
    for (event, cause) in causes {
        let flood = Flood::new();
        let (window, button) = (flood.window, flood.button);
        let node = match event {
            EventKind::Click => button,
            _ => window,
        };
        let (app, platform) = (&flood.harness.app, &flood.harness.platform);
        let (app, platform) = (app.clone(), Rc::clone(platform));
        let sender = flood.sender.clone();
        flood.harness.on(node, event, move |_| {
            let text = app.property(button, PropertyId::Text).unwrap();
            assert_ne!(text, "".into());
            let shown = platform.control(button, |c| c.properties[&PropertyId::Text].clone());
            assert_eq!(shown, text);
            sender.send("handled").unwrap();
        });
        let first = move |app: &Application| {
            cause(app, window, button);
            app.set(button, PropertyId::Text, "first").unwrap();
        };
        flood.poster.post(first).unwrap();
        let second = move |app: &Application| app.set(button, PropertyId::Text, "second").unwrap();
        flood.poster.post(second).unwrap();
        assert_eq!(flood.turn(), ["handled"]);
    }
}

/// Also after `quit`, when the batch waits for a new effect, and when a callback has
/// panicked.
#[test]
fn handlers_wait_for_the_batch_of_posted_callbacks() {
    type Change = fn(&Application, NodeId);
    let nest: Change = |app, window| {
        app.create_effect(window, &[], move |app| {
            app.create_effect(window, &[], |_| {}).unwrap();
        })
        .unwrap();
    };
    let close: Change = |app, window| app.close(window).unwrap();
    let quit: Change = |app, _| app.quit();
    let close_and_panic: Change = |app, window| {
        app.close(window).unwrap();
        panic!("a callback panics");
    };
    let changes: [&[Change]; 5] = [
        &[quit],
        &[close, nest],
        &[nest, close],
        &[nest, quit],
        &[close_and_panic],
    ];
    for changes in changes {
        let flood = Flood::new();
        let (window, button) = (flood.window, flood.button);
        let platform = Rc::clone(&flood.harness.platform);
        let sender = flood.sender.clone();
        flood.harness.on(window, EventKind::Closed, move |_| {
            let shown = platform.control(button, |c| c.properties[&PropertyId::Text].clone());
            assert_eq!(shown, "new".into());
            sender.send("handled").unwrap();
        });
        let set = move |app: &Application| app.set(button, PropertyId::Text, "new").unwrap();
        flood.poster.post(set).unwrap();
        for &change in changes {
            let change = move |app: &Application| change(app, window);
            flood.poster.post(change).unwrap();
        }
        let app = &flood.harness.app;
        while app.is_turn_requested() {
            let turn = std::panic::AssertUnwindSafe(|| app.run_turn());
            // A callback has, not the handler.
            if std::panic::catch_unwind(turn).is_err() {
                assert_eq!(flood.said(), [""; 0]);
            }
        }
        assert_eq!(flood.said(), ["handled"]);
    }
}

/// `focus` comes last, whatever the callbacks after it change.
#[test]
fn a_posted_callback_gives_the_focus_to_what_it_creates() {
    let flood = Flood::new();
    let (window, button) = (flood.window, flood.button);
    let create = move |app: &Application| {
        let new = app.create(WidgetKind::TextInput).unwrap();
        let column = app.children(window).unwrap()[0];
        app.append(column, new).unwrap();
        app.focus(new).unwrap();
    };
    flood.poster.post(create).unwrap();
    let change = move |app: &Application| app.set(button, PropertyId::Text, "x").unwrap();
    flood.poster.post(change).unwrap();
    let app = &flood.harness.app;
    flood.turns();
    let column = app.children(window).unwrap()[0];
    let new = app.children(column).unwrap()[1];
    assert_eq!(flood.harness.platform.focus.get(), Some(new));
}

/// What was put off for the callback that panics has the next turn.
#[test]
fn a_panic_loses_no_change_of_the_callbacks_before_it() {
    let flood = Flood::new();
    let (app, button) = (&flood.harness.app, flood.button);
    let change = move |app: &Application| app.set(button, PropertyId::Text, "x").unwrap();
    flood.poster.post(change).unwrap();
    flood.poster.post(|_| panic!("a callback panics")).unwrap();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        while app.run_turn().is_ok() {}
    }))
    .unwrap_err();
    if flood.shown(PropertyId::Text) != "x".into() {
        assert!(app.is_turn_requested());
        flood.turn();
    }
    assert_eq!(flood.shown(PropertyId::Text), "x".into());
    assert!(!app.is_turn_requested());
}

/// Nor its own changes, which the handlers after it find in the controls.
#[test]
fn a_callback_that_panics_loses_no_change() {
    let flood = Flood::new();
    let (app, button) = (&flood.harness.app, flood.button);
    let platform = Rc::clone(&flood.harness.platform);
    let sender = flood.sender.clone();
    flood.harness.on(button, EventKind::Click, move |_| {
        let shown = platform.control(button, |c| c.properties[&PropertyId::Text].clone());
        assert_eq!(shown, "x".into());
        sender.send("handled").unwrap();
    });
    let change = move |app: &Application| {
        app.set(button, PropertyId::Text, "x").unwrap();
        panic!("a callback panics");
    };
    flood.poster.post(change).unwrap();
    let turn = std::panic::AssertUnwindSafe(|| app.run_turn());
    std::panic::catch_unwind(turn).unwrap_err();
    assert!(app.is_turn_requested());
    flood.harness.platform.click(button);
    assert_eq!(flood.turn(), ["handled"]);
    assert!(!app.is_turn_requested());
}

/// It stays stale, so each turn that settles panics.
#[test]
fn a_signal_that_always_panics_keeps_nothing_else_from_running() {
    let flood = Flood::new();
    let app = &flood.harness.app;
    let source = app.create_source().unwrap();
    let is_first = std::cell::Cell::new(true);
    app.create_derived(&[source], move |_| {
        assert!(is_first.take(), "the signal panics");
        true
    })
    .unwrap();
    flood.turn();
    let change = move |app: &Application| app.source_changed(source).unwrap();
    flood.poster.post(|_| {}).unwrap();
    flood.poster.post(change).unwrap();
    // Until nothing asks for a turn any more.
    let said = || {
        for _ in 0..10 {
            if !app.is_turn_requested() {
                return flood.said();
            }
            let turn = std::panic::AssertUnwindSafe(|| app.run_turn());
            std::panic::catch_unwind(turn).unwrap_err();
        }
        panic!("the turns do not end");
    };
    assert_eq!(said(), [""; 0]);
    flood.post("posted", |_| {});
    flood.post("posted too", |_| {});
    flood.harness.platform.click(flood.button);
    assert_eq!(said(), ["click", "posted", "posted too"]);
}

/// The effects end with the window, so the turn settles.
#[test]
fn an_endless_chain_of_new_effects_does_not_keep_a_window_open() {
    fn again(app: &Application, node: NodeId) {
        let next = move |app: &Application| again(app, node);
        app.create_effect(node, &[], next).unwrap();
    }
    type End = fn(&Application, NodeId);
    let ends: [End; 2] = [
        |app, _| app.quit(),
        |app, window| app.close(window).unwrap(),
    ];
    for end in ends {
        let flood = Flood::new();
        let window = flood.window;
        flood.post("first", move |app| {
            again(app, window);
            end(app, window);
        });
        assert_eq!(flood.turn(), ["first", "closed"]);
        assert!(flood.harness.app.is_finished());
    }
}

#[test]
fn an_error_does_not_keep_the_rest_from_running() {
    let flood = Flood::new();
    flood.post("first", |_| {});
    flood.post("second", |_| {});
    // It never settles.
    let app = flood.harness.app.clone();
    let source = app.create_source().unwrap();
    let again = app.clone();
    app.create_effect(flood.button, &[source], move |_| {
        again.source_changed(source).unwrap();
    })
    .unwrap();
    for word in ["first", "second"] {
        app.source_changed(source).unwrap();
        assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
        assert_eq!(flood.said(), [word]);
        assert_eq!(app.is_turn_requested(), word == "first");
    }
}

#[test]
fn quit_overtakes_what_was_posted_before_it() {
    let flood = Flood::new();
    let (released, on) = channel();
    let poster = flood.poster.clone();
    flood.post("first", move |_| {
        thread::spawn(move || poster.quit().unwrap())
            .join()
            .unwrap();
    });
    for _ in 0..2 {
        let release = Released(released.clone());
        flood.post("not run", move |_| drop(release));
    }
    flood.harness.platform.click(flood.button);
    assert_eq!(flood.turn(), ["click", "first", "closed"]);
    assert!(flood.harness.app.is_finished());

    // Neither in a further turn, for which nothing asks.
    assert_eq!(flood.turn(), [""; 0]);
    let release = Released(released);
    flood.post("not run", move |_| drop(release));
    assert_eq!(flood.turn(), [""; 0]);
    assert!(!flood.harness.app.is_turn_requested());
    assert!(on.try_recv().is_err(), "it is still to be released");
    let Flood {
        harness, poster, ..
    } = flood;
    drop(harness);
    let here = thread::current().id();
    assert_eq!(on.try_iter().collect::<Vec<_>>(), [here; 3]);
    assert_eq!(poster.quit(), Err(ApplicationGone));
}

/// Those that wait are handled, although `quit` comes first.
#[test]
fn quit_from_any_place_comes_after_input_and_before_posted_callbacks() {
    type Quit = fn(&Application);
    for quit in [
        |app: &Application| app.quit(),
        |app: &Application| app.poster().quit().unwrap(),
    ] as [Quit; 2]
    {
        // Between two turns, with input and callbacks that wait.
        let flood = Flood::new();
        flood.post("not run", |_| {});
        flood.harness.platform.click(flood.button);
        quit(&flood.harness.app);
        quit(&flood.harness.app);
        assert!(!flood.harness.app.is_finished());
        assert_eq!(flood.turn(), ["click", "closed"]);
        assert!(flood.harness.app.is_finished());

        // In a posted callback, with one that has time in the same turn.
        let flood = Flood::new();
        let sender = flood.sender.clone();
        flood
            .poster
            .post(move |app| {
                sender.send("first").unwrap();
                quit(app);
            })
            .unwrap();
        flood.post("not run", |_| {});
        assert_eq!(flood.turn(), ["first", "closed"]);

        // In a handler, with input that waits.
        let flood = Flood::new();
        let (app, sender) = (flood.harness.app.clone(), flood.sender.clone());
        flood.harness.on(flood.button, EventKind::Click, move |_| {
            sender.send("click").unwrap();
            quit(&app);
        });
        for _ in 0..2 {
            flood.harness.platform.click(flood.button);
        }
        assert_eq!(flood.turn(), ["click", "click", "closed"]);
        assert!(flood.harness.app.is_finished());
    }
}

/// Applications save there.
#[test]
fn the_handler_of_closed_finds_what_was_typed_before_quit() {
    let harness = Harness::new();
    let (window, column) = harness.window();
    let input = harness.child(column, WidgetKind::TextInput);
    harness.turn();
    let (sender, said) = channel();
    let changes = sender.clone();
    harness.on(input, EventKind::Change, move |event| {
        changes.send(event.value.clone().unwrap()).unwrap();
    });
    let app = harness.app.clone();
    harness.on(window, EventKind::Closed, move |_| {
        let value = app.property(input, PropertyId::Value).unwrap();
        sender.send(value).unwrap();
    });
    let typed = |value: &str| InputEvent::Edit {
        node: input,
        value: value.into(),
    };
    // More than a turn may have rounds for what arises in it.
    let last = 150;
    for number in 0..=last {
        harness.platform.sink.push(typed(&number.to_string()));
    }
    let poster = harness.app.poster();
    thread::spawn(move || poster.quit().unwrap())
        .join()
        .unwrap();
    harness.turn();
    assert!(harness.app.is_finished());
    let said: Vec<_> = said.try_iter().collect();
    assert_eq!(said.len(), last + 2);
    let last = last.to_string();
    assert_eq!(said[said.len() - 2..], [(*last).into(), (*last).into()]);
}

/// A handler may cause input for ever. What counts is that which waits when the
/// handler that quits has returned.
#[test]
fn quit_does_not_wait_for_input_that_comes_later() {
    let flood = Flood::new();
    let (app, sender) = (flood.harness.app.clone(), flood.sender.clone());
    let platform = Rc::clone(&flood.harness.platform);
    let button = flood.button;
    flood.harness.on(button, EventKind::Click, move |_| {
        sender.send("click").unwrap();
        app.quit();
        platform.click(button);
    });
    flood.harness.platform.click(button);
    assert_eq!(flood.turn(), ["click", "click", "closed"]);
    assert!(!flood.harness.app.is_turn_requested());
}

/// A binding may catch the panic and go on.
#[test]
fn a_panic_does_not_keep_the_rest_from_running() {
    let flood = Flood::new();
    let (app, sender) = (flood.harness.app.clone(), flood.sender.clone());
    let is_first = std::cell::Cell::new(true);
    flood.harness.on(flood.button, EventKind::Click, move |_| {
        sender.send("click").unwrap();
        assert!(!is_first.take(), "the first click panics");
    });
    let panics = || {
        let turn = std::panic::AssertUnwindSafe(|| app.run_turn());
        std::panic::catch_unwind(turn).unwrap_err();
        assert!(app.is_turn_requested());
        flood.said()
    };
    for _ in 0..2 {
        flood.harness.platform.click(flood.button);
    }
    assert_eq!(panics(), ["click"]);
    assert_eq!(flood.turn(), ["click"]);

    flood.post("panics", |_| panic!("a callback panics"));
    flood.post("after it", |_| {});
    assert_eq!(panics(), ["panics"]);
    assert_eq!(flood.turn(), ["after it"]);
    assert!(!app.is_turn_requested());

    let sender = flood.sender.clone();
    flood.post("panics", |_| panic!("a callback panics"));
    let after = move |_: &Application| {
        sender.send("after a turn").unwrap();
        Ok(())
    };
    flood.poster.post_after_turn(after).unwrap();
    assert_eq!(panics(), ["panics"]);
    assert_eq!(flood.turn(), ["after a turn"]);

    flood.post("panics", |app| {
        app.quit();
        panic!("a callback panics");
    });
    assert_eq!(panics(), ["panics"]);
    assert_eq!(flood.turn(), ["closed"]);
}

/// Whoever wants something done before the end posts it, and quits in there.
#[test]
fn a_posted_callback_that_quits_comes_after_the_others() {
    let flood = Flood::new();
    flood.post("first", |_| {});
    flood.post("second", |_| {});
    flood.post("last", Application::quit);
    let turns: Vec<_> = (0..3).flat_map(|_| flood.turn()).collect();
    assert_eq!(turns, ["first", "second", "last", "closed"]);
}

#[test]
fn a_question_for_the_clipboard_that_a_backend_forgets_has_an_empty_answer() {
    let harness = Harness::new();
    harness.window();
    let log = Rc::new(RefCell::new(Vec::new()));
    let taken = Rc::clone(&log);
    let paste = move |text| taken.borrow_mut().push(text);
    harness.app.paste_text(paste).unwrap();
    harness.turn();
    harness.turn();
    assert_eq!(*log.borrow(), [""]);
}
