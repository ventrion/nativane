//! The buttons of a RadioGroup: where they are, what keys and clicks do with them,
//! and what a screen reader finds.

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSAccessibilityRadioButtonRole, NSAccessibilityRadioGroupRole,
    NSAccessibilityUnignoredDescendant, NSButton, NSCell, NSControlStateValueOn,
    NSEventModifierFlags, NSEventType, NSView,
};
use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSPoint};

use crate::support::{Buttons, Key, RETURN, SPACE, Seen, Ui, handled, is_tracking};

crate::tests![
    one_button_for_each_option_one_below_the_other,
    a_click_chooses_and_tells_once,
    options_that_go_during_a_press_leave_the_value_shown,
    two_groups_are_independent,
    tab_enters_at_the_chosen_option_and_leaves_the_group,
    after_a_choice_without_the_focus_tab_enters_at_the_new_one,
    arrows_choose_and_go_around,
    a_space_reaches_the_button_once,
    enter_presses_the_primary_button,
    the_focus_follows_the_value_and_new_options,
    a_group_that_moves_keeps_the_focus_on_the_chosen_option,
    disabled_and_hidden_groups_take_nothing,
    a_group_in_a_small_frame_is_cut_off,
    the_option_with_the_focus_is_brought_into_view,
    a_dialog_starts_at_the_chosen_option,
    a_screen_reader_finds_the_group_and_its_options,
];

const UP: Key = Key("\u{f700}", 126);
const DOWN: Key = Key("\u{f701}", 125);
const LEFT: Key = Key("\u{f702}", 123);
const RIGHT: Key = Key("\u{f703}", 124);
const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();

fn strings(all: &[&str]) -> Value {
    Value::Strings(
        all.iter()
            .map(|text| (*text).to_string())
            .collect::<Vec<_>>()
            .into(),
    )
}

fn radio_group(ui: &Ui, options: &[&str]) -> NodeId {
    ui.node(
        WidgetKind::RadioGroup,
        &[(PropertyId::Options, strings(options))],
    )
}

/// The buttons of the options that there are.
fn buttons(ui: &Ui, node: NodeId) -> Vec<Retained<NSButton>> {
    let views = ui.view(node).subviews().to_vec().into_iter();
    let buttons = views.filter_map(|view| view.downcast::<NSButton>().ok());
    buttons.filter(|button| !button.isHidden()).collect()
}

fn marked(ui: &Ui, node: NodeId) -> Vec<usize> {
    let states = buttons(ui, node);
    let states = states
        .iter()
        .map(|button| button.state() == NSControlStateValueOn);
    states
        .enumerate()
        .filter_map(|(place, is_on)| is_on.then_some(place))
        .collect()
}

/// The option whose button has the focus of the window.
fn focused(ui: &Ui, window: NodeId, node: NodeId) -> Option<usize> {
    let focus = ui
        .native(window)
        .firstResponder()?
        .downcast::<NSButton>()
        .ok()?;
    let buttons = buttons(ui, node);
    buttons
        .iter()
        .position(|button| std::ptr::eq(&**button, &*focus))
}

fn change(node: NodeId, option: &str) -> Seen {
    (node, EventKind::Change, Some(Value::String(option.into())))
}

fn press(ui: &Ui, window: NodeId, key: Key) {
    ui.press(window, NONE, key);
    ui.settle();
}

/// What AppKit does for a Tab, or a Tab with Shift. It takes the key itself from a
/// button only with the setting "Keyboard navigation".
fn tab(ui: &Ui, window: NodeId, is_forward: bool) {
    let native = ui.native(window);
    let focus = native
        .firstResponder()
        .and_then(|focus| focus.downcast::<NSView>().ok());
    let focus = focus.expect("a control has the focus");
    match is_forward {
        true => native.selectKeyViewFollowingView(&focus),
        false => native.selectKeyViewPrecedingView(&focus),
    }
    ui.settle();
}

fn focus(ui: &Ui, node: NodeId) {
    handled(ui.app.focus(node));
    ui.settle();
}

fn click(ui: &Ui, window: NodeId, button: &NSButton) {
    let size = button.bounds().size;
    let middle = NSPoint::new(size.width / 2.0, size.height / 2.0);
    let place = button.convertPoint_toView(middle, None);
    ui.mouse(window, NSEventType::LeftMouseDown, place);
    ui.mouse(window, NSEventType::LeftMouseUp, place);
}

