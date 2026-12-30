//! A Message: a question over a window, which is answered once.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, Answer, EventKind, InputError, InputEvent, NodeId, Op, PropertyId,
    TurnError, UsageError, WidgetKind,
};

use crate::support::Ui;

type Log = Rc<RefCell<Vec<String>>>;

struct Scene {
    ui: Ui,
    window: NodeId,
    input: NodeId,
    log: Log,
}

/// The texts of `confirm`, `reject` and `cancel`.
type Buttons = [&'static str; 3];

const ALL: Buttons = ["Save", "Don't save", "Cancel"];

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(400., 300.);
        let input = ui.add(window, WidgetKind::TextInput, &[]);
        let log = Log::default();
        let scene = Scene {
            ui,
            window,
            input,
            log,
        };
        scene.follow(window, EventKind::Closed, "window closed");
        scene.ui.headless.run().unwrap();
        scene
    }

    fn follow(&self, node: NodeId, event: EventKind, entry: &'static str) {
        let log = Rc::clone(&self.log);
        let push = move |_: &_| log.borrow_mut().push(entry.into());
        self.ui.app.set_handler(node, event, push).unwrap();
    }

    /// A message whose answers are logged by their names.
    fn message(&self, buttons: Buttons) -> NodeId {
        let message = self.ui.app.create(WidgetKind::Message).unwrap();
        for (answer, text) in Answer::ALL.into_iter().zip(buttons) {
            let app = &self.ui.app;
            app.set(message, answer.property(), text).unwrap();
            self.follow(message, answer.event(), answer.name());
        }
        message
    }

    fn open(&self, buttons: Buttons) -> NodeId {
        let message = self.message(buttons);
        self.ui.app.open(message, self.window).unwrap();
        self.ui.headless.run().unwrap();
        message
    }

    fn push(&self, event: InputEvent) {
        self.ui.sink.push(event);
    }

    fn run(&self) {
        self.ui.headless.run().unwrap();
    }

    fn logged(&self) -> Vec<String> {
        self.log.take()
    }

    /// Whether the control below has the keyboard focus.
    fn has_focus(&self) -> bool {
        self.ui
            .headless
            .control(self.input)
            .is_some_and(|c| c.focused)
    }

    fn is_there(&self, node: NodeId) -> bool {
        self.ui.app.kind(node).is_ok()
    }
}

#[test]
fn a_message_is_answered_once_and_gone_after_its_handler() {
    let scene = Scene::new();
    for answer in Answer::ALL {
        let node = scene.open(ALL);
        assert_eq!(scene.ui.app.roots(), [scene.window, node]);
        assert_eq!(scene.ui.app.owner(node), Ok(Some(scene.window)));
        assert!(scene.ui.app.observe(node).unwrap().is_some());

        scene.push(InputEvent::Answer { node, answer });
        // The second click of a double click, on whatever button, and a key.
        scene.push(InputEvent::Answer {
            node,
            answer: Answer::Reject,
        });
        scene.push(InputEvent::Enter { node });
        scene.push(InputEvent::CloseRequested { node });
        scene.run();
        assert_eq!(scene.logged(), [answer.name()]);
        assert!(!scene.is_there(node));
        assert_eq!(scene.ui.headless.control(node), None);
        assert_eq!(scene.ui.app.roots(), [scene.window]);
    }
}

#[test]
fn without_a_handler_an_answer_only_takes_it_away() {
    let scene = Scene::new();
    let message = scene.ui.app.create(WidgetKind::Message).unwrap();
    scene.ui.app.open(message, scene.window).unwrap();
    scene.run();
    let confirm = Action::Answer(Answer::Confirm);
    scene.ui.app.perform(message, &confirm).unwrap();
    scene.run();
    assert!(!scene.is_there(message));
}

#[test]
fn enter_confirms_and_escape_leaves_what_it_can() {
    let scene = Scene::new();
    let cases: [(Buttons, Option<&str>); 4] = [
        (ALL, Some("cancel")),
        (["Delete", "", "Cancel"], Some("cancel")),
        (["OK", "", ""], Some("confirm")),
        (["Yes", "No", ""], None),
    ];
    for (buttons, escaped) in cases {
        let message = scene.open(buttons);
        scene.ui.headless.press_escape(message);
        scene.run();
        assert_eq!(scene.logged(), Vec::from_iter(escaped), "{buttons:?}");
        assert_eq!(scene.is_there(message), escaped.is_none());
        if escaped.is_some() {
            scene.open(buttons);
        }
        let message = scene.ui.app.roots()[1];
        scene.ui.headless.press_enter(message);
        scene.run();
        assert_eq!(scene.logged(), ["confirm"], "{buttons:?}");
    }
}

