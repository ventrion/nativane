//! Windows with an owner, and the button that Enter presses.

use std::cell::RefCell;
use std::rc::Rc;

use nativane_core::PropertyId::{Enabled, Primary, Visible};
use nativane_core::{
    Action, ActionError, EventKind, InputEvent, NodeId, Op, PropertyId, UsageError, WidgetKind,
};

use crate::support::{Ui, size, text};

/// What the handlers have been called for.
type Log = Rc<RefCell<Vec<String>>>;

/// A window with a text input and a button, over which Dialogs open.
struct Scene {
    ui: Ui,
    window: NodeId,
    input: NodeId,
    button: NodeId,
    log: Log,
}

impl Scene {
    fn new() -> Scene {
        let ui = Ui::new();
        let window = ui.window(400., 300.);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        let button = ui.add(column, WidgetKind::Button, &[text("below")]);
        let log = Log::default();
        let scene = Scene {
            ui,
            window,
            input,
            button,
            log,
        };
        scene.follow(window, EventKind::Closed, "window closed");
        scene.follow(button, EventKind::Click, "below");
        scene.ui.run();
        scene
    }

    fn follow(&self, node: NodeId, event: EventKind, entry: &'static str) {
        let log = Rc::clone(&self.log);
        let note = move |_: &_| log.borrow_mut().push(entry.into());
        self.ui.app.set_handler(node, event, note).unwrap();
    }

    /// A Dialog with a button in it.
    fn dialog(&self, closed: &'static str) -> (NodeId, NodeId) {
        let dialog = self.ui.app.create(WidgetKind::Dialog).unwrap();
        let button = self.ui.add(dialog, WidgetKind::Button, &[text("ok")]);
        self.follow(dialog, EventKind::Closed, closed);
        (dialog, button)
    }

    fn open(&self, dialog: NodeId, owner: NodeId) -> Result<(), UsageError> {
        self.ui.app.open(dialog, owner)
    }

    fn focused(&self, node: NodeId) -> bool {
        self.ui.headless.control(node).is_some_and(|c| c.focused)
    }

    fn perform(&self, node: NodeId, action: Action) -> Result<(), ActionError> {
        let done = self.ui.app.perform(node, &action);
        self.ui.run();
        done
    }

    fn logged(&self) -> Vec<String> {
        self.log.take()
    }
}

#[test]
fn a_dialog_is_a_root_from_open_until_it_is_closed() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let (dialog, button) = scene.dialog("dialog closed");
    scene.ui.run();
    assert_eq!(app.roots(), [scene.window]);
    assert_eq!(
        scene.perform(button, Action::Click),
        Err(ActionError::Hidden)
    );

    scene.open(dialog, scene.window).unwrap();
    assert_eq!(app.roots(), [scene.window, dialog]);
    assert_eq!(app.owner(dialog), Ok(Some(scene.window)));
    assert_eq!(app.observe(button), Ok(None));
    scene.ui.run();
    assert_eq!(scene.ui.size(dialog), scene.ui.size(button));
    assert_eq!(scene.perform(button, Action::Click), Ok(()));

    app.close(dialog).unwrap();
    scene.ui.run();
    assert_eq!(scene.logged(), ["dialog closed"]);
    assert_eq!(app.roots(), [scene.window]);
    let gone = Err(UsageError::StaleNode(dialog));
    assert_eq!(scene.open(dialog, scene.window), gone);
}

#[test]
fn what_cannot_be_opened_is_refused_and_changes_nothing() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let (dialog, button) = scene.dialog("");
    let (other, _) = scene.dialog("");
    let refused = [
        (
            button,
            scene.window,
            UsageError::NotOpened(WidgetKind::Button),
        ),
        (
            scene.window,
            dialog,
            UsageError::NotOpened(WidgetKind::Window),
        ),
        (
            dialog,
            scene.button,
            UsageError::InvalidOwner(WidgetKind::Button),
        ),
        (dialog, dialog, UsageError::OwnerNotOpen(WidgetKind::Dialog)),
        (dialog, other, UsageError::OwnerNotOpen(WidgetKind::Dialog)),
    ];
    for (node, owner, error) in refused {
        assert_eq!(scene.open(node, owner), Err(error));
    }
    assert_eq!(
        app.add_root(dialog),
        Err(UsageError::NeedsOwner(WidgetKind::Dialog))
    );
    assert_eq!(app.roots(), [scene.window]);

    scene.open(dialog, scene.window).unwrap();
    let twice = Err(UsageError::AlreadyOpen(WidgetKind::Dialog));
    assert_eq!(scene.open(dialog, scene.window), twice);
    let window = app.create(WidgetKind::Window).unwrap();
    assert_eq!(scene.open(dialog, window), twice);
    assert_eq!(app.owner(dialog), Ok(Some(scene.window)));
    let is_root = Err(UsageError::AlwaysRoot(WidgetKind::Dialog));
    assert_eq!(app.detach(dialog), is_root);
    assert_eq!(app.scroll_into_view(dialog), is_root);
    let column = app.create(WidgetKind::Column).unwrap();
    assert!(matches!(
        app.append(column, dialog),
        Err(UsageError::InvalidParent { .. })
    ));
    scene.ui.run();
}