fn one_button_for_each_option_one_below_the_other() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a", "a much longer option", "Save & close"]);
    let empty = radio_group(&ui, &[]);
    ui.window(&[group, empty]);
    ui.settle();
    let all = buttons(&ui, group);
    let titles: Vec<_> = all
        .iter()
        .map(|button| button.title().to_string())
        .collect();
    assert_eq!(titles, ["a", "a much longer option", "Save & close"]);
    assert_eq!(marked(&ui, group), Vec::<usize>::new());
    let tops: Vec<_> = all.iter().map(|button| button.frame().origin.y).collect();
    assert!(tops[0] < tops[1] && tops[1] < tops[2], "{tops:?}");
    let size = ui.observe(group).frame;
    let widest = all.iter().map(|button| button.intrinsicContentSize().width);
    let widest = widest.fold(0.0, f64::max);
    assert!(size.width >= widest, "{size:?}, {widest}");
    let height = all[0].intrinsicContentSize().height;
    assert!(size.height >= 3.0 * height, "{size:?}, {height}");
    assert!(!ui.view(group).clipsToBounds());
    let none = ui.observe(empty).frame;
    assert_eq!(none.height, 0.0, "{none:?}");
    focus(&ui, empty);
    assert!(!ui.is_focused(empty));
    assert!(ui.app.perform(empty, &Action::Focus).is_err());
}

fn a_click_chooses_and_tells_once() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a", "b", "c"]);
    let (window, _) = ui.window(&[group]);
    ui.listen(group, EventKind::Change);
    ui.settle();
    ui.wait_for_mouse(window);
    let all = buttons(&ui, group);
    click(&ui, window, &all[1]);
    assert_eq!(ui.events(1), [change(group, "b")]);
    assert_eq!(marked(&ui, group), [1]);
    assert_eq!(
        ui.value(group, PropertyId::Value),
        Value::String("b".into())
    );
    click(&ui, window, &all[1]);
    click(&ui, window, &all[2]);
    assert_eq!(ui.events(1), [change(group, "c")]);
    for (value, expected) in [("a", vec![0]), ("none of them", vec![]), ("b", vec![1])] {
        ui.set(group, PropertyId::Value, value);
        ui.settle();
        assert_eq!(marked(&ui, group), expected, "{value}");
    }
    assert_eq!(ui.take_events(), []);
    // As an inspecting program does it.
    ui.app
        .perform(group, &Action::SetValue("c".into()))
        .unwrap();
    assert_eq!(ui.events(1), [change(group, "c")]);
    assert_eq!(marked(&ui, group), [2]);
    ui.app
        .perform(group, &Action::SetValue("c".into()))
        .unwrap();
    ui.settle();
    assert_eq!(ui.take_events(), []);
    assert!(
        ui.app
            .perform(group, &Action::SetValue("d".into()))
            .is_err()
    );
}

/// The press is on an option that the application takes away before the button of
/// the mouse is let go: nothing is chosen, and the value is still shown. So it is if
/// the button that is hidden now is clicked all the same, as by a screen reader that
/// still has it.
fn options_that_go_during_a_press_leave_the_value_shown() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a", "b", "c"]);
    ui.set(group, PropertyId::Value, "a");
    let (window, _) = ui.window(&[group]);
    ui.listen(group, EventKind::Change);
    ui.settle();
    ui.wait_for_mouse(window);
    let last = buttons(&ui, group).swap_remove(2);
    let size = last.bounds().size;
    let middle = NSPoint::new(size.width / 2.0, size.height / 2.0);
    let place = last.convertPoint_toView(middle, None);
    ui.mouse(window, NSEventType::LeftMouseDown, place);
    let mut step = 0;
    ui.wait_for("the end of the press", || {
        if step == 0 && is_tracking() {
            step = 1;
            ui.set(group, PropertyId::Options, strings(&["a", "b"]));
        } else if step == 1 && !ui.app.is_turn_requested() {
            step = 2;
            ui.mouse(window, NSEventType::LeftMouseUp, place);
        }
        step == 2 && !is_tracking()
    });
    ui.settle();
    ui.pass();
    for how in ["let go", "clicked all the same"] {
        assert_eq!(marked(&ui, group), [0], "{how}");
        assert_eq!(ui.take_events(), [], "{how}");
        let value = ui.value(group, PropertyId::Value);
        assert_eq!(value, Value::String("a".into()), "{how}");
        // SAFETY: a button takes a click without a sender.
        unsafe { last.performClick(None) };
        ui.settle();
    }
}

