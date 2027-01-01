//! Each rule just inside and just outside its limit, and that a defect is
//! reported once.

use nativane_core::{
    Bytes, EnumValue, ImageFileError, MenuRole, NodeId, Observed, PropertyId, Rect, Size, Value,
    WidgetKind,
};
use serde_json::{Value as Json, json};

use nativane_headless::StandIn;
use nativane_inspect::protocol::{Defect, MethodResult};

use crate::support::Ui;

fn rect([x, y, width, height]: [f64; 4]) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// Has the platform show a node with this frame and need for space.
pub fn show(ui: &Ui, node: NodeId, frame: [f64; 4], [width, height]: [f64; 2]) {
    let observed = Observed {
        frame: rect(frame),
        window_frame: rect(frame),
        content_size: Size { width, height },
        focused: false,
    };
    ui.tamper.shows.borrow_mut().insert(node, observed);
}

fn types(issues: &[(String, Json)]) -> Vec<&str> {
    let types = issues.iter().map(|(_, issue)| issue["type"].as_str());
    types.map(Option::unwrap).collect()
}

/// A 200 x 100 column and in it one node, which the layout puts at the top
/// left with its natural size.
fn one(kind: WidgetKind, text: &str) -> (Ui, NodeId, NodeId) {
    let ui = Ui::new();
    let (window, column) = ui.window("main");
    for (property, pixels) in [(PropertyId::Width, 200.0), (PropertyId::Height, 100.0)] {
        ui.set(window, property, nativane_core::Length::px(pixels).unwrap());
    }
    let node = ui.add(column, kind, "", text);
    ui.headless.run().unwrap();
    (ui, column, node)
}

#[test]
fn text_clipped() {
    for (content, expected) in [
        ([56.0, 24.0], None),
        ([57.0, 25.0], None),
        ([57.1, 24.0], Some([57.1, 24.0])),
        ([56.0, 25.1], Some([56.0, 25.1])),
        ([80.0, 40.0], Some([80.0, 40.0])),
    ] {
        let (ui, _, button) = one(WidgetKind::Button, "Hello");
        show(&ui, button, [0.0, 0.0, 56.0, 24.0], content);
        let issue = expected.map(|[width, height]| {
            let issue = json!({
                "type": "text_clipped", "required_width": width, "required_height": height,
                "actual_width": 56, "actual_height": 24
            });
            ("main/column[0]/button[0]".to_string(), normal(issue))
        });
        assert_eq!(ui.issues(), Vec::from_iter(issue), "{content:?}");
    }
}

/// Its options are not nodes, so the group says it for them. What a platform
/// does with them is its own, so no scenario for all of them has this case.
#[test]
fn a_radio_group_narrower_than_an_option_is_clipped() {
    let (ui, column, _) = one(WidgetKind::Label, "");
    let group = ui.add(column, WidgetKind::RadioGroup, "", "");
    let options: nativane_core::Strings = ["A long option"].into_iter().collect();
    ui.set(group, PropertyId::Options, options);
    ui.set(group, PropertyId::AccessibleLabel, "Sides");
    ui.headless.run().unwrap();
    assert_eq!(types(&ui.issues()), Vec::<&str>::new());
    ui.set(
        group,
        PropertyId::Width,
        nativane_core::Length::px(40.0).unwrap(),
    );
    ui.headless.run().unwrap();
    assert_eq!(types(&ui.issues()), ["text_clipped"]);
}

/// The file is fine then, so it is not the place to look.
#[test]
fn a_picture_without_memory_for_it_is_told_apart() {
    const PNG: &[u8] = include_bytes!("../../../nativane-conformance/pictures/quarters.png");
    let (ui, column, _) = one(WidgetKind::Label, "");
    let image = ui.add(column, WidgetKind::Image, "", "");
    ui.set(image, PropertyId::Data, Bytes::from(PNG));
    for (error, expected) in [
        (
            ImageFileError::Content,
            "The Image shows nothing, as what follows its header cannot be decoded: give it the \
             bytes of a PNG or JPEG file as `data`, or no `data`.",
        ),
        (
            ImageFileError::Memory,
            "The Image shows nothing, as there is not enough memory for its picture: give a \
             smaller picture, or show fewer large ones at once.",
        ),
    ] {
        ui.tamper.decode_error.set(Some(error));
        ui.headless.run().unwrap();
        let Ok(MethodResult::Issues(found)) = ui.call("issues", "{}") else {
            panic!("no issues");
        };
        let messages = found.issues.into_iter().map(|found| found.issue.message);
        assert_eq!(messages.collect::<Vec<_>>(), [expected]);
    }
}

