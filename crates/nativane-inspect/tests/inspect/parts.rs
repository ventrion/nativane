//! What an application tells of the widget in a NativeHost, and what an agent asks of it.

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
fn a_value_that_the_application_does_not_take_has_failed() {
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
    // A host that tells no value is not judged.
    act(&ui, "sales", r#"set_value="Dec""#).unwrap();

    let now = act(&ui, "sales", r#"set_value="Mar""#)
        .unwrap()
        .node
        .unwrap();
    assert_eq!(now.properties["value"], Value::from("Mar").into());
    let error = act(&ui, "sales", r#"set_value="Dec""#).unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Failed));
    assert!(error.message.contains("\"Mar\""), "{}", error.message);
    // It has that already.
    act(&ui, "sales", r#"set_value="Mar""#).unwrap();
}
