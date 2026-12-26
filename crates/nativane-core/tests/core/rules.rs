//! The seven rules of section 3 of the architecture document.

use std::cell::RefCell;
use std::rc::Rc;
use std::thread;

use nativane_core::{
    Capability, EventKind, InputError, InputEvent, Op, PropertyId, TurnError, UsageError, Value,
    WidgetKind,
};

use crate::recording::Harness;

/// Rule 1. The recording backend refuses a wrong order, in every other test
/// too. This one has each case the rule names.
#[test]
fn rule_1_ops_arrive_in_an_order_that_can_be_applied() {
    let harness = Harness::new();
    let app = &harness.app;
    // Built from the bottom up, so the order of the calls would not do.
    let button = harness.create(WidgetKind::Button);
    let column = harness.create(WidgetKind::Column);
    let window = harness.create(WidgetKind::Window);
    app.append(column, button).unwrap();
    app.append(window, column).unwrap();
    app.set(button, PropertyId::Text, "OK").unwrap();
    app.set(button, PropertyId::Enabled, true).unwrap();
    let ops = harness.turn();
    let set = |op: &&Op| matches!(op, Op::Set { .. });
    assert_eq!(
        ops.iter().filter(set).collect::<Vec<_>>(),
        [&Op::Set {
            node: button,
            property: PropertyId::Text,
            value: "OK".into(),
        }],
        "the backend assumes the defaults, so they are not sent"
    );

    app.destroy(window).unwrap();
    let destroy = |node| Op::Destroy { node };
    assert_eq!(harness.turn(), [button, column, window].map(destroy));
}

/// Rule 1. A node leaves its parent before that is destroyed, in whatever
/// order the application did it.
#[test]
fn rule_1_the_mirrored_tree_decides_the_order_of_destruction() {
    let harness = Harness::new();
    let app = &harness.app;
    let (_, column) = harness.window();
    let row = harness.child(column, WidgetKind::Row);
    let label = harness.child(row, WidgetKind::Label);
    let kept = harness.child(row, WidgetKind::Button);
    harness.turn();

    app.detach(label).unwrap();
    app.detach(kept).unwrap();
    app.destroy(row).unwrap();
    app.destroy(label).unwrap();
    let expected = [
        Op::Remove {
            parent: row,
            child: kept,
        },
        Op::Destroy { node: label },
        Op::Destroy { node: row },
    ];
    assert_eq!(harness.turn(), expected);
}

#[test]
fn rule_2_input_waits_in_the_queue_for_the_turn() {
    let harness = Harness::new();
    let (_, column) = harness.window();
    let button = harness.child(column, WidgetKind::Button);
    harness.turn();
    let clicks = harness.record(button, EventKind::Click);
    harness.platform.take_turn_requests();

    harness.platform.click(button);
    assert!(clicks.borrow().is_empty(), "called from the callback");
    assert_eq!(harness.platform.take_turn_requests(), 1);
    harness.turn();
    assert_eq!(*clicks.borrow(), [None]);
}

#[test]
fn rule_3_a_user_edit_is_stored_and_reported_but_not_sent_back() {
    let harness = Harness::new();
    let (_, column) = harness.window();
    let input = harness.child(column, WidgetKind::TextInput);
    let checkbox = harness.child(column, WidgetKind::Checkbox);
    harness.turn();
    let changes = harness.record(checkbox, EventKind::Change);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (app, log) = (harness.app.clone(), Rc::clone(&seen));
    harness.on(input, EventKind::Change, move |event| {
        // The core has the value before the handler runs.
        let stored = app.property(event.node, PropertyId::Value).unwrap();
        log.borrow_mut().push((event.value.clone(), stored));
    });

    harness.platform.edit(input, "a");
    harness.platform.edit(checkbox, true);
    assert_eq!(harness.turn(), []);
    assert_eq!(*seen.borrow(), [(Some("a".into()), "a".into())]);
    assert_eq!(*changes.borrow(), [Some(true.into())]);

    // The core knows what the control has, so going back is a change.
    harness.app.set(input, PropertyId::Value, "").unwrap();
    assert_eq!(harness.turn().len(), 1);
    harness
        .app
        .set(checkbox, PropertyId::Checked, true)
        .unwrap();
    assert_eq!(harness.turn(), []);
}

