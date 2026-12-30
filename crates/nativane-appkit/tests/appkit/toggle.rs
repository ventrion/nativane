//! The switch of a Toggle and its text, and the line of a Separator.

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSControlStateValueOn, NSEventModifierFlags, NSEventType, NSSwitch,
    NSTextField, NSView,
};
use nativane_core::{Action, EventKind, NodeId, PropertyId, WidgetKind};
use objc2::rc::Retained;
use objc2_foundation::NSPoint;

use crate::input::outline;
use crate::support::{SPACE, Seen, Ui, handled, is_ink};

crate::tests![
    a_click_on_the_text_or_the_switch_and_the_space_bar_switch_it,
    the_text_is_at_the_left_and_the_switch_at_the_right_end,
    a_narrow_toggle_keeps_its_switch_at_the_right_end,
    a_toggle_in_a_column_with_a_name_keeps_its_own,
    a_separator_is_a_line_across_its_container,
    a_thick_separator_is_a_thin_line_in_the_middle_of_its_frame,
];

fn change(node: NodeId, is_on: bool) -> Seen {
    (node, EventKind::Change, Some(is_on.into()))
}

/// The text and the switch in the view of a Toggle.
fn parts(ui: &Ui, node: NodeId) -> (Retained<NSTextField>, Retained<NSSwitch>) {
    let parts = ui.view(node).subviews();
    let label = parts.objectAtIndex(0).downcast::<NSTextField>().unwrap();
    let switch = parts.objectAtIndex(1).downcast::<NSSwitch>().unwrap();
    (label, switch)
}

fn is_on(ui: &Ui, node: NodeId) -> bool {
    parts(ui, node).1.state() == NSControlStateValueOn
}

fn a_click_on_the_text_or_the_switch_and_the_space_bar_switch_it() {
    let ui = Ui::new();
    let toggle = ui.text(WidgetKind::Toggle, "Wi-Fi");
    ui.length(toggle, PropertyId::Width, 240.0);
    // Above it, where the clicks of `wait_for_mouse` are, and below it, so that it
    // is not at the edge of the window, is something that does nothing with them.
    let [above, below] = ["Settings", "Saved"].map(|text| ui.text(WidgetKind::Label, text));
    let (window, _) = ui.window(&[above, toggle, below]);
    ui.listen(toggle, EventKind::Change);
    ui.settle();
    ui.wait_for_mouse(window);
    let middle = ui.middle(toggle);
    // On the text, between it and the switch, and on the switch.
    for (from_middle, is_on_after) in [(-96.0, true), (0.0, false), (100.0, true)] {
        let place = NSPoint::new(middle.x + from_middle, middle.y);
        ui.mouse(window, NSEventType::LeftMouseDown, place);
        ui.mouse(window, NSEventType::LeftMouseUp, place);
        assert_eq!(ui.events(1), [change(toggle, is_on_after)], "{from_middle}");
        assert_eq!(is_on(&ui, toggle), is_on_after);
    }
    handled(ui.app.focus(toggle));
    ui.settle();
    assert!(ui.is_focused(toggle));
    ui.press(window, NSEventModifierFlags::empty(), SPACE);
    assert_eq!(ui.events(1), [change(toggle, false)]);
    for action in [Action::Toggle, Action::Click] {
        ui.app.perform(toggle, &action).unwrap();
        ui.settle();
    }
    assert_eq!(ui.events(2), [change(toggle, true), change(toggle, false)]);
    // Not by the application.
    ui.set(toggle, PropertyId::Checked, true);
    ui.settle();
    assert!(is_on(&ui, toggle));
    assert_eq!(ui.take_events(), []);
    // Nor by a click while it is disabled.
    ui.set(toggle, PropertyId::Enabled, false);
    ui.settle();
    let place = NSPoint::new(middle.x - 96.0, middle.y);
    ui.mouse(window, NSEventType::LeftMouseDown, place);
    ui.mouse(window, NSEventType::LeftMouseUp, place);
    ui.pass();
    ui.settle();
    assert!(is_on(&ui, toggle));
    assert_eq!(ui.take_events(), []);
}

fn the_text_is_at_the_left_and_the_switch_at_the_right_end() {
    let ui = Ui::new();
    let natural = ui.text(WidgetKind::Toggle, "Wi-Fi");
    let wide = ui.text(WidgetKind::Toggle, "Wi-Fi");
    let bare = ui.node(WidgetKind::Toggle, &[]);
    ui.length(wide, PropertyId::Width, 240.0);
    let (_, column) = ui.window(&[natural, wide, bare]);
    ui.set(column, PropertyId::Align, nativane_core::Align::Start);
    ui.settle();
    let (label, switch) = parts(&ui, wide);
    let area = |view: &NSView| view.alignmentRectForFrame(view.frame());
    let (text, mark) = (area(&label), area(&switch));
    assert_eq!(text.origin.x, 0.0);
    assert_eq!(mark.origin.x + mark.size.width, 240.0);
    assert!(text.size.width < mark.origin.x);
    let [natural_frame, bare_frame] = [natural, bare].map(|node| ui.observe(node).frame);
    assert_eq!(bare_frame.width, mark.size.width.ceil());
    let expected = text.size.width + 8.0 + mark.size.width;
    assert!(
        (natural_frame.width - expected).abs() <= 1.0,
        "{natural_frame:?}"
    );
    // Its name for a screen reader is its text.
    let name = switch.accessibilityLabel().map(|name| name.to_string());
    assert_eq!(name.as_deref(), Some("Wi-Fi"));
    // Something is drawn at the left and at the right end.
    let picture = ui.picture(wide);
    let width = picture[0].len();
    let background = picture[0][width / 2];
    let has_ink = |columns: std::ops::Range<usize>| {
        let mut rows = picture.iter();
        rows.any(|row| row[columns.clone()].iter().any(|p| is_ink(*p, background)))
    };
    assert!(has_ink(0..width / 5) && has_ink(width - width / 8..width));
}

