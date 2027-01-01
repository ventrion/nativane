//! The JSON format, as clients see it.

use nativane_core::{EventKind, Insets, Length, PropertyId, Size, WidgetKind};
use nativane_headless::StandIn;
use nativane_inspect::protocol::{MethodResult, Outcome, Request, codes, schema};
use serde_json::{Value as Json, json};

use crate::issues::show;
use crate::support::{Ui, request};

const SCHEMA: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/inspection.schema.json"
);

/// Checks messages against one definition of the published schema.
fn published(definition: &str) -> jsonschema::Validator {
    let text = std::fs::read_to_string(SCHEMA).unwrap();
    let mut schema: Json = serde_json::from_str(&text).unwrap();
    let root = schema.as_object_mut().unwrap();
    // Either of the two is too little: a request is no response.
    root.remove("anyOf");
    root.insert("$ref".into(), format!("#/$defs/{definition}").into());
    jsonschema::validator_for(&schema).unwrap()
}

fn assert_published(definition: &str, message: &str) {
    let message: Json = serde_json::from_str(message).unwrap();
    let validator = published(definition);
    let errors: Vec<_> = validator
        .iter_errors(&message)
        .map(|error| format!("{}: {error}", error.instance_path()))
        .collect();
    assert_eq!(errors, Vec::<String>::new(), "{message}");
}

/// The answer as it is shown, after both messages have been checked against
/// the schema.
fn json(ui: &Ui, method: &str, params: &str) -> String {
    assert_published("Request", &request(method, params));
    let mut response = ui.answer(method, params).response;
    assert_published("Response", &response.to_json());
    if let Outcome::Result(MethodResult::Tree(tree)) = &mut response.outcome {
        // That of the test program contains a hash.
        assert!(tree.name.take().unwrap().starts_with("inspect"));
    }
    serde_json::to_string_pretty(&response).unwrap()
}

/// A form with one issue of its own making: the button is too narrow.
fn form() -> Ui {
    let ui = Ui::new();
    let (window, column) = ui.window("main");
    ui.set(window, PropertyId::Title, "Sign up");
    ui.set(column, PropertyId::Padding, Insets::uniform(8.0).unwrap());
    ui.set(column, PropertyId::Gap, 4.5);
    let name = ui.add(column, WidgetKind::TextInput, "name", "");
    ui.set(name, PropertyId::AccessibleLabel, "Name");
    let hidden = ui.add(column, WidgetKind::Label, "", "Invalid name");
    ui.set(hidden, PropertyId::Visible, false);
    let submit = ui.add(column, WidgetKind::Button, "submit", "Submit application");
    ui.set(submit, PropertyId::Width, Length::px(120.0).unwrap());
    let app = ui.app.clone();
    ui.app
        .set_handler(name, EventKind::Change, move |event| {
            let value = event.value.clone().unwrap();
            app.set(submit, PropertyId::AccessibleLabel, value).unwrap();
        })
        .unwrap();
    ui
}

