//! Properties that follow signals, and the focus an application asks for.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nativane_core::{
    Application, EventKind, InputEvent, NodeId, PropertyId, SignalId, TurnError, UsageError, Value,
    WidgetKind,
};

use crate::recording::{Harness, Platform};

/// A source with a text, as a host language keeps it.
#[derive(Clone)]
struct Text {
    source: SignalId,
    value: Rc<RefCell<String>>,
}

impl Text {
    fn new(app: &Application, value: &str) -> Text {
        Text {
            source: app.create_source().unwrap(),
            value: Rc::new(RefCell::new(value.into())),
        }
    }

    fn set(&self, app: &Application, value: &str) {
        app.source_changed(self.source).unwrap();
        *self.value.borrow_mut() = value.into();
    }

    fn bind(&self, app: &Application, node: NodeId, property: PropertyId) {
        let value = Rc::clone(&self.value);
        let read = move |_: &Application| Some(value.borrow().as_str().into());
        app.bind(node, property, &[self.source], read).unwrap();
    }
}

fn form() -> (Harness, NodeId, NodeId) {
    let harness = Harness::new();
    let (_, column) = harness.window();
    let input = harness.child(column, WidgetKind::TextInput);
    let label = harness.child(column, WidgetKind::Label);
    (harness, input, label)
}

#[test]
fn a_bound_property_has_the_value_at_once_and_follows() {
    let (harness, _, label) = form();
    let app = &harness.app;
    let text = Text::new(app, "one");
    text.bind(app, label, PropertyId::Text);
    assert_eq!(harness.value(label, PropertyId::Text), "one".into());
    harness.turn();
    assert!(!app.is_turn_requested());
    text.set(app, "two");
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), "two".into());
}

#[test]
fn the_first_value_is_computed_once() {
    let (harness, _, label) = form();
    let app = &harness.app;
    let source = app.create_source().unwrap();
    let runs = Rc::new(Cell::new(0));
    let count = Rc::clone(&runs);
    let value = move |_: &Application| {
        count.set(count.get() + 1);
        Some("text".into())
    };
    app.bind(label, PropertyId::Text, &[source], value).unwrap();
    harness.turn();
    assert_eq!(runs.get(), 1);
    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!(runs.get(), 2);
}

#[test]
fn a_source_that_the_first_value_changes_counts() {
    let (harness, _, label) = form();
    let app = &harness.app;
    let text = Text::new(app, "one");
    let state = text.clone();
    let value = move |app: &Application| {
        let value = state.value.borrow().clone();
        if value == "one" {
            state.set(app, "two");
        }
        Some(value.into())
    };
    app.bind(label, PropertyId::Text, &[text.source], value)
        .unwrap();
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), "two".into());
}

#[test]
fn a_property_follows_until_set_or_bound_again() {
    let (harness, _, label) = form();
    let app = &harness.app;
    let [first, second] = ["first", "second"].map(|text| Text::new(app, text));
    first.bind(app, label, PropertyId::Text);
    second.bind(app, label, PropertyId::Text);
    assert_eq!(Rc::strong_count(&first.value), 1, "the old one is dropped");
    first.set(app, "late");
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), "second".into());

    // A refused value changes nothing, so the property still follows.
    app.set(label, PropertyId::Text, 1.0).unwrap_err();
    second.set(app, "still bound");
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), "still bound".into());

    app.set(label, PropertyId::Text, "fixed").unwrap();
    assert_eq!(Rc::strong_count(&second.value), 1);
    second.set(app, "late");
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), "fixed".into());
}

#[test]
fn a_value_may_set_its_property() {
    let (harness, _, label) = form();
    let app = &harness.app;
    let text = Text::new(app, "one");
    let state = text.clone();
    let value = move |app: &Application| {
        let value = state.value.borrow().clone();
        if value == "end" {
            app.set(label, PropertyId::Text, "fixed").unwrap();
        }
        Some(value.into())
    };
    app.bind(label, PropertyId::Text, &[text.source], value)
        .unwrap();
    text.set(app, "end");
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), "fixed".into());
    assert_eq!(Rc::strong_count(&text.value), 1);
}