fn a_narrow_toggle_keeps_its_switch_at_the_right_end() {
    let ui = Ui::new();
    let toggle = ui.text(
        WidgetKind::Toggle,
        "A setting with a name that has no room here",
    );
    ui.length(toggle, PropertyId::Width, 150.0);
    let (_, column) = ui.window(&[toggle]);
    ui.set(column, PropertyId::Align, nativane_core::Align::Start);
    ui.settle();
    assert_eq!(ui.observe(toggle).frame.width, 150.0);
    let (label, switch) = parts(&ui, toggle);
    let area = |view: &NSView| view.alignmentRectForFrame(view.frame());
    let (text, mark) = (area(&label), area(&switch));
    assert_eq!(text.origin.x, 0.0);
    assert_eq!(mark.origin.x + mark.size.width, 150.0);
    // It is cut off before the switch.
    assert!(text.size.width <= mark.origin.x - 8.0, "{text:?}, {mark:?}");
}

fn a_toggle_in_a_column_with_a_name_keeps_its_own() {
    let ui = Ui::new();
    let toggle = ui.text(WidgetKind::Toggle, "Wi-Fi");
    let (window, column) = ui.window(&[toggle]);
    ui.set(column, PropertyId::AccessibleLabel, "Network");
    ui.settle();
    let content = ui.native(window).contentView().unwrap();
    assert_eq!(outline(&content), "(Network(Wi-Fi))");
    ui.set(toggle, PropertyId::AccessibleLabel, "Wireless");
    ui.settle();
    assert_eq!(outline(&content), "(Network(Wireless))");
    ui.set(toggle, PropertyId::AccessibleLabel, "");
    ui.settle();
    assert_eq!(outline(&content), "(Network(Wi-Fi))");
}

fn a_thick_separator_is_a_thin_line_in_the_middle_of_its_frame() {
    let ui = Ui::new();
    let flat = ui.node(WidgetKind::Separator, &[]);
    let upright = ui.node(WidgetKind::Separator, &[]);
    ui.length(flat, PropertyId::Height, 21.0);
    ui.length(upright, PropertyId::Width, 41.0);
    let row = ui.app.create(WidgetKind::Row).unwrap();
    ui.length(row, PropertyId::Height, 16.0);
    ui.app.append(row, upright).unwrap();
    // Below a Label, as a picture of the top of a window has the line under its
    // title bar.
    ui.window(&[ui.text(WidgetKind::Label, "Above"), flat, row]);
    ui.settle();
    assert_eq!(ui.observe(flat).frame.height, 21.0);
    assert_eq!(ui.observe(upright).frame.width, 41.0);
    // Each is one line of the natural thickness, in the middle of its frame.
    let area = |node: NodeId| {
        let view = ui.view(node);
        view.alignmentRectForFrame(view.frame())
    };
    assert_eq!(area(upright).size.width, 1.0);
    assert_eq!(area(upright).size.height, 16.0);
    assert_eq!(area(flat).size.height, 1.0);
    // And what is seen is there, not at an edge of the frame.
    for (node, is_upright) in [(flat, false), (upright, true)] {
        let picture = ui.picture(node);
        let background = picture[0][0];
        let (across, along) = match is_upright {
            true => (picture[0].len(), picture.len()),
            false => (picture.len(), picture[0].len()),
        };
        let pixel = |at: usize, on: usize| match is_upright {
            true => picture[on][at],
            false => picture[at][on],
        };
        let drawn: Vec<usize> = (0..across)
            .filter(|&at| (0..along).any(|on| pixel(at, on) != background))
            .collect();
        let middle = across / 2;
        // One point, which may be two pixels and soften those beside it.
        let is_in_middle = |at: &usize| at.abs_diff(middle) <= 3;
        assert!(
            !drawn.is_empty() && drawn.iter().all(is_in_middle),
            "{drawn:?} of {across}, upright: {is_upright}"
        );
    }
}

fn a_separator_is_a_line_across_its_container() {
    let ui = Ui::new();
    let flat = ui.node(WidgetKind::Separator, &[]);
    let upright = ui.node(WidgetKind::Separator, &[]);
    let row = ui.app.create(WidgetKind::Row).unwrap();
    ui.length(row, PropertyId::Height, 40.0);
    ui.app
        .append(row, ui.text(WidgetKind::Label, "Left"))
        .unwrap();
    ui.app.append(row, upright).unwrap();
    let (_, column) = ui.window(&[flat, row]);
    ui.settle();
    let [across, down] = [flat, upright].map(|node| ui.observe(node).frame);
    assert_eq!(across.width, ui.observe(column).frame.width);
    assert_eq!((across.height, down.width, down.height), (1.0, 1.0, 40.0));
    let focus = ui.app.perform(flat, &Action::Focus);
    assert!(focus.is_err(), "{focus:?}");
    // Each is drawn, as one line along its frame.
    let window = ui.picture(column);
    let background = window[window.len() - 1][0];
    for (node, is_upright) in [(flat, false), (upright, true)] {
        let picture = ui.picture(node);
        let pixels = picture.iter().flatten();
        let drawn = pixels.filter(|pixel| **pixel != background).count();
        let along = if is_upright {
            picture.len()
        } else {
            picture[0].len()
        };
        assert!(
            drawn > along / 2,
            "{drawn} of {along}, upright: {is_upright}"
        );
    }
    // Moved to the Column it lies flat again.
    ui.app.append(column, upright).unwrap();
    ui.settle();
    let now = ui.observe(upright).frame;
    assert_eq!((now.width, now.height), (across.width, 1.0));
}
