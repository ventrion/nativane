//! What the core tells a backend about the rows of a List, and what a host may do with
//! their signals.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{Application, NodeId, Op, RowSource, SignalId, UsageError, WidgetKind};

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
