//! The pointer and keys for the widget in a NativeHost, from the request to the backend.

use nativane_core::{
    HostKey, InputStep, Key, KeyPress, Modifiers, NodeId, Part, PointerButton, PropertyId, Rect,
    Size, WidgetKind,
};
use nativane_headless::StandIn;
use nativane_inspect::protocol::{Error, MethodResult, Outcome, Refusal, codes};

use crate::support::{Ui, request};

/// A window with the host "level", 100 by 50, that has the parts "4" and "1,2", and a Button.
fn level() -> (Ui, NodeId) {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    ui.set(column, PropertyId::Align, nativane_core::Align::Start);
    let host = ui.add(column, WidgetKind::NativeHost, "level", "");
    ui.add(column, WidgetKind::Button, "ok", "OK");
    attach(&ui, host, true);
    let part = |name: &str, x| Part {
        name: name.into(),
        text: String::new(),
        frame: Rect {
            x,
            y: 10.0,
            width: 20.0,
            height: 30.0,
        },
    };
    let parts = move || vec![part("4", 60.0), part("1,2", 0.0), part("far", 500.0)];
    ui.app.set_parts(host, Some(Box::new(parts))).unwrap();
    ui.app.run_turn().unwrap();
    (ui, host)
}

fn attach(ui: &Ui, host: NodeId, takes_focus: bool) {
    let content = StandIn {
        type_name: "Level".into(),
        min_width: 100.0,
        natural: Size {
            width: 100.0,
            height: 50.0,
        },
        takes_focus,
    };
    ui.headless.attach(host, content).unwrap();
}

