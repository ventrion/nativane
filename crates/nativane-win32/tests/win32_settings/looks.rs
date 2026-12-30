//! The tests of looks.rs that change a setting of the session.

use crate::common::looks::{contrast, luminance};
use crate::support::Ui;
use nativane_core::{PropertyId, WidgetKind};

/// What the backend draws itself where Windows has no colours for dark mode.
#[test]
fn texts_and_marks_can_be_seen_in_dark_mode() {
    let ui = Ui::dark();
    let text = "Some words";
    let hint = ui.node(
        WidgetKind::TextInput,
        &[(PropertyId::Placeholder, text.into())],
    );
    let written = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, text.into())]);
    let locked = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, text.into())]);
    ui.set(locked, PropertyId::Enabled, false);
    let [unchecked, checked, disabled] = [(); 3].map(|()| ui.text(WidgetKind::Checkbox, text));
    ui.set(checked, PropertyId::Checked, true);
    ui.set(disabled, PropertyId::Enabled, false);
    let nodes = [hint, written, locked, unchecked, checked, disabled];
    for node in nodes {
        ui.length(node, PropertyId::Width, 160.0);
    }
    ui.window(&nodes);
    ui.settle();
    let inputs = [
        ("placeholder", hint),
        ("text", written),
        ("disabled text", locked),
    ];
    let boxes = [("checkbox", unchecked), ("disabled checkbox", disabled)];
    // The text of a checkbox is beside its box.
    let all = inputs.iter().map(|case| (case, 3));
    let all = all.chain(boxes.iter().map(|case| (case, 20)));
    let mut hard_to_read = Vec::new();
    for ((name, node), from) in all {
        let picture = ui.picture(*node);
        let (ground, ratio) = contrast(&picture, from..picture[0].len() - 3);
        if luminance(ground) > 0.1 || ratio < 3.0 {
            hard_to_read.push(format!("{name}: {ratio:.2} on {ground:?}"));
        }
    }
    assert!(hard_to_read.is_empty(), "{hard_to_read:?}");
    let mark = |node| {
        let picture = ui.picture(node);
        let rows = picture.into_iter().map(|row| row[..16].to_vec());
        rows.collect::<Vec<_>>()
    };
    let (empty, full) = (mark(unchecked), mark(checked));
    let pairs = empty.iter().flatten().zip(full.iter().flatten());
    let differing = pairs.filter(|(one, other)| one != other).count();
    assert!(differing > 20, "only {differing} pixels differ");
}
