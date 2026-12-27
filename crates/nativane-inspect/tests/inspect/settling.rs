//! Requests to an application that has more to do than one turn has time for. How
//! much that is, nothing tells: only the limit of the caller ends the wait.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use nativane_core::{Application, EventKind, NodeId, POST_BUDGET, Poster, PropertyId, WidgetKind};
use nativane_inspect::protocol::{ActionResult, MethodResult, PropertyValue, codes};

use crate::actions::{act, controls, is_echo};
use crate::support::{Asked, Ui};

/// Keeps the application busy.
fn work(duration: Duration) {
    let start = Instant::now();
    while start.elapsed() < duration {
        std::hint::spin_loop();
    }
}

/// What an application posts to itself: something that ends.
#[derive(Clone, Copy, Debug)]
struct Backlog {
    pieces: usize,
    each: Duration,
    /// Whether each piece posts the next, instead of all being there at once.
    is_chain: bool,
}

const fn pieces(pieces: usize, milliseconds: u64) -> Backlog {
    Backlog {
        pieces,
        each: Duration::from_millis(milliseconds),
        is_chain: false,
    }
}

const fn chain(length: usize, milliseconds: u64) -> Backlog {
    Backlog {
        is_chain: true,
        ..pieces(length, milliseconds)
    }
}

const BACKLOGS: [Backlog; 6] = [
    pieces(1, 0),
    pieces(12, 10),
    pieces(100, 1),
    pieces(100, 0),
    chain(12, 10),
    chain(100, 0),
];

impl Backlog {
    /// Each piece adds a Label to `column`.
    fn post(self, poster: &Poster, column: NodeId) {
        for _ in 0..if self.is_chain { 1 } else { self.pieces } {
            let piece = move |app: &Application| {
                let label = app.create(WidgetKind::Label).unwrap();
                app.append(column, label).unwrap();
                work(self.each);
                if self.is_chain && self.pieces > 1 {
                    let pieces = self.pieces - 1;
                    Backlog { pieces, ..self }.post(&app.poster(), column);
                }
            };
            poster.post(piece).unwrap();
        }
    }
}

/// A window with a button and a column for labels.
struct Busy {
    ui: Ui,
    button: NodeId,
    labels: NodeId,
}

impl Busy {
    fn new() -> Busy {
        let ui = controls();
        let column = ui.app.children(ui.app.roots()[0]).unwrap()[0];
        let button = ui.app.children(column).unwrap()[0];
        let labels = ui.add(column, WidgetKind::Column, "labels", "");
        ui.headless.run().unwrap();
        Busy { ui, button, labels }
    }

    fn labels(&self) -> usize {
        self.ui.app.children(self.labels).unwrap().len()
    }

    fn click(&self) -> Asked {
        let click = r#"{"target":"button","action":"click"}"#;
        self.ui.ask("action", click)
    }

    /// Runs turns until the application has settled for the request.
    fn wait(&self, asked: &mut Asked) {
        while asked.is_settling() {
            asked.turn(&self.ui.app);
        }
    }
}