#[test]
fn a_value_may_bind_its_property_to_something_else() {
    let (harness, _, label) = form();
    let app = &harness.app;
    let [first, second] = ["first", "second"].map(|text| Text::new(app, text));
    let (state, other) = (first.clone(), second.clone());
    let value = move |app: &Application| {
        let value = state.value.borrow().clone();
        if value == "end" {
            other.bind(app, label, PropertyId::Text);
        }
        Some(value.into())
    };
    app.bind(label, PropertyId::Text, &[first.source], value)
        .unwrap();
    first.set(app, "end");
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), "second".into());
    assert_eq!(Rc::strong_count(&first.value), 1, "the old one is dropped");
    second.set(app, "changed");
    harness.turn();
    assert_eq!(harness.value(label, PropertyId::Text), "changed".into());
}

#[test]
fn a_value_may_destroy_its_node() {
    let (harness, input, label) = form();
    let app = &harness.app;
    let text = Text::new(app, "one");
    let bind = |node, property| {
        let state = text.clone();
        app.bind(node, property, &[text.source], move |app| {
            let value = state.value.borrow().clone();
            if value == "end" {
                app.destroy(node).unwrap();
            }
            Some(value.into())
        })
    };
    bind(label, PropertyId::Text).unwrap();
    harness.turn();
    text.set(app, "end");
    harness.turn();
    assert_eq!(app.kind(label), Err(UsageError::StaleNode(label)));
    assert_eq!(Rc::strong_count(&text.value), 1);

    // Already the first value.
    let result = bind(input, PropertyId::Value);
    assert_eq!(result, Err(UsageError::StaleNode(input)));
    assert_eq!(Rc::strong_count(&text.value), 1);
    harness.turn();
}

#[test]
fn a_value_that_releases_a_signal_being_bound_to_changes_nothing() {
    let (harness, _, label) = form();
    let app = &harness.app;
    let old = Text::new(app, "old");
    old.bind(app, label, PropertyId::Text);
    let source = app.create_source().unwrap();
    let release = move |app: &Application| {
        app.release_signal(source).unwrap();
        Some("new".into())
    };
    assert_eq!(
        app.bind(label, PropertyId::Text, &[source], release),
        Err(UsageError::StaleSignal(source))
    );
    assert_eq!(harness.value(label, PropertyId::Text), "old".into());
    old.set(app, "still followed");
    harness.turn();
    assert_eq!(
        harness.value(label, PropertyId::Text),
        "still followed".into()
    );
}

/// Each `value` sets what the other property follows.
#[test]
fn two_bound_properties_that_feed_each_other_settle_or_end_with_the_error() {
    let (harness, input, label) = form();
    let app = &harness.app;
    let [left, right] = [(); 2].map(|()| (app.create_source().unwrap(), Rc::new(Cell::new(0))));
    let limit = Rc::new(Cell::new(5));
    let bind = |node, property, own: &(SignalId, Rc<Cell<i32>>), other: &(_, Rc<Cell<_>>)| {
        let (value, limit) = (Rc::clone(&own.1), Rc::clone(&limit));
        let (source, next) = (other.0, Rc::clone(&other.1));
        app.bind(node, property, &[own.0], move |app| {
            if value.get() < limit.get() {
                app.source_changed(source).unwrap();
                next.set(value.get() + 1);
            }
            Some(value.get().to_string().into())
        })
        .unwrap();
    };
    bind(label, PropertyId::Text, &left, &right);
    bind(input, PropertyId::Value, &right, &left);
    harness.turn();
    assert_eq!((left.1.get(), right.1.get()), (4, 5));
    assert_eq!(harness.value(label, PropertyId::Text), "4".into());
    assert_eq!(harness.value(input, PropertyId::Value), "5".into());

    limit.set(i32::MAX);
    app.source_changed(left.0).unwrap();
    assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
}

#[test]
fn a_property_follows_as_long_as_its_node_lives() {
    let (harness, _, label) = form();
    let app = &harness.app;
    let text = Text::new(app, "one");
    text.bind(app, label, PropertyId::Text);
    app.destroy(label).unwrap();
    assert_eq!(Rc::strong_count(&text.value), 1);
    text.set(app, "two");
    harness.turn();
}