/// Rule 3 for a user who types faster than turns run. If the reaction to the
/// first edit were sent before the second is handled, the control would lose
/// the second one while the core stores it.
#[test]
fn rule_3_an_edit_in_the_queue_is_not_overwritten() {
    let harness = Harness::new();
    let (_, column) = harness.window();
    let input = harness.child(column, WidgetKind::TextInput);
    harness.turn();
    let app = harness.app.clone();
    harness.on(input, EventKind::Change, move |event| {
        if event.value == Some("a".into()) {
            app.set(event.node, PropertyId::Value, "A").unwrap();
        }
    });
    harness.platform.edit(input, "a");
    harness.platform.edit(input, "ab");
    assert_eq!(harness.turn(), []);
    assert_eq!(harness.value(input, PropertyId::Value), "ab".into());
}

#[test]
fn rule_4_setting_a_property_does_not_emit_change() {
    let harness = Harness::new();
    let (_, column) = harness.window();
    let input = harness.child(column, WidgetKind::TextInput);
    harness.turn();
    let changes = harness.record(input, EventKind::Change);

    harness.app.set(input, PropertyId::Value, "a").unwrap();
    assert_eq!(harness.turn().len(), 1);
    assert_eq!(*changes.borrow(), []);

    // A backend that breaks the rule is told, and does no harm.
    harness.platform.filters_echo.set(false);
    harness.app.set(input, PropertyId::Value, "b").unwrap();
    let event = InputEvent::Edit {
        node: input,
        value: "b".into(),
    };
    let error = TurnError::Input(InputError::Echo { event });
    assert_eq!(harness.app.run_turn(), Err(error));
    assert_eq!(*changes.borrow(), []);
    assert_eq!(harness.value(input, PropertyId::Value), "b".into());
}

/// Rule 5 is mostly up to the backend, so this shows what one has to do. The
/// core's part is not to touch a control whose content is right already.
#[test]
fn rule_5_caret_and_composition_survive_unless_the_text_differs() {
    let harness = Harness::new();
    let (_, column) = harness.window();
    let input = harness.child(column, WidgetKind::TextInput);
    harness.turn();
    let app = harness.app.clone();
    harness.on(input, EventKind::Change, move |event| {
        let value = event.value.clone().unwrap();
        app.set(event.node, PropertyId::Value, value).unwrap();
    });
    let state = || harness.platform.control(input, |c| (c.caret, c.composing));

    harness.platform.edit(input, "grün");
    harness.platform.control(input, |control| {
        control.caret = 2;
        control.composing = true;
    });
    harness.turn();
    assert_eq!(state(), (2, true));

    let set = |value: &str| Op::Set {
        node: input,
        property: PropertyId::Value,
        value: value.into(),
    };
    harness.platform.apply_value(&set("grün"));
    assert_eq!(state(), (2, true), "the backend compares");
    harness.platform.apply_value(&set("blau"));
    assert_eq!(state(), (4, false));
}