fn result(asked: &Asked) -> ActionResult {
    match asked.result() {
        Some(Ok(MethodResult::Action(result))) => *result,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_action_waits_for_everything_that_it_causes() {
    for backlog in BACKLOGS {
        let busy = Busy::new();
        let (poster, labels) = (busy.ui.app.poster(), busy.labels);
        busy.ui
            .app
            .set_handler(busy.button, EventKind::Click, move |_| {
                backlog.post(&poster, labels);
            })
            .unwrap();
        let mut asked = busy.click();
        if backlog.each >= POST_BUDGET {
            // The rest is left to the loop, which has other things to do as well.
            assert!(asked.is_settling() && busy.labels() == 1, "{backlog:?}");
        }
        busy.wait(&mut asked);
        assert_eq!(result(&asked).turn_error, None, "{backlog:?}");
        assert_eq!(busy.labels(), backlog.pieces, "{backlog:?}");
    }
}

#[test]
fn every_request_waits_for_what_was_posted_before_it() {
    let requests = [
        ("tree", "{}"),
        ("node", r#"{"target":"labels"}"#),
        ("issues", "{}"),
        ("action", r#"{"target":"button","action":"click"}"#),
    ];
    for backlog in BACKLOGS {
        // All of them wait in the same way.
        let is_short = backlog.pieces < 100;
        let requests = requests.iter().filter(|r| is_short || r.0 == "action");
        for (method, params) in requests {
            let busy = Busy::new();
            let clicked_at = Arc::new(AtomicUsize::new(0));
            let (app, labels, at) = (busy.ui.app.clone(), busy.labels, Arc::clone(&clicked_at));
            busy.ui
                .app
                .set_handler(busy.button, EventKind::Click, move |_| {
                    at.store(app.children(labels).unwrap().len(), Ordering::Relaxed);
                })
                .unwrap();
            backlog.post(&busy.ui.app.poster(), busy.labels);
            let mut asked = busy.ui.ask(method, params);
            if backlog.each >= POST_BUDGET {
                assert!(asked.is_settling() && busy.labels() == 1, "{backlog:?}");
            }
            busy.wait(&mut asked);
            assert_eq!(busy.labels(), backlog.pieces, "{backlog:?}");
            match asked.result().unwrap().unwrap() {
                MethodResult::Tree(tree) => {
                    let column = &tree.roots[0].children[0];
                    assert_eq!(column.children[3].children.len(), backlog.pieces);
                }
                MethodResult::Node(node) => assert_eq!(node.children.len(), backlog.pieces),
                MethodResult::Issues(_) => {}
                MethodResult::Action(result) => {
                    assert_eq!(result.turn_error, None, "{backlog:?}");
                    assert_eq!(clicked_at.load(Ordering::Relaxed), backlog.pieces);
                }
                MethodResult::Screenshot(_) => panic!("no picture was asked for"),
            }
        }
    }
}

#[test]
fn a_node_that_posted_work_makes_can_be_operated() {
    let busy = Busy::new();
    let poster = busy.ui.app.poster();
    pieces(12, 10).post(&poster, busy.labels);
    let labels = busy.labels;
    let make = move |app: &Application| {
        let check = app.create(WidgetKind::Checkbox).unwrap();
        app.set(check, PropertyId::Id, "late").unwrap();
        app.append(labels, check).unwrap();
    };
    poster.post(make).unwrap();
    let node = act(&busy.ui, "late", "toggle").unwrap().node.unwrap();
    assert_eq!(node.properties["checked"], PropertyValue::Bool(true));
}

/// The loop has the error of its turn already.
#[test]
fn the_client_hears_of_errors_in_the_turns_of_the_loop() {
    for is_before in [true, false] {
        let busy = Busy::new();
        let app = &busy.ui.app;
        let input = app.children(app.parent(busy.button).unwrap().unwrap());
        let input = input.unwrap()[1];
        busy.ui.headless.send_echoes(true);
        let poster = app.poster();
        let post = move || {
            for piece in 0..3 {
                let fails = move |app: &Application| {
                    if piece == 1 {
                        // An echo: the backend fires the signal of its own change.
                        app.set(input, PropertyId::Value, "echo").unwrap();
                    }
                    work(POST_BUDGET);
                };
                poster.post(fails).unwrap();
            }
        };
        if is_before {
            post();
        } else {
            app.set_handler(busy.button, EventKind::Click, move |_| post())
                .unwrap();
        }
        let mut asked = busy.click();
        assert!(asked.is_settling());
        let failed = app.run_turn();
        assert!(is_echo(failed.as_ref().unwrap_err()));
        asked.go_on(app, &failed);
        assert_eq!(asked.handled.turn, Ok(()));
        busy.wait(&mut asked);
        let message = result(&asked).turn_error.unwrap();
        assert!(message.contains("invalid input: "), "{message}");
        assert_eq!(message.contains("pending"), is_before, "{message}");
    }
}

fn never_rests(app: &Application) {
    app.poster().post(never_rests).unwrap();
}

/// More comes in than there is time for.
fn floods(app: &Application) {
    for _ in 0..2 {
        app.poster().post(floods).unwrap();
    }
    work(POST_BUDGET);
}

#[test]
fn an_application_that_never_settles_answers_when_the_time_is_over() {
    for endless in [never_rests, floods] {
        let busy = Busy::new();
        let (app, button) = (busy.ui.app.clone(), busy.button);
        busy.ui
            .app
            .set_handler(button, EventKind::Click, move |_| {
                app.set(button, PropertyId::Text, "clicked").unwrap();
            })
            .unwrap();
        busy.ui.app.poster().post(endless).unwrap();
        let mut clicked = busy.click();
        for _ in 0..20 {
            assert!(clicked.is_settling());
            clicked.turn(&busy.ui.app);
        }
        // It is over for the time after the action as well.
        busy.ui.is_late.store(true, Ordering::Relaxed);
        clicked.turn(&busy.ui.app);
        // The action is complete nevertheless, and the answer says why it may not be
        // the last word.
        let clicked = result(&clicked);
        let text = clicked.node.unwrap().properties["text"].clone();
        assert_eq!(text, PropertyValue::String("clicked".into()));
        let message = clicked.turn_error.unwrap();
        assert!(message.contains("has not settled"), "{message}");
        // The others have no member for it.
        assert!(busy.ui.call("tree", "{}").is_ok());
        let error = busy.ui.call("node", r#"{"target":"none"}"#).unwrap_err();
        assert_eq!(error.code, codes::TARGET_NOT_FOUND);
    }
}

/// Not that the node is not there, which is only because the windows are gone.
#[test]
fn a_request_that_waits_when_the_application_quits_hears_that_it_is_ending() {
    let requests = [
        ("tree", "{}"),
        ("node", r#"{"target":"button"}"#),
        ("issues", "{}"),
        ("action", r#"{"target":"button","action":"click"}"#),
    ];
    for (method, params) in requests {
        // While it waits, or before it has begun.
        for is_waiting in [true, false] {
            let busy = Busy::new();
            busy.ui.app.poster().post(never_rests).unwrap();
            if !is_waiting {
                busy.ui.app.quit();
            }
            let mut asked = busy.ui.ask(method, params);
            if is_waiting {
                assert!(asked.is_settling());
                busy.ui.app.quit();
            }
            busy.wait(&mut asked);
            let error = asked.result().unwrap().unwrap_err();
            assert_eq!(error.code, codes::APPLICATION_ENDED, "{method}: {error:?}");
        }
    }
}

#[test]
fn a_request_that_waits_for_a_picture_when_the_application_quits_hears_the_same() {
    for (method, params) in [("tree", "{}"), ("node", r#"{"target":"button"}"#)] {
        let busy = Busy::new();
        busy.ui.headless.draw_later();
        busy.ui
            .app
            .set(busy.button, PropertyId::Text, "new")
            .unwrap();
        let asked = busy.ui.ask(method, params);
        assert!(asked.waiting().is_some(), "{method}");
        busy.ui.app.quit();
        busy.ui.app.run_turn().unwrap();
        let error = asked.result().unwrap().unwrap_err();
        assert_eq!(error.code, codes::APPLICATION_ENDED, "{method}: {error:?}");
    }
}