#[test]
fn only_the_last_one_that_is_shown_can_be_operated() {
    let scene = Scene::new();
    let (first, in_first) = scene.dialog("");
    let (second, in_second) = scene.dialog("");
    let (third, in_third) = scene.dialog("");
    scene.open(first, scene.window).unwrap();
    scene.open(second, scene.window).unwrap();
    // Over the first one, but in front of the second as well.
    scene.open(third, first).unwrap();
    scene.ui.run();
    let all = [scene.button, in_first, in_second, in_third];
    let expect = |expected: [Result<(), NodeId>; 4]| {
        for (button, expected) in all.into_iter().zip(expected) {
            let expected = expected.map_err(ActionError::Covered);
            assert_eq!(scene.perform(button, Action::Click), expected);
        }
    };
    expect([Err(third), Err(third), Err(third), Ok(())]);
    for action in [
        Action::Close,
        Action::Resize {
            width: Some(500.),
            height: None,
        },
    ] {
        let covered = Err(ActionError::Covered(third));
        assert_eq!(scene.perform(scene.window, action), covered);
    }

    // One that is hidden is in nobody's way, and hides what is over it.
    scene.ui.set(third, Visible, false);
    scene.ui.run();
    assert_eq!(
        scene.perform(in_third, Action::Click),
        Err(ActionError::Hidden)
    );
    assert_eq!(
        scene.perform(in_first, Action::Click),
        Err(ActionError::Covered(second))
    );
    scene.ui.set(third, Visible, true);
    scene.ui.set(first, Visible, false);
    scene.ui.run();
    assert_eq!(scene.ui.app.observe(in_third), Ok(None));
    assert_eq!(scene.perform(in_second, Action::Click), Ok(()));
    scene.ui.set(scene.window, Visible, false);
    scene.ui.run();
    assert_eq!(
        scene.perform(in_second, Action::Click),
        Err(ActionError::Hidden)
    );
}

#[test]
fn other_windows_and_scrolling_go_on() {
    let scene = Scene::new();
    let other = scene.ui.window(200., 100.);
    let view = scene.ui.add(other, WidgetKind::Column, &[]);
    let elsewhere = scene.ui.add(view, WidgetKind::Button, &[]);
    let scrolling = scene.ui.add(view, WidgetKind::ScrollView, &[]);
    let line = scene.ui.add(scrolling, WidgetKind::Label, &[]);
    let (dialog, _) = scene.dialog("");
    scene.open(dialog, scene.window).unwrap();
    scene.ui.run();
    assert_eq!(scene.perform(elsewhere, Action::Click), Ok(()));
    let (over, _) = scene.dialog("");
    scene.open(over, other).unwrap();
    scene.ui.run();
    assert_eq!(scene.perform(line, Action::ScrollTo), Ok(()));
}

/// The second click of a double click on the button that opens a Dialog.
#[test]
fn input_for_a_window_that_a_dialog_has_covered_is_dropped() {
    let scene = Scene::new();
    let (dialog, _) = scene.dialog("dialog closed");
    let (app, window) = (scene.ui.app.clone(), scene.window);
    let opened = move |_: &_| app.open(dialog, window).unwrap();
    let app = &scene.ui.app;
    app.set_handler(scene.button, EventKind::Click, opened)
        .unwrap();
    scene.ui.run();
    let click = Action::Click;
    app.perform(scene.button, &click).unwrap();
    app.perform(scene.button, &click).unwrap();
    app.perform(scene.input, &Action::SetValue("typed".into()))
        .unwrap();
    app.perform(scene.window, &Action::Close).unwrap();
    // Would panic at the second click.
    scene.ui.run();
    assert_eq!(app.roots(), [scene.window, dialog]);
    // The input shows the edit.
    assert_eq!(
        app.property(scene.input, PropertyId::Value),
        Ok("typed".into())
    );
    assert!(scene.logged().is_empty());
}

