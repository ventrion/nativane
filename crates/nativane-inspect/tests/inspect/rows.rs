//! The rows of a Table: what the inspection tells of them, and the actions that name
//! records by their keys.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{Application, NodeId, PropertyId, RecordSource, Size, WidgetKind};
use nativane_inspect::protocol::{Defect, Error, MethodResult, Node, Refusal, Rows, codes};
use serde_json::json;

use crate::actions::act;
use crate::support::Ui;

/// The record n has the key `kn` and the texts `n` and, in the second column, `n!`.
struct Numbers {
    asked: Rc<Cell<usize>>,
}

impl RecordSource for Numbers {
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        self.asked.set(self.asked.get() + rows.len());
        let texts = rows.flat_map(|row| (0..columns).map(move |c| (row, c)));
        texts
            .map(|(row, c)| format!("{row}{}", "!".repeat(c)))
            .collect()
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|row| format!("k{row}")).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let place = |key: &String| key.strip_prefix('k')?.parse().ok().filter(|n| *n < 1000);
        Some(keys.iter().map(place).collect())
    }
}

struct Scene {
    ui: Ui,
    window: NodeId,
    table: NodeId,
    asked: Rc<Cell<usize>>,
}

/// A Table `files` with 1000 rows, of which three are in view.
fn scene() -> Scene {
    let ui = Ui::new();
    let (window, column) = ui.window("main");
    let table = ui.add(column, WidgetKind::Table, "files", "");
    ui.set(table, PropertyId::Multiple, true);
    ui.set(table, PropertyId::AccessibleLabel, "Files");
    ui.add(table, WidgetKind::TableColumn, "", "Name");
    ui.add(table, WidgetKind::TableColumn, "", "Size");
    let asked = Rc::new(Cell::new(0));
    let source = Numbers {
        asked: Rc::clone(&asked),
    };
    ui.app.set_records(table, 1000, source).unwrap();
    ui.set(
        table,
        PropertyId::Height,
        nativane_core::Length::px(84.0).unwrap(),
    );
    ui.headless.run().unwrap();
    Scene {
        ui,
        window,
        table,
        asked,
    }
}

impl Scene {
    fn node(&self, params: &str) -> Result<Node, Error> {
        match self.ui.call("node", params)? {
            MethodResult::Node(node) => Ok(*node),
            other => panic!("{other:?}"),
        }
    }

