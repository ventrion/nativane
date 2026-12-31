//! What an application tells of the widget in a NativeHost, and what an agent asks of it.

use std::cell::Cell;
use std::rc::Rc;

use nativane_core::{EventKind, NodeId, Part, PropertyId, Rect, Value, WidgetKind};
use nativane_inspect::protocol::{Defect, Issue, MethodResult, Node, Refusal, codes};

use crate::actions::act;
use crate::support::Ui;

fn part(name: &str, x: f64) -> Part {
    Part {
        name: name.into(),
        text: format!("{name}: 40"),
        frame: Rect {
            x,
            y: 5.0,
            width: 10.0,
            height: 20.0,
        },
    }
}

/// A host 60 x 30, below another node that is 20 high.
fn chart(tell: impl FnMut() -> Vec<Part> + 'static) -> (Ui, NodeId) {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    let above = ui.add(column, WidgetKind::NativeHost, "above", "");
    let host = ui.add(column, WidgetKind::NativeHost, "sales", "");
    for (node, height) in [(above, 20.0), (host, 30.0)] {
        for (property, pixels) in [(PropertyId::Width, 60.0), (PropertyId::Height, height)] {
            ui.set(node, property, nativane_core::Length::px(pixels).unwrap());
        }
    }
    ui.app.set_parts(host, Some(Box::new(tell))).unwrap();
    ui.headless.run().unwrap();
    (ui, host)
}