fn act(ui: &Ui, target: &str, members: &str) -> Result<MethodResult, Error> {
    ui.call("action", &format!(r#"{{"target":"{target}",{members}}}"#))
}

fn refusal(ui: &Ui, target: &str, members: &str) -> (Refusal, String) {
    let error = act(ui, target, members).unwrap_err();
    assert_eq!(error.code, codes::REFUSED, "{error:?}");
    assert!(ui.headless.take_inputs().is_empty(), "{members}");
    (error.data.unwrap().reason.unwrap(), error.message)
}

fn steps(ui: &Ui) -> Vec<InputStep> {
    let inputs = ui.headless.take_inputs();
    inputs.into_iter().map(|(_, step, _)| step).collect()
}

const DOWN: InputStep = InputStep::Down(PointerButton::Primary);
const UP: InputStep = InputStep::Up(PointerButton::Primary);

fn to(x: f64, y: f64) -> InputStep {
    InputStep::Move { x, y }
}

#[test]
fn each_action_is_made_of_steps_that_leave_nothing_pressed() {
    let (ui, _) = level();
    for (members, expected) in [
        (
            r#""action":"hover","value":"30,12.5""#,
            vec![to(30.0, 12.5)],
        ),
        (
            r#""action":"press","value":"4""#,
            vec![to(70.0, 25.0), DOWN, UP],
        ),
        // A part with a name like a place is reached by its place.
        (
            r#""action":"press","value":"1,2""#,
            vec![to(1.0, 2.0), DOWN, UP],
        ),
        (
            r#""action":"press","value":"0,0","double":true"#,
            vec![to(0.0, 0.0), DOWN, UP, DOWN, UP],
        ),
        (
            r#""action":"drag","value":["4","10,12","-5,900"]"#,
            vec![to(70.0, 25.0), DOWN, to(10.0, 12.0), to(-5.0, 900.0), UP],
        ),
        (
            r#""action":"wheel","value":["30,12","-3"]"#,
            vec![to(30.0, 12.0), InputStep::Wheel(-3)],
        ),
    ] {
        act(&ui, "level", members).unwrap();
        assert_eq!(steps(&ui), expected, "{members}");
    }
}

#[test]
fn a_press_and_a_drag_have_a_button_and_modifiers() {
    let (ui, host) = level();
    let with = r#""with":"Ctrl+Shift","button":"right""#;
    act(
        &ui,
        "level",
        &format!(r#""action":"press","value":"4",{with}"#),
    )
    .unwrap();
    let held = Modifiers {
        ctrl: true,
        shift: true,
        alt: false,
    };
    let inputs = ui.headless.take_inputs();
    assert!(
        inputs
            .iter()
            .all(|(node, _, with)| (*node, *with) == (host, held))
    );
    assert_eq!(inputs[1].1, InputStep::Down(PointerButton::Secondary));
    for wrong in [
        r#""action":"hover","value":"1,1","with":"Shift""#,
        r#""action":"key","value":"Up","button":"left""#,
        r#""action":"drag","value":["1,1","2,2"],"double":true"#,
        r#""action":"click","value":"4","with":"Shift""#,
        r#""action":"press","value":"1,1","with":"Hyper""#,
    ] {
        let error = ui.answer("action", &format!(r#"{{"target":"level",{wrong}}}"#));
        let Outcome::Error(error) = error.response.outcome else {
            panic!("{wrong}");
        };
        assert_eq!(error.code, codes::INVALID_PARAMS, "{wrong}");
    }
}

#[test]
fn keys_and_text_need_the_focus_in_the_host() {
    let (ui, _) = level();
    let (reason, message) = refusal(&ui, "level", r#""action":"key","value":"Right""#);
    assert_eq!(reason, Refusal::Failed);
    // Nothing has arrived, so there is nothing to leave out the next time.
    assert!(!message.contains("after"), "{message}");
    assert!(message.contains("\"focus\""), "{message}");
    act(&ui, "level", r#""action":"focus""#).unwrap();
    act(
        &ui,
        "level",
        r#""action":"key","value":["Right","Ctrl+A","a","A","+"]"#,
    )
    .unwrap();
    let key = |key, ctrl| {
        let with = Modifiers {
            ctrl,
            ..Modifiers::default()
        };
        InputStep::Key(KeyPress { with, key })
    };
    let character = |c| key(HostKey::Character(c), false);
    let right = key(HostKey::Named(Key::Right), false);
    let select_all = key(HostKey::Character('a'), true);
    let expected = [
        right,
        select_all,
        character('a'),
        character('A'),
        character('+'),
    ];
    assert_eq!(steps(&ui), expected);
    act(&ui, "level", r#""action":"type","value":"1é\r\n""#).unwrap();
    let enter = key(HostKey::Named(Key::Enter), false);
    assert_eq!(steps(&ui), [character('1'), character('é'), enter]);
}

/// The rest would go to whatever is behind the widget.
#[test]
fn keys_end_where_tab_leads_out_of_the_host() {
    let (ui, _) = level();
    act(&ui, "level", r#""action":"press","value":"1,1""#).unwrap();
    steps(&ui);
    let error = act(
        &ui,
        "level",
        r#""action":"key","value":["Up","Tab","Up","Up"]"#,
    )
    .unwrap_err();
    let data = error.data.unwrap();
    assert_eq!((data.reason, data.done), (Some(Refusal::Failed), Some(2)));
    let expected = "level: after 2 of 4 keys: the focus has left";
    assert!(error.message.starts_with(expected), "{}", error.message);
    assert_eq!(steps(&ui).len(), 2);
}

#[test]
fn what_cannot_be_done_is_refused_and_does_nothing() {
    let (ui, host) = level();
    act(&ui, "level", r#""action":"focus""#).unwrap();
    for (members, expected) in [
        (r#""action":"hover","value":"100,10""#, "100x50"),
        (r#""action":"press","value":"-1,10""#, "100x50"),
        (r#""action":"press","value":"far""#, "100x50"),
        (r#""action":"drag","value":["10,50","10,10"]"#, "100x50"),
        (r#""action":"press","value":"5""#, "only: 4, 1,2, far"),
    ] {
        let (reason, message) = refusal(&ui, "level", members);
        assert_eq!(reason, Refusal::Failed, "{message}");
        assert!(message.contains(expected), "{message}");
    }
    for keys in [
        r#""Ctrl+C""#,
        r#""Ctrl+Shift+V""#,
        r#"["Up","Ctrl+X"]"#,
        r#""Shift+Delete""#,
    ] {
        let (reason, message) = refusal(&ui, "level", &format!(r#""action":"key","value":{keys}"#));
        assert_eq!(reason, Refusal::Unsupported);
        assert!(message.contains("clipboard"), "{message}");
    }
    // With Cyrillic letters. The second is where a Latin keyboard has the C.
    for key in ["Ctrl+\u{444}", "Ctrl+\u{441}", "Ctrl+Shift+\u{421}"] {
        let (reason, message) =
            refusal(&ui, "level", &format!(r#""action":"key","value":"{key}""#));
        assert_eq!(reason, Refusal::Unsupported);
        assert!(message.contains("the Latin letter"), "{message}");
    }
    let (reason, message) = refusal(&ui, "ok", r#""action":"press","value":"1,1""#);
    assert_eq!(reason, Refusal::Unsupported);
    assert!(message.contains("a Button has \"click\""), "{message}");

    let press = r#""action":"press","value":"1,1""#;
    ui.set(host, PropertyId::Enabled, false);
    assert_eq!(refusal(&ui, "level", press).0, Refusal::Disabled);
    ui.set(host, PropertyId::Visible, false);
    assert_eq!(refusal(&ui, "level", press).0, Refusal::Hidden);
    ui.set(host, PropertyId::Visible, true);
    ui.set(host, PropertyId::Enabled, true);
    let window = ui.app.roots()[0];
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.set(dialog, PropertyId::Id, "ask");
    ui.app.open(dialog, window).unwrap();
    let (reason, message) = refusal(&ui, "level", press);
    assert_eq!(reason, Refusal::Covered);
    assert!(message.contains("ask"), "{message}");
    ui.app.destroy(dialog).unwrap();
    ui.headless.detach(host).unwrap();
    let (reason, message) = refusal(&ui, "level", press);
    assert_eq!(reason, Refusal::Unsupported);
    assert!(message.contains("nothing is in"), "{message}");
}

#[test]
fn what_is_neither_a_place_nor_a_key_is_a_wrong_parameter() {
    let (ui, _) = level();
    for members in [
        r#""action":"hover""#,
        r#""action":"press","value":["1,1","2,2"]"#,
        r#""action":"press","value":4"#,
        r#""action":"drag","value":["1,1"]"#,
        r#""action":"drag","value":"1,1""#,
        r#""action":"wheel","value":["1,1","down"]"#,
        r#""action":"wheel","value":["1,1","0"]"#,
        r#""action":"wheel","value":"1,1""#,
        r#""action":"key","value":"Insert""#,
        r#""action":"key","value":["Up","Super+Up"]"#,
        r#""action":"key","value":[]"#,
        r#""action":"type","value":"""#,
    ] {
        let error = act(&ui, "level", members).unwrap_err();
        assert_eq!(error.code, codes::INVALID_PARAMS, "{members}: {error:?}");
        assert!(ui.headless.take_inputs().is_empty());
    }
}

/// On a platform it takes several turns of the loop until the widget has everything.
#[test]
fn the_answer_comes_when_the_widget_has_got_it() {
    let (ui, host) = level();
    ui.headless.input_later(true);
    let press = r#"{"target":"level","action":"press","value":"1,1"}"#;
    let mut asked = ui.ask("action", press);
    assert!(asked.is_settling());
    asked.turn(&ui.app);
    assert!(asked.is_settling() && asked.responses.try_recv().is_err());
    ui.headless.input_arrives();
    asked.turn(&ui.app);
    let response = asked.responses.try_recv().unwrap();
    assert!(matches!(
        response.outcome,
        Outcome::Result(MethodResult::Action(_))
    ));
    assert_eq!(steps(&ui).len(), 3);

    // What is destroyed meanwhile gets nothing, and somebody hears of it.
    let mut asked = ui.ask("action", press);
    ui.headless.detach(host).unwrap();
    ui.headless.input_arrives();
    asked.turn(&ui.app);
    let Outcome::Error(error) = asked.responses.try_recv().unwrap().outcome else {
        panic!("no error");
    };
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Failed));
    assert!(steps(&ui).is_empty());
}

/// What is typed may be a secret, and programs print what they get.
#[test]
fn a_debug_print_has_no_text() {
    let text = nativane_core::HostInput::Text("secret".into());
    let keys = nativane_core::HostInput::Keys(vec!["Q".parse().unwrap()]);
    let printed = format!("{text:?} {keys:?}");
    assert!(
        !printed.contains("secret") && !printed.contains('Q'),
        "{printed}"
    );
}

#[test]
fn the_request_has_the_members_of_the_documentation() {
    let message = request(
        "action",
        r#"{"target":"level","action":"press","value":"1,1","with":"Shift","button":"left","double":false}"#,
    );
    let parsed = nativane_inspect::protocol::Request::parse(message.as_bytes()).unwrap();
    assert_eq!(
        serde_json::to_value(&parsed).unwrap(),
        serde_json::from_str::<serde_json::Value>(&message).unwrap()
    );
}
