//! What the core tells a backend about the rows of a List, and what a host may do with
//! their signals.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{
    Application, EventKind, NodeId, Op, RowSource, SignalId, UsageError, WidgetKind,
};

use crate::recording::Harness;

/// Keys that a test changes. Each row is a Label.
#[derive(Clone, Default)]
struct Keys {
    all: Rc<RefCell<Vec<u32>>>,
    /// The signal of each row, in the order in which they were made.
    signals: Rc<RefCell<Vec<SignalId>>>,
}

impl RowSource for Keys {
    fn build(&mut self, app: &Application, list: NodeId, _: usize, record: SignalId) -> bool {
        self.signals.borrow_mut().push(record);
        let label = app.create(WidgetKind::Label).unwrap();
        app.append(list, label).unwrap();
        true
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        self.all.borrow()[rows].iter().map(u32::to_string).collect()
    }

    fn find(&mut self, _: &Application, _: &[String]) -> Option<Vec<Option<usize>>> {
        None
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

fn list(harness: &Harness, count: u32) -> (NodeId, Keys) {
    let (_, column) = harness.window();
    let list = harness.child(column, WidgetKind::List);
    let keys = Keys::default();
    keys.all.borrow_mut().extend(0..count);
    let source = keys.clone();
    let app = &harness.app;
    app.set_list_records(list, count as usize, source).unwrap();
    (list, keys)
}

fn places(ops: &[Op]) -> Option<Vec<usize>> {
    let mut places = ops.iter().filter_map(|op| match op {
        Op::SetListRows { rows, .. } => Some(rows.places.clone()),
        _ => None,
    });
    let first = places.next();
    assert_eq!(places.next(), None);
    first
}

/// A backend that puts each row where its place is has to hear of it, also if the same
/// places have other rows now.
#[test]
fn the_places_come_with_every_change_of_the_rows() {
    let harness = Harness::new();
    let (list, keys) = list(&harness, 5);
    assert_eq!(places(&harness.turn()), Some(vec![0, 1, 2, 3, 4]));
    let before = harness.app.children(list).unwrap();

    keys.all.borrow_mut().reverse();
    harness.app.reset_records(list, 5).unwrap();
    let ops = harness.turn();
    assert_eq!(places(&ops), Some(vec![0, 1, 2, 3, 4]));
    assert!(matches!(ops.last(), Some(Op::SetListRows { .. })));
    let after = harness.app.children(list).unwrap();
    assert!(before.iter().rev().eq(&after));

    // Other records in the same places.
    *keys.all.borrow_mut() = (10..15).collect();
    harness.app.reset_records(list, 5).unwrap();
    assert_eq!(places(&harness.turn()), Some(vec![0, 1, 2, 3, 4]));
    // Nothing has moved.
    harness.app.reset_records(list, 5).unwrap();
    assert_eq!(places(&harness.turn()), None);
}

#[test]
fn only_the_core_changes_and_releases_the_signal_of_a_row() {
    let harness = Harness::new();
    let (list, keys) = list(&harness, 2);
    harness.turn();
    let app = &harness.app;
    let record = keys.signals.borrow()[0];
    let refused = Err(UsageError::SignalOfRow(record));
    assert_eq!(app.source_changed(record), refused);
    assert_eq!(app.release_signal(record), refused);

    let seen = Rc::new(RefCell::new(0));
    let runs = Rc::clone(&seen);
    let derived = app.create_derived(&[record], move |_| {
        *runs.borrow_mut() += 1;
        true
    });
    let derived = derived.unwrap();
    app.refresh(derived).unwrap();
    app.update_record(list, 0).unwrap();
    app.refresh(derived).unwrap();
    assert_eq!(*seen.borrow(), 2);

    app.destroy(list).unwrap();
    let stale = Err(UsageError::StaleSignal(record));
    assert_eq!(app.release_signal(record), stale);
    app.release_signal(derived).unwrap();
}

#[test]
fn a_list_is_in_no_row_of_another_one() {
    let harness = Harness::new();
    let (list, _) = list(&harness, 1);
    harness.turn();
    let app = &harness.app;
    let row = app.children(list).unwrap()[0];
    // Neither right away nor by a detour, but it may leave the row that it would be in.
    struct Nested(Rc<RefCell<Vec<UsageError>>>);
    impl RowSource for Nested {
        fn build(&mut self, app: &Application, list: NodeId, _: usize, _: SignalId) -> bool {
            let row = app.create(WidgetKind::Column).unwrap();
            let inner = app.create(WidgetKind::List).unwrap();
            app.set_list_records(inner, 0, Keys::default()).unwrap();
            app.append(row, inner).unwrap();
            let refused = app.append(list, row).unwrap_err();
            app.detach(inner).unwrap();
            app.append(list, row).unwrap();
            let late = app.append(row, inner).unwrap_err();
            self.0.borrow_mut().extend([refused, late]);
            true
        }

        fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
            rows.map(|row| row.to_string()).collect()
        }

        fn find(&mut self, _: &Application, _: &[String]) -> Option<Vec<Option<usize>>> {
            None
        }

        fn refused(&mut self, _: &Application, _: UsageError) {}
    }
    let errors = Rc::default();
    app.set_list_records(list, 1, Nested(Rc::clone(&errors)))
        .unwrap();
    assert!(app.kind(row).is_err());
    harness.turn();
    let expected = [UsageError::ListInRow, UsageError::ListInRow];
    assert_eq!(*errors.borrow(), expected);
}

/// Rows of a Column with three Labels, and a Dialog with each if `with_dialog`.
struct Tall {
    count: Rc<Cell<usize>>,
    with_dialog: bool,
    leaf: WidgetKind,
}

impl RowSource for Tall {
    fn build(&mut self, app: &Application, list: NodeId, _: usize, _: SignalId) -> bool {
        let row = app.create(WidgetKind::Column).unwrap();
        for _ in 0..3 {
            app.append(row, app.create(self.leaf).unwrap()).unwrap();
        }
        app.append(list, row).unwrap();
        if self.with_dialog {
            app.create(WidgetKind::Dialog).unwrap();
        }
        true
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|row| row.to_string()).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let place = |key: &String| key.parse().ok().filter(|place| *place < self.count.get());
        Some(keys.iter().map(place).collect())
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

/// A List with 40 rows in view and all that belong to them.
fn tall(harness: &Harness, with_dialog: bool, leaf: WidgetKind) -> (NodeId, Rc<Cell<usize>>) {
    let (_, column) = harness.window();
    let list = harness.child(column, WidgetKind::List);
    let count = Rc::new(Cell::new(10_000));
    let source = Tall {
        count: Rc::clone(&count),
        with_dialog,
        leaf,
    };
    harness.app.set_list_records(list, 10_000, source).unwrap();
    look_at(harness, list, 0..40);
    settle(harness);
    (list, count)
}

fn look_at(harness: &Harness, list: NodeId, rows: Range<usize>) {
    harness.platform.sink.rows_in_view(list, rows);
}

/// How many nodes each turn creates and destroys until nothing is left to do.
fn settle(harness: &Harness) -> Vec<(usize, usize)> {
    let mut turns = Vec::new();
    while harness.app.is_turn_requested() {
        harness.app.run_turn().unwrap();
        let ops = harness.platform.take_ops();
        let count = |is_meant: fn(&&Op) -> bool| ops.iter().filter(is_meant).count();
        turns.push((
            count(|op| matches!(op, Op::Create { .. })),
            count(|op| matches!(op, Op::Destroy { .. })),
        ));
    }
    harness.check_mirror();
    turns
}

/// Many controls take long to destroy, so they go in pieces like those that are built.
#[test]
fn rows_that_have_gone_are_destroyed_in_pieces() {
    for with_dialog in [false, true] {
        let harness = Harness::new();
        let (list, _) = tall(&harness, with_dialog, WidgetKind::Label);
        let of_a_row = 4 + usize::from(with_dialog);
        let old = harness.app.children(list).unwrap();
        assert_eq!(old.len(), 80);

        look_at(&harness, list, 5_000..5_040);
        harness.app.run_turn().unwrap();
        harness.platform.take_ops();
        // For the application they are gone, and the List has only the new ones.
        assert!(old.iter().all(|row| !harness.is_alive(*row)));
        let shown = harness.platform.control(list, |list| list.children.clone());
        assert_eq!(Ok(shown), harness.app.children(list));
        // The others are in nothing, and the user can do nothing with them.
        let left = old.iter().filter(|row| harness.platform.has(**row));
        let left: Vec<NodeId> = left.copied().collect();
        assert_eq!(left.len(), 80 - 64_usize.div_ceil(of_a_row));
        for row in left {
            assert_eq!(harness.platform.control(row, |row| row.parent), None);
        }

        let turns = settle(&harness);
        let most = 64 + of_a_row;
        let is_short = |(new, old): &(usize, usize)| *new < most && *old < most;
        assert!(turns.iter().all(is_short), "{turns:?}");
        let destroyed: usize = turns.iter().map(|(_, destroyed)| destroyed).sum();
        assert_eq!(
            destroyed,
            80 * of_a_row - 64_usize.next_multiple_of(of_a_row)
        );
        // A window, a column, the List and 120 rows.
        assert_eq!(harness.platform.len(), 3 + 120 * of_a_row);
    }
}

/// While the user drags the bar, each turn may have another place.
#[test]
fn rows_that_wait_for_their_end_do_not_pile_up() {
    let harness = Harness::new();
    let (list, _) = tall(&harness, false, WidgetKind::Label);
    for step in 1..100 {
        look_at(&harness, list, step * 90..step * 90 + 40);
        harness.app.run_turn().unwrap();
        assert!(harness.platform.len() <= 3 + 81 * 4 + 64);
    }
}

/// What is in it may be a widget of the application, which it may want at once.
#[test]
fn a_row_with_a_native_host_is_destroyed_at_once() {
    let harness = Harness::new();
    let (list, _) = tall(&harness, false, WidgetKind::NativeHost);
    let old = harness.app.children(list).unwrap();
    look_at(&harness, list, 5_000..5_040);
    harness.app.run_turn().unwrap();
    assert!(old.iter().all(|row| !harness.platform.has(*row)));
}

/// A node that the application takes out of a row stays, though the row waits.
#[test]
fn what_was_taken_out_of_a_row_stays_without_it() {
    let harness = Harness::new();
    let (list, count) = tall(&harness, false, WidgetKind::Label);
    let app = &harness.app;
    let column = app.parent(list).unwrap().unwrap();
    let rows = app.children(list).unwrap();
    let last = *rows.last().unwrap();
    let labels = app.children(last).unwrap();
    app.append(column, labels[0]).unwrap();
    app.destroy(labels[1]).unwrap();
    app.append(rows[70], labels[2]).unwrap();
    count.set(1);
    app.reset_records(list, 1).unwrap();
    app.run_turn().unwrap();
    assert!(harness.platform.has(last));
    assert!(!harness.platform.has(labels[1]));
    let parent = |node| harness.platform.control(node, |node| node.parent);
    assert_eq!(parent(labels[0]), Some(column));
    settle(&harness);
    assert_eq!(app.children(column).unwrap(), [list, labels[0]]);
    assert_eq!(harness.platform.len(), 4 + 4);
}

/// A ScrollView in which nothing takes the focus can be reached with the keyboard.
#[test]
fn a_row_whose_scroll_view_has_the_focus_stays() {
    let harness = Harness::new();
    let (list, _) = tall(&harness, false, WidgetKind::ScrollView);
    let row = harness.app.children(list).unwrap()[0];
    let view = harness.app.children(row).unwrap()[1];
    harness.platform.focus.set(Some(view));
    look_at(&harness, list, 5_000..5_040);
    settle(&harness);
    assert!(harness.is_alive(view));
    // Without the focus the row goes as others do.
    harness.platform.focus.set(None);
    look_at(&harness, list, 6_000..6_040);
    settle(&harness);
    assert!(!harness.is_alive(view));
}

/// Back before all of the old row is destroyed, its record has a new one, and what the
/// user still does with the old one is dropped.
#[test]
fn a_record_that_comes_back_has_a_new_row_while_the_old_one_waits() {
    let harness = Harness::new();
    let (list, _) = tall(&harness, false, WidgetKind::TextInput);
    let old = harness.app.children(list).unwrap();
    // The last row is destroyed last.
    let input = harness.app.children(old[79]).unwrap()[0];
    let changes = harness.record(input, EventKind::Change);
    look_at(&harness, list, 5_000..5_040);
    harness.app.run_turn().unwrap();
    harness.platform.take_ops();
    assert!(harness.platform.has(input), "it waits");

    look_at(&harness, list, 0..40);
    harness.platform.edit(input, "typed");
    settle(&harness);
    assert!(!harness.platform.has(input));
    assert!(changes.borrow().is_empty());
    let new = harness.app.children(list).unwrap();
    assert_eq!(new.len(), 80);
    assert!(new.iter().all(|row| !old.contains(row)));
}

/// Neither `destroy` nor the end of the application leaves a control for later.
#[test]
fn rows_that_wait_go_with_their_list_and_with_the_application() {
    for quits in [false, true] {
        for with_dialog in [false, true] {
            let harness = Harness::new();
            let (list, _) = tall(&harness, with_dialog, WidgetKind::Label);
            look_at(&harness, list, 5_000..5_040);
            harness.app.run_turn().unwrap();
            match quits {
                true => harness.app.quit(),
                false => harness.app.destroy(list).unwrap(),
            }
            harness.app.run_turn().unwrap();
            assert_eq!(harness.platform.len(), if quits { 0 } else { 2 });
            settle(&harness);
        }
    }
}
