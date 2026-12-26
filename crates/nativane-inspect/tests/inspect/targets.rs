//! How a target names a node.

use nativane_core::{PropertyId, WidgetKind};
use nativane_inspect::protocol::{Error, MethodResult, Node, codes};
use proptest::prelude::*;

use crate::support::Ui;

fn node(ui: &Ui, target: &str) -> Result<Node, Error> {
    let target = serde_json::to_string(target).unwrap();
    match ui.call("node", &format!(r#"{{"target":{target}}}"#))? {
        MethodResult::Node(node) => Ok(*node),
        other => panic!("{other:?}"),
    }
}

fn path(ui: &Ui, target: &str) -> String {
    node(ui, target).unwrap().path
}

#[test]
fn a_node_has_an_id_or_a_path_that_counts_its_kind() {
    let ui = Ui::new();
    let (window, column) = ui.window("main");
    ui.window("");
    ui.add(column, WidgetKind::Label, "", "a");
    ui.add(column, WidgetKind::TextInput, "name", "");
    ui.add(column, WidgetKind::Label, "", "b");
    assert_eq!(path(&ui, "main"), "main");
    assert_eq!(path(&ui, "window[1]"), "window[1]");
    assert_eq!(path(&ui, "name"), "main/column[0]/text_input[0]");
    let second = node(&ui, "main/column[0]/label[1]").unwrap();
    assert_eq!(second.properties["text"], "b".to_string().into_value());

    for target in ["", "/", "Main", "main/", "main/column", "main/column[00]"] {
        let error = node(&ui, target).unwrap_err();
        assert_eq!(error.code, codes::TARGET_NOT_FOUND, "{target}");
    }
    // Not usable as a path, so the root gets a segment, but still as an id.
    for id in ["a/b", "a[0]", "two words", "line\nbreak"] {
        ui.set(window, PropertyId::Id, id);
        assert_eq!(path(&ui, id), "window[0]");
    }
}

trait IntoValue {
    fn into_value(self) -> nativane_inspect::protocol::PropertyValue;
}

impl IntoValue for String {
    fn into_value(self) -> nativane_inspect::protocol::PropertyValue {
        nativane_inspect::protocol::PropertyValue::String(self)
    }
}

#[test]
fn a_target_that_fits_several_nodes_is_an_error_with_usable_paths() {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    ui.add(column, WidgetKind::Button, "ok", "first");
    ui.add(column, WidgetKind::Button, "ok", "second");
    // An id that looks like the path of another node.
    ui.add(column, WidgetKind::Label, "main/column[0]", "third");
    for (target, expected) in [
        (
            "ok",
            ["main/column[0]/button[0]", "main/column[0]/button[1]"],
        ),
        (
            "main/column[0]",
            ["main/column[0]/label[0]", "/main/column[0]"],
        ),
    ] {
        let error = node(&ui, target).unwrap_err();
        assert_eq!(error.code, codes::TARGET_AMBIGUOUS);
        assert_eq!(error.data.unwrap().paths, expected);
        for path in expected {
            assert!(error.message.contains(path));
            assert_eq!(node(&ui, path).unwrap().path, path);
        }
    }
}

fn check(ui: &Ui, node: &Node, seen: &mut Vec<String>) {
    let found = self::node(ui, &node.path).unwrap();
    assert_eq!(&found, node);
    assert!(!seen.contains(&node.path));
    seen.push(node.path.clone());
    for child in &node.children {
        check(ui, child, seen);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    /// Whatever the ids are, a path that is reported names its node.
    #[test]
    fn every_reported_path_is_unique_and_leads_back(
        ids in prop::collection::vec(
            prop::sample::select(vec![
                "", "main", "a", "/a", "/main", "window[0]", "window[1]", "main/column[0]",
                "/main/column[0]", "a/column[0]/label[1]", "//a", "column[0]",
            ]),
            12,
        ),
    ) {
        let ui = Ui::new();
        for ids in ids.chunks(4) {
            let (_, column) = ui.window(ids[0]);
            ui.set(column, PropertyId::Id, ids[1]);
            ui.add(column, WidgetKind::Label, ids[2], "a");
            ui.add(column, WidgetKind::Label, ids[3], "b");
        }
        let Ok(MethodResult::Tree(tree)) = ui.call("tree", "{}") else {
            panic!("no tree");
        };
        let mut seen = Vec::new();
        for root in &tree.roots {
            check(&ui, root, &mut seen);
        }
        prop_assert_eq!(seen.len(), 12);
    }
}