/// A text that wraps can do with the width of its longest word, which says
/// nothing about what to change if the text is only too high.
#[test]
fn the_message_about_a_clipped_text_names_what_helps() {
    for (content, expected) in [
        (
            [64.0, 35.0],
            "At its width of 280 the text needs a height of 35 but the Label is only 20 high: \
             make it at least 35 high or shorten the text.",
        ),
        (
            [300.0, 20.0],
            "The text needs a width of 300 but the Label is only 280 wide: make it at least 300 \
             wide or shorten the text.",
        ),
        (
            [300.0, 35.0],
            "The text needs 300 x 35 but the Label is 280 x 20: make it at least 300 wide and 35 \
             high, or shorten the text.",
        ),
    ] {
        let (ui, _, label) = one(WidgetKind::Label, "Hello");
        show(&ui, label, [0.0, 0.0, 280.0, 20.0], content);
        let Ok(MethodResult::Issues(issues)) = ui.call("issues", "{}") else {
            panic!("no issues");
        };
        let clipped = issues.issues.iter().map(|found| &found.issue);
        let clipped = clipped.filter(|issue| matches!(issue.defect, Defect::TextClipped { .. }));
        let messages: Vec<_> = clipped.map(|issue| issue.message.as_str()).collect();
        assert_eq!(messages, [expected]);
    }
}

/// Numbers as the protocol writes them: 80 and not 80.0.
fn normal(mut json: Json) -> Json {
    for value in json.as_object_mut().unwrap().values_mut() {
        if let Some(number) = value.as_f64().filter(|number| number.fract() == 0.0) {
            *value = json!(number as i64);
        }
    }
    json
}

/// A Grid is in the tree under its kind, and what sticks out of it is reported
/// as of any container.
#[test]
fn a_grid_and_what_sticks_out_of_it() {
    let (ui, _, grid) = one(WidgetKind::Grid, "");
    ui.set(grid, PropertyId::Columns, 2.0);
    let label = ui.add(grid, WidgetKind::Label, "", "Hello");
    ui.headless.run().unwrap();
    show(&ui, grid, [0.0, 0.0, 40.0, 16.0], [40.0, 16.0]);
    show(&ui, label, [2.0, 0.0, 40.0, 16.0], [40.0, 16.0]);
    let mut issues = ui.issues();
    issues.retain(|(_, issue)| issue["type"] != "frame_mismatch");
    let issue = json!({ "type": "overflow", "side": "right", "amount": 2.0, "children": 1 });
    let path = "main/column[0]/grid[0]/label[0]".to_string();
    assert_eq!(issues, [(path, normal(issue))]);
    let tree = ui.answer("tree", "{}").response.to_json();
    let tree: Json = serde_json::from_str(&tree).unwrap();
    let node = &tree["result"]["roots"][0]["children"][0]["children"][0];
    assert_eq!(node["path"], "main/column[0]/grid[0]", "{tree}");
    assert_eq!(node["kind"], "Grid");
    assert_eq!(node["properties"]["columns"], 2.0, "{node}");
}

#[test]
fn overflow() {
    for (frame, side, amount) in [
        ([-1.0, -1.0, 40.0, 16.0], "", 0.0),
        ([161.0, 85.0, 40.0, 16.0], "", 0.0),
        ([-1.5, 0.0, 40.0, 16.0], "left", 1.5),
        ([0.0, -20.0, 40.0, 16.0], "top", 20.0),
        ([162.0, 0.0, 40.0, 16.0], "right", 2.0),
        ([0.0, 85.25, 40.0, 16.0], "bottom", 1.25),
    ] {
        let (ui, _, label) = one(WidgetKind::Label, "Hello");
        show(&ui, label, frame, [40.0, 16.0]);
        let mut issues = ui.issues();
        issues.retain(|(_, issue)| issue["type"] != "frame_mismatch");
        let expected = (!side.is_empty()).then(|| {
            let issue =
                json!({ "type": "overflow", "side": side, "amount": amount, "children": 1 });
            ("main/column[0]/label[0]".to_string(), normal(issue))
        });
        assert_eq!(issues, Vec::from_iter(expected), "{frame:?}");
    }
}

