//! The slider of a Slider and the bar of a ProgressBar.

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSEventModifierFlags, NSEventType, NSProgressIndicator, NSSlider,
};
use nativane_core::{Action, ActionError, EventKind, NodeId, PropertyId, Value, WidgetKind};
use objc2::rc::Retained;
use objc2_foundation::{NSNumber, NSPoint, NSString};

use crate::support::{Key, Seen, Ui, handled};

crate::tests![
    the_keys_move_a_slider_by_steps_by_tenths_and_to_its_limits,
    a_slider_goes_by_its_step_and_to_a_maximum_between_two_steps,
    dragging_the_knob_reports_each_value_it_passes,
    a_value_outside_the_limits_is_shown_as_the_nearest_and_not_reported,
    set_value_takes_a_number_to_the_next_step_and_refuses_one_outside,
    a_screen_reader_has_the_name_and_value_of_a_slider_and_moves_it,
    a_progress_bar_shows_its_part_or_that_it_goes_on,
    both_are_160_wide_and_keep_the_frame_they_are_given,
];

// The characters and codes of the keys that AppKit has.
const LEFT: Key = Key("\u{f702}", 123);
const RIGHT: Key = Key("\u{f703}", 124);
const DOWN: Key = Key("\u{f701}", 125);
const UP: Key = Key("\u{f700}", 126);
const HOME: Key = Key("\u{f729}", 115);
const END: Key = Key("\u{f72b}", 119);
const PAGE_UP: Key = Key("\u{f72c}", 116);
const PAGE_DOWN: Key = Key("\u{f72d}", 121);

fn changes(node: NodeId, values: &[f64]) -> Vec<Seen> {
    let change = |value: &f64| (node, EventKind::Change, Some(Value::F64(*value)));
    values.iter().map(change).collect()
}

fn values(events: &[Seen]) -> Vec<f64> {
    let value = |(_, _, value): &Seen| match value {
        Some(Value::F64(value)) => *value,
        other => panic!("no number: {other:?}"),
    };
    events.iter().map(value).collect()
}

fn view(ui: &Ui, node: NodeId) -> Retained<NSSlider> {
    ui.view(node).downcast::<NSSlider>().unwrap()
}

/// A shown Slider of this width, with something above and below it.
fn slider(ui: &Ui, width: f64) -> (NodeId, NodeId) {
    let slider = ui.node(WidgetKind::Slider, &[]);
    ui.length(slider, PropertyId::Width, width);
    let [above, below] = ["Volume", "Saved"].map(|text| ui.text(WidgetKind::Label, text));
    let (window, _) = ui.window(&[above, slider, below]);
    ui.listen(slider, EventKind::Change);
    ui.settle();
    (slider, window)
}

fn press(ui: &Ui, window: NodeId, key: Key) {
    ui.press(window, NSEventModifierFlags::empty(), key);
}

fn the_keys_move_a_slider_by_steps_by_tenths_and_to_its_limits() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    ui.set(node, PropertyId::Number, 30.0);
    handled(ui.app.focus(node));
    ui.settle();
    assert!(ui.is_focused(node));
    let keys = [
        RIGHT, UP, LEFT, DOWN, PAGE_UP, PAGE_DOWN, END, RIGHT, HOME, PAGE_DOWN,
    ];
    for key in keys {
        press(&ui, window, key);
    }
    let expected = [31.0, 32.0, 31.0, 30.0, 40.0, 30.0, 100.0, 0.0];
    assert_eq!(ui.events(expected.len()), changes(node, &expected));
    assert_eq!(view(&ui, node).doubleValue(), 0.0);
}

fn a_slider_goes_by_its_step_and_to_a_maximum_between_two_steps() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    ui.set(node, PropertyId::Step, 0.3);
    ui.set(node, PropertyId::Maximum, 1.0);
    handled(ui.app.focus(node));
    ui.settle();
    for key in [RIGHT, RIGHT, RIGHT, RIGHT, LEFT] {
        press(&ui, window, key);
    }
    let expected = [0.3, 0.6, 0.9, 1.0, 0.9];
    assert_eq!(ui.events(expected.len()), changes(node, &expected));
}

fn dragging_the_knob_reports_each_value_it_passes() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    ui.wait_for_mouse(window);
    let middle = ui.middle(node);
    let at = |from_middle: f64| NSPoint::new(middle.x + from_middle, middle.y);
    let value = || view(&ui, node).doubleValue();
    // On the knob at the left end.
    ui.mouse(window, NSEventType::LeftMouseDown, at(-92.0));
    for (from_middle, at_least, at_most) in [
        (-50.0, 15.0, 30.0),
        (0.0, 45.0, 55.0),
        (120.0, 100.0, 100.0),
    ] {
        ui.drag(window, at(from_middle));
        ui.wait_for("the knob", || (at_least..=at_most).contains(&value()));
    }
    ui.drag(window, at(0.0));
    ui.wait_for("the knob comes back", || (45.0..=55.0).contains(&value()));
    ui.mouse(window, NSEventType::LeftMouseUp, at(0.0));
    ui.settle();
    let seen = values(&ui.take_events());
    let top = seen.iter().position(|value| *value == 100.0);
    let top = top.unwrap_or_else(|| panic!("never at the end: {seen:?}"));
    assert!(top >= 2, "{seen:?}");
    assert!(seen[..=top].is_sorted(), "{seen:?}");
    assert!(seen[top..].iter().rev().is_sorted(), "{seen:?}");
    // Each a step, and none twice in a row.
    assert!(seen.iter().all(|value| value.fract() == 0.0), "{seen:?}");
    assert!(seen.windows(2).all(|pair| pair[0] != pair[1]), "{seen:?}");
    assert_eq!(Some(&value()), seen.last());
    assert_eq!(ui.value(node, PropertyId::Number), Value::F64(value()));
}