#[test]
fn an_edit_that_the_signal_does_not_take_over_is_undone() {
    let (harness, input, _) = form();
    let app = &harness.app;
    let text = Text::new(app, "12");
    text.bind(app, input, PropertyId::Value);
    harness.turn();
    // Only digits are taken over.
    let state = text.clone();
    let weak = app.downgrade();
    harness.on(input, EventKind::Change, move |event| {
        if let Some(Value::String(new)) = &event.value {
            let digits: String = new.chars().filter(char::is_ascii_digit).collect();
            if digits != *state.value.borrow() {
                state.set(&weak.upgrade().unwrap(), &digits);
            }
        }
    });
    harness.platform.edit(input, "123");
    assert!(harness.turn().is_empty(), "the control shows it already");
    harness.platform.edit(input, "123x");
    assert_eq!(harness.turn().len(), 1);
    assert_eq!(harness.value(input, PropertyId::Value), "123".into());

    // Fast typing: the older edit does not undo the newer one.
    harness.platform.edit(input, "123y");
    harness.platform.edit(input, "1234");
    assert!(harness.turn().is_empty());
    assert_eq!(harness.value(input, PropertyId::Value), "1234".into());
}

#[test]
fn an_edit_stands_if_the_value_panics() {
    let (harness, input, _) = form();
    let app = &harness.app;
    let source = app.create_source().unwrap();
    let panics = Rc::new(Cell::new(false));
    let is_next = Rc::clone(&panics);
    let value = move |_: &Application| {
        assert!(!is_next.take(), "as the test wants");
        Some("state".into())
    };
    app.bind(input, PropertyId::Value, &[source], value)
        .unwrap();
    harness.turn();
    panics.set(true);
    harness.platform.edit(input, "edit");
    let turn = std::panic::AssertUnwindSafe(|| app.run_turn());
    assert!(std::panic::catch_unwind(turn).is_err());
    harness.turn();
    assert_eq!(harness.value(input, PropertyId::Value), "edit".into());

    app.source_changed(source).unwrap();
    harness.turn();
    assert_eq!(harness.value(input, PropertyId::Value), "state".into());
}

#[test]
fn what_cannot_be_bound_is_an_error() {
    let (harness, input, label) = form();
    let app = &harness.app;
    let source = app.create_source().unwrap();
    let bind = |node, property, value: Value| {
        app.bind(node, property, &[source], move |_| Some(value.clone()))
    };
    assert_eq!(
        bind(label, PropertyId::Value, "x".into()),
        Err(UsageError::NoSuchProperty {
            kind: WidgetKind::Label,
            property: PropertyId::Value
        })
    );
    assert!(matches!(
        bind(label, PropertyId::Grow, (-1.0).into()),
        Err(UsageError::InvalidValue(_))
    ));
    app.release_signal(source).unwrap();
    assert_eq!(
        bind(label, PropertyId::Text, "x".into()),
        Err(UsageError::StaleSignal(source))
    );
    app.destroy(input).unwrap();
    assert_eq!(
        bind(input, PropertyId::Value, "x".into()),
        Err(UsageError::StaleNode(input))
    );
}

#[test]
fn the_focus_is_given_when_the_control_is_there() {
    let harness = Harness::new();
    let app = &harness.app;
    let window = harness.create(WidgetKind::Window);
    let column = harness.child(window, WidgetKind::Column);
    let [first, second, hidden] = [(); 3].map(|()| harness.child(column, WidgetKind::TextInput));
    app.focus(first).unwrap();
    app.focus(second).unwrap();
    harness.turn();
    assert_eq!(harness.platform.focus.take(), Some(second));

    // A turn that has nothing else to do gives it, too.
    app.focus(first).unwrap();
    assert!(app.is_turn_requested());
    assert!(harness.turn().is_empty());
    assert_eq!(harness.platform.focus.take(), Some(first));

    app.set(hidden, PropertyId::Visible, false).unwrap();
    app.focus(hidden).unwrap();
    harness.turn();
    app.focus(first).unwrap();
    app.destroy(first).unwrap();
    harness.turn();
    assert_eq!(harness.platform.focus.take(), None);

    assert_eq!(app.focus(first), Err(UsageError::StaleNode(first)));
    assert_eq!(
        app.focus(column),
        Err(UsageError::NotFocusable(WidgetKind::Column))
    );
}