#[test]
fn a_button_without_a_text_is_not_there_but_the_first_always_is() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let message = scene.open(["", "\n", "Can\ncel"]);
    let texts = Answer::ALL.map(|answer| app.property(message, answer.property()).unwrap());
    assert_eq!(texts, ["OK", "", "Cancel"].map(Into::into));
    assert_eq!(
        app.answers(message),
        Ok(vec![Answer::Confirm, Answer::Cancel])
    );
    assert_eq!(app.answers(scene.window), Ok(Vec::new()));

    let Err(ActionError::Failed(reason)) = app.perform(message, &Action::Answer(Answer::Reject))
    else {
        panic!("there is no such button");
    };
    assert_eq!(
        reason,
        "the Message has no button reject, only: confirm, cancel"
    );
    // It went while the click was on its way.
    scene.push(InputEvent::Answer {
        node: message,
        answer: Answer::Reject,
    });
    scene.run();
    assert_eq!(scene.logged(), [""; 0]);
    assert!(scene.is_there(message));
    for action in [Action::Click, Action::Close, Action::Focus] {
        let refused = app.perform(message, &action);
        assert_eq!(refused, Err(ActionError::Unsupported), "{action:?}");
    }
}

#[test]
fn the_window_behind_a_message_cannot_be_operated() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    app.perform(scene.input, &Action::Focus).unwrap();
    let message = scene.open(ALL);
    let refused = app.perform(scene.input, &Action::Submit);
    assert_eq!(refused, Err(ActionError::Covered(message)));
    assert!(!scene.has_focus());

    scene.push(InputEvent::CloseRequested { node: scene.window });
    scene.run();
    assert_eq!(scene.logged(), [""; 0]);

    // Hidden, it stays open and is in nobody's way, and nothing can answer it.
    app.set(message, PropertyId::Visible, false).unwrap();
    scene.run();
    let confirm = Action::Answer(Answer::Confirm);
    assert_eq!(app.perform(message, &confirm), Err(ActionError::Hidden));
    scene.push(InputEvent::Enter { node: message });
    scene.run();
    assert_eq!(scene.logged(), [""; 0]);
    assert!(scene.has_focus());
    app.perform(scene.input, &Action::Submit).unwrap();

    app.set(message, PropertyId::Visible, true).unwrap();
    scene.run();
    app.perform(message, &confirm).unwrap();
    scene.run();
    assert_eq!(scene.logged(), ["confirm"]);
    assert!(scene.has_focus());
}

#[test]
fn the_last_one_opened_is_answered_first_whatever_kind_it_is() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let first = scene.open(["1", "", ""]);
    let dialog = app.create(WidgetKind::Dialog).unwrap();
    scene.ui.add(dialog, WidgetKind::Label, &[]);
    app.open(dialog, scene.window).unwrap();
    let last = scene.message(["2", "", ""]);
    app.open(last, dialog).unwrap();
    scene.run();
    let confirm = Action::Answer(Answer::Confirm);
    assert_eq!(
        app.perform(first, &confirm),
        Err(ActionError::Covered(last))
    );
    assert_eq!(
        app.perform(dialog, &Action::Close),
        Err(ActionError::Covered(last))
    );
    scene.push(InputEvent::Answer {
        node: first,
        answer: Answer::Confirm,
    });
    scene.run();
    assert!(scene.is_there(first));

    // The question goes with the Dialog that it is over, without an answer.
    app.close(dialog).unwrap();
    scene.run();
    assert!(!scene.is_there(last) && scene.logged().is_empty());
    app.perform(first, &confirm).unwrap();
    scene.run();
    assert_eq!(scene.logged(), ["confirm"]);
}

#[test]
fn a_handler_opens_the_next_question_closes_the_window_or_quits() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let first = scene.message(["Next", "", ""]);
    let next = scene.message(ALL);
    let (window, handle) = (scene.window, app.clone());
    let open = move |_: &_| handle.open(next, window).unwrap();
    app.set_handler(first, EventKind::Confirm, open).unwrap();
    let handle = app.clone();
    let close = move |_: &_| handle.close(window).unwrap();
    app.set_handler(next, EventKind::Reject, close).unwrap();

    app.open(first, window).unwrap();
    scene.run();
    app.perform(first, &Action::Answer(Answer::Confirm))
        .unwrap();
    scene.run();
    assert_eq!(app.roots(), [window, next]);
    app.perform(next, &Action::Answer(Answer::Reject)).unwrap();
    scene.run();
    assert_eq!(scene.logged(), ["window closed"]);
    assert!(app.is_finished());

    let scene = Scene::new();
    let message = scene.open(ALL);
    let handle = scene.ui.app.clone();
    let quit = move |_: &_| handle.quit();
    let app = &scene.ui.app;
    app.set_handler(message, EventKind::Confirm, quit).unwrap();
    app.perform(message, &Action::Answer(Answer::Confirm))
        .unwrap();
    scene.run();
    assert!(app.is_finished());
}