fn two_groups_are_independent() {
    let ui = Ui::new();
    let [one, other] = [(); 2].map(|()| radio_group(&ui, &["a", "b"]));
    ui.window(&[one, other]);
    ui.set(one, PropertyId::Value, "a");
    ui.set(other, PropertyId::Value, "b");
    ui.settle();
    ui.app.perform(one, &Action::SetValue("b".into())).unwrap();
    ui.settle();
    assert_eq!((marked(&ui, one), marked(&ui, other)), (vec![1], vec![1]));
    ui.app.perform(one, &Action::SetValue("a".into())).unwrap();
    ui.settle();
    assert_eq!((marked(&ui, one), marked(&ui, other)), (vec![0], vec![1]));
}

fn tab_enters_at_the_chosen_option_and_leaves_the_group() {
    let ui = Ui::new();
    let before = ui.text(WidgetKind::Button, "Before");
    let after = ui.text(WidgetKind::Button, "After");
    let group = radio_group(&ui, &["a", "b", "c"]);
    let (window, _) = ui.window(&[before, group, after]);
    ui.settle();
    let _navigation = Buttons::new(&buttons(&ui, group)[0]);
    for (value, entry) in [("", 0), ("b", 1)] {
        ui.set(group, PropertyId::Value, value);
        focus(&ui, before);
        tab(&ui, window, true);
        assert_eq!(focused(&ui, window, group), Some(entry), "{value:?}");
        assert!(ui.is_focused(group));
        tab(&ui, window, true);
        assert!(ui.is_focused(after), "{value:?}");
        tab(&ui, window, false);
        assert_eq!(focused(&ui, window, group), Some(entry), "{value:?}");
        tab(&ui, window, false);
        assert!(ui.is_focused(before), "{value:?}");
        focus(&ui, group);
        assert_eq!(focused(&ui, window, group), Some(entry), "{value:?}");
    }
}

fn after_a_choice_without_the_focus_tab_enters_at_the_new_one() {
    let ui = Ui::new();
    let before = ui.text(WidgetKind::Button, "Before");
    let group = radio_group(&ui, &["a", "b", "c"]);
    let (window, _) = ui.window(&[before, group]);
    ui.set(group, PropertyId::Value, "a");
    ui.settle();
    let _navigation = Buttons::new(&buttons(&ui, group)[0]);
    focus(&ui, before);
    ui.app
        .perform(group, &Action::SetValue("c".into()))
        .unwrap();
    ui.settle();
    tab(&ui, window, true);
    assert_eq!(focused(&ui, window, group), Some(2));
    focus(&ui, before);
    ui.wait_for_mouse(window);
    // A click gives no button the focus.
    ui.listen(group, EventKind::Change);
    click(&ui, window, &buttons(&ui, group)[1]);
    assert_eq!(ui.events(1), [change(group, "b")]);
    assert!(ui.is_focused(before));
    tab(&ui, window, true);
    assert_eq!(focused(&ui, window, group), Some(1));
    focus(&ui, before);
    ui.set(group, PropertyId::Value, "a");
    ui.settle();
    tab(&ui, window, true);
    assert_eq!(focused(&ui, window, group), Some(0));
}

fn arrows_choose_and_go_around() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a", "b", "c"]);
    let (window, _) = ui.window(&[group]);
    ui.listen(group, EventKind::Change);
    focus(&ui, group);
    assert_eq!(focused(&ui, window, group), Some(0));
    assert_eq!(marked(&ui, group), Vec::<usize>::new());
    for (key, place, option) in [
        (DOWN, 1, "b"),
        (RIGHT, 2, "c"),
        (DOWN, 0, "a"),
        (UP, 2, "c"),
        (LEFT, 1, "b"),
    ] {
        press(&ui, window, key);
        assert_eq!(focused(&ui, window, group), Some(place), "{option}");
        assert_eq!(marked(&ui, group), [place], "{option}");
        assert_eq!(ui.events(1), [change(group, option)]);
    }
}

/// Whether macOS presses the button is for macOS to say, and on a locked screen it
/// does not.
fn a_space_reaches_the_button_once() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a", "b"]);
    let (window, _) = ui.window(&[group]);
    focus(&ui, group);
    let navigation = Buttons::new(&buttons(&ui, group)[0]);
    press(&ui, window, SPACE);
    assert_eq!(navigation.take_spaces(), 1);
    ui.hold(window, SPACE, 5);
    ui.settle();
    assert_eq!(navigation.take_spaces(), 0);
}