#[test]
fn every_method_has_its_result() {
    let ui = form();
    insta::assert_snapshot!("tree", json(&ui, "tree", "{}"));
    insta::assert_snapshot!("node", json(&ui, "node", r#"{"target":"submit"}"#));
    insta::assert_snapshot!("issues", json(&ui, "issues", "{}"));
    let params = r#"{"target":"name","action":"set_value","value":"Ada"}"#;
    insta::assert_snapshot!("action", json(&ui, "action", params));
    let params = r#"{"target":"main/column[0]/label[0]","action":"click"}"#;
    insta::assert_snapshot!("refused", json(&ui, "action", params));

    let ui = Ui::with_picture(Some(b"\x89PNG"));
    ui.window("main");
    insta::assert_snapshot!("screenshot", json(&ui, "screenshot", "{}"));
}

/// The platform's name for what is in it, also while it is hidden.
#[test]
fn a_native_host_names_its_content() {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    let map = ui.add(column, WidgetKind::NativeHost, "map", "");
    let content = StandIn {
        type_name: "MapView".into(),
        min_width: 20.0,
        natural: Size {
            width: 40.0,
            height: 30.0,
        },
        takes_focus: false,
    };
    ui.headless.attach(map, content).unwrap();
    let params = r#"{"target":"map"}"#;
    insta::assert_snapshot!("native_host", json(&ui, "node", params));
    ui.set(map, PropertyId::Visible, false);
    assert!(json(&ui, "node", params).contains("\"content\": \"MapView\""));
    ui.headless.detach(map).unwrap();
    assert!(!json(&ui, "node", params).contains("content"));
}

#[test]
fn a_label_tells_what_it_names_and_the_node_its_name() {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    let input = ui.add(column, WidgetKind::TextInput, "", "");
    let label = ui.add(column, WidgetKind::Label, "of", "City");
    ui.set(label, PropertyId::Names, input);
    let params = r#"{"target":"main/column[0]"}"#;
    insta::assert_snapshot!("named", json(&ui, "node", params));
    // The name that the application gives it is among its properties.
    ui.set(input, PropertyId::AccessibleLabel, "Town");
    let own = json(&ui, "node", r#"{"target":"main/column[0]/text_input[0]"}"#);
    assert!(own.contains("\"accessible_label\": \"Town\"") && !own.contains("\"name\""));
    // One that is in no window has no path, and no node has none.
    ui.app.detach(input).unwrap();
    let label = r#"{"target":"of"}"#;
    assert!(!json(&ui, "node", label).contains("\"names\""));
}

#[test]
fn an_ambiguous_target() {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    ui.add(column, WidgetKind::Label, "twin", "a");
    ui.add(column, WidgetKind::Label, "twin", "b");
    let params = r#"{"target":"twin"}"#;
    insta::assert_snapshot!("ambiguous", json(&ui, "node", params));
}

#[test]
fn an_action_whose_turn_fails() {
    let ui = form();
    let column = ui.app.children(ui.app.roots()[0]).unwrap()[0];
    let name = ui.app.children(column).unwrap()[0];
    let app = ui.app.clone();
    ui.app
        .set_handler(name, EventKind::Change, move |_| {
            app.set(name, PropertyId::Value, "ADA").unwrap();
        })
        .unwrap();
    ui.headless.run().unwrap();
    // The backend fires the signal of its own change, which is a bug in it.
    ui.headless.send_echoes(true);
    let params = r#"{"target":"name","action":"set_value","value":"Ada"}"#;
    let request = request("action", params);
    assert_published("Request", &request);
    let answer = ui.answer("action", params);
    assert!(answer.turn.is_err());
    assert_published("Response", &answer.response.to_json());
    let text = serde_json::to_string_pretty(&answer.response).unwrap();
    assert!(text.contains("\"turn_error\""), "{text}");
    insta::assert_snapshot!("turn_error", text);
}

#[test]
fn every_type_of_issue() {
    let ui = Ui::new();
    let (window, column) = ui.window("main");
    for (property, pixels) in [(PropertyId::Width, 200.0), (PropertyId::Height, 100.0)] {
        ui.set(window, property, Length::px(pixels).unwrap());
    }
    let clipped = ui.add(column, WidgetKind::Button, "twin", "Save");
    let flat = ui.add(column, WidgetKind::Label, "twin", "Name");
    let wide = ui.add(column, WidgetKind::Label, "", "Hello");
    ui.add(column, WidgetKind::TextInput, "nameless", "");
    let menu = ui.add(window, WidgetKind::Menu, "", "File");
    for name in ["Save", "Send"] {
        let item = ui.add(menu, WidgetKind::MenuItem, "", name);
        ui.set(item, PropertyId::Shortcut, "Ctrl+S");
    }
    ui.headless.run().unwrap();
    show(&ui, clipped, [0.0, 0.0, 20.0, 24.0], [56.0, 24.0]);
    show(&ui, flat, [0.0, 24.0, 40.0, 0.0], [32.0, 16.0]);
    show(&ui, wide, [180.0, 24.0, 40.0, 16.0], [40.0, 16.0]);
    let text = json(&ui, "issues", "{}");
    for kind in [
        "text_clipped",
        "overflow",
        "zero_size",
        "duplicate_id",
        "duplicate_shortcut",
        "missing_accessible_name",
        "frame_mismatch",
    ] {
        assert!(text.contains(&format!("\"{kind}\"")), "{kind}");
    }
    insta::assert_snapshot!("every_issue", text);
    // The same in the tree.
    json(&ui, "tree", "{}");
}

/// What the application refuses, the schema refuses, and the other way round.
#[test]
fn the_schema_accepts_what_the_application_accepts() {
    let validator = published("Request");
    let mut cases: Vec<(Json, bool)> = Vec::new();
    let mut case = |method: &str, params: Option<Json>, accepted| {
        let mut message = json!({ "jsonrpc": "2.0", "id": 1, "method": method });
        if let Some(params) = params {
            message["params"] = params;
        }
        cases.push((message, accepted));
    };
    for method in ["tree", "issues"] {
        case(method, None, true);
        case(method, Some(json!({})), true);
        case(method, Some(json!({ "target": "a" })), false);
        case(method, Some(json!([])), false);
        case(method, Some(Json::Null), false);
    }
    case("node", None, false);
    case("node", Some(json!({})), false);
    case("node", Some(json!({ "target": "a" })), true);
    case("node", Some(json!({ "target": "a", "rows": "0-9" })), true);
    case("node", Some(json!({ "target": "a", "rows": 9 })), false);
    case("node", Some(json!({ "target": null })), false);
    case("node", Some(json!({ "target": "a", "x": 1 })), false);
    case("node", Some(json!(["a"])), false);
    let action = |action: Json, value: Option<Json>| {
        let mut params = json!({ "target": "a", "action": action });
        if let Some(value) = value {
            params["value"] = value;
        }
        Some(params)
    };
    case("action", None, false);
    for name in ["toggle", "submit", "focus", "close"] {
        case("action", action(name.into(), None), true);
        case("action", action(name.into(), Some(Json::Null)), true);
        case("action", action(name.into(), Some(json!("x"))), false);
    }
    for value in [
        json!("x"),
        json!(1.5),
        json!(true),
        json!(["x", "y"]),
        json!([]),
    ] {
        case("action", action("set_value".into(), Some(value)), true);
    }
    for value in [None, Some(Json::Null), Some(json!([1])), Some(json!({}))] {
        case("action", action("set_value".into(), value), false);
    }
    case(
        "action",
        action("resize".into(), Some(json!("400x300"))),
        true,
    );
    for name in ["scroll_to", "click"] {
        for value in [None, Some(Json::Null), Some(json!("key"))] {
            case("action", action(name.into(), value), true);
        }
    }
    for value in [None, Some(Json::Null)] {
        case("action", action("resize".into(), value), false);
    }
    case("action", action("fly".into(), None), false);
    case("action", action(json!({ "click": null }), None), false);
    case("screenshot", None, true);
    case("screenshot", Some(json!({})), true);
    case("screenshot", Some(json!({ "target": "a" })), true);
    case("screenshot", Some(json!({ "target": null })), true);
    case("screenshot", Some(json!({ "target": 1 })), false);
    case("screenshot", Some(Json::Null), false);
    case("quit", None, false);
    for (id, accepted) in [
        ("0", true),
        ("-9223372036854775808", true),
        ("18446744073709551615", true),
        (r#""a""#, true),
        ("1.5", false),
        ("18446744073709551616", false),
        ("null", false),
        ("true", false),
        ("[1]", false),
        ("{}", false),
    ] {
        let message = format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"tree"}}"#);
        cases.push((serde_json::from_str(&message).unwrap(), accepted));
    }
    let extra = json!({ "jsonrpc": "2.0", "id": 1, "method": "screenshot", "target": "a" });
    cases.push((extra, false));
    cases.push((json!({ "jsonrpc": "2.0", "method": "tree" }), false));

    for (message, accepted) in cases {
        let parsed = Request::parse(message.to_string().as_bytes());
        assert_eq!(parsed.is_ok(), accepted, "application: {message}");
        assert_eq!(validator.is_valid(&message), accepted, "schema: {message}");
        if let Err(response) = parsed {
            assert_published("Response", &response.to_json());
        }
    }
}

#[test]
fn a_message_says_what_to_send() {
    for (method, params, message) in [
        (
            "tree",
            r#"{"target":"a"}"#,
            r#""tree" has no parameter "target"; it takes none"#,
        ),
        (
            "node",
            r#"{"id":"a"}"#,
            r#""node" has no parameter "id"; it takes "target", "rows""#,
        ),
        (
            "node",
            "{}",
            r#""node" needs the parameter "target", a string"#,
        ),
        (
            "node",
            r#"{"target":5}"#,
            r#""target" must be a string, not a number"#,
        ),
        (
            "screenshot",
            r#"{"target":["a"]}"#,
            r#""target" must be a string, not an array"#,
        ),
        (
            "action",
            r#"{"target":"a"}"#,
            r#""action" needs the parameter "action", a string"#,
        ),
        (
            "action",
            r#"{"target":"a","action":"fly"}"#,
            r#""action" must be "click", "set_value", "toggle", "submit", "focus", "scroll_to", "close", "resize", "hover", "press", "drag", "wheel", "key" or "type", not "fly""#,
        ),
        (
            "action",
            r#"{"target":"a","action":{"click":null}}"#,
            r#""action" must be a string, not an object"#,
        ),
        (
            "action",
            r#"{"target":"a","action":"set_value","value":[1]}"#,
            r#""value" must be a string, a number, a boolean or a list of strings (a TextInput takes a string), not an array"#,
        ),
    ] {
        let request = request(method, params);
        let response = Request::parse(request.as_bytes()).unwrap_err();
        let Outcome::Error(error) = response.outcome else {
            panic!("{request}");
        };
        assert_eq!(error.code, codes::INVALID_PARAMS, "{request}");
        assert_eq!(error.message, message);
    }
}

#[test]
fn an_unknown_member_of_a_request_is_named() {
    let request = br#"{"jsonrpc":"2.0","id":1,"method":"screenshot","target":"nope"}"#;
    let response = Request::parse(request).unwrap_err();
    let Outcome::Error(error) = response.outcome else {
        panic!("no error");
    };
    assert_eq!(error.code, codes::INVALID_REQUEST);
    assert!(error.message.contains(r#""target""#), "{}", error.message);
}

#[test]
fn the_published_schema_is_up_to_date() {
    let schema = serde_json::to_string_pretty(&schema()).unwrap() + "\n";
    if std::env::var_os("UPDATE_SCHEMA").is_some() {
        // Other tests read the file, which must never be half written.
        let new = format!("{SCHEMA}.new");
        std::fs::write(&new, &schema).unwrap();
        std::fs::rename(new, SCHEMA).unwrap();
    }
    let published = std::fs::read_to_string(SCHEMA).unwrap_or_default();
    assert!(
        published == schema,
        "docs/inspection.schema.json is out of date: run this test with UPDATE_SCHEMA=1"
    );
}

#[test]
fn an_impossible_request_gets_an_error_with_its_id() {
    let cases = [
        ("", codes::PARSE_ERROR, "null"),
        ("{\"id\":1", codes::PARSE_ERROR, "null"),
        ("\u{0}\u{1}", codes::PARSE_ERROR, "null"),
        (&"[".repeat(1000), codes::PARSE_ERROR, "null"),
        ("[]", codes::INVALID_REQUEST, "null"),
        (r#"{"id":1,"method":"tree"}"#, codes::INVALID_REQUEST, "1"),
        (
            r#"{"jsonrpc":"2.0","id":"a"}"#,
            codes::INVALID_REQUEST,
            r#""a""#,
        ),
        (
            r#"{"jsonrpc":"2.0","method":"tree"}"#,
            codes::INVALID_REQUEST,
            "null",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"quit"}"#,
            codes::METHOD_NOT_FOUND,
            "1",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"screenshot","target":"nope"}"#,
            codes::INVALID_REQUEST,
            "1",
        ),
        (
            r#"{"jsonrpc":"2.0","id":18446744073709551616,"method":"tree"}"#,
            codes::INVALID_REQUEST,
            "null",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1.5,"method":"quit"}"#,
            codes::INVALID_REQUEST,
            "null",
        ),
        // Meant this way: a number that no 64-bit float holds is not read.
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"action","params":{"value":1e999}}"#,
            codes::PARSE_ERROR,
            "null",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"node"}"#,
            codes::INVALID_PARAMS,
            "1",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"node","params":["main"]}"#,
            codes::INVALID_PARAMS,
            "1",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"tree","params":{"target":"main"}}"#,
            codes::INVALID_PARAMS,
            "1",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"action","params":{"target":"main","action":"fly"}}"#,
            codes::INVALID_PARAMS,
            "1",
        ),
    ];
    for (message, code, id) in cases {
        let response = Request::parse(message.as_bytes()).unwrap_err();
        assert_eq!(
            serde_json::to_string(&response.id).unwrap(),
            id,
            "{message}"
        );
        assert_published("Response", &response.to_json());
        match response.outcome {
            Outcome::Error(error) => assert_eq!(error.code, code, "{message}"),
            Outcome::Result(_) => panic!("{message}"),
        }
    }
    assert!(Request::parse(b"\xff\xfe").is_err());
}

#[test]
fn a_request_reads_back_as_it_was_written() {
    let ui = form();
    for (method, params) in [
        ("tree", "{}"),
        (
            "action",
            r#"{"target":"a","action":"set_value","value":1.5}"#,
        ),
        ("screenshot", r#"{"target":"a"}"#),
    ] {
        ui.answer(method, params);
        let text = format!(r#"{{"jsonrpc":"2.0","id":"x","method":"{method}","params":{params}}}"#);
        let request = Request::parse(text.as_bytes()).unwrap();
        let written = serde_json::to_vec(&request).unwrap();
        assert_eq!(Request::parse(&written).unwrap(), request);
    }
}