#[test]
fn rule_6_invalid_use_is_an_error_and_changes_nothing() {
    let harness = Harness::new();
    let app = &harness.app;
    let (window, column) = harness.window();
    let row = harness.child(column, WidgetKind::Row);
    let label = harness.child(row, WidgetKind::Label);
    let other_window = harness.create(WidgetKind::Window);
    let free = harness.create(WidgetKind::Label);
    let stale = harness.create(WidgetKind::Label);
    app.destroy(stale).unwrap();
    harness.turn();
    harness.platform.take_turn_requests();

    let append = |parent, child| app.append(parent, child);
    let set = |node, property, value: Value| app.set(node, property, value);
    let invalid_parent = |parent, child| Err(UsageError::InvalidParent { parent, child });
    let gone = Err(UsageError::StaleNode(stale));
    for result in [
        append(stale, free),
        append(column, stale),
        set(stale, PropertyId::Text, "x".into()),
        app.detach(stale),
        app.destroy(stale),
        app.add_root(stale),
        app.close(stale),
        app.set_handler(stale, EventKind::Click, |_| {}),
        app.remove_handler(stale, EventKind::Click),
        app.kind(stale).map(|_| ()),
        app.parent(stale).map(|_| ()),
        app.children(stale).map(|_| ()),
        app.property(stale, PropertyId::Text).map(|_| ()),
        app.has_handler(stale, EventKind::Click).map(|_| ()),
        app.observe(stale).map(|_| ()),
    ] {
        assert_eq!(result, gone);
    }

    use WidgetKind::{Column, Label, Window};
    assert_eq!(append(label, free), invalid_parent(Label, Label));
    assert_eq!(append(column, other_window), invalid_parent(Column, Window));
    assert_eq!(append(window, free), Err(UsageError::SecondChild(Window)));
    assert_eq!(append(row, column), Err(UsageError::Cycle));
    assert_eq!(append(row, row), Err(UsageError::Cycle));
    assert_eq!(
        app.insert(column, free, 2),
        Err(UsageError::IndexOutOfRange { index: 2, len: 1 })
    );
    assert_eq!(app.add_root(row), Err(UsageError::HasParent));
    assert_eq!(app.detach(window), Err(UsageError::AlwaysRoot(Window)));

    assert_eq!(
        set(label, PropertyId::Checked, true.into()),
        Err(UsageError::NoSuchProperty {
            kind: Label,
            property: PropertyId::Checked,
        })
    );
    let invalid = |result| matches!(result, Err(UsageError::InvalidValue(_)));
    assert!(invalid(set(label, PropertyId::Text, true.into())));
    assert!(invalid(set(column, PropertyId::Gap, f64::NAN.into())));
    assert!(invalid(set(column, PropertyId::Gap, (-1.0).into())));
    let no_event = |kind, event| Err(UsageError::NoSuchEvent { kind, event });
    assert_eq!(
        app.set_handler(label, EventKind::Click, |_| {}),
        no_event(Label, EventKind::Click)
    );
    assert_eq!(app.close(column), no_event(Column, EventKind::Closed));

    assert_eq!(harness.platform.take_turn_requests(), 0);
    assert_eq!(harness.turn(), []);
}

/// Rule 7. That nothing else can leave the thread is a matter of types; the
/// documentation of `Application` has a test for it.
#[test]
fn rule_7_other_threads_post_to_the_ui_thread() {
    let harness = Harness::new();
    let (window, _) = harness.window();
    let poster = harness.app.poster();
    harness.platform.take_turn_requests();

    let (sender, receiver) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let title = "from elsewhere";
        poster
            .post(move |app| {
                app.set(window, PropertyId::Title, title).unwrap();
                sender.send(thread::current().id()).unwrap();
            })
            .unwrap();
    })
    .join()
    .unwrap();

    assert!(receiver.try_recv().is_err(), "ran before the turn");
    assert_eq!(harness.platform.take_turn_requests(), 1);
    assert_eq!(harness.turn().len(), 1);
    assert_eq!(receiver.try_recv(), Ok(thread::current().id()));
    let title = harness.value(window, PropertyId::Title);
    assert_eq!(title, "from elsewhere".into());
}

/// Section 3: a backend without `multiple_windows` gets at most one Window.
#[test]
fn a_second_window_needs_the_capability_multiple_windows() {
    let harness = Harness::with_capabilities(&[]);
    let app = &harness.app;
    let window = harness.create(WidgetKind::Window);
    let refused = UsageError::MissingCapability(Capability::MultipleWindows);
    assert_eq!(app.create(WidgetKind::Window), Err(refused.clone()));
    assert!(refused.to_string().contains("multiple_windows"));
    assert_eq!(app.roots(), [window]);

    // Once it is destroyed there is room for another.
    app.destroy(window).unwrap();
    app.create(WidgetKind::Window).unwrap();
    harness.turn();
}