fn enter_presses_the_primary_button() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a", "b"]);
    let primary = ui.text(WidgetKind::Button, "OK");
    ui.set(primary, PropertyId::Primary, true);
    ui.listen(primary, EventKind::Click);
    ui.listen(group, EventKind::Change);
    let (window, _) = ui.window(&[group, primary]);
    focus(&ui, group);
    press(&ui, window, RETURN);
    assert_eq!(ui.events(1), [(primary, EventKind::Click, None)]);
    assert_eq!(marked(&ui, group), Vec::<usize>::new());
}

fn the_focus_follows_the_value_and_new_options() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a", "b", "c"]);
    let (window, _) = ui.window(&[group]);
    ui.listen(group, EventKind::Change);
    focus(&ui, group);
    ui.set(group, PropertyId::Value, "c");
    ui.settle();
    assert_eq!(focused(&ui, window, group), Some(2));
    // Both in one turn, whichever comes first.
    ui.set(group, PropertyId::Options, strings(&["x", "y", "z"]));
    ui.set(group, PropertyId::Value, "y");
    ui.settle();
    assert_eq!(
        (focused(&ui, window, group), marked(&ui, group)),
        (Some(1), vec![1])
    );
    ui.set(group, PropertyId::Value, "n");
    ui.set(group, PropertyId::Options, strings(&["m", "n"]));
    ui.settle();
    assert_eq!(
        (focused(&ui, window, group), marked(&ui, group)),
        (Some(1), vec![1])
    );
    // The chosen option is gone.
    ui.set(group, PropertyId::Options, strings(&["d", "e", "f"]));
    ui.settle();
    assert_eq!(
        (focused(&ui, window, group), marked(&ui, group)),
        (Some(0), vec![])
    );
    ui.set(group, PropertyId::Options, strings(&[]));
    ui.settle();
    assert!(buttons(&ui, group).is_empty());
    assert!(!ui.is_focused(group));
    ui.set(group, PropertyId::Options, strings(&["g"]));
    ui.settle();
    assert_eq!(buttons(&ui, group).len(), 1);
    assert_eq!(ui.take_events(), []);
}

fn a_group_that_moves_keeps_the_focus_on_the_chosen_option() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a", "b", "c"]);
    let other = ui.node(WidgetKind::Column, &[]);
    let (window, column) = ui.window(&[group, other]);
    ui.set(group, PropertyId::Value, "b");
    focus(&ui, group);
    assert_eq!(focused(&ui, window, group), Some(1));
    handled(ui.app.detach(group));
    handled(ui.app.append(other, group));
    ui.set(group, PropertyId::Options, strings(&["x", "y", "z"]));
    ui.set(group, PropertyId::Value, "z");
    ui.settle();
    assert_eq!(focused(&ui, window, group), Some(2), "{column:?}");
}

fn disabled_and_hidden_groups_take_nothing() {
    for property in [PropertyId::Enabled, PropertyId::Visible] {
        let ui = Ui::new();
        let before = ui.text(WidgetKind::Button, "Before");
        let group = radio_group(&ui, &["a", "b"]);
        let after = ui.text(WidgetKind::Button, "After");
        let (window, _) = ui.window(&[before, group, after]);
        ui.listen(group, EventKind::Change);
        ui.settle();
        let _navigation = Buttons::new(&buttons(&ui, group)[0]);
        focus(&ui, group);
        ui.set(group, property, false);
        ui.settle();
        assert!(!ui.is_focused(group), "{property:?}");
        assert_eq!(focused(&ui, window, group), None, "{property:?}");
        focus(&ui, group);
        assert!(!ui.is_focused(group), "{property:?}");
        assert!(
            ui.app
                .perform(group, &Action::SetValue("b".into()))
                .is_err()
        );
        focus(&ui, before);
        tab(&ui, window, true);
        assert!(ui.is_focused(after), "{property:?}");
        assert_eq!(ui.take_events(), []);
        ui.set(group, property, true);
        ui.settle();
        focus(&ui, before);
        tab(&ui, window, true);
        assert_eq!(focused(&ui, window, group), Some(0), "{property:?}");
    }
}