/// Only what `zero_size` reports is left out of `overflow`: a container that
/// is thinner than a pixel can still stick out.
#[test]
fn overflow_of_a_node_without_area() {
    for (kind, text, is_overflow) in [
        (WidgetKind::Column, "", true),
        (WidgetKind::Label, " ", true),
        // Reported as `zero_size`.
        (WidgetKind::Label, "a", false),
        (WidgetKind::Button, "a", false),
    ] {
        // Less than a pixel wide, and less than a pixel high.
        for frame in [[0.0, 0.0, 0.5, 150.0], [0.0, 150.0, 40.0, 0.0]] {
            let (ui, _, node) = one(kind, text);
            show(&ui, node, frame, [8.0, 16.0]);
            let issues = ui.issues();
            let types = types(&issues);
            assert_eq!(
                types.contains(&"overflow"),
                is_overflow,
                "{kind:?} {frame:?}"
            );
        }
    }
}

#[test]
fn zero_size() {
    for (kind, text, size, is_issue) in [
        (WidgetKind::Label, "a", [1.0, 1.0], false),
        (WidgetKind::Label, "a", [0.9, 16.0], true),
        (WidgetKind::Label, "a", [8.0, 0.0], true),
        (WidgetKind::Label, "  ", [0.0, 0.0], false),
        (WidgetKind::Button, "a", [0.0, 24.0], true),
        (WidgetKind::NativeHost, "", [0.0, 32.0], true),
        (WidgetKind::Column, "", [0.0, 0.0], false),
    ] {
        let (ui, _, node) = one(kind, text);
        show(&ui, node, [0.0, 0.0, size[0], size[1]], [8.0, 16.0]);
        let issues = ui.issues();
        let types = types(&issues);
        assert_eq!(types.contains(&"zero_size"), is_issue, "{kind:?} {size:?}");
        // Not the same defect twice.
        assert!(!is_issue || !types.contains(&"text_clipped"));
    }
}

/// A host that nothing was attached to, and one whose widget has no size.
#[test]
fn a_native_host_says_why_nothing_is_seen() {
    let (ui, _, host) = one(WidgetKind::NativeHost, "");
    let message = || {
        let Ok(MethodResult::Issues(found)) = ui.call("issues", "{}") else {
            panic!("no issues");
        };
        let messages = found.issues.into_iter().map(|found| found.issue.message);
        messages.collect::<Vec<_>>().join(" ")
    };
    assert!(message().starts_with("Nothing is attached to the NativeHost"));

    let content = |width, height| StandIn {
        type_name: "Map".into(),
        min_width: 0.0,
        natural: Size { width, height },
        takes_focus: false,
    };
    ui.headless.attach(host, content(0.0, 0.0)).unwrap();
    assert!(message().starts_with("The NativeHost is shown but only 0 x 0 in size"));
    ui.headless.attach(host, content(40.0, 30.0)).unwrap();
    assert_eq!(message(), "");

    ui.headless.detach(host).unwrap();
    assert!(message().starts_with("Nothing is attached"));
    // What is hidden need not show anything.
    ui.set(host, PropertyId::Visible, false);
    assert_eq!(message(), "");
}