    fn rows(&self) -> Rows {
        self.node(r#"{"target":"files"}"#).unwrap().rows.unwrap()
    }
}

/// The place of the first one, and the keys with a `*` for those that are selected.
fn short(rows: &Rows) -> (usize, String) {
    let keys = rows.shown.iter().map(|row| {
        let mark = if row.selected { "*" } else { "" };
        format!("{mark}{}", row.key)
    });
    (rows.first, keys.collect::<Vec<_>>().join(" "))
}

#[test]
fn a_table_tells_of_the_rows_in_view() {
    let scene = scene();
    let node = scene.node(r#"{"target":"files"}"#).unwrap();
    let expected = json!({
        "count": 1000,
        "first": 0,
        "shown": [
            { "key": "k0", "cells": ["0", "0!"] },
            { "key": "k1", "cells": ["1", "1!"] },
            { "key": "k2", "cells": ["2", "2!"] },
        ],
    });
    assert_eq!(serde_json::to_value(&node.rows).unwrap(), expected);
    assert_eq!(node.children.len(), 2);
    assert_eq!(node.children[0].rows, None);

    // Other rows get into view without a turn, as their texts are there.
    scene.ui.headless.scroll(scene.table, 100.0);
    assert_eq!(short(&scene.rows()), (5, "k5 k6 k7".into()));
}

#[test]
fn an_answer_waits_for_the_texts() {
    let scene = scene();
    scene.ui.headless.scroll(scene.table, 500.0 * 20.0);
    assert_eq!(scene.ui.app.is_current(scene.window), Ok(false));
    let rows = scene.rows();
    assert_eq!(rows.first, 500);
    assert_eq!(rows.shown[0].cells, ["500", "500!"]);
}

#[test]
fn any_rows_can_be_read_without_scrolling() {
    let scene = scene();
    act(&scene.ui, "files", r#"set_value="k501""#).unwrap();
    let read = |rows: &str| {
        let params = format!(r#"{{"target":"files","rows":"{rows}"}}"#);
        scene.node(&params).map(|node| node.rows.unwrap())
    };
    assert_eq!(
        short(&read("500-502").unwrap()),
        (500, "k500 *k501 k502".into())
    );
    assert_eq!(read("7").unwrap().shown[0].cells, ["7", "7!"]);
    assert_eq!(short(&read("998-1200").unwrap()), (998, "k998 k999".into()));
    assert_eq!(short(&read("2000").unwrap()), (1000, String::new()));
    assert_eq!(read("0-999").unwrap().shown.len(), 1000);
    assert_eq!(scene.rows().first, 0);
    for wrong in [
        "",
        "-",
        "5-",
        "5-4",
        "+1",
        "a",
        "0-1000",
        "0-18446744073709551615",
    ] {
        let error = read(wrong).unwrap_err();
        assert_eq!(error.code, codes::INVALID_PARAMS, "{wrong}");
    }
    let error = scene.node(r#"{"target":"main","rows":"1"}"#).unwrap_err();
    assert_eq!(error.message, "main: a Window has no rows");
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Unsupported));
}

#[test]
fn actions_name_records_by_their_keys() {
    let scene = scene();
    let ui = &scene.ui;
    let error = act(ui, "files", "submit").unwrap_err();
    assert_eq!(error.message, "files: no row is selected");
    let node = act(ui, "files", r#"set_value=["k2","k0"]"#).unwrap().node;
    let node = node.unwrap();
    assert_eq!(json!(node.properties["selection"]), json!(["k0", "k2"]));
    assert_eq!(short(&node.rows.unwrap()), (0, "*k0 k1 *k2".into()));
    act(ui, "files", "submit").unwrap();
    act(ui, "files", r#"set_value=[]"#).unwrap();
    assert_eq!(short(&scene.rows()), (0, "k0 k1 k2".into()));

    let node = act(ui, "files", r#"scroll_to="k999""#).unwrap().node;
    let rows = node.unwrap().rows.unwrap();
    assert_eq!(short(&rows), (997, "k997 k998 k999".into()));
    assert_eq!(rows.shown[2].cells, ["999", "999!"]);

    for (action, message) in [
        (
            r#"scroll_to="gone""#,
            r#"files: no record has the key "gone""#,
        ),
        (
            r#"set_value="gone""#,
            r#"files: no record has the key "gone""#,
        ),
        (
            r#"set_value=["k1","gone"]"#,
            r#"files: no record has the key "gone""#,
        ),
        (
            "scroll_to=1",
            "the \"value\" of \"scroll_to\" is the key of a record, a string",
        ),
        (
            "set_value=1",
            "files: \"value\" for a Table must be a list of strings, not a number",
        ),
    ] {
        assert_eq!(act(ui, "files", action).unwrap_err().message, message);
    }
    let error = act(ui, "main", r#"scroll_to="k1""#).unwrap_err();
    assert_eq!(error.message, "main: a Window has no records to scroll to");
}

#[test]
fn several_keys_are_refused_without_multiple() {
    let scene = scene();
    let ui = &scene.ui;
    ui.set(scene.table, PropertyId::Multiple, false);
    act(ui, "files", r#"set_value=["k1"]"#).unwrap();
    let error = act(ui, "files", r#"set_value=["k2","k0"]"#).unwrap_err();
    assert_eq!(
        error.message,
        "files: the Table takes one key, as `multiple` is false"
    );
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Failed));
    // And nothing has moved.
    assert_eq!(short(&scene.rows()), (0, "k0 *k1 k2".into()));
}

#[test]
fn reading_costs_only_the_rows_in_view() {
    let scene = scene();
    let before = scene.asked.get();
    scene.rows();
    scene.ui.call("tree", "{}").unwrap();
    assert_eq!(scene.asked.get(), before);
}

#[test]
fn columns_that_are_wider_than_their_table_are_no_issue_but_no_name_is() {
    let scene = scene();
    let size = Size {
        width: 100.0,
        height: 200.0,
    };
    scene.ui.headless.resize(scene.window, size).unwrap();
    assert_eq!(scene.ui.issues(), []);
    scene.ui.set(scene.table, PropertyId::AccessibleLabel, "");
    let issues = scene.ui.issues();
    let expected = serde_json::to_value(Defect::MissingAccessibleName).unwrap();
    assert_eq!(issues, [("main/column[0]/table[0]".to_owned(), expected)]);
}
