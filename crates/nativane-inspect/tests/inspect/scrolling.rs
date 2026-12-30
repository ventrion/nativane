//! Nodes in a ScrollView: where they are, what is wrong with them, and how an
//! action reaches them.

use nativane_core::{Length, PropertyId, ScrollAxis, WidgetKind};
use nativane_inspect::protocol::{MethodResult, Node, Refusal};
use serde_json::json;

use crate::actions::act;
use crate::support::Ui;

/// A window of 200 x 100 with a ScrollView: twenty buttons of 32 x 24 and, as
/// the last one, a text of 48 x 16. The bar takes 12.
fn list() -> Ui {
    let ui = Ui::new();
    let window = ui.app.create(WidgetKind::Window).unwrap();
    ui.set(window, PropertyId::Id, "main");
    ui.set(window, PropertyId::Width, Length::px(200.).unwrap());
    ui.set(window, PropertyId::Height, Length::px(100.).unwrap());
    let view = ui.add(window, WidgetKind::ScrollView, "view", "");
    let column = ui.add(view, WidgetKind::Column, "column", "");
    for index in 0..20 {
        ui.add(column, WidgetKind::Button, &format!("b{index}"), "ok");
    }
    ui.add(column, WidgetKind::Label, "last", "a text");
    ui
}

fn node(ui: &Ui, target: &str) -> Node {
    match ui.call("node", &format!(r#"{{"target":"{target}"}}"#)) {
        Ok(MethodResult::Node(node)) => *node,
        other => panic!("{other:?}"),
    }
}

/// The tops of its two frames, and whether it is out of view.
fn place(ui: &Ui, target: &str) -> (f64, f64, bool) {
    let node = node(ui, target);
    let (frame, window_frame) = (node.frame.unwrap(), node.window_frame.unwrap());
    (frame.y, window_frame.y, node.out_of_view)
}

#[test]
fn a_node_out_of_view_is_reported_as_such_and_has_no_issue() {
    let ui = list();
    assert_eq!(ui.issues(), []);
    // The fifth begins in the view.
    assert_eq!(place(&ui, "b4"), (96., 96., false));
    assert_eq!(place(&ui, "b5"), (120., 120., true));
    assert_eq!(place(&ui, "last"), (480., 480., true));
    assert!(!node(&ui, "view").out_of_view && !node(&ui, "main").out_of_view);
    assert!(node(&ui, "last").visible);
    let text = serde_json::to_value(node(&ui, "b4")).unwrap();
    assert_eq!(text.get("out_of_view"), None);
    let text = serde_json::to_value(node(&ui, "b5")).unwrap();
    assert_eq!(text["out_of_view"], json!(true));
}

#[test]
fn an_action_scrolls_there_and_so_does_scroll_to() {
    let ui = list();
    assert_eq!(node(&ui, "last").window_frame.unwrap().y, 480.);
    let result = act(&ui, "last", "scroll_to").unwrap().node.unwrap();
    assert!(!result.out_of_view);
    assert_eq!(place(&ui, "last"), (480., 84., false));
    assert_eq!(place(&ui, "b0"), (0., -396., true));
    act(&ui, "b0", "click").unwrap();
    assert_eq!(place(&ui, "b0"), (0., 0., false));
    let focused = act(&ui, "b10", "focus").unwrap().node.unwrap();
    assert!(focused.focused && !focused.out_of_view);

    let refused = act(&ui, "view", "scroll_to").unwrap_err();
    assert_eq!(refused.message, "view: the node is in no ScrollView");
    assert_eq!(refused.data.unwrap().reason, Some(Refusal::Unsupported));
}

#[test]
fn what_sticks_out_is_a_defect_only_where_it_cannot_be_reached() {
    let ui = list();
    let column = ui
        .app
        .children(ui.app.children(ui.app.roots()[0]).unwrap()[0])
        .unwrap()[0];
    ui.set(column, PropertyId::Width, Length::px(300.).unwrap());
    let overflow = |side, amount| {
        let issue = json!({ "type": "overflow", "side": side, "amount": amount, "children": 1 });
        ("main/scroll_view[0]/column[0]".to_owned(), issue)
    };
    let numbers = |issues: Vec<(String, serde_json::Value)>| {
        let issues = issues.into_iter().map(|(path, mut issue)| {
            issue["amount"] = json!(issue["amount"].as_f64().map(|a| a as i64));
            (path, issue)
        });
        issues.collect::<Vec<_>>()
    };
    let view = ui.app.parent(column).unwrap().unwrap();
    // Else the window would be as wide as it needs.
    ui.set(view, PropertyId::MaxWidth, Length::px(200.).unwrap());
    assert_eq!(numbers(ui.issues()), [overflow("right", 100)]);
    ui.set(view, PropertyId::Axis, ScrollAxis::Horizontal);
    ui.set(view, PropertyId::MaxHeight, Length::px(100.).unwrap());
    ui.set(column, PropertyId::Height, Length::px(600.).unwrap());
    assert_eq!(numbers(ui.issues()), [overflow("bottom", 500)]);
}

/// Then its content cannot be seen at all.
#[test]
fn a_view_that_has_given_way_to_nothing_is_a_defect() {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    ui.set(column, PropertyId::Height, Length::px(24.).unwrap());
    let view = ui.add(column, WidgetKind::ScrollView, "view", "");
    let button = ui.add(column, WidgetKind::Button, "button", "ok");
    ui.set(button, PropertyId::Shrink, 0.);
    ui.add(view, WidgetKind::Label, "label", "a text");
    let issues = ui.issues();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].0, "main/column[0]/scroll_view[0]");
    assert_eq!(issues[0].1["type"], "zero_size");
}
