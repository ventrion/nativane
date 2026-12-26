//! The JSON format, as clients see it.

use nativane_core::{EventKind, Insets, Length, PropertyId, WidgetKind};
use nativane_inspect::protocol::{MethodResult, Outcome, Request, codes, schema};

use crate::support::Ui;

fn json(ui: &Ui, method: &str, params: &str) -> String {
    let mut response = ui.answer(method, params).response;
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

#[test]
fn the_published_schema_is_up_to_date() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/inspection.schema.json"
    );
    let schema = serde_json::to_string_pretty(&schema()).unwrap() + "\n";
    if std::env::var_os("UPDATE_SCHEMA").is_some() {
        std::fs::write(path, &schema).unwrap();
    }
    let published = std::fs::read_to_string(path).unwrap_or_default();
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
        assert_eq!(serde_json::to_string(&response.id).unwrap(), id);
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
