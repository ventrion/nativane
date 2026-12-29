//! An OpenDialog and a SaveDialog: the platform's dialogs for files, which are answered once.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, Answer, CaptureError, EventKind, Files, InputError, InputEvent, NodeId,
    PropertyId, Rect, TurnError, UsageError, Value, WidgetKind,
};

use crate::support::Ui;

type Log = Rc<RefCell<Vec<String>>>;

struct Scene {
    ui: Ui,
    window: NodeId,
    log: Log,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(400., 300.);
        ui.add(window, WidgetKind::TextInput, &[]);
        let log = Log::default();
        let scene = Scene { ui, window, log };
        scene.follow(window, EventKind::Closed, "window closed");
        scene.run();
        scene
    }

    fn follow(&self, node: NodeId, event: EventKind, entry: &'static str) {
        let log = Rc::clone(&self.log);
        let push = move |event: &nativane_core::Event| {
            let entry = match &event.value {
                Some(Value::String(path)) => format!("{entry} {path}"),
                Some(Value::Strings(paths)) => format!("{entry} [{}]", paths.join(" ")),
                _ => entry.to_owned(),
            };
            log.borrow_mut().push(entry);
        };
        self.ui.app.set_handler(node, event, push).unwrap();
    }

    fn dialog(&self, kind: WidgetKind) -> NodeId {
        let dialog = self.ui.app.create(kind).unwrap();
        self.follow(dialog, EventKind::Confirm, "confirm");
        self.follow(dialog, EventKind::Cancel, "cancel");
        dialog
    }

    fn open(&self, kind: WidgetKind) -> NodeId {
        let dialog = self.dialog(kind);
        self.ui.app.open(dialog, self.window).unwrap();
        self.run();
        dialog
    }

    fn push(&self, node: NodeId, files: Files) {
        self.ui.sink.push(InputEvent::Files { node, files });
    }

    fn act(&self, node: NodeId, action: Action) -> Result<(), ActionError> {
        self.ui.app.perform(node, &action)
    }

    fn run(&self) {
        self.ui.headless.run().unwrap();
    }

    fn logged(&self) -> Vec<String> {
        self.log.take()
    }

    fn is_there(&self, node: NodeId) -> bool {
        self.ui.app.kind(node).is_ok()
    }
}

fn chosen(paths: &[&str]) -> Files {
    Files::Chosen(paths.iter().map(|path| path.to_string()).collect())
}

fn texts(paths: &[&str]) -> Value {
    let paths: Vec<_> = paths.iter().map(|path| path.to_string()).collect();
    Value::Strings(paths.into())
}

#[test]
fn the_paths_go_to_the_handler_and_the_dialog_is_gone_after_it() {
    let scene = Scene::new();
    let open = scene.open(WidgetKind::OpenDialog);
    assert_eq!(scene.ui.app.owner(open), Ok(Some(scene.window)));
    scene.push(open, chosen(&["/a b.txt", "/c"]));
    // What the platform says twice counts once.
    scene.push(open, Files::Cancelled);
    scene.run();
    assert_eq!(scene.logged(), ["confirm [/a b.txt /c]"]);
    assert!(!scene.is_there(open));

    let save = scene.open(WidgetKind::SaveDialog);
    scene.push(save, chosen(&["/new.txt"]));
    scene.run();
    assert_eq!(scene.logged(), ["confirm /new.txt"]);
    assert!(!scene.is_there(save));
}

#[test]
fn choosing_nothing_cancels() {
    for files in [Files::Cancelled, chosen(&[])] {
        for kind in [WidgetKind::OpenDialog, WidgetKind::SaveDialog] {
            let scene = Scene::new();
            let dialog = scene.open(kind);
            scene.push(dialog, files.clone());
            scene.run();
            assert_eq!(scene.logged(), ["cancel"]);
            assert!(!scene.is_there(dialog));
        }
    }
}

