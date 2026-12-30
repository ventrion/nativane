//! The rows of a List: what the inspection tells of them, and the actions on those that
//! are far away.

use std::ops::Range;

use nativane_core::{Application, NodeId, PropertyId, RowSource, SignalId, UsageError, WidgetKind};
use nativane_inspect::protocol::{Error, MethodResult, Node, PropertyValue, Refusal};
use serde_json::json;

use crate::actions::act;
use crate::support::Ui;

/// The record n has the key `kn`. Its row is a check box with the text n, in a Column
/// with some Labels that make it slow to build.
struct Numbers {
    labels: usize,
    /// No row is built for this one.
    without: Option<usize>,
}

impl RowSource for Numbers {
    fn build(&mut self, app: &Application, list: NodeId, place: usize, _: SignalId) -> bool {
        let row = app.create(WidgetKind::Column).unwrap();
        let check = app.create(WidgetKind::Checkbox).unwrap();
        app.set(check, PropertyId::Text, place.to_string()).unwrap();
        app.append(row, check).unwrap();
        for _ in 0..self.labels {
            app.append(row, app.create(WidgetKind::Label).unwrap())
                .unwrap();
        }
        app.append(list, row).unwrap();
        self.without != Some(place)
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|row| format!("k{row}")).collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let place = |key: &String| key.strip_prefix('k')?.parse().ok().filter(|n| *n < 1000);
        Some(keys.iter().map(place).collect())
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        panic!("{error}");
    }
}

struct Scene {
    ui: Ui,
    window: NodeId,
    list: NodeId,
}

/// A List `tasks` with 1000 rows of 20 pixels, of which three are in view.
fn scene(source: Numbers) -> Scene {
    let ui = Ui::new();
    let (window, column) = ui.window("main");
    let list = ui.add(column, WidgetKind::List, "tasks", "");
    ui.set(list, PropertyId::AccessibleLabel, "Tasks");
    let px = |height| nativane_core::Length::px(height).unwrap();
    ui.set(list, PropertyId::RowHeight, px(20.0));
    ui.set(list, PropertyId::Height, px(60.0));
    ui.app.set_list_records(list, 1000, source).unwrap();
    ui.headless.run().unwrap();
    Scene { ui, window, list }
}

fn plain() -> Numbers {
    Numbers {
        labels: 0,
        without: Some(1),
    }
}

impl Scene {
    fn node(&self, params: &str) -> Result<Node, Error> {
        match self.ui.call("node", params)? {
            MethodResult::Node(node) => Ok(*node),
            other => panic!("{other:?}"),
        }
    }

    fn list(&self) -> Node {
        self.node(r#"{"target":"tasks"}"#).unwrap()
    }
}

#[test]
fn a_list_tells_of_the_rows_in_view_and_where_they_are_in_the_tree() {
    let scene = scene(plain());
    let node = scene.list();
    let expected = json!({
        "count": 1000,
        "first": 0,
        "shown": [
            { "key": "k0", "cells": [], "node": "main/column[0]/list[0]/column[0]" },
            // The function has built none.
            { "key": "k1", "cells": [] },
            { "key": "k2", "cells": [], "node": "main/column[0]/list[0]/column[1]" },
        ],
    });
    assert_eq!(serde_json::to_value(&node.rows).unwrap(), expected);
    // Those around them are nodes too.
    let second = &node.children[1];
    assert_eq!(second.path, "main/column[0]/list[0]/column[1]");
    assert!(!second.out_of_view && node.children[4].out_of_view);
    assert_eq!(second.rows, None);
    assert!(node.issues.is_empty(), "{:?}", node.issues);

    // Those that no node stands for can be read like those of a Table.
    let read = scene.node(r#"{"target":"tasks","rows":"998-1200"}"#);
    let expected = json!({
        "count": 1000,
        "first": 998,
        "shown": [{ "key": "k998", "cells": [] }, { "key": "k999", "cells": [] }],
    });
    assert_eq!(serde_json::to_value(read.unwrap().rows).unwrap(), expected);
}

#[test]
fn an_answer_waits_for_the_rows() {
    // More than one turn builds.
    let scene = scene(Numbers {
        labels: 30,
        without: None,
    });
    scene.ui.headless.scroll(scene.list, 500.0 * 20.0);
    assert_eq!(scene.ui.app.is_current(scene.window), Ok(false));
    let node = scene.list();
    assert!(!node.outdated);
    let rows = node.rows.unwrap();
    assert_eq!((rows.first, rows.shown.len()), (500, 3));
    assert!(rows.shown.iter().all(|row| row.node.is_some()));
}

#[test]
fn an_action_scrolls_to_a_key_and_operates_what_is_in_the_row() {
    let scene = scene(plain());
    act(&scene.ui, "tasks", r#"scroll_to="k500""#).unwrap();
    let rows = scene.list().rows.unwrap();
    assert_eq!(rows.first, 498);
    let row = rows.shown[2].node.clone().unwrap();
    let check = scene.node(&format!(r#"{{"target":"{row}/checkbox[0]"}}"#));
    let check = check.unwrap();
    assert_eq!(
        check.properties["text"],
        PropertyValue::String("500".into())
    );
    let done = act(&scene.ui, &check.path, "toggle").unwrap();
    assert_eq!(
        done.node.unwrap().properties["checked"],
        PropertyValue::Bool(true)
    );

    // One in the margin comes into view by it.
    let last = scene.list().children.pop().unwrap();
    assert!(last.out_of_view);
    let done = act(&scene.ui, &format!("{}/checkbox[0]", last.path), "toggle").unwrap();
    assert!(!done.node.unwrap().out_of_view);

    let error = act(&scene.ui, "tasks", r#"scroll_to="gone""#).unwrap_err();
    assert_eq!(error.data.unwrap().reason, Some(Refusal::Failed));
}