#[test]
fn a_window_closes_the_dialogs_over_it_before_itself() {
    for quits in [false, true] {
        let scene = Scene::new();
        let (first, _) = scene.dialog("first");
        let (second, _) = scene.dialog("second");
        let (never, _) = scene.dialog("never opened");
        scene.open(first, scene.window).unwrap();
        scene.open(second, first).unwrap();
        // It is not in the way of what is still open, and goes with it.
        let (late, _) = scene.dialog("late");
        let (app, window) = (scene.ui.app.clone(), scene.window);
        let log = Rc::clone(&scene.log);
        let open_late = move |_: &_| {
            log.borrow_mut().push("first".into());
            app.open(late, window).unwrap();
        };
        let app = &scene.ui.app;
        app.set_handler(first, EventKind::Closed, open_late)
            .unwrap();
        scene.ui.run();
        match quits {
            false => app.close(scene.window).unwrap(),
            true => app.quit(),
        }
        scene.ui.run();
        assert_eq!(scene.logged(), ["second", "first", "window closed"]);
        assert!(app.is_finished());
        assert!(app.kind(late).is_err());
        assert!(app.kind(never).is_ok());
    }
}

#[test]
fn destroying_a_window_destroys_the_dialogs_over_it_without_an_event() {
    let scene = Scene::new();
    let (first, _) = scene.dialog("first");
    let (second, button) = scene.dialog("second");
    scene.open(first, scene.window).unwrap();
    scene.open(second, first).unwrap();
    scene.ui.run();
    scene.ui.tap.batches.take();
    scene.ui.app.destroy(scene.window).unwrap();
    scene.ui.run();
    assert!(scene.logged().is_empty());
    assert!(scene.ui.app.kind(button).is_err());
    assert!(scene.ui.app.is_finished());
    let batches = scene.ui.tap.batches.take();
    let destroyed = batches.iter().flatten().filter_map(|op| match op {
        Op::Destroy { node } => Some(*node),
        _ => None,
    });
    let roots = destroyed.filter(|node| [first, second, scene.window].contains(node));
    assert_eq!(roots.collect::<Vec<_>>(), [second, first, scene.window]);
}

#[test]
fn a_dialog_that_was_never_opened_can_be_closed() {
    let scene = Scene::new();
    let (dialog, _) = scene.dialog("dialog closed");
    scene.ui.app.close(dialog).unwrap();
    scene.ui.run();
    assert_eq!(scene.logged(), ["dialog closed"]);
    assert!(scene.ui.app.kind(dialog).is_err());
}

#[test]
fn a_dialog_can_be_opened_before_its_window_is_shown() {
    let ui = Ui::new();
    let window = ui.window(400., 300.);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    let button = ui.add(dialog, WidgetKind::Button, &[]);
    ui.app.open(dialog, window).unwrap();
    ui.run();
    assert!(ui.headless.control(button).unwrap().focused);
}

#[test]
fn escape_asks_to_close_a_dialog_and_nothing_else() {
    let scene = Scene::new();
    let (dialog, _) = scene.dialog("dialog closed");
    scene.open(dialog, scene.window).unwrap();
    scene.follow(dialog, EventKind::CloseRequested, "asked");
    scene.ui.run();
    scene.ui.headless.press_escape(dialog);
    scene.ui.run();
    assert_eq!(scene.logged(), ["asked"]);
    scene
        .ui
        .app
        .remove_handler(dialog, EventKind::CloseRequested)
        .unwrap();
    scene.ui.headless.press_escape(dialog);
    scene.ui.run();
    assert_eq!(scene.logged(), ["dialog closed"]);
    scene.ui.headless.press_escape(scene.window);
    scene.ui.run();
    assert_eq!(scene.ui.app.roots(), [scene.window]);
}

#[test]
fn the_focus_goes_into_a_dialog_and_back() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    scene.perform(scene.input, Action::Focus).unwrap();
    let (first, in_first) = scene.dialog("");
    let (second, in_second) = scene.dialog("");
    scene.open(first, scene.window).unwrap();
    scene.ui.run();
    assert!(scene.focused(in_first));
    scene.open(second, scene.window).unwrap();
    // Of no use while a Dialog is in front.
    app.focus(scene.button).unwrap();
    scene.ui.run();
    assert!(scene.focused(in_second));

    // The one in front keeps it, and gives it back to where it was before both.
    app.close(first).unwrap();
    scene.ui.run();
    assert!(scene.focused(in_second));
    app.close(second).unwrap();
    scene.ui.run();
    assert!(scene.focused(scene.input));
}