#[test]
fn a_path_that_is_no_text_cancels_and_the_user_and_the_developer_hear_of_it() {
    let scene = Scene::new();
    let dialog = scene.open(WidgetKind::OpenDialog);
    let names = vec!["b\u{fffd}d".to_owned()];
    scene.push(dialog, Files::WithoutPath(names.clone()));
    let kind = WidgetKind::OpenDialog;
    let error = InputError::WithoutPath { kind, names };
    assert_eq!(scene.ui.headless.run(), Err(TurnError::Input(error)));
    scene.run();
    assert_eq!(scene.logged(), ["cancel"]);
    let app = &scene.ui.app;
    let [window, message] = app.roots()[..] else {
        panic!("{:?}", app.roots());
    };
    assert_eq!(app.kind(message), Ok(WidgetKind::Message));
    assert_eq!(app.owner(message), Ok(Some(window)));
    let Ok(Value::String(text)) = app.property(message, PropertyId::Text) else {
        panic!("the message has no text");
    };
    assert!(text.starts_with("b\u{fffd}d\n"), "{text}");
    scene.act(message, Action::Answer(Answer::Confirm)).unwrap();
    scene.run();
    assert_eq!(app.roots(), [window]);
}

#[test]
fn a_handler_that_closes_the_window_leaves_no_message() {
    let scene = Scene::new();
    let dialog = scene.open(WidgetKind::SaveDialog);
    let (app, window) = (scene.ui.app.clone(), scene.window);
    let close = move |_: &_| app.destroy(window).unwrap();
    scene
        .ui
        .app
        .set_handler(dialog, EventKind::Cancel, close)
        .unwrap();
    scene.push(dialog, Files::WithoutPath(vec!["x".into()]));
    scene.ui.headless.run().unwrap_err();
    scene.run();
    assert!(scene.ui.app.roots().is_empty());
}

#[test]
fn a_dialog_that_cannot_be_shown_is_cancelled_with_an_error() {
    let scene = Scene::new();
    let dialog = scene.open(WidgetKind::SaveDialog);
    scene.push(dialog, Files::Failed("no portal".into()));
    let error = InputError::NoDialog {
        kind: WidgetKind::SaveDialog,
        reason: "no portal".into(),
    };
    assert_eq!(scene.ui.headless.run(), Err(TurnError::Input(error)));
    scene.run();
    assert_eq!(scene.logged(), ["cancel"]);
    assert_eq!(scene.ui.app.roots(), [scene.window]);
}

#[test]
fn an_action_answers_as_the_user_would() {
    let cases = [
        (Action::SetValue("/a".into()), "confirm [/a]"),
        (Action::SetValue(texts(&["/a", "/b"])), "confirm [/a /b]"),
        (Action::Close, "cancel"),
    ];
    for (action, expected) in cases {
        let scene = Scene::new();
        let dialog = scene.open(WidgetKind::OpenDialog);
        scene
            .ui
            .app
            .set(dialog, PropertyId::Multiple, true)
            .unwrap();
        scene.run();
        scene.act(dialog, action).unwrap();
        // One after it is too late.
        scene.act(dialog, Action::Close).unwrap();
        scene.run();
        assert_eq!(scene.logged(), [expected]);
        assert!(!scene.is_there(dialog));
    }
    let scene = Scene::new();
    let dialog = scene.open(WidgetKind::SaveDialog);
    scene.act(dialog, Action::SetValue("/a".into())).unwrap();
    scene.run();
    assert_eq!(scene.logged(), ["confirm /a"]);
}

#[test]
fn an_action_that_no_user_could_do_is_refused_and_leaves_the_dialog_open() {
    let scene = Scene::new();
    let refused = |kind, action: Action| {
        let dialog = scene.open(kind);
        let error = scene.act(dialog, action).unwrap_err();
        scene.run();
        assert!(scene.is_there(dialog));
        scene.ui.app.destroy(dialog).unwrap();
        scene.run();
        assert!(scene.logged().is_empty());
        error
    };
    let failed = |kind, value: Value| {
        let error = refused(kind, Action::SetValue(value));
        assert!(matches!(error, ActionError::Failed(_)), "{error}");
    };
    // Without `multiple` it is one.
    failed(WidgetKind::OpenDialog, texts(&["/a", "/b"]));
    failed(WidgetKind::OpenDialog, texts(&[]));
    failed(WidgetKind::OpenDialog, "".into());
    failed(WidgetKind::OpenDialog, Value::Bool(true));
    failed(WidgetKind::OpenDialog, "/a\0b".into());
    failed(WidgetKind::OpenDialog, texts(&["/a\0b"]));
    failed(WidgetKind::SaveDialog, "/a\0b".into());
    failed(WidgetKind::SaveDialog, texts(&["/a"]));
    failed(WidgetKind::SaveDialog, "".into());
    let resize = Action::Resize {
        width: Some(10.0),
        height: None,
    };
    for action in [Action::Click, Action::Submit, Action::Focus, resize] {
        let error = refused(WidgetKind::SaveDialog, action);
        assert_eq!(error, ActionError::Unsupported);
    }
}

