//! The value and the parts of a NativeHost, and what an agent does with them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, EventKind, Part, PropertyId, Rect, UsageError, Value, WidgetKind,
};

use crate::recording::Harness;

fn part(name: &str, x: f64) -> Part {
    Part {
        name: name.into(),
        text: format!("the {name}"),
        frame: Rect {
            x,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        },
    }
}

fn failed(result: Result<(), ActionError>) -> String {
    match result {
        Err(ActionError::Failed(reason)) => reason,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_agent_sets_the_value_through_the_application() {
    let h = Harness::new();
    let (_, column) = h.window();
    let host = h.child(column, WidgetKind::NativeHost);
    h.turn();
    let set = Action::SetValue("4".into());
    assert_eq!(h.app.perform(host, &set), Err(ActionError::Unsupported));

    let asked = h.record(host, EventKind::SetValue);
    h.app.set(host, PropertyId::HostedValue, "3").unwrap();
    // The backend has no use for it, so nothing waits for a turn.
    h.app.perform(host, &set).unwrap();
    assert!(asked.borrow().is_empty(), "never inside the call");
    assert_eq!(h.turn(), []);
    assert_eq!(*asked.borrow(), [Some("4".into())]);
    // What it shows is up to the application.
    assert_eq!(h.value(host, PropertyId::HostedValue), "3".into());

    let number = Action::SetValue(Value::F64(4.0));
    failed(h.app.perform(host, &number));
    h.app.set(host, PropertyId::Enabled, false).unwrap();
    h.turn();
    assert_eq!(h.app.perform(host, &set), Err(ActionError::Disabled));
}

#[test]
fn an_agent_clicks_a_part_that_is_there_now() {
    let h = Harness::new();
    let (_, column) = h.window();
    let host = h.child(column, WidgetKind::NativeHost);
    let names = Rc::new(RefCell::new(vec!["a", "b"]));
    let told = Rc::clone(&names);
    let tell = move || told.borrow().iter().map(|name| part(name, 0.0)).collect();
    h.app.set_parts(host, Some(Box::new(tell))).unwrap();
    h.turn();
    let click = |name: &str| h.app.perform(host, &Action::ClickPart(name.into()));
    assert_eq!(click("a"), Err(ActionError::Unsupported));

    let clicked = h.record(host, EventKind::ClickPart);
    click("b").unwrap();
    h.turn();
    assert_eq!(*clicked.borrow(), [Some("b".into())]);
    assert_eq!(failed(click("c")), "there is no part \"c\", only: a, b");
    names.borrow_mut().clear();
    assert_eq!(failed(click("a")), "the widget has no parts now");
    assert_eq!(h.turn(), []);
    assert_eq!(clicked.borrow().len(), 1);
}

#[test]
fn parts_that_are_wrong_are_left_out() {
    let h = Harness::new();
    let host = h.create(WidgetKind::NativeHost);
    assert_eq!(h.app.parts(host), Ok(None));
    let tell = || {
        let mut odd = part("odd", f64::NAN);
        odd.text.clear();
        let mut wide = part("wide", 0.0);
        wide.frame.width = -1.0;
        vec![
            part("a", 1.0),
            part("", 0.0),
            part("", 0.0),
            odd,
            wide,
            part("a", 2.0),
        ]
    };
    h.app.set_parts(host, Some(Box::new(tell))).unwrap();
    let parts = h.app.parts(host).unwrap().unwrap();
    assert_eq!(parts.parts, [part("a", 1.0)]);
    assert_eq!(parts.wrong.len(), 4, "{:?}", parts.wrong);

    h.app.set_parts(host, None).unwrap();
    assert_eq!(h.app.parts(host), Ok(None));
    let label = h.create(WidgetKind::Label);
    let wrong = Err(UsageError::NotAHost(WidgetKind::Label));
    assert_eq!(h.app.set_parts(label, None), wrong);
    assert_eq!(h.app.parts(label).map(drop), wrong);
}

#[test]
fn the_function_only_computes_and_goes_with_its_node() {
    let h = Harness::new();
    let host = h.create(WidgetKind::NativeHost);
    let source = h.app.create_source().unwrap();
    let (app, refused) = (h.app.clone(), Rc::new(Cell::new(false)));
    let seen = Rc::clone(&refused);
    let tell = move || {
        seen.set(app.source_changed(source) == Err(UsageError::Recomputing));
        // It asks for itself, and may take itself away.
        assert_eq!(app.parts(host), Ok(None));
        app.set_parts(host, None).unwrap();
        vec![part("a", 0.0)]
    };
    h.app.set_parts(host, Some(Box::new(tell))).unwrap();
    assert_eq!(h.app.parts(host).unwrap().unwrap().parts.len(), 1);
    assert!(refused.get());

    let kept = Rc::new(());
    let holds = Rc::clone(&kept);
    let tell = move || vec![part(&Rc::strong_count(&holds).to_string(), 0.0)];
    h.app.set_parts(host, Some(Box::new(tell))).unwrap();
    assert_eq!(Rc::strong_count(&kept), 2);
    h.app.destroy(host).unwrap();
    assert_eq!(Rc::strong_count(&kept), 1);
}