#[test]
fn missing_accessible_name() {
    for (kind, property, text, is_issue) in [
        (WidgetKind::Button, PropertyId::Text, "Save", false),
        (WidgetKind::Button, PropertyId::Text, " ", true),
        (
            WidgetKind::Button,
            PropertyId::AccessibleLabel,
            "Save",
            false,
        ),
        (WidgetKind::Checkbox, PropertyId::Text, "", true),
        (WidgetKind::Toggle, PropertyId::Text, "", true),
        (WidgetKind::Toggle, PropertyId::Text, "Dark mode", false),
        (
            WidgetKind::Separator,
            PropertyId::AccessibleLabel,
            "",
            false,
        ),
        (WidgetKind::TextInput, PropertyId::Placeholder, "Name", true),
        (WidgetKind::TextInput, PropertyId::Value, "Ada", true),
        (
            WidgetKind::TextInput,
            PropertyId::AccessibleLabel,
            "Name",
            false,
        ),
        (WidgetKind::TextArea, PropertyId::Value, "Ada", true),
        (
            WidgetKind::TextArea,
            PropertyId::AccessibleLabel,
            "Notes",
            false,
        ),
        (WidgetKind::Label, PropertyId::Text, "", false),
        (WidgetKind::Column, PropertyId::AccessibleLabel, "", false),
    ] {
        let (ui, _, node) = one(kind, "");
        ui.set(node, property, text);
        let issues = ui.issues();
        let expected: &[_] = if is_issue {
            &["missing_accessible_name"]
        } else {
            &[]
        };
        assert_eq!(types(&issues), expected, "{kind:?} {property:?}");
    }
}

#[test]
fn a_label_that_names_a_control_is_a_name_unless_it_says_nothing() {
    let (ui, _, input) = one(WidgetKind::TextInput, "");
    let column = ui.app.parent(input).unwrap().unwrap();
    let label = ui.add(column, WidgetKind::Label, "of", "City");
    ui.set(label, PropertyId::Names, input);
    assert!(types(&ui.issues()).is_empty());
    ui.set(label, PropertyId::Text, " ");
    assert_eq!(types(&ui.issues()), ["missing_accessible_name"]);
    ui.set(label, PropertyId::AccessibleLabel, "City");
    assert!(types(&ui.issues()).is_empty());
}

#[test]
fn frame_mismatch() {
    for (frame, is_issue) in [
        ([1.0, 1.0, 41.0, 15.0], false),
        ([1.1, 0.0, 40.0, 16.0], true),
        ([0.0, 1.1, 40.0, 16.0], true),
        ([0.0, 0.0, 41.1, 16.0], true),
        ([0.0, 0.0, 40.0, 17.1], true),
    ] {
        let (ui, _, label) = one(WidgetKind::Label, "Hello");
        show(&ui, label, frame, [40.0, 16.0]);
        let expected = is_issue.then(|| {
            let actual = frame.map(|number| normal(json!({ "": number }))[""].clone());
            let issue =
                json!({ "type": "frame_mismatch", "expected": [0, 0, 40, 16], "actual": actual });
            ("main/column[0]/label[0]".to_string(), issue)
        });
        assert_eq!(ui.issues(), Vec::from_iter(expected), "{frame:?}");
    }
}

#[test]
fn duplicate_id() {
    let (ui, column, _) = one(WidgetKind::Label, "Hello");
    let hidden = ui.add(column, WidgetKind::Label, "twin", "a");
    assert_eq!(ui.issues(), []);
    ui.set(hidden, PropertyId::Visible, false);
    let shown = ui.add(column, WidgetKind::Label, "twin", "b");
    let paths = ["main/column[0]/label[1]", "main/column[0]/label[2]"];
    // Once, at the first node that is shown.
    let issue = json!({ "type": "duplicate_id", "paths": paths });
    assert_eq!(ui.issues(), [(paths[1].to_string(), issue)]);
    ui.set(shown, PropertyId::Visible, false);
    assert_eq!(ui.issues(), []);
}

/// Its tab is on the screen, whichever page is shown.
#[test]
fn a_tab_without_a_name_is_reported_and_what_is_on_a_hidden_page_is_not() {
    let ui = Ui::new();
    let (_, column) = ui.window("main");
    let tabs = ui.add(column, WidgetKind::Tabs, "tabs", "");
    let shown = ui.add(tabs, WidgetKind::Tab, "shown", "One");
    let hidden = ui.add(tabs, WidgetKind::Tab, "hidden", "");
    ui.add(shown, WidgetKind::Label, "", "text");
    ui.add(hidden, WidgetKind::TextInput, "input", "");
    let nameless = |path: &str| {
        let issue = json!({ "type": "missing_accessible_name" });
        (path.to_owned(), issue)
    };
    assert_eq!(ui.issues(), [nameless("main/column[0]/tabs[0]/tab[1]")]);
    ui.set(hidden, PropertyId::Key, "hidden");
    assert_eq!(ui.issues(), [nameless("main/column[0]/tabs[0]/tab[1]")]);
    ui.set(hidden, PropertyId::AccessibleLabel, "Two");
    assert_eq!(ui.issues(), []);
    ui.set(tabs, PropertyId::Value, "hidden");
    assert_eq!(
        ui.issues(),
        [nameless("main/column[0]/tabs[0]/tab[1]/text_input[0]")]
    );
}

