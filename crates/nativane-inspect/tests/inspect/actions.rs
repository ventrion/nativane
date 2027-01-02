//! Actions and pictures: when they return, and why they are refused.

use std::cell::Cell;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, Application, EventKind, InputError, Length, PropertyId, TurnError, Value,
    WidgetKind,
};
use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Argument, Call, Error, Id, MethodResult, Outcome,
    PropertyValue, Refusal, Request, Version, codes,
};

use crate::support::{Answer, Ui, request};

fn px(pixels: f64) -> Value {
    Length::px(pixels).unwrap().into()
}

pub fn act(ui: &Ui, target: &str, action: &str) -> Result<ActionResult, Error> {
    let params = match action.split_once('=') {
        Some((action, value)) => {
            format!(r#"{{"target":"{target}","action":"{action}","value":{value}}}"#)
        }
        None => format!(r#"{{"target":"{target}","action":"{action}"}}"#),
    };
    match ui.call("action", &params)? {
        MethodResult::Action(result) => Ok(*result),
        other => panic!("{other:?}"),
    }
}

/// A window with a control of each kind.
pub fn controls() -> Ui {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    ui.add(column, WidgetKind::Button, "button", "Button");
    ui.add(column, WidgetKind::TextInput, "input", "");
    ui.add(column, WidgetKind::Checkbox, "check", "Check");
    ui
}

/// The same with a Toggle "switch" and a Separator "line".
fn controls_and_switch() -> Ui {
    let ui = controls();
    let column = ui.app.children(ui.app.roots()[0]).unwrap()[0];
    ui.add(column, WidgetKind::Toggle, "switch", "Switch");
    ui.add(column, WidgetKind::Separator, "line", "");
    ui
}

#[test]
fn an_action_answers_with_the_settled_node() {
    let ui = controls_and_switch();
    let result = act(&ui, "input", r#"set_value="Ada""#).unwrap();
    let value = PropertyValue::String("Ada".into());
    assert_eq!(result.node.unwrap().properties["value"], value);
    for target in ["check", "switch"] {
        let node = act(&ui, target, "toggle").unwrap().node.unwrap();
        assert_eq!(node.properties["checked"], PropertyValue::Bool(true));
        let node = act(&ui, target, "click").unwrap().node.unwrap();
        assert_eq!(node.properties["checked"], PropertyValue::Bool(false));
    }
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
    let ui = controls_and_switch();
    let column = ui.app.children(ui.app.roots()[0]).unwrap()[0];
    let reason = |target, action| {
        let error = act(&ui, target, action).unwrap_err();
        assert_eq!(error.code, codes::REFUSED);
        assert!(error.message.starts_with(target));
        error.data.unwrap().reason.unwrap()
    };
    assert_eq!(reason("button", "toggle"), Refusal::Unsupported);
    assert_eq!(reason("line", "click"), Refusal::Unsupported);
    assert_eq!(reason("line", "focus"), Refusal::Unsupported);
    ui.set(column, PropertyId::Enabled, false);
    assert_eq!(reason("button", "click"), Refusal::Disabled);
    ui.set(column, PropertyId::Visible, false);
    assert_eq!(reason("button", "click"), Refusal::Hidden);

    // Such a message does not parse, but a request can be built by hand.
    for (action, value) in [
        (ActionKind::SetValue, None),
        (ActionKind::Click, Some(Argument::Number(1.0))),
    ] {
        let params = ActionParams::new("button", action, value);
        let request = Request {
            jsonrpc: Version::V2,
            id: Id::Number(1.into()),
            call: Call::Action(params),
        };
        let Outcome::Error(error) = ui.answer_to(request).response.outcome else {
            panic!("no error");
        };
        assert_eq!(error.code, codes::INVALID_PARAMS);
    }
}

/// The line breaks of a TextArea come as they are written, and are shown as the core
/// has them.
#[test]
fn a_text_area_takes_several_lines() {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    let area = ui.add(column, WidgetKind::TextArea, "area", "");
    ui.headless.run().unwrap();
    act(&ui, "area", r#"set_value="one\r\ntwo\n""#).unwrap();
    let value = ui.app.property(area, PropertyId::Value).unwrap();
    assert_eq!(value, "one\ntwo\n".into());
    let error = act(&ui, "area", "set_value=1.5").unwrap_err();
    let message = "area: \"value\" for a TextArea must be a string, not a number";
    assert_eq!(error.message, message);
    let error = act(&ui, "area", "submit").unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));
}

#[test]
fn a_value_of_the_wrong_type_says_what_to_send() {
    let ui = controls();
    for (value, kind) in [("true", "a boolean"), ("1.5", "a number")] {
        let error = act(&ui, "input", &format!("set_value={value}")).unwrap_err();
        assert_eq!(error.code, codes::INVALID_PARAMS);
        let message = format!("input: \"value\" for a TextInput must be a string, not {kind}");
        assert_eq!(error.message, message);
        assert_eq!(error.data, None);
    }
}

#[test]
fn a_slider_is_set_to_a_number_and_a_progress_bar_to_nothing() {
    let ui = controls();
    let column = ui.app.children(ui.app.roots()[0]).unwrap()[0];
    ui.add(column, WidgetKind::Slider, "volume", "");
    ui.add(column, WidgetKind::ProgressBar, "upload", "");

    let node = act(&ui, "volume", "set_value=30.4").unwrap().node.unwrap();
    assert_eq!(node.properties["value"], PropertyValue::Number(30.0));
    let error = act(&ui, "volume", r#"set_value="30""#).unwrap_err();
    assert_eq!(error.code, codes::INVALID_PARAMS);
    let message = "volume: \"value\" for a Slider must be a number, not a string";
    assert_eq!(error.message, message);
    let error = act(&ui, "volume", "set_value=101").unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Failed));
    assert_eq!(error.message, "volume: 101 is outside the limits, 0 to 100");
    let node = act(&ui, "volume", "focus").unwrap().node.unwrap();
    assert!(node.focused);
    assert_eq!(node.properties["value"], PropertyValue::Number(30.0));

    for action in ["set_value=1", "focus"] {
        let error = act(&ui, "upload", action).unwrap_err();
        assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));
    }
}