/// An input method may commit its text when its control loses the focus.
#[test]
fn an_edit_that_the_change_of_focus_causes_is_handled_in_the_turn() {
    let (harness, input, _) = form();
    harness.turn();
    let events = harness.record(input, EventKind::Change);
    let platform = Rc::clone(&harness.platform);
    *harness.platform.during_call.borrow_mut() = Some(Box::new(move || {
        let value = "committed".into();
        platform.sink.push(InputEvent::Edit { node: input, value });
    }));
    harness.app.focus(input).unwrap();
    harness.app.run_turn().unwrap();
    assert_eq!(*events.borrow(), [Some("committed".into())]);
}

/// What the change of focus causes comes before the scrolling, which shows the
/// node where it is then, and does not get lost.
#[test]
fn a_node_is_scrolled_into_view_when_the_focus_has_settled() {
    let harness = Harness::new();
    let app = &harness.app;
    let window = harness.create(WidgetKind::Window);
    let column = harness.child(window, WidgetKind::Column);
    let [input, other] = [(); 2].map(|()| harness.child(column, WidgetKind::TextInput));
    let view = harness.child(column, WidgetKind::ScrollView);
    let label = harness.child(view, WidgetKind::Label);
    harness.turn();
    let platform = &harness.platform;
    let ask = |during_focus: Box<dyn FnOnce()>| {
        *platform.during_call.borrow_mut() = Some(during_focus);
        app.focus(input).unwrap();
        app.scroll_into_view(label).unwrap();
        app.run_turn().unwrap();
    };

    // A handler of the platform for the focus changes something at once.
    let text = Text::new(app, "");
    text.bind(app, label, PropertyId::Text);
    harness.turn();
    let changed = text.clone();
    let in_handler = app.clone();
    ask(Box::new(move || changed.set(&in_handler, "focused")));
    assert_eq!(platform.shown.take(), [label]);
    assert_eq!(harness.value(label, PropertyId::Text), "focused".into());

    // The control that loses the focus reports an edit.
    let seen = Rc::new(Cell::new(false));
    let (watched, is_first) = (Rc::clone(platform), Rc::clone(&seen));
    harness.on(other, EventKind::Change, move |_| {
        is_first.set(watched.shown.borrow().is_empty());
    });
    let edited = Rc::clone(platform);
    ask(Box::new(move || {
        let value = "committed".into();
        edited.sink.push(InputEvent::Edit { node: other, value });
    }));
    assert!(seen.get());
    assert_eq!(platform.shown.take(), [label]);

    // A handler that passes the focus on.
    let in_handler = app.clone();
    ask(Box::new(move || in_handler.focus(other).unwrap()));
    assert_eq!(platform.focus.take(), Some(other));
    assert_eq!(platform.shown.take(), [label]);

    // One that asks for another node while it is scrolled to the first one.
    let another = harness.child(column, WidgetKind::ScrollView);
    let next = harness.child(another, WidgetKind::Label);
    app.run_turn().unwrap();
    let in_handler = app.clone();
    *platform.during_call.borrow_mut() = Some(Box::new(move || {
        in_handler.scroll_into_view(next).unwrap();
    }));
    app.scroll_into_view(label).unwrap();
    app.run_turn().unwrap();
    assert_eq!(platform.shown.take(), [label, next]);
}

/// Handlers of the platform that pass the focus back and forth end the turn as
/// other endless work does.
#[test]
fn a_focus_that_is_passed_back_and_forth_does_not_settle() {
    fn pass_on(platform: &Rc<Platform>, app: &Application, to: NodeId, next: NodeId) {
        let (again, in_handler) = (Rc::clone(platform), app.clone());
        *platform.during_call.borrow_mut() = Some(Box::new(move || {
            in_handler.focus(to).unwrap();
            pass_on(&again, &in_handler, next, to);
        }));
    }
    let harness = Harness::new();
    let app = &harness.app;
    let window = harness.create(WidgetKind::Window);
    let column = harness.child(window, WidgetKind::Column);
    let [first, second] = [(); 2].map(|()| harness.child(column, WidgetKind::TextInput));
    harness.turn();
    pass_on(&harness.platform, app, second, first);
    app.focus(first).unwrap();
    harness.platform.take_turn_requests();
    assert_eq!(app.run_turn(), Err(TurnError::Unsettled));
    assert_eq!(harness.platform.take_turn_requests(), 0);
    // The next turn goes on with it.
    harness.platform.during_call.take();
    app.run_turn().unwrap();
    assert!(harness.platform.focus.take().is_some());
}

