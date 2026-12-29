//! The reference backend finds a core that breaks the rules for ops.

use nativane_core::{
    Application, Backend, Insets, NodeId, Op, PropertyId, Rect, Size, Value, WidgetKind,
};
use nativane_headless::HeadlessBackend;

const WINDOW: u32 = 1;
const COLUMN: u32 = 2;
const LABEL: u32 = 3;
const OTHER: u32 = 4;
const INNER: u32 = 5;
const UNKNOWN: u32 = 9;

fn node(number: u32) -> NodeId {
    NodeId::new(number, 1).unwrap()
}

fn create(number: u32, kind: WidgetKind) -> Op {
    let node = node(number);
    Op::Create { node, kind }
}

fn insert(parent: u32, child: u32, index: usize) -> Op {
    let (parent, child) = (node(parent), node(child));
    Op::Insert {
        parent,
        child,
        index,
    }
}

fn open(dialog: u32, owner: u32) -> Op {
    let (node, owner) = (node(dialog), node(owner));
    Op::Open { node, owner }
}

fn remove(parent: u32, child: u32) -> Op {
    let (parent, child) = (node(parent), node(child));
    Op::Remove { parent, child }
}

fn destroy(number: u32) -> Op {
    Op::Destroy { node: node(number) }
}

fn set(number: u32, property: PropertyId, value: impl Into<Value>) -> Op {
    Op::Set {
        node: node(number),
        property,
        value: value.into(),
    }
}

fn frame(number: u32, width: f64) -> Op {
    let frame = Rect {
        width,
        ..Rect::default()
    };
    Op::SetFrame {
        node: node(number),
        frame,
    }
}

fn min_size(number: u32, width: f64) -> Op {
    let size = Size { width, height: 0. };
    Op::SetMinSize {
        node: node(number),
        size,
    }
}

/// The error for `op` after a Window with a Column with a Label and a Column,
/// and a Label without a parent. Nothing has changed if there is one.
fn result(op: Op) -> Result<(), String> {
    let mut result = Ok(());
    Application::new(|sink| {
        let (mut backend, headless) = HeadlessBackend::new(sink);
        backend.apply(&[
            create(WINDOW, WidgetKind::Window),
            create(COLUMN, WidgetKind::Column),
            create(LABEL, WidgetKind::Label),
            create(INNER, WidgetKind::Column),
            create(OTHER, WidgetKind::Label),
            insert(WINDOW, COLUMN, 0),
            insert(COLUMN, LABEL, 0),
            insert(COLUMN, INNER, 1),
        ])?;
        let numbers = [WINDOW, COLUMN, LABEL, OTHER, INNER, UNKNOWN];
        let state = || numbers.map(|number| headless.control(node(number)));
        let before = state();
        result = backend.apply(&[op]).map_err(|error| error.to_string());
        assert_eq!(result.is_err(), state() == before);
        Ok(backend)
    })
    .unwrap();
    result
}

#[test]
fn an_op_that_breaks_the_rules_is_refused() {
    let refused = [
        (create(LABEL, WidgetKind::Label), "has a control"),
        (set(UNKNOWN, PropertyId::Text, "a"), "no control"),
        (set(LABEL, PropertyId::Gap, 1.), "have the property"),
        (set(COLUMN, PropertyId::Gap, -1.), "not allowed"),
        (set(COLUMN, PropertyId::Gap, "a"), "not allowed"),
        (insert(UNKNOWN, OTHER, 0), "no control"),
        (insert(COLUMN, UNKNOWN, 0), "no control"),
        (insert(COLUMN, OTHER, 3), "no such index"),
        (insert(COLUMN, LABEL, 0), "has a parent"),
        (insert(LABEL, OTHER, 0), "no more children"),
        (insert(WINDOW, OTHER, 0), "no more children"),
        (insert(INNER, WINDOW, 0), "a window has no parent"),
        (open(LABEL, WINDOW), "not of a kind that is opened"),
        (open(UNKNOWN, WINDOW), "no control"),
        (remove(COLUMN, OTHER), "not the child's parent"),
        (remove(WINDOW, LABEL), "not the child's parent"),
        (remove(UNKNOWN, LABEL), "no control"),
        (remove(COLUMN, UNKNOWN), "no control"),
        (destroy(UNKNOWN), "no control"),
        (destroy(COLUMN), "still has children"),
        (frame(UNKNOWN, 1.), "no control"),
        (frame(LABEL, f64::NAN), "no frame"),
        (frame(LABEL, f64::INFINITY), "no frame"),
        (frame(LABEL, -1.), "no frame"),
        (min_size(UNKNOWN, 1.), "no control"),
        (min_size(LABEL, 1.), "no root"),
        (min_size(WINDOW, f64::INFINITY), "no size"),
    ];
    for (op, reason) in refused {
        let error = result(op.clone()).expect_err(&format!("{op:?}"));
        assert!(error.contains(reason), "{op:?}: {error}");
    }

    let accepted = [
        create(UNKNOWN, WidgetKind::Label),
        set(COLUMN, PropertyId::Padding, Insets::uniform(1.).unwrap()),
        insert(COLUMN, OTHER, 2),
        remove(COLUMN, LABEL),
        destroy(LABEL),
        frame(LABEL, 1.),
        min_size(WINDOW, 1.),
    ];
    for op in accepted {
        assert_eq!(result(op.clone()), Ok(()), "{op:?}");
    }
}

/// Without this, looking for the root of a control would never end.
#[test]
fn a_cycle_is_refused() {
    Application::new(|sink| {
        let (mut backend, _) = HeadlessBackend::new(sink);
        backend.apply(&[
            create(COLUMN, WidgetKind::Column),
            create(INNER, WidgetKind::Column),
            insert(COLUMN, INNER, 0),
        ])?;
        for (parent, child) in [(INNER, COLUMN), (COLUMN, COLUMN)] {
            let error = backend.apply(&[insert(parent, child, 0)]).unwrap_err();
            assert!(error.to_string().contains("contains the parent"));
        }
        Ok(backend)
    })
    .unwrap();
}