#[test]
fn set_value_on_a_control_without_a_value_says_what_to_use() {
    let ui = controls_and_switch();
    for (target, kind, instead) in [
        ("check", "Checkbox", "toggle"),
        ("switch", "Toggle", "toggle"),
        ("button", "Button", "click"),
    ] {
        let error = act(&ui, target, r#"set_value="x""#).unwrap_err();
        assert_eq!(error.code, codes::REFUSED);
        assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));
        let message = format!("{target}: a {kind} has no \"set_value\", use \"{instead}\"");
        assert_eq!(error.message, message);
    }
}

/// Makes the backend fail in the turn that is pending, and after a click.
fn failing_turns(ui: &Ui) {
    let column = ui.app.children(ui.app.roots()[0]).unwrap()[0];
    let [button, input, _] = ui.app.children(column).unwrap()[..] else {
        panic!("no controls");
    };
    ui.headless.run().unwrap();
    let app = ui.app.clone();
    ui.app
        .set_handler(button, EventKind::Click, move |_| {
            app.set(input, PropertyId::Value, "after").unwrap();
        })
        .unwrap();
    ui.headless.send_echoes(true);
    // An echo: the backend fires the signal of its own change.
    ui.set(input, PropertyId::Value, "pending");
}

pub fn is_echo(error: &TurnError) -> bool {
    matches!(error, TurnError::Input(InputError::Echo { .. }))
}

fn turn_error(answer: Answer) -> String {
    let Outcome::Result(MethodResult::Action(result)) = answer.response.outcome else {
        panic!("no result");
    };
    result.turn_error.unwrap()
}