#[test]
fn a_question_that_goes_with_its_window_has_no_answer() {
    let scene = Scene::new();
    let message = scene.open(ALL);
    scene.ui.app.close(scene.window).unwrap();
    // Too late.
    scene.push(InputEvent::Enter { node: message });
    scene.run();
    assert_eq!(scene.logged(), ["window closed"]);
    assert!(scene.ui.app.is_finished());

    let scene = Scene::new();
    scene.open(ALL);
    scene.ui.app.quit();
    scene.run();
    assert_eq!(scene.logged(), ["window closed"]);
    assert!(scene.ui.app.is_finished());

    let scene = Scene::new();
    let message = scene.open(ALL);
    scene.ui.app.destroy(message).unwrap();
    scene.run();
    assert_eq!(scene.logged(), [""; 0]);
    assert_eq!(scene.ui.app.roots(), [scene.window]);
}

#[test]
fn a_message_is_hidden_with_its_owner_and_waits() {
    let scene = Scene::new();
    let message = scene.open(ALL);
    let app = &scene.ui.app;
    app.set(scene.window, PropertyId::Visible, false).unwrap();
    scene.run();
    assert_eq!(app.observe(message), Ok(None));
    let answer = Action::Answer(Answer::Confirm);
    assert_eq!(app.perform(message, &answer), Err(ActionError::Hidden));
    // A click that was on its way.
    scene.push(InputEvent::Answer {
        node: message,
        answer: Answer::Confirm,
    });
    scene.run();
    assert_eq!(scene.logged(), [""; 0]);
    assert_eq!(app.roots(), [scene.window, message]);

    app.set(scene.window, PropertyId::Visible, true).unwrap();
    scene.run();
    assert!(app.observe(message).unwrap().is_some());
    app.perform(message, &answer).unwrap();
    scene.run();
    assert_eq!(scene.logged(), ["confirm"]);
}

#[test]
fn a_message_goes_without_an_answer_with_an_owner_that_is_destroyed() {
    let scene = Scene::new();
    let message = scene.open(ALL);
    scene.ui.app.destroy(scene.window).unwrap();
    scene.run();
    assert_eq!(scene.logged(), [""; 0]);
    assert!(!scene.is_there(message));
    assert_eq!(scene.ui.app.roots(), []);
}

#[test]
fn a_handler_destroys_the_window_under_its_question() {
    let scene = Scene::new();
    let message = scene.open(ALL);
    let (app, window) = (scene.ui.app.clone(), scene.window);
    let log = Rc::clone(&scene.log);
    let handler = move |_: &_| {
        log.borrow_mut().push("confirm".into());
        app.destroy(window).unwrap();
    };
    scene
        .ui
        .app
        .set_handler(message, EventKind::Confirm, handler)
        .unwrap();
    scene.push(InputEvent::Enter { node: message });
    scene.run();
    // The window is destroyed, not closed, and nothing is wrong.
    assert_eq!(scene.logged(), ["confirm"]);
    assert!(!scene.is_there(message) && !scene.is_there(window));
}

#[test]
fn what_a_message_cannot_do_is_refused_and_changes_nothing() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let kind = WidgetKind::Message;
    let message = scene.message(ALL);
    let label = app.create(WidgetKind::Label).unwrap();
    let column = app.create(WidgetKind::Column).unwrap();
    assert_eq!(app.add_root(message), Err(UsageError::NeedsOwner(kind)));
    assert_eq!(app.detach(message), Err(UsageError::AlwaysRoot(kind)));
    assert!(app.append(message, label).is_err());
    assert!(app.append(column, message).is_err());
    let event = EventKind::Closed;
    assert_eq!(
        app.close(message),
        Err(UsageError::NoSuchEvent { kind, event })
    );
    app.open(message, scene.window).unwrap();
    assert_eq!(
        app.open(message, scene.window),
        Err(UsageError::AlreadyOpen(kind))
    );
    let dialog = app.create(WidgetKind::Dialog).unwrap();
    assert_eq!(
        app.open(dialog, message),
        Err(UsageError::InvalidOwner(kind))
    );
    scene.run();
    assert_eq!(app.roots(), [scene.window, message]);

    // The platform reports what no Message, or only a Message, has.
    let event = InputEvent::Click { node: message };
    scene.push(event.clone());
    let refused = InputError::WrongKind { event, kind };
    assert_eq!(scene.ui.headless.run(), Err(TurnError::Input(refused)));
    let event = InputEvent::Answer {
        node: scene.window,
        answer: Answer::Confirm,
    };
    scene.push(event.clone());
    let kind = WidgetKind::Window;
    let refused = InputError::WrongKind { event, kind };
    assert_eq!(scene.ui.headless.run(), Err(TurnError::Input(refused)));
}

#[test]
fn the_backend_gets_texts_and_no_frame() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    scene.ui.tap.batches.take();
    let message = scene.open(ALL);
    let batches = scene.ui.tap.batches.take();
    let is_frame = |op: &&Op| matches!(op, Op::SetFrame { node, .. } if *node == message);
    assert_eq!(batches.iter().flatten().find(is_frame), None);
    app.set(message, PropertyId::Confirm, "Save (4)").unwrap();
    scene.run();
    let shown = scene.ui.headless.control(message).unwrap();
    assert_eq!(shown.value(PropertyId::Confirm), Some(&"Save (4)".into()));
}