/// A turn that fails before its end leaves the focus to the next one.
#[test]
fn a_failed_turn_does_not_lose_the_focus() {
    let (harness, input, _) = form();
    harness.app.focus(input).unwrap();
    harness.platform.fails.set(true);
    harness.app.run_turn().unwrap_err();
    assert!(harness.app.is_turn_requested());
    harness.app.run_turn().unwrap();
    assert_eq!(harness.platform.focus.take(), Some(input));
}

/// State goes one way: it keeps its line breaks, which the core removes from
/// what a bound TextInput gets.
#[test]
fn a_bound_text_input_settles_without_the_line_breaks_of_its_source() {
    let (harness, input, _) = form();
    let app = &harness.app;
    let text = Text::new(app, "a\r\nb");
    let runs = Rc::new(Cell::new(0));
    let (count, value) = (Rc::clone(&runs), Rc::clone(&text.value));
    let read = move |_: &Application| {
        count.set(count.get() + 1);
        Some(value.borrow().as_str().into())
    };
    app.bind(input, PropertyId::Value, &[text.source], read)
        .unwrap();
    let changes = harness.record(input, EventKind::Change);
    let both = |expected: &str| {
        assert_eq!(harness.value(input, PropertyId::Value), expected.into());
        let shown = harness.platform.control(input, |control| {
            control.properties.get(&PropertyId::Value).cloned()
        });
        assert_eq!(shown, Some(expected.into()));
        assert!(!app.is_turn_requested());
    };
    harness.turn();
    both("ab");
    assert_eq!(runs.get(), 1);

    // Nothing but a line break typed: no change, and the control loses it.
    harness.platform.edit(input, "a\nb");
    harness.turn();
    both("ab");
    assert_eq!(*changes.borrow(), []);

    // A change that the source does not take over is undone.
    harness.platform.edit(input, "a\nbc");
    harness.turn();
    both("ab");
    assert_eq!(changes.take(), [Some("abc".into())]);
    assert_eq!(runs.get(), 2);
    assert_eq!(*text.value.borrow(), "a\r\nb");

    text.set(app, "c\nd");
    harness.turn();
    both("cd");
    assert_eq!(*text.value.borrow(), "c\nd");
}

/// A TextArea has several lines, and `\n` alone between them. The control may show the
/// user's line breaks written in another way, as after a paste: it gets those of the
/// core. The source keeps its own, and the two agree all the same.
#[test]
fn a_bound_text_area_settles_with_line_feeds_alone() {
    let harness = Harness::new();
    let (_, column) = harness.window();
    let area = harness.child(column, WidgetKind::TextArea);
    let app = &harness.app;
    let text = Text::new(app, "a\r\nb");
    text.bind(app, area, PropertyId::Value);
    let value = Rc::clone(&text.value);
    let source = text.source;
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    let weak = app.downgrade();
    let take_over = move |event: &nativane_core::Event| {
        if let Some(Value::String(new)) = &event.value {
            log.borrow_mut().push(new.clone());
            value.borrow_mut().clone_from(new);
            weak.upgrade().unwrap().source_changed(source).unwrap();
        }
    };
    app.set_handler(area, EventKind::Change, take_over).unwrap();
    let both = |expected: &str| {
        harness.turn();
        assert_eq!(harness.value(area, PropertyId::Value), expected.into());
        let shown = harness.platform.control(area, |control| {
            control.properties.get(&PropertyId::Value).cloned()
        });
        assert_eq!(shown, Some(expected.into()));
        assert!(!app.is_turn_requested());
    };
    both("a\nb");

    harness.platform.edit(area, "a\r\nb\rc\r\n");
    both("a\nb\nc\n");
    assert_eq!(seen.take(), ["a\nb\nc\n"]);
    assert_eq!(*text.value.borrow(), "a\nb\nc\n");

    // The same lines, written in another way: no change, and the control gets the LF.
    harness.platform.edit(area, "a\r\nb\nc\n");
    both("a\nb\nc\n");
    assert_eq!(seen.take(), Vec::<String>::new());
}