#[test]
fn a_failed_pending_turn_reaches_the_caller_and_the_client() {
    let ui = controls();
    failing_turns(&ui);
    let answer = ui.answer("action", r#"{"target":"input","action":"focus"}"#);
    assert!(is_echo(answer.turn.as_ref().unwrap_err()));
    assert_eq!(answer.turn_after_action, None);
    let message = turn_error(answer);
    let start = "a turn that was pending failed: the backend reported invalid input: ";
    assert!(message.starts_with(start), "{message}");
}

#[test]
fn neither_of_two_failed_turns_is_lost() {
    let ui = controls();
    failing_turns(&ui);
    let answer = ui.answer("action", r#"{"target":"button","action":"click"}"#);
    let pending = answer.turn.clone().unwrap_err();
    let after = answer.turn_after_action.clone().unwrap();
    assert!(is_echo(&pending) && is_echo(&after));
    assert_ne!(pending, after);
    let message = turn_error(answer);
    assert!(message.contains("\"pending\""), "{message}");
    assert!(message.contains("\"after\""), "{message}");
}

#[test]
fn a_refused_action_tells_of_a_failed_pending_turn() {
    let ui = controls();
    failing_turns(&ui);
    let answer = ui.answer("action", r#"{"target":"nothing","action":"click"}"#);
    assert!(answer.turn.is_err());
    let Outcome::Error(error) = answer.response.outcome else {
        panic!("no error");
    };
    assert_eq!(error.code, codes::TARGET_NOT_FOUND);
    let pending = "; a turn that was pending failed: the backend reported invalid input: ";
    assert!(error.message.contains(pending), "{}", error.message);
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

/// The width and height that `resize` has answered with.
fn resized(ui: &Ui, value: &str) -> [f64; 2] {
    let result = act(ui, "main", &format!(r#"resize="{value}""#)).unwrap();
    assert_eq!(result.turn_error, None);
    let frame = result.node.unwrap().frame.unwrap();
    [frame.width, frame.height]
}

#[test]
fn resize_answers_with_the_size_that_the_window_got() {
    let ui = Ui::new();
    let (window, column) = ui.window("main");
    ui.set(window, PropertyId::Width, px(300.0));
    ui.set(window, PropertyId::Height, px(200.0));
    let words = ui.add(column, WidgetKind::Label, "words", "aaaa bbbb cccc dddd");
    ui.set(words, PropertyId::Wrap, true);
    ui.headless.run().unwrap();

    assert_eq!(resized(&ui, "400x250"), [400.0, 250.0]);
    // One of the two may be left out.
    assert_eq!(resized(&ui, "350x"), [350.0, 250.0]);
    assert_eq!(resized(&ui, "x300.5"), [350.0, 300.5]);
    // Never smaller than the content needs, which here is the longest word and,
    // at that width, one line for each.
    assert_eq!(resized(&ui, "1x1"), [32.0, 64.0]);
    // Widened and flattened at once, it takes the height that the content needs
    // at the new width.
    assert_eq!(resized(&ui, "300x1"), [300.0, 16.0]);
    assert_eq!(ui.issues(), []);
    // The application has asked for nothing else.
    assert_eq!(
        ui.app.property(window, PropertyId::Width).unwrap(),
        px(300.0)
    );
    assert_eq!(
        ui.app.property(window, PropertyId::Height).unwrap(),
        px(200.0)
    );
}

#[test]
fn a_size_beyond_the_largest_length_counts_as_that_length() {
    let ui = Ui::new();
    ui.window("main");
    ui.headless.run().unwrap();
    let huge = "9".repeat(39);
    let value = format!("{huge}x{huge}");
    assert_eq!(resized(&ui, &value), [33_554_432.0, 33_554_432.0]);
    assert_eq!(ui.issues(), []);
}

#[test]
fn a_widened_window_grows_to_a_minimum_height_that_has_not_changed() {
    let ui = Ui::new();
    let (window, column) = ui.window("main");
    // Nothing in it changes with the width of the window, so no frame and no
    // minimum size does.
    ui.set(column, PropertyId::Width, px(80.0));
    ui.set(column, PropertyId::Height, px(60.0));
    ui.set(window, PropertyId::Width, px(100.0));
    ui.headless.run().unwrap();

    assert_eq!(resized(&ui, "300x10"), [300.0, 60.0]);
}

#[test]
fn only_a_window_can_be_resized() {
    let ui = controls();
    let detached = ui.app.create(WidgetKind::Column).unwrap();
    ui.set(detached, PropertyId::Id, "embedded");
    ui.app.add_root(detached).unwrap();
    for (target, kind) in [("button", "Button"), ("embedded", "Column")] {
        let error = act(&ui, target, r#"resize="100x100""#).unwrap_err();
        assert_eq!(error.code, codes::REFUSED);
        assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));
        let message = format!("{target}: only a Window or Dialog can be resized, not a {kind}");
        assert_eq!(error.message, message);
    }
}

#[test]
fn an_invisible_window_is_not_resized() {
    let ui = controls();
    ui.set(ui.app.roots()[0], PropertyId::Visible, false);
    let error = act(&ui, "main", r#"resize="100x100""#).unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Hidden));
}

#[test]
fn where_the_page_decides_the_size_resize_says_what_to_do_instead() {
    let ui = Ui::in_a_page();
    ui.window("main");
    let error = act(&ui, "main", r#"resize="100x100""#).unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));
    assert_eq!(
        error.message,
        "main: the page decides the size of a Window; whoever controls the page should change \
         the size of its viewport or of the element with the application instead, for example \
         with Playwright's setViewportSize"
    );
}

#[test]
fn where_the_window_is_embedded_resize_says_who_decides_the_size() {
    let ui = Ui::new();
    ui.tamper.embedded.set(true);
    ui.window("main");
    let error = act(&ui, "main", r#"resize="100x100""#).unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));
    assert_eq!(
        error.message,
        "main: the Window is embedded: the application around it decides its size"
    );
}

#[test]
fn a_size_that_is_none_says_how_to_write_one() {
    let ui = controls();
    let format = "\"resize\" needs a size as its \"value\": \"400x300\", \"400x\" (keeps the \
                  height) or \"x300\" (keeps the width), in logical pixels above 0";
    for value in [
        r#""""#,
        r#""x""#,
        r#""400""#,
        r#""400x300x1""#,
        r#""0x300""#,
        r#""400x0.0""#,
        r#""-4x3""#,
        r#""+4x3""#,
        r#""4e2x3""#,
        r#""infx3""#,
        r#""nanx3""#,
        r#"".5x3""#,
        r#""5.x3""#,
        r#""400X300""#,
        r#"" 400x300""#,
        "400",
        "true",
    ] {
        let error = act(&ui, "main", &format!("resize={value}")).unwrap_err();
        assert_eq!(error.code, codes::INVALID_PARAMS, "{value}");
        assert_eq!(error.message, format, "{value}");
    }
    // Too large for a number.
    let huge = format!(r#"resize="{}x3""#, "9".repeat(400));
    assert_eq!(act(&ui, "main", &huge).unwrap_err().message, format);
    // Without a value the message is about that.
    let params = r#"{"target":"main","action":"resize"}"#;
    let message = request("action", params);
    let error = Request::parse(message.as_bytes()).unwrap_err();
    let Outcome::Error(error) = error.outcome else {
        panic!("no error");
    };
    assert_eq!(error.code, codes::INVALID_PARAMS);
    assert_eq!(
        error.message,
        "\"set_value\" and \"resize\" need a \"value\", \"scroll_to\" may have one for a Table \
         or a List and \"click\" for a Message or a NativeHost, and no other action takes one"
    );
}

#[test]
fn a_size_that_is_no_number_of_pixels_changes_nothing() {
    let ui = controls();
    let window = ui.app.roots()[0];
    ui.headless.run().unwrap();
    let before = ui.headless.control(window).unwrap().frame;
    for (width, height) in [
        (None, None),
        (Some(0.0), None),
        (Some(-1.0), Some(100.0)),
        (Some(100.0), Some(f64::NAN)),
        (Some(f64::INFINITY), None),
    ] {
        let error = ui
            .app
            .perform(window, &Action::Resize { width, height })
            .unwrap_err();
        assert!(matches!(error, ActionError::Failed(_)), "{error}");
        ui.headless.run().unwrap();
        assert_eq!(ui.headless.control(window).unwrap().frame, before);
    }
}

#[test]
fn a_size_that_the_window_has_not_got_is_told() {
    let ui = controls();
    let size = |resize: &str| {
        let done = act(&ui, "main", &format!(r#"resize="{resize}""#)).unwrap();
        done.size_instead
    };
    assert_eq!(size("600x400"), None);
    // What is not asked for is not judged.
    assert_eq!(size("500x"), None);
    ui.tamper.keeps_its_size.set(true);
    assert_eq!(size("900x500").as_deref(), Some("500x400"));
    assert_eq!(size("x300").as_deref(), Some("500x400"));
    // A platform rounds to whole pixels.
    assert_eq!(size("500.4x400"), None);
}

/// The window of [`controls`] with a Dialog "rename" over it.
fn with_dialog(ui: &Ui) -> nativane_core::NodeId {
    let window = ui.app.roots()[0];
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.set(dialog, PropertyId::Id, "rename");
    ui.add(dialog, WidgetKind::TextInput, "name", "");
    ui.app.open(dialog, window).unwrap();
    dialog
}

#[test]
fn an_action_behind_a_dialog_is_refused_with_its_name() {
    let ui = controls();
    let dialog = with_dialog(&ui);
    let clicks = Rc::new(Cell::new(0));
    let count = Rc::clone(&clicks);
    let button = ui
        .app
        .children(ui.app.children(ui.app.roots()[0]).unwrap()[0])
        .unwrap()[0];
    let clicked = move |_: &_| count.set(count.get() + 1);
    ui.app
        .set_handler(button, EventKind::Click, clicked)
        .unwrap();
    for (target, action) in [("button", "click"), ("input", "focus"), ("main", "close")] {
        let error = act(&ui, target, action).unwrap_err();
        assert_eq!(error.code, codes::REFUSED);
        assert_eq!(error.data.unwrap().reason, Some(Refusal::Covered));
        let front = r#"the Dialog "rename" is in front of its window"#;
        let message = format!("{target}: {front} and has to be closed first");
        assert_eq!(error.message, message);
    }
    assert_eq!(clicks.get(), 0);
    let value = act(&ui, "name", r#"set_value="Ada""#)
        .unwrap()
        .node
        .unwrap();
    assert_eq!(
        value.properties["value"],
        PropertyValue::String("Ada".into())
    );
    let resized = act(&ui, "rename", r#"resize="300x""#)
        .unwrap()
        .node
        .unwrap();
    assert_eq!(resized.owner, Some("main".into()));
    let frame = serde_json::to_value(resized.frame).unwrap();
    assert_eq!(frame[2], 300.0);
    assert!(act(&ui, "rename", "close").unwrap().node.is_none());
    assert!(ui.app.kind(dialog).is_err());
    act(&ui, "button", "click").unwrap();
    assert_eq!(clicks.get(), 1);
}

#[test]
fn a_message_is_answered_by_the_name_of_a_button() {
    let ui = controls();
    let window = ui.app.roots()[0];
    let message = ui.app.create(WidgetKind::Message).unwrap();
    ui.set(message, PropertyId::Id, "ask");
    ui.set(message, PropertyId::Cancel, "Keep it");
    let answers = Rc::new(Cell::new(0));
    let count = Rc::clone(&answers);
    let answered = move |_: &_| count.set(count.get() + 1);
    ui.app
        .set_handler(message, EventKind::Cancel, answered)
        .unwrap();
    ui.app.open(message, window).unwrap();

    let error = act(&ui, "button", "click").unwrap_err();
    let front = r#"the Message "ask" is in front of its window and has to be answered first"#;
    assert_eq!(error.message, format!("button: {front}"));
    for action in ["click", r#"click="reject""#, r#"click="Keep it""#] {
        let error = act(&ui, "ask", action).unwrap_err();
        assert_eq!(error.code, codes::INVALID_PARAMS);
        let needs = r#""click" on a Message needs the button as its "value""#;
        let there = r#"this one has "confirm", "cancel""#;
        assert_eq!(error.message, format!("ask: {needs}; {there}"));
    }
    let error = act(&ui, "ask", "close").unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));

    let MethodResult::Tree(tree) = ui.call("tree", "{}").unwrap() else {
        panic!("no tree");
    };
    assert_eq!(tree.roots[1].owner, Some("main".into()));
    assert!(tree.roots[1].frame.is_some());

    let done = act(&ui, "ask", r#"click="cancel""#).unwrap();
    assert!(done.node.is_none());
    assert_eq!(answers.get(), 1);
    assert!(ui.app.kind(message).is_err());
    let error = act(&ui, "button", r#"click="confirm""#).unwrap_err();
    assert_eq!(error.code, codes::INVALID_PARAMS);
    act(&ui, "button", "click").unwrap();
}

#[test]
fn a_dialog_is_a_root_with_an_owner_and_hidden_with_it() {
    let ui = controls();
    with_dialog(&ui);
    let tree = |ui: &Ui| match ui.call("tree", "{}").unwrap() {
        MethodResult::Tree(tree) => tree,
        other => panic!("{other:?}"),
    };
    let roots = tree(&ui).roots;
    let shown: Vec<_> = roots
        .iter()
        .map(|root| (&*root.path, &root.owner))
        .collect();
    assert_eq!(shown, [("main", &None), ("rename", &Some("main".into()))]);
    ui.set(ui.app.roots()[0], PropertyId::Visible, false);
    let roots = tree(&ui).roots;
    assert!(!roots[1].visible && !roots[1].children[0].visible);
    assert_eq!(roots[1].frame, None);
}

#[test]
fn a_dialog_in_a_page_has_the_size_that_the_application_says() {
    let ui = Ui::in_a_page();
    ui.window("main");
    with_dialog(&ui);
    let error = act(&ui, "rename", r#"resize="300x""#).unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));
    assert!(
        error.message.contains("width and height"),
        "{}",
        error.message
    );
}
