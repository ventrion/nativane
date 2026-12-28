//! The size and the focus of a RadioGroup without a screen.

use nativane_core::{Action, ActionError, NodeId, PropertyId, Strings, Value, WidgetKind};

use crate::support::{Ui, px};

fn list(texts: &[&str]) -> Value {
    texts.iter().copied().collect::<Strings>().into()
}

fn group(ui: &Ui, options: &[&str]) -> (NodeId, NodeId) {
    let window = ui.window(300.0, 200.0);
    let column = ui.add(window, WidgetKind::Column, &[]);
    let set = [(PropertyId::Options, list(options))];
    let group = ui.add(column, WidgetKind::RadioGroup, &set);
    ui.run();
    (window, group)
}

fn focus(ui: &Ui, node: NodeId) -> Result<(), ActionError> {
    let done = ui.app.perform(node, &Action::Focus);
    ui.run();
    done
}

fn is_focused(ui: &Ui, node: NodeId) -> bool {
    ui.headless.control(node).unwrap().focused
}

#[test]
fn it_is_as_wide_as_the_widest_option_and_as_high_as_all() {
    let ui = Ui::new();
    let (_, group) = group(&ui, &["One", "Both sides", "No"]);
    // A box of 16, 8 of space and ten characters; three lines of 16 and 4 between them.
    assert_eq!(ui.size(group), [104.0, 56.0]);
    ui.set(group, PropertyId::Options, list(&[]));
    ui.run();
    assert_eq!(ui.size(group), [0.0, 0.0]);
}

#[test]
fn a_group_without_options_takes_no_focus() {
    let ui = Ui::new();
    let (_, empty) = group(&ui, &[]);
    let refused = focus(&ui, empty);
    assert!(
        matches!(refused, Err(ActionError::Failed(_))),
        "{refused:?}"
    );
    assert!(!is_focused(&ui, empty));

    ui.set(empty, PropertyId::Options, list(&["One", "Both"]));
    ui.run();
    focus(&ui, empty).unwrap();
    assert!(is_focused(&ui, empty));
    // Other options leave it in the group, none take it out.
    ui.set(empty, PropertyId::Options, list(&["Three"]));
    ui.run();
    assert!(is_focused(&ui, empty));
    ui.set(empty, PropertyId::Options, list(&[]));
    ui.run();
    assert!(!is_focused(&ui, empty));
}

#[test]
fn a_dialog_passes_over_a_group_without_options() {
    for options in [&[][..], &["One"]] {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.run();
        let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
        let column = ui.add(dialog, WidgetKind::Column, &[]);
        let set = [(PropertyId::Options, list(options))];
        let group = ui.add(column, WidgetKind::RadioGroup, &set);
        let width = [(PropertyId::Width, px(80.0).into())];
        let input = ui.add(column, WidgetKind::TextInput, &width);
        ui.app.open(dialog, window).unwrap();
        ui.run();
        assert_eq!(is_focused(&ui, group), !options.is_empty());
        assert_eq!(is_focused(&ui, input), options.is_empty());
    }
}