#[test]
fn a_dialog_is_as_large_as_its_content_or_as_asked() {
    let scene = Scene::new();
    let (dialog, button) = scene.dialog("");
    scene.open(dialog, scene.window).unwrap();
    scene.ui.run();
    let natural = scene.ui.size(button);
    let smallest = scene.ui.headless.control(dialog).unwrap().min_size;
    assert_eq!([smallest.width, smallest.height], natural);
    // Larger than its window.
    scene.ui.headless.resize(dialog, size(900., 700.)).unwrap();
    assert_eq!(scene.ui.size(button), [900., 700.]);
    scene.ui.headless.resize(dialog, size(1., 1.)).unwrap();
    assert_eq!(scene.ui.size(button), natural);
}

/// Presses Enter in a window with these Buttons, and returns which were clicked.
fn pressed(buttons: &[&[PropertyId]]) -> Vec<String> {
    let scene = Scene::new();
    let (dialog, _) = scene.dialog("");
    let app = &scene.ui.app;
    app.clear(dialog).unwrap();
    let column = scene.ui.add(dialog, WidgetKind::Column, &[]);
    for (off, name) in buttons.iter().zip(["first", "second"]) {
        let view = scene.ui.add(column, WidgetKind::ScrollView, &[]);
        let button = scene
            .ui
            .add(view, WidgetKind::Button, &[(Primary, true.into())]);
        for property in *off {
            scene.ui.set(button, *property, false);
        }
        scene.follow(button, EventKind::Click, name);
    }
    scene.open(dialog, scene.window).unwrap();
    scene.ui.run();
    // On nothing: the focus would be on the first Button otherwise.
    scene.ui.set(column, Enabled, false);
    scene.ui.run();
    scene.ui.set(column, Enabled, true);
    scene.ui.run();
    scene.ui.headless.press_enter(dialog);
    scene.ui.run();
    // Not from the window below.
    scene.ui.headless.press_enter(scene.window);
    scene.ui.run();
    scene.logged()
}

#[test]
fn enter_presses_the_first_primary_button_that_is_not_hidden() {
    assert_eq!(pressed(&[&[], &[]]), ["first"]);
    assert_eq!(pressed(&[&[Visible], &[]]), ["second"]);
    // The user learns that it does not go on, instead of something else happening.
    assert_eq!(pressed(&[&[Enabled], &[]]), Vec::<String>::new());
    assert_eq!(pressed(&[&[Primary], &[]]), ["second"]);
    assert_eq!(pressed(&[&[Primary]]), Vec::<String>::new());
}

#[test]
fn a_control_with_the_focus_takes_enter_before_the_primary_button() {
    let scene = Scene::new();
    let app = &scene.ui.app;
    let column = app.parent(scene.button).unwrap().unwrap();
    let primary = scene
        .ui
        .add(column, WidgetKind::Button, &[(Primary, true.into())]);
    scene.follow(primary, EventKind::Click, "primary");
    let checkbox = scene.ui.add(column, WidgetKind::Checkbox, &[]);
    scene.ui.run();
    let enter = |node| {
        scene.perform(node, Action::Focus).unwrap();
        scene.ui.headless.press_enter(scene.window);
        scene.ui.run();
        scene.logged()
    };
    assert_eq!(enter(scene.button), ["below"]);
    assert_eq!(enter(checkbox), ["primary"]);
    assert_eq!(enter(scene.input), ["primary"]);
    scene.follow(scene.input, EventKind::Submit, "submit");
    assert_eq!(enter(scene.input), ["submit"]);
}

#[test]
fn enter_is_only_reported_for_a_root() {
    let scene = Scene::new();
    let mut sink = None;
    let app = nativane_core::Application::new(|given| {
        sink = Some(given.clone());
        Ok(nativane_headless::HeadlessBackend::new(given).0)
    });
    let app = app.unwrap();
    let window = app.create(WidgetKind::Window).unwrap();
    let button = app.create(WidgetKind::Button).unwrap();
    app.append(window, button).unwrap();
    sink.unwrap().push(InputEvent::Enter { node: button });
    assert!(app.run_turn().is_err());
    drop(scene);
}