fn a_group_in_a_small_frame_is_cut_off() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a much longer option", "b", "c", "d"]);
    ui.length(group, PropertyId::Width, 40.0);
    ui.length(group, PropertyId::Height, 30.0);
    let (window, column) = ui.window(&[group]);
    ui.settle();
    let size = ui.observe(group).frame;
    assert_eq!(
        (size.width, size.height),
        (40.0, 30.0),
        "{window:?} {column:?}"
    );
    assert!(ui.view(group).clipsToBounds());
    assert_eq!(buttons(&ui, group).len(), 4);
    for button in buttons(&ui, group) {
        assert!(button.visibleRect().size.width <= 41.0);
    }
}

/// How much of the height of the option with the focus can be seen.
fn seen_of_focus(ui: &Ui, window: NodeId, group: NodeId) -> (f64, f64) {
    let place = focused(ui, window, group).expect("the focus is in the group");
    let button = &buttons(ui, group)[place];
    (
        button.visibleRect().size.height,
        button.bounds().size.height,
    )
}

fn the_option_with_the_focus_is_brought_into_view() {
    let ui = Ui::new();
    let options = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let group = radio_group(&ui, &options);
    let view = ui.node(WidgetKind::ScrollView, &[]);
    handled(ui.app.append(view, group));
    ui.length(view, PropertyId::Height, 60.0);
    let (window, _) = ui.window(&[view]);
    ui.set(group, PropertyId::Value, "h");
    focus(&ui, group);
    let (seen, whole) = seen_of_focus(&ui, window, group);
    assert!(seen >= whole - 0.5, "focus: {seen} of {whole}");
    for key in [DOWN, UP, UP, UP, UP, DOWN] {
        press(&ui, window, key);
        let (seen, whole) = seen_of_focus(&ui, window, group);
        assert!(seen >= whole - 0.5, "an arrow: {seen} of {whole}");
    }
}

fn a_dialog_starts_at_the_chosen_option() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    let group = radio_group(&ui, &["a", "b", "c"]);
    ui.set(group, PropertyId::Value, "b");
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    ui.set(dialog, PropertyId::Title, "Choose");
    handled(ui.app.append(dialog, group));
    ui.settle();
    let _navigation = Buttons::new(&buttons(&ui, group)[0]);
    ui.app.open(dialog, window).unwrap();
    ui.settle();
    assert_eq!(focused(&ui, dialog, group), Some(1));
}

fn a_screen_reader_finds_the_group_and_its_options() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["a", "b"]);
    ui.set(group, PropertyId::AccessibleLabel, "Size");
    ui.set(group, PropertyId::Value, "b");
    let (window, _) = ui.window(&[group]);
    ui.settle();
    let view = ui.view(group);
    // SAFETY: constants of the system.
    let (group_role, button_role) = unsafe {
        (
            NSAccessibilityRadioGroupRole,
            NSAccessibilityRadioButtonRole,
        )
    };
    assert_eq!(view.accessibilityRole().as_deref(), Some(group_role));
    assert_eq!(view.accessibilityLabel().unwrap().to_string(), "Size");
    let content = ui.native(window).contentView().unwrap();
    assert_eq!(crate::input::outline(&content), "(Size(a b))");
    for (place, button) in buttons(&ui, group).iter().enumerate() {
        // SAFETY: a view takes part in the accessibility.
        let element = unsafe { NSAccessibilityUnignoredDescendant(button) }.unwrap();
        let cell = element.downcast::<NSCell>().unwrap();
        assert_eq!(cell.accessibilityRole().as_deref(), Some(button_role));
        // SAFETY: a radio button answers with a number.
        let value: Option<Retained<objc2_foundation::NSNumber>> =
            unsafe { msg_send![&*cell, accessibilityValue] };
        assert_eq!(value.unwrap().integerValue(), isize::from(place == 1));
    }
    // What a screen reader counts for the place of each: those of the options that
    // there are, and no hidden button.
    for (options, expected) in [
        (&["a", "b", "c"][..], "(Size(a b c))"),
        (&["a"], "(Size(a))"),
    ] {
        ui.set(group, PropertyId::Options, strings(options));
        ui.settle();
        assert_eq!(crate::input::outline(&content), expected);
        // SAFETY: a view takes part in the accessibility.
        let children: Option<Retained<NSArray<AnyObject>>> =
            unsafe { msg_send![&*view, accessibilityChildren] };
        assert_eq!(children.unwrap().len(), options.len());
    }
}
