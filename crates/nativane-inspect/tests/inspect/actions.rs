//! Actions and pictures: when they return, and why they are refused.

use std::cell::Cell;
use std::rc::Rc;

use nativane_core::{Application, EventKind, InputError, PropertyId, TurnError, WidgetKind};
use nativane_inspect::protocol::{
    ActionResult, Error, MethodResult, Outcome, PropertyValue, Refusal, codes,
};

use crate::support::Ui;

fn act(ui: &Ui, target: &str, action: &str) -> Result<ActionResult, Error> {
    let params = match action.split_once('=') {
        Some((action, value)) => {
            format!(r#"{{"target":"{target}","action":"{action}","value":{value}}}"#)
        }
        None => format!(r#"{{"target":"{target}","action":"{action}"}}"#),
    };
    match ui.call("action", &params)? {
        MethodResult::Action(result) => Ok(result),
        other => panic!("{other:?}"),
    }
}

/// A window with a control of each kind.
fn controls() -> Ui {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    ui.add(column, WidgetKind::Button, "button", "Button");
    ui.add(column, WidgetKind::TextInput, "input", "");
    ui.add(column, WidgetKind::Checkbox, "check", "Check");
    ui
}

#[test]
fn an_action_answers_with_the_settled_node() {
    let ui = controls();
    let result = act(&ui, "input", r#"set_value="Ada""#).unwrap();
    let value = PropertyValue::String("Ada".into());
    assert_eq!(result.node.unwrap().properties["value"], value);
    let node = act(&ui, "check", "toggle").unwrap().node.unwrap();
    assert_eq!(node.properties["checked"], PropertyValue::Bool(true));
    let node = act(&ui, "input", "focus").unwrap().node.unwrap();
    assert!(node.focused);
    assert!(act(&ui, "input", "submit").unwrap().turn_error.is_none());
    assert!(act(&ui, "main", "close").unwrap().node.is_none());
    assert!(ui.app.is_finished());
}

#[test]
fn changes_that_wait_come_first_and_later_turns_are_waited_for() {
    let ui = controls();
    let button = ui
        .app
        .children(ui.app.children(ui.app.roots()[0]).unwrap()[0])
        .unwrap()[0];
    ui.set(button, PropertyId::Enabled, false);
    ui.headless.run().unwrap();
    ui.set(button, PropertyId::Enabled, true);
    let app = ui.app.clone();
    ui.app
        .set_handler(button, EventKind::Click, move |_| {
            // Three more turns, one after the other.
            fn later(app: &Application, button: nativane_core::NodeId, left: usize) {
                app.set(button, PropertyId::Text, format!("{left}"))
                    .unwrap();
                if left > 0 {
                    let post = move |app: &Application| later(app, button, left - 1);
                    app.poster().post(post).unwrap();
                }
            }
            later(&app, button, 3);
        })
        .unwrap();
    let node = act(&ui, "button", "click").unwrap().node.unwrap();
    assert_eq!(node.properties["text"], PropertyValue::String("0".into()));
}

#[test]
fn an_impossible_action_says_why() {
    let ui = controls();
    let column = ui.app.children(ui.app.roots()[0]).unwrap()[0];
    let reason = |target, action| {
        let error = act(&ui, target, action).unwrap_err();
        assert_eq!(error.code, codes::REFUSED);
        assert!(error.message.starts_with(target));
        error.data.unwrap().reason.unwrap()
    };
    assert_eq!(reason("button", "toggle"), Refusal::Unsupported);
    assert_eq!(reason("input", "set_value=true"), Refusal::Failed);
    ui.set(column, PropertyId::Enabled, false);
    assert_eq!(reason("button", "click"), Refusal::Disabled);
    ui.set(column, PropertyId::Visible, false);
    assert_eq!(reason("button", "click"), Refusal::Hidden);

    for action in ["set_value", "click=1"] {
        let error = act(&ui, "button", action).unwrap_err();
        assert_eq!(error.code, codes::INVALID_PARAMS);
    }
}

#[test]
fn a_failing_turn_shows_in_the_answer_and_reaches_the_caller() {
    let ui = controls();
    let button = ui
        .app
        .children(ui.app.children(ui.app.roots()[0]).unwrap()[0])
        .unwrap()[0];
    ui.headless.run().unwrap();
    let app = ui.app.clone();
    ui.app
        .set_handler(button, EventKind::Click, move |_| {
            // An echo: the backend fires the signal of its own change.
            let input = app.children(app.parent(button).unwrap().unwrap()).unwrap()[1];
            app.set(input, PropertyId::Value, "set").unwrap();
        })
        .unwrap();
    ui.headless.send_echoes(true);
    let answer = ui.answer("action", r#"{"target":"button","action":"click"}"#);
    let echo = |error: &TurnError| matches!(error, TurnError::Input(InputError::Echo { .. }));
    assert!(echo(&answer.turn.unwrap_err()));
    let Outcome::Result(MethodResult::Action(result)) = answer.response.outcome else {
        panic!("no result");
    };
    let message = result.turn_error.unwrap();
    assert!(message.contains("invalid input: "), "{message}");
    assert!(result.node.is_some());
}

#[test]
fn an_application_that_never_rests_still_answers() {
    let ui = controls();
    fn again(app: &Application) {
        app.poster().post(again).unwrap();
    }
    ui.app.poster().post(again).unwrap();
    let result = act(&ui, "button", "click").unwrap();
    assert!(result.turn_error.unwrap().contains("not settled"));
}

#[test]
fn a_request_inside_a_turn_is_refused() {
    let ui = Rc::new(controls());
    let code = Rc::new(Cell::new(0));
    let (inner, seen) = (Rc::clone(&ui), Rc::clone(&code));
    let window = ui.app.roots()[0];
    ui.app
        .set_handler(window, EventKind::CloseRequested, move |_| {
            seen.set(inner.call("tree", "{}").unwrap_err().code);
        })
        .unwrap();
    act(&ui, "main", "close").unwrap();
    assert_eq!(code.get(), codes::INTERNAL_ERROR);
    ui.app.destroy(window).unwrap();
}

#[test]
fn a_picture_needs_a_capable_backend_and_a_shown_node() {
    let error = controls().call("screenshot", "{}").unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));

    let ui = Ui::with_picture(Some(b"png"));
    let error = ui.call("screenshot", "{}").unwrap_err();
    assert_eq!(error.code, codes::TARGET_NOT_FOUND);
    let (window, _) = ui.window("main");
    ui.window("other");
    let error = ui.call("screenshot", "{}").unwrap_err();
    assert_eq!(error.data.unwrap().paths, ["main", "other"]);
    let Ok(MethodResult::Screenshot(picture)) = ui.call("screenshot", r#"{"target":"main"}"#)
    else {
        panic!("no picture");
    };
    assert_eq!(picture.png, b"png");
    ui.set(window, PropertyId::Visible, false);
    let error = ui.call("screenshot", r#"{"target":"main"}"#).unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Hidden));
}