#[test]
fn duplicate_shortcut_and_names_in_a_menu() {
    let ui = Ui::new();
    let (window, _) = ui.window("main");
    let (other, _) = ui.window("other");
    let item = |window, name| {
        let menu = ui.add(window, WidgetKind::Menu, "", "File");
        let item = ui.add(menu, WidgetKind::MenuItem, "", name);
        ui.set(item, PropertyId::Shortcut, "ctrl+s");
        item
    };
    let first = item(window, "Save");
    item(window, "Send");
    item(other, "Save");
    let paths = ["main/menu[0]/menu_item[0]", "main/menu[1]/menu_item[0]"];
    let issue = json!({ "type": "duplicate_shortcut", "paths": paths });
    assert_eq!(ui.issues(), [(paths[0].to_string(), issue)]);
    ui.set(first, PropertyId::Enabled, false);
    assert_eq!(ui.issues(), []);
    ui.set(first, PropertyId::Text, "");
    let nameless = json!({ "type": "missing_accessible_name" });
    assert_eq!(ui.issues(), [(paths[0].to_string(), nameless)]);
    let quit = Value::Enum(EnumValue::MenuRole(MenuRole::Quit));
    ui.set(first, PropertyId::Role, quit);
    assert_eq!(ui.issues(), []);
}

#[test]
fn a_context_menu_needs_no_text_and_its_shortcuts_may_be_those_of_the_bar() {
    let ui = Ui::new();
    let (window, column) = ui.window("main");
    let bar = ui.add(window, WidgetKind::Menu, "", "File");
    let menu = ui.app.create(WidgetKind::Menu).unwrap();
    ui.app.set_context_menu(column, Some(menu)).unwrap();
    for menu in [bar, menu, menu] {
        let item = ui.add(menu, WidgetKind::MenuItem, "", "Save");
        ui.set(item, PropertyId::Shortcut, "ctrl+s");
    }
    assert_eq!(ui.issues(), []);
    ui.add(menu, WidgetKind::Menu, "", "");
    let path = "main/column[0]/menu[0]/menu[0]".to_string();
    let nameless = json!({ "type": "missing_accessible_name" });
    assert_eq!(ui.issues(), [(path, nameless)]);
}

#[test]
fn a_real_layout_reports_a_defect_once_and_nothing_that_is_hidden() {
    // Five buttons of 24 in a column of 60, which is wrapped in another one.
    let (ui, column, _) = one(WidgetKind::Label, "");
    let outer = ui.add(column, WidgetKind::Column, "", "");
    let inner = ui.add(outer, WidgetKind::Column, "", "");
    ui.set(
        inner,
        PropertyId::Height,
        nativane_core::Length::px(60.0).unwrap(),
    );
    for text in ["a", "b", "c", "d", "e"] {
        ui.add(inner, WidgetKind::Button, "", text);
    }
    let last = "main/column[0]/column[0]/column[0]/button[4]";
    let issue = json!({ "type": "overflow", "side": "bottom", "amount": 60, "children": 3 });
    assert_eq!(ui.issues(), [(last.to_string(), issue)]);

    // One that is worth many: too low, clipped, nameless.
    let bad = ui.add(inner, WidgetKind::Checkbox, "", "");
    ui.set(
        bad,
        PropertyId::Height,
        nativane_core::Length::px(2.0).unwrap(),
    );
    assert_eq!(ui.issues().len(), 3);
    ui.set(outer, PropertyId::Visible, false);
    assert_eq!(ui.issues(), []);
}
