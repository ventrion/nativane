//! The tree, and that only differences are sent.

use nativane_core::{EventKind, MAX_DEPTH, Op, PropertyId, UsageError, Value, WidgetKind};

use crate::recording::Harness;

#[test]
fn only_what_differs_from_the_sent_value_is_sent() {
    let harness = Harness::new();
    let app = &harness.app;
    let (window, column) = harness.window();
    let title = |value: &str| app.set(window, PropertyId::Title, value).unwrap();
    let sent = |value: &str| {
        [Op::Set {
            node: window,
            property: PropertyId::Title,
            value: value.into(),
        }]
    };

    title("a");
    title("b");
    assert_eq!(harness.turn(), sent("b"), "the last value, once");
    title("b");
    assert_eq!(harness.turn(), []);
    title("c");
    title("b");
    assert_eq!(harness.turn(), [], "back to what the backend has");
    title("");
    assert_eq!(harness.turn(), sent(""), "the default is a value too");

    app.set(column, PropertyId::Gap, 0.0).unwrap();
    assert_eq!(harness.turn(), []);
}

#[test]
fn a_node_that_never_reached_the_backend_leaves_no_trace() {
    let harness = Harness::new();
    let app = &harness.app;
    let (_, column) = harness.window();
    let row = harness.child(column, WidgetKind::Row);
    harness.child(row, WidgetKind::Label);
    app.set(row, PropertyId::Gap, 4.0).unwrap();
    app.destroy(row).unwrap();
    app.run_turn().unwrap();
    assert!(harness.platform.take_batches().is_empty());
}

#[test]
fn destroying_a_node_destroys_its_subtree() {
    let harness = Harness::new();
    let (window, column) = harness.window();
    let row = harness.child(column, WidgetKind::Row);
    let label = harness.child(row, WidgetKind::Label);
    harness.turn();
    harness.app.destroy(column).unwrap();
    harness.turn();
    assert!([column, row, label].map(|n| harness.is_alive(n)) == [false; 3]);
    assert_eq!(harness.app.children(window), Ok(vec![]));
    assert_eq!(harness.platform.len(), 1);
}

#[test]
fn a_moved_node_keeps_its_control() {
    let harness = Harness::new();
    let app = &harness.app;
    let (_, column) = harness.window();
    let [first, second] = [(); 2].map(|()| harness.child(column, WidgetKind::Row));
    let input = harness.child(first, WidgetKind::TextInput);
    harness.turn();
    harness.platform.control(input, |control| control.caret = 7);

    app.append(second, input).unwrap();
    let remove = Op::Remove {
        parent: first,
        child: input,
    };
    let insert = Op::Insert {
        parent: second,
        child: input,
        index: 0,
    };
    assert_eq!(harness.turn(), [remove, insert]);
    assert_eq!(harness.platform.control(input, |c| c.caret), 7);

    // Detached over the end of a turn, then inserted next to its old parent.
    app.detach(input).unwrap();
    assert_eq!(harness.turn().len(), 1);
    assert_eq!(app.parent(input), Ok(None));
    app.insert(column, input, 1).unwrap();
    assert_eq!(harness.turn().len(), 1);
    assert_eq!(app.children(column), Ok(vec![first, input, second]));
}

#[test]
fn a_move_among_siblings_moves_only_one_control() {
    let harness = Harness::new();
    let app = &harness.app;
    let (_, column) = harness.window();
    let [a, b, c, d] = [(); 4].map(|()| harness.child(column, WidgetKind::Label));
    harness.turn();

    app.insert(column, a, 3).unwrap();
    assert_eq!(app.children(column), Ok(vec![b, c, d, a]));
    let (parent, child) = (column, a);
    let expected = [
        Op::Remove { parent, child },
        Op::Insert {
            parent,
            child,
            index: 3,
        },
    ];
    assert_eq!(harness.turn(), expected);

    // Building the list again does not disturb the controls either.
    for child in [b, c, d, a] {
        app.detach(child).unwrap();
    }
    for child in [b, c, d, a] {
        app.append(column, child).unwrap();
    }
    assert_eq!(harness.turn(), []);
}

#[test]
fn a_parent_and_its_child_can_change_places() {
    let harness = Harness::new();
    let app = &harness.app;
    let (_, column) = harness.window();
    let outer = harness.child(column, WidgetKind::Row);
    let inner = harness.child(outer, WidgetKind::Row);
    harness.turn();
    app.append(column, inner).unwrap();
    app.append(inner, outer).unwrap();
    harness.turn();
    assert_eq!(app.children(column), Ok(vec![inner]));
    assert_eq!(app.children(inner), Ok(vec![outer]));
}

#[test]
fn a_window_can_get_another_child_once_the_first_is_gone() {
    let harness = Harness::new();
    let app = &harness.app;
    let (window, column) = harness.window();
    let row = harness.create(WidgetKind::Row);
    assert!(app.append(window, row).is_err());
    app.append(window, column).unwrap();
    app.detach(column).unwrap();
    app.append(window, row).unwrap();
    harness.turn();
    assert_eq!(app.children(window), Ok(vec![row]));
}

#[test]
fn a_reused_slot_does_not_accept_the_old_handle() {
    let harness = Harness::new();
    let old = harness.create(WidgetKind::Label);
    harness.app.destroy(old).unwrap();
    let new = harness.create(WidgetKind::Label);
    assert_eq!(old.index(), new.index());
    let result = harness.app.kind(old);
    assert_eq!(result, Err(UsageError::StaleNode(old)));
}