fn node(ui: &Ui, target: &str) -> Node {
    match ui
        .call("node", &format!(r#"{{"target":"{target}"}}"#))
        .unwrap()
    {
        MethodResult::Node(node) => *node,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_node_has_its_parts_where_they_are_in_the_window() {
    let (ui, _) = chart(|| vec![part("Jan", 0.0), part("Feb", 12.0)]);
    let sales = node(&ui, "sales");
    let feb = &sales.parts[1];
    assert_eq!((feb.name.as_str(), feb.text.as_str()), ("Feb", "Feb: 40"));
    let host = sales.window_frame.unwrap();
    let there = feb.window_frame.unwrap();
    assert_eq!((feb.frame.x, feb.frame.y), (12.0, 5.0));
    assert_eq!((there.x, there.y), (host.x + 12.0, host.y + 5.0));
    assert!(host.y >= 20.0);
    assert!(node(&ui, "above").parts.is_empty());
}

#[test]
fn an_answer_has_at_most_a_thousand_parts() {
    let many = || (0..1005).map(|n| part(&n.to_string(), 0.0)).collect();
    let (ui, _) = chart(many);
    let sales = node(&ui, "sales");
    assert_eq!((sales.parts.len(), sales.more_parts), (1000, 5));
}

#[test]
fn parts_that_are_wrong_are_an_issue() {
    let (ui, _) = chart(|| vec![part("Jan", 0.0), part("Jan", 12.0)]);
    let sales = node(&ui, "sales");
    let wrong = |issue: &&Issue| issue.defect == Defect::WrongParts;
    let issue = sales.issues.iter().find(wrong).unwrap();
    assert!(issue.message.contains("\"Jan\""), "{}", issue.message);
    assert_eq!(sales.parts.len(), 1);
}

#[test]
fn a_click_needs_a_part_and_somebody_who_hears_it() {
    let (ui, host) = chart(|| vec![part("Jan", 0.0)]);
    let refusal = |action: &str| act(&ui, "sales", action).unwrap_err();
    let reason = |action: &str| refusal(action).data.unwrap().reason;
    assert_eq!(reason(r#"click="Jan""#), Some(Refusal::Unsupported));
    assert_eq!(reason(r#"set_value="Jan""#), Some(Refusal::Unsupported));
    let hear = |_: &nativane_core::Event| {};
    ui.app
        .set_handler(host, EventKind::ClickPart, hear)
        .unwrap();
    ui.app.set_handler(host, EventKind::SetValue, hear).unwrap();

    act(&ui, "sales", r#"click="Jan""#).unwrap();
    assert_eq!(reason(r#"click="Feb""#), Some(Refusal::Failed));
    for action in ["click", "click=1", "set_value=1"] {
        assert_eq!(refusal(action).code, codes::INVALID_PARAMS, "{action}");
    }
}

#[test]
fn a_value_that_the_application_does_not_take_yet_is_told() {
    let (ui, host) = chart(Vec::new);
    let app = ui.app.clone();
    let take = move |event: &nativane_core::Event| {
        if let Some(Value::String(value)) = &event.value
            && value != "Dec"
        {
            app.set(host, PropertyId::HostedValue, value.as_str())
                .unwrap();
        }
    };
    ui.app.set_handler(host, EventKind::SetValue, take).unwrap();
    let unchanged = |value: &str| {
        let action = format!(r#"set_value="{value}""#);
        act(&ui, "sales", &action).unwrap().value_unchanged
    };
    // A host that tells no value is not judged.
    assert_eq!(unchanged("Dec"), None);

    assert_eq!(unchanged("Mar"), None);
    // It may take it later, or not at all.
    assert_eq!(unchanged("Dec").as_deref(), Some("Mar"));
    // It has that already.
    assert_eq!(unchanged("Mar"), None);
}

#[test]
fn an_empty_value_is_a_value() {
    for is_bound in [false, true] {
        let (ui, host) = chart(Vec::new);
        ui.app
            .set_handler(host, EventKind::SetValue, |_| {})
            .unwrap();
        if is_bound {
            let empty = |_: &nativane_core::Application| Some(Value::from(""));
            ui.app
                .bind(host, PropertyId::HostedValue, &[], empty)
                .unwrap();
        } else {
            ui.set(host, PropertyId::HostedValue, "");
        }
        let done = act(&ui, "sales", r#"set_value="Mar""#).unwrap();
        assert_eq!(done.value_unchanged.as_deref(), Some(""), "{is_bound}");
    }
}

#[test]
fn parts_are_asked_for_only_where_the_answer_tells_of_the_node() {
    let asked = Rc::new(Cell::new(0));
    let count = Rc::clone(&asked);
    let (ui, host) = chart(move || {
        count.set(count.get() + 1);
        vec![part("Jan", 0.0)]
    });
    let column = ui.app.parent(host).unwrap().unwrap();
    let button = ui.add(column, WidgetKind::Button, "go", "Go");
    ui.app
        .set_handler(button, EventKind::Click, |_| {})
        .unwrap();
    ui.app
        .set_handler(host, EventKind::ClickPart, |_| {})
        .unwrap();
    let asks = |answer: &dyn Fn()| {
        let before = asked.get();
        answer();
        asked.get() - before
    };
    assert_eq!(asks(&|| drop(node(&ui, "go"))), 0);
    assert_eq!(asks(&|| drop(node(&ui, "above"))), 0);
    assert_eq!(asks(&|| drop(act(&ui, "go", "click").unwrap())), 0);
    assert_eq!(
        asks(&|| drop(ui.call("screenshot", r#"{"target":"go"}"#))),
        0
    );
    assert_eq!(asks(&|| drop(node(&ui, "sales"))), 1);
    assert_eq!(asks(&|| drop(node(&ui, "main"))), 1);
    assert_eq!(asks(&|| drop(ui.call("tree", "{}").unwrap())), 1);
    // For its wrong parts.
    assert_eq!(asks(&|| drop(ui.issues())), 1);
    // To find the part, and to tell of the node afterwards.
    assert_eq!(
        asks(&|| drop(act(&ui, "sales", r#"click="Jan""#).unwrap())),
        2
    );
}

#[test]
fn many_wrong_parts_make_a_short_message() {
    let many = || {
        let negative = |n: i32| Part {
            frame: Rect {
                width: -1.0,
                ..Rect::default()
            },
            ..part(&format!("bar {n}"), 0.0)
        };
        (0..40_000).map(negative).collect()
    };
    let (ui, _) = chart(many);
    let issues = node(&ui, "sales").issues;
    let wrong = |issue: &&Issue| issue.defect == Defect::WrongParts;
    let message = &issues.iter().find(wrong).unwrap().message;
    assert!(message.len() < 500, "{} bytes", message.len());
    assert!(message.contains("\"bar 0\""), "{message}");
    assert!(message.contains("40000"), "{message}");
}
