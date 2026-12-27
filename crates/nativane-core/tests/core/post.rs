//! Posted work, when there is more of it than a turn has time for, and `quit`.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Instant;

use nativane_core::{
    Application, ApplicationGone, EventKind, InputEvent, NodeId, POST_BUDGET, Poster, PropertyId,
    TurnError, WidgetKind,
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
    let platform = std::rc::Rc::clone(&flood.harness.platform);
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