#[test]
fn a_root_can_be_something_other_than_a_window() {
    let harness = Harness::new();
    let app = &harness.app;
    let column = harness.create(WidgetKind::Column);
    let button = harness.child(column, WidgetKind::Button);
    assert_eq!(app.roots(), []);
    app.add_root(column).unwrap();
    app.add_root(column).unwrap();
    assert_eq!(app.roots(), [column]);
    harness.turn();

    let clicks = harness.record(button, EventKind::Click);
    harness.platform.click(button);
    harness.turn();
    assert_eq!(clicks.borrow().len(), 1);

    assert!(!app.is_finished());
    app.destroy(column).unwrap();
    assert!(app.is_finished());
}

#[test]
fn a_root_stops_being_one_when_it_gets_a_parent() {
    let harness = Harness::new();
    let app = &harness.app;
    let (window, column) = harness.window();
    let row = harness.create(WidgetKind::Row);
    app.add_root(row).unwrap();
    assert_eq!(app.roots(), [window, row]);
    app.append(column, row).unwrap();
    assert_eq!(app.roots(), [window]);
    app.detach(row).unwrap();
    assert_eq!(app.roots(), [window]);
}

#[test]
fn the_tree_can_be_read() {
    let harness = Harness::new();
    let app = &harness.app;
    let (window, column) = harness.window();
    let button = harness.child(column, WidgetKind::Button);
    harness.on(button, EventKind::Click, |_| {});
    app.set(button, PropertyId::Text, "OK").unwrap();

    assert_eq!(app.roots(), [window]);
    assert_eq!(app.children(column), Ok(vec![button]));
    assert_eq!(app.parent(button), Ok(Some(column)));
    assert_eq!(app.kind(button), Ok(WidgetKind::Button));
    assert_eq!(harness.value(button, PropertyId::Text), "OK".into());
    let visible = harness.value(button, PropertyId::Visible);
    assert_eq!(visible, Value::Bool(true), "the default");
    assert!(app.property(button, PropertyId::Checked).is_err());
    assert_eq!(app.has_handler(button, EventKind::Click), Ok(true));
    app.remove_handler(button, EventKind::Click).unwrap();
    assert_eq!(app.has_handler(button, EventKind::Click), Ok(false));
    assert_eq!(app.backend_info().name, "recording");
}

/// `InputEvent::Edit` does not say which property it is about.
#[test]
fn a_kind_has_at_most_one_property_the_user_edits() {
    for kind in WidgetKind::ALL {
        let edits = kind.events().iter().filter(|e| e.property.is_some());
        assert!(edits.count() <= 1, "{}", kind.name());
    }
}

/// A tree has at most `MAX_DEPTH` levels, however it is put together.
#[test]
fn an_insertion_that_makes_a_tree_too_deep_is_refused() {
    let harness = Harness::new();
    let app = &harness.app;
    // The nodes of a chain of this many levels, from the top.
    let chain = |kind, levels: usize| {
        let mut nodes = vec![harness.create(kind)];
        for _ in 1..levels {
            nodes.push(harness.child(nodes[nodes.len() - 1], WidgetKind::Column));
        }
        nodes
    };
    let full = chain(WidgetKind::Window, MAX_DEPTH);
    let leaf = harness.create(WidgetKind::Label);
    let refused = app.append(full[MAX_DEPTH - 1], leaf);
    assert_eq!(refused, Err(UsageError::TooDeep));
    assert_eq!(app.children(full[MAX_DEPTH - 1]), Ok(vec![]));
    assert_eq!(app.parent(leaf), Ok(None));
    app.append(full[MAX_DEPTH - 2], leaf).unwrap();

    // What counts is the deepest node of the subtree, not its number of nodes.
    let (top, below) = (
        chain(WidgetKind::Column, 100),
        chain(WidgetKind::Column, 28),
    );
    for _ in 0..200 {
        harness.child(below[0], WidgetKind::Label);
    }
    let old = harness.create(WidgetKind::Row);
    app.append(old, below[0]).unwrap();
    let extra = harness.child(below[27], WidgetKind::Label);
    let refused = app.insert(top[99], below[0], 0);
    assert_eq!(refused, Err(UsageError::TooDeep));
    assert_eq!(app.parent(below[0]), Ok(Some(old)), "a refused move");
    app.destroy(extra).unwrap();
    app.insert(top[99], below[0], 0).unwrap();
    // Within the same tree, a move towards the top makes room.
    assert_eq!(app.append(below[27], leaf), Err(UsageError::TooDeep));
    app.append(top[98], below[0]).unwrap();
    app.append(below[27], leaf).unwrap();
    harness.turn();
}

#[test]
fn the_backend_hears_once_that_the_mark_of_a_menu_item_is_set() {
    let harness = Harness::new();
    let (window, _) = harness.window();
    let menu = harness.child(window, WidgetKind::Menu);
    let item = harness.child(menu, WidgetKind::MenuItem);
    let check = harness.child(menu, WidgetKind::MenuItem);
    harness.turn();

    let set = |node, checked: bool| {
        let set = harness
            .app
            .set(node, PropertyId::Checked, Value::Bool(checked));
        set.unwrap();
    };
    let told = |node, checked: bool| Op::Set {
        node,
        property: PropertyId::Checked,
        value: Value::Bool(checked),
    };
    // Also the default, as there was no box before; twice in one turn counts once.
    set(item, false);
    set(check, true);
    set(check, false);
    assert_eq!(harness.turn(), [told(item, false), told(check, false)]);
    set(item, false);
    assert_eq!(harness.turn(), []);
    set(item, true);
    set(item, false);
    assert_eq!(harness.turn(), []);
}