#[test]
fn the_window_behind_a_dialog_cannot_be_operated() {
    let scene = Scene::new();
    let dialog = scene.open(WidgetKind::OpenDialog);
    let refused = scene.act(scene.window, Action::Close);
    assert_eq!(refused, Err(ActionError::Covered(dialog)));
    scene
        .ui
        .sink
        .push(InputEvent::CloseRequested { node: scene.window });
    scene.run();
    assert!(scene.is_there(scene.window));
}

#[test]
fn an_answer_counts_also_behind_a_message() {
    let scene = Scene::new();
    let dialog = scene.open(WidgetKind::OpenDialog);
    let message = scene.open(WidgetKind::Message);
    // An action is for what is in front.
    let refused = scene.act(dialog, Action::Close);
    assert_eq!(refused, Err(ActionError::Covered(message)));
    // The platform has closed its dialog, so there is no second chance.
    scene.push(dialog, chosen(&["/a"]));
    scene.run();
    assert_eq!(scene.logged(), ["confirm [/a]"]);
    assert!(scene.is_there(message));
}

#[test]
fn a_dialog_goes_without_an_answer_with_its_window() {
    type End = fn(&Scene, NodeId);
    let ends: [(End, &[&str]); 4] = [
        (
            |scene, _| scene.ui.app.close(scene.window).unwrap(),
            &["window closed"],
        ),
        (|scene, _| scene.ui.app.quit(), &["window closed"]),
        (|scene, _| scene.ui.app.destroy(scene.window).unwrap(), &[]),
        (|scene, dialog| scene.ui.app.destroy(dialog).unwrap(), &[]),
    ];
    for (end, expected) in ends {
        let scene = Scene::new();
        let dialog = scene.open(WidgetKind::OpenDialog);
        end(&scene, dialog);
        scene.run();
        scene.push(dialog, chosen(&["/late"]));
        scene.run();
        assert_eq!(scene.logged(), expected);
        assert!(!scene.is_there(dialog));
    }
}

#[test]
fn what_a_dialog_cannot_do_is_refused() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let dialog = scene.dialog(WidgetKind::OpenDialog);
    let kind = WidgetKind::OpenDialog;
    assert_eq!(app.add_root(dialog), Err(UsageError::NeedsOwner(kind)));
    app.insert(scene.window, dialog, 0).unwrap_err();
    app.open(dialog, scene.window).unwrap();
    assert_eq!(
        app.open(dialog, scene.window),
        Err(UsageError::AlreadyOpen(kind))
    );
    let message = app.create(WidgetKind::Message).unwrap();
    assert_eq!(
        app.open(message, dialog),
        Err(UsageError::InvalidOwner(kind))
    );
    app.close(dialog).unwrap_err();
    app.destroy(message).unwrap();
    scene.run();
    assert!(scene.is_there(dialog));
    assert!(matches!(app.capture(dialog), Err(CaptureError::Failed(_))));
    let shown = app.observe(dialog).unwrap().unwrap();
    assert_eq!(shown.frame, Rect::default());
    app.set(scene.window, PropertyId::Visible, false).unwrap();
    scene.run();
    assert_eq!(app.observe(dialog), Ok(None));
    assert_eq!(scene.act(dialog, Action::Close), Err(ActionError::Hidden));
}

#[test]
fn an_extension_is_what_comes_after_the_dot_and_a_name_has_no_folder() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let dialog = scene.dialog(WidgetKind::SaveDialog);
    let set = |extensions: &[&str]| app.set(dialog, PropertyId::Extensions, texts(extensions));
    set(&["txt", "TXT", "c++", "日本"]).unwrap();
    for wrong in [".txt", "", "tar.gz", "*", "a\tb", "a;b", "a/b"] {
        let error = set(&["md", wrong]).unwrap_err().to_string();
        assert!(error.contains("number 1"), "{error}");
    }
    let kept = app.property(dialog, PropertyId::Extensions);
    assert_eq!(kept, Ok(texts(&["txt", "TXT", "c++", "日本"])));

    let set = |name: &str| app.set(dialog, PropertyId::FileName, name);
    set("no\r\ntes.txt").unwrap();
    for wrong in ["/tmp/a", "a\\b"] {
        set(wrong).unwrap_err();
    }
    let kept = app.property(dialog, PropertyId::FileName);
    assert_eq!(kept, Ok("notes.txt".into()));
}