fn a_value_outside_the_limits_is_shown_as_the_nearest_and_not_reported() {
    let ui = Ui::new();
    let (node, window) = slider(&ui, 200.0);
    handled(ui.app.focus(node));
    ui.set(node, PropertyId::Number, 250.0);
    ui.settle();
    assert_eq!(view(&ui, node).doubleValue(), 100.0);
    ui.set(node, PropertyId::Maximum, 300.0);
    ui.settle();
    assert_eq!(view(&ui, node).doubleValue(), 250.0);
    ui.set(node, PropertyId::Minimum, 400.0);
    ui.settle();
    assert_eq!(view(&ui, node).doubleValue(), 400.0);
    press(&ui, window, RIGHT);
    press(&ui, window, LEFT);
    ui.pass();
    assert_eq!(ui.take_events(), []);
    assert_eq!(ui.value(node, PropertyId::Number), Value::F64(250.0));
}

fn set_value_takes_a_number_to_the_next_step_and_refuses_one_outside() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 200.0);
    let choose = |value: f64| ui.app.perform(node, &Action::SetValue(Value::F64(value)));
    choose(41.6).unwrap();
    assert_eq!(ui.events(1), changes(node, &[42.0]));
    assert_eq!(view(&ui, node).doubleValue(), 42.0);
    choose(42.0).unwrap();
    assert!(matches!(choose(101.0), Err(ActionError::Failed(_))));
    ui.set(node, PropertyId::Enabled, false);
    ui.settle();
    assert!(choose(1.0).is_err());
    ui.pass();
    assert_eq!(ui.take_events(), []);
}

fn a_screen_reader_has_the_name_and_value_of_a_slider_and_moves_it() {
    let ui = Ui::new();
    let (node, _) = slider(&ui, 200.0);
    ui.set(node, PropertyId::AccessibleLabel, "Volume");
    ui.set(node, PropertyId::Number, 30.0);
    ui.settle();
    let cell = view(&ui, node).cell().unwrap();
    let name = cell.accessibilityLabel().map(|name| name.to_string());
    assert_eq!(name.as_deref(), Some("Volume"));
    let value = cell.accessibilityValue();
    let value = value.and_then(|value| value.downcast::<NSNumber>().ok());
    assert_eq!(value.map(|value| value.doubleValue()), Some(30.0));
    // AppKit answers `false` also where it has moved the slider.
    cell.accessibilityPerformIncrement();
    assert_eq!(ui.events(1), changes(node, &[31.0]));
    cell.accessibilityPerformDecrement();
    assert_eq!(ui.events(1), changes(node, &[30.0]));
}

fn a_progress_bar_shows_its_part_or_that_it_goes_on() {
    let ui = Ui::new();
    let bar = ui.node(
        WidgetKind::ProgressBar,
        &[(PropertyId::Number, Value::F64(60.0))],
    );
    ui.set(bar, PropertyId::AccessibleLabel, "Done");
    ui.window(&[bar]);
    ui.settle();
    let view = ui.view(bar).downcast::<NSProgressIndicator>().unwrap();
    assert!(!view.isIndeterminate());
    assert_eq!(view.doubleValue(), 0.6);
    let name = view.accessibilityLabel().map(|name| name.to_string());
    assert_eq!(name, Some(NSString::from_str("Done").to_string()));
    ui.set(bar, PropertyId::Maximum, 30.0);
    ui.settle();
    assert_eq!(view.doubleValue(), 1.0);
    ui.set(bar, PropertyId::Maximum, 0.0);
    ui.settle();
    assert_eq!(view.doubleValue(), 0.0);
    // It settles while it goes on.
    ui.set(bar, PropertyId::Indeterminate, true);
    ui.settle();
    assert!(view.isIndeterminate());
    for is_visible in [false, true] {
        ui.set(bar, PropertyId::Visible, is_visible);
        ui.settle();
    }
    ui.set(bar, PropertyId::Indeterminate, false);
    ui.set(bar, PropertyId::Maximum, 100.0);
    ui.settle();
    assert_eq!(view.doubleValue(), 0.6);
}

fn both_are_160_wide_and_keep_the_frame_they_are_given() {
    let ui = Ui::new();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    ui.set(column, PropertyId::Align, nativane_core::Align::Start);
    let [slider, bar, narrow, thin] = [
        WidgetKind::Slider,
        WidgetKind::ProgressBar,
        WidgetKind::Slider,
        WidgetKind::ProgressBar,
    ]
    .map(|kind| {
        let node = ui.node(kind, &[]);
        ui.app.append(column, node).unwrap();
        node
    });
    for node in [narrow, thin] {
        ui.length(node, PropertyId::Width, 40.0);
        ui.length(node, PropertyId::Height, 61.0);
    }
    ui.window(&[column]);
    ui.settle();
    let size = |node| {
        let frame = ui.observe(node).frame;
        (frame.width, frame.height)
    };
    assert_eq!(size(slider).0, 160.0);
    assert_eq!(size(bar).0, 160.0);
    assert_eq!((size(narrow), size(thin)), ((40.0, 61.0), (40.0, 61.0)));
    assert!(!view(&ui, narrow).isVertical());
}
