//! The buttons of a RadioGroup: where they are, what keys and clicks do with them,
//! and where the focus goes.

use nativane_core::{Action, ActionError, Align, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, RECT};
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, IUIAutomationSelectionItemPattern,
    TreeScope_Children, UIA_GroupControlTypeId, UIA_PositionInSetPropertyId,
    UIA_RadioButtonControlTypeId, UIA_SelectionItemPatternId, UIA_SizeOfSetPropertyId,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, IsWindowEnabled, VK_DOWN, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use crate::common::radio::{buttons, focused, marked, radio_group, strings};
use crate::support::{Seen, Ui, handled, outer, send};
use crate::user::{bring_to_front, click, hold, press, release};

fn chosen(node: NodeId, value: &str) -> Seen {
    (node, EventKind::Change, Some(Value::from(value)))
}

/// A group between two buttons, in a window that has the keyboard.
struct Scene {
    ui: Ui,
    window: NodeId,
    column: NodeId,
    before: NodeId,
    group: NodeId,
    after: NodeId,
}

impl Scene {
    fn new(options: &[&str], value: &str) -> Scene {
        let ui = Ui::new();
        let before = ui.text(WidgetKind::Button, "before");
        let group = radio_group(&ui, options, value);
        let after = ui.text(WidgetKind::Button, "after");
        let (window, column) = ui.window(&[before, group, after]);
        ui.set(column, PropertyId::Align, Align::Start);
        ui.settle();
        bring_to_front(&ui, window);
        Scene {
            ui,
            window,
            column,
            before,
            group,
            after,
        }
    }

    /// With the focus on the button before the group.
    fn at_the_button_before(&self) {
        self.ui.app.perform(self.before, &Action::Focus).unwrap();
    }

    fn focused(&self) -> Option<String> {
        focused(&self.ui, self.group)
    }

    fn marked(&self) -> Vec<String> {
        marked(&self.ui, self.group)
    }

    #[track_caller]
    fn tab(&self) {
        press(&[], VK_TAB);
        self.ui.settle();
    }

    #[track_caller]
    fn shift_tab(&self) {
        press(&[VK_SHIFT], VK_TAB);
        self.ui.settle();
    }

    #[track_caller]
    fn key(&self, key: nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) {
        press(&[], key);
        self.ui.settle();
    }

    /// Waits until this option has the focus.
    #[track_caller]
    fn reaches(&self, option: &str) {
        let what = format!("the focus on {option}");
        self.ui
            .wait_for(&what, || self.focused().as_deref() == Some(option));
    }

    #[track_caller]
    fn leaves(&self, to: NodeId) {
        self.ui
            .wait_for("the focus outside", || self.ui.is_focused(to));
    }
}

fn places(ui: &Ui, group: NodeId) -> Vec<RECT> {
    buttons(ui, group).into_iter().map(outer).collect()
}

#[test]
fn the_options_are_one_below_the_other_and_as_wide_as_the_widest() {
    let ui = Ui::new();
    let short = radio_group(&ui, &["a", "b"], "");
    let long = radio_group(&ui, &["a", "An option that is much longer", "b & c"], "");
    let none = radio_group(&ui, &[], "");
    let (_, column) = ui.window(&[short, long, none]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    let [short_size, long_size, none_size] = [short, long, none].map(|node| ui.observe(node).frame);
    assert!(long_size.width > short_size.width + 100.0, "{long_size:?}");
    assert!(long_size.height > short_size.height * 1.4, "{long_size:?}");
    assert_eq!((none_size.width, none_size.height), (0.0, 0.0));
    let all = places(&ui, long);
    let group = outer(ui.handle(long));
    for button in &all {
        assert_eq!((button.left, button.right), (group.left, group.right));
    }
    assert_eq!(all[0].top, group.top);
    assert_eq!(all[2].bottom, group.bottom);
    // Four dialog units are between two, at 96 dots per inch.
    assert_eq!(all[1].top - all[0].bottom, 7);
    assert_eq!(all[2].top - all[1].bottom, 7);
    // Nothing is cut off at its natural size.
    let seen = ui.observe(long);
    assert!(
        seen.content_size.width <= seen.frame.width + 1.0,
        "{seen:?}"
    );
}

#[test]
fn a_narrow_or_low_group_cuts_its_options_off() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["An option that is much longer", "b", "c"], "");
    ui.length(group, PropertyId::Width, 60.0);
    ui.length(group, PropertyId::Height, 20.0);
    let (_, column) = ui.window(&[group]);
    ui.set(column, PropertyId::Align, Align::Start);
    ui.settle();
    let around = outer(ui.handle(group));
    assert_eq!(
        (around.right - around.left, around.bottom - around.top),
        (60, 20)
    );
    let all = places(&ui, group);
    assert!(all.iter().all(|button| button.right == around.right));
    // The others are where they would be, and are not seen there.
    assert!(all[1].top >= around.bottom, "{all:?} {around:?}");
    let seen = ui.observe(group);
    assert!(seen.content_size.height > seen.frame.height, "{seen:?}");
}

#[test]
fn tab_enters_at_the_chosen_option_or_the_first_and_leaves_the_group() {
    let scene = Scene::new(&["One", "Two", "Three"], "");
    scene.at_the_button_before();
    scene.tab();
    scene.reaches("One");
    // Coming there chooses nothing.
    assert_eq!(scene.marked(), Vec::<String>::new());
    assert_eq!(scene.ui.take_events(), []);
    scene.tab();
    scene.leaves(scene.after);
    scene.shift_tab();
    scene.reaches("One");
    scene.shift_tab();
    scene.leaves(scene.before);
    scene.ui.set(scene.group, PropertyId::Value, "Two");
    scene.ui.settle();
    scene.tab();
    scene.reaches("Two");
    scene.tab();
    scene.leaves(scene.after);
    scene.shift_tab();
    scene.reaches("Two");
    assert_eq!(scene.ui.take_events(), []);
}

#[test]
fn the_arrows_choose_and_go_around_at_the_ends() {
    let scene = Scene::new(&["One", "Two", "Three"], "");
    scene.at_the_button_before();
    scene.tab();
    scene.reaches("One");
    let steps = [
        (VK_DOWN, "Two"),
        (VK_RIGHT, "Three"),
        (VK_DOWN, "One"),
        (VK_UP, "Three"),
        (VK_LEFT, "Two"),
    ];
    for (key, option) in steps {
        scene.key(key);
        assert_eq!(scene.ui.events(1), [chosen(scene.group, option)]);
        assert_eq!(scene.marked(), [option]);
        assert_eq!(scene.focused().as_deref(), Some(option));
    }
    scene.tab();
    scene.leaves(scene.after);
    assert_eq!(scene.ui.take_events(), []);
}

#[test]
fn space_chooses_the_option_with_the_focus_once() {
    let scene = Scene::new(&["One", "Two"], "");
    scene.at_the_button_before();
    scene.tab();
    scene.reaches("One");
    scene.key(VK_SPACE);
    assert_eq!(scene.ui.events(1), [chosen(scene.group, "One")]);
    scene.key(VK_SPACE);
    assert_eq!(scene.ui.take_events(), []);
    // One that was held before the focus came does nothing.
    scene.ui.set(scene.group, PropertyId::Value, "");
    scene.ui.settle();
    scene.at_the_button_before();
    hold(VK_SPACE, 1);
    let held = scene.ui.handle(scene.before);
    scene.ui.wait_for("it is pressed", || {
        send(held, wm::BM_GETSTATE, 0, 0) & 4 != 0
    });
    scene.ui.app.perform(scene.group, &Action::Focus).unwrap();
    hold(VK_SPACE, 3);
    release(VK_SPACE);
    scene.ui.settle();
    assert_eq!(scene.marked(), Vec::<String>::new());
    assert_eq!(scene.ui.take_events(), []);
}

#[test]
fn a_click_chooses_and_one_on_the_chosen_option_does_not() {
    let scene = Scene::new(&["One", "Two"], "One");
    let [one, two] = [0, 1].map(|at| buttons(&scene.ui, scene.group)[at]);
    click(two, 1);
    assert_eq!(scene.ui.events(1), [chosen(scene.group, "Two")]);
    assert_eq!(scene.marked(), ["Two"]);
    // Also two that follow each other fast, which Windows takes for a double click.
    click(two, 2);
    scene.ui.settle();
    assert_eq!(scene.ui.take_events(), []);
    click(one, 1);
    assert_eq!(scene.ui.events(1), [chosen(scene.group, "One")]);
    scene.tab();
    scene.leaves(scene.after);
}

#[test]
fn enter_presses_the_primary_button() {
    let scene = Scene::new(&["One"], "");
    scene.ui.listen(scene.after, EventKind::Click);
    scene.ui.set(scene.after, PropertyId::Primary, true);
    scene.ui.settle();
    scene.ui.app.perform(scene.group, &Action::Focus).unwrap();
    scene.ui.settle();
    scene.key(VK_RETURN);
    assert_eq!(scene.ui.events(1), [(scene.after, EventKind::Click, None)]);
    assert_eq!(scene.marked(), Vec::<String>::new());
}

#[test]
fn what_the_application_sets_is_shown_and_sends_nothing() {
    let scene = Scene::new(&["One", "Two"], "One");
    assert_eq!(scene.marked(), ["One"]);
    for (value, shown) in [
        ("Two", &["Two"][..]),
        ("Six", &[]),
        ("One", &["One"]),
        ("", &[]),
    ] {
        scene.ui.set(scene.group, PropertyId::Value, value);
        scene.ui.settle();
        assert_eq!(scene.marked(), shown);
    }
    assert_eq!(scene.ui.take_events(), []);
}

#[test]
fn a_choice_that_the_application_does_not_take_is_undone() {
    let scene = Scene::new(&["One", "Two"], "One");
    let app = scene.ui.app.downgrade();
    let keep = move |event: &nativane_core::Event| {
        let app = app.upgrade().unwrap();
        handled(app.set(event.node, PropertyId::Value, "One"));
    };
    handled(
        scene
            .ui
            .app
            .set_handler(scene.group, EventKind::Change, keep),
    );
    scene.ui.app.perform(scene.group, &Action::Focus).unwrap();
    scene.ui.settle();
    scene.key(VK_DOWN);
    scene.reaches("One");
    assert_eq!(scene.marked(), ["One"]);
    scene.tab();
    scene.leaves(scene.after);
}

#[test]
fn a_value_that_is_set_while_the_focus_is_in_the_group_takes_it_along() {
    let scene = Scene::new(&["One", "Two"], "One");
    scene.ui.app.perform(scene.group, &Action::Focus).unwrap();
    scene.ui.settle();
    scene.ui.set(scene.group, PropertyId::Value, "Two");
    scene.ui.settle();
    scene.reaches("Two");
    // None is chosen: it stays where it is.
    scene.ui.set(scene.group, PropertyId::Value, "");
    scene.ui.settle();
    scene.reaches("Two");
    assert_eq!(scene.ui.take_events(), []);
}

/// In whichever order the two are set, in one turn.
#[test]
fn other_options_and_a_value_take_the_focus_to_the_chosen_one() {
    let scene = Scene::new(&["One", "Two"], "One");
    scene.ui.app.perform(scene.group, &Action::Focus).unwrap();
    scene.ui.settle();
    scene
        .ui
        .set(scene.group, PropertyId::Options, strings(&["Four", "Five"]));
    scene.ui.set(scene.group, PropertyId::Value, "Five");
    scene.ui.settle();
    scene.reaches("Five");
    assert_eq!(scene.marked(), ["Five"]);
    scene.ui.set(scene.group, PropertyId::Value, "Seven");
    scene.ui.set(
        scene.group,
        PropertyId::Options,
        strings(&["Six", "Seven", "Eight"]),
    );
    scene.ui.settle();
    scene.reaches("Seven");
    assert_eq!(scene.marked(), ["Seven"]);
    assert_eq!(scene.ui.take_events(), []);
}

#[test]
fn the_focus_stays_in_the_group_with_other_options_and_leaves_an_empty_one() {
    let scene = Scene::new(&["One", "Two", "Three"], "Three");
    scene.ui.app.perform(scene.group, &Action::Focus).unwrap();
    scene.ui.settle();
    // The button with the focus goes.
    scene
        .ui
        .set(scene.group, PropertyId::Options, strings(&["Three"]));
    scene.ui.settle();
    scene.reaches("Three");
    // Its option goes: to the first, and nothing is chosen.
    scene
        .ui
        .set(scene.group, PropertyId::Options, strings(&["Four", "Five"]));
    scene.ui.settle();
    scene.reaches("Four");
    assert_eq!(scene.marked(), Vec::<String>::new());
    scene.ui.set(scene.group, PropertyId::Options, strings(&[]));
    scene.ui.settle();
    assert!(buttons(&scene.ui, scene.group).is_empty());
    // To the window, which gets the keys.
    // SAFETY: takes no argument.
    assert_eq!(unsafe { GetFocus() }, scene.ui.handle(scene.window));
    scene.tab();
    scene.leaves(scene.after);
    // Past the group.
    scene.shift_tab();
    scene.leaves(scene.before);
    assert_eq!(scene.ui.take_events(), []);
    let refused = scene.ui.app.perform(scene.group, &Action::Focus);
    assert!(
        matches!(refused, Err(ActionError::Failed(_))),
        "{refused:?}"
    );
}

/// The group is put somewhere else in the batch that gives it other options.
#[test]
fn a_group_that_moves_and_gets_other_options_keeps_the_focus_on_the_chosen_one() {
    let scene = Scene::new(&["One", "Two"], "Two");
    let view = scene.ui.app.create(WidgetKind::ScrollView).unwrap();
    scene.ui.length(view, PropertyId::Height, 200.0);
    scene.ui.length(view, PropertyId::Width, 200.0);
    let inner = scene.ui.app.create(WidgetKind::Column).unwrap();
    scene.ui.app.append(view, inner).unwrap();
    scene.ui.app.append(scene.column, view).unwrap();
    scene.ui.settle();
    scene.ui.app.perform(scene.group, &Action::Focus).unwrap();
    scene.ui.settle();
    scene.reaches("Two");
    scene.ui.app.detach(scene.group).unwrap();
    scene.ui.app.append(inner, scene.group).unwrap();
    scene.ui.set(
        scene.group,
        PropertyId::Options,
        strings(&["Three", "Four"]),
    );
    scene.ui.set(scene.group, PropertyId::Value, "Four");
    scene.ui.settle();
    scene.reaches("Four");
    assert_eq!(scene.marked(), ["Four"]);
}

/// A choice that does not move the focus moves where Tab enters all the same.
#[test]
fn tab_enters_at_what_a_tool_has_chosen() {
    let scene = Scene::new(&["One", "Two", "Three"], "Two");
    scene.at_the_button_before();
    let choice = Action::SetValue(Value::from("Three"));
    scene.ui.app.perform(scene.group, &choice).unwrap();
    assert_eq!(scene.ui.events(1), [chosen(scene.group, "Three")]);
    assert!(scene.ui.is_focused(scene.before));
    scene.tab();
    scene.reaches("Three");
    scene.tab();
    scene.leaves(scene.after);
}

#[test]
fn two_groups_of_a_window_know_nothing_of_each_other() {
    let ui = Ui::new();
    let [first, second] = [(); 2].map(|()| radio_group(&ui, &["One", "Two"], ""));
    let (window, _) = ui.window(&[first, second]);
    ui.settle();
    bring_to_front(&ui, window);
    ui.app.perform(first, &Action::Focus).unwrap();
    ui.settle();
    for option in ["Two", "One", "Two"] {
        press(&[], VK_DOWN);
        assert_eq!(ui.events(1), [chosen(first, option)]);
    }
    assert_eq!(marked(&ui, first), ["Two"]);
    assert_eq!(focused(&ui, first).as_deref(), Some("Two"));
    assert!(marked(&ui, second).is_empty());
    press(&[], VK_TAB);
    ui.wait_for("the other", || {
        focused(&ui, second).as_deref() == Some("One")
    });
    press(&[], VK_DOWN);
    assert_eq!(ui.events(1), [chosen(second, "Two")]);
    assert_eq!(marked(&ui, second), ["Two"]);
    assert_eq!(marked(&ui, first), ["Two"]);
}

/// As in a dialog of Windows the arrows of a Button may lead to what is next to it,
/// but they choose nothing there.
#[test]
fn the_arrows_of_a_button_next_to_a_group_choose_nothing() {
    // Whichever option an arrow would lead to, one of these does not show it.
    for value in ["Two", "One", ""] {
        let scene = Scene::new(&["One", "Two"], value);
        let shown = Vec::from_iter((!value.is_empty()).then_some(value));
        for from in [scene.before, scene.after] {
            for key in [VK_DOWN, VK_UP] {
                scene.ui.app.perform(from, &Action::Focus).unwrap();
                scene.ui.settle();
                scene.key(key);
                assert_eq!(scene.marked(), shown, "{value:?}");
                assert_eq!(scene.ui.take_events(), [], "{value:?}");
            }
        }
    }
}

#[test]
fn a_disabled_or_hidden_group_gives_up_the_focus() {
    let scene = Scene::new(&["One", "Two"], "One");
    for property in [PropertyId::Enabled, PropertyId::Visible] {
        scene.ui.app.perform(scene.group, &Action::Focus).unwrap();
        scene.ui.settle();
        scene.ui.set(scene.group, property, false);
        scene.ui.settle();
        assert_eq!(scene.focused(), None);
        // A key still arrives in the window.
        scene.tab();
        scene.leaves(scene.after);
        scene.shift_tab();
        scene.leaves(scene.before);
        if property == PropertyId::Enabled {
            for button in buttons(&scene.ui, scene.group) {
                // SAFETY: takes a handle.
                assert!(!unsafe { IsWindowEnabled(button) }.as_bool());
            }
            let choice = Action::SetValue(Value::from("Two"));
            let refused = scene.ui.app.perform(scene.group, &choice);
            assert!(refused.is_err(), "{refused:?}");
        }
        scene.ui.set(scene.group, property, true);
        scene.ui.settle();
    }
    assert_eq!(scene.marked(), ["One"]);
    assert_eq!(scene.ui.take_events(), []);
}

/// Higher than its ScrollView: what has the focus is in view.
#[test]
fn an_option_that_gets_the_focus_is_scrolled_into_view() {
    let ui = Ui::new();
    let options: Vec<String> = (1..=12).map(|n| format!("Option {n}")).collect();
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    let group = radio_group(&ui, &options, "Option 9");
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    ui.length(view, PropertyId::Height, 80.0);
    ui.length(view, PropertyId::Width, 200.0);
    ui.app.append(view, group).unwrap();
    let (window, _) = ui.window(&[view]);
    ui.settle();
    bring_to_front(&ui, window);
    let in_view = |at: usize| {
        let (around, button) = (outer(ui.handle(view)), outer(buttons(&ui, group)[at]));
        button.top >= around.top && button.bottom <= around.bottom
    };
    assert!(!in_view(8));
    ui.app.perform(group, &Action::Focus).unwrap();
    ui.settle();
    assert_eq!(focused(&ui, group).as_deref(), Some("Option 9"));
    ui.wait_for("the chosen option in view", || in_view(8));
    for at in 9..12 {
        press(&[], VK_DOWN);
        ui.settle();
        ui.wait_for("the option in view", || in_view(at));
    }
    // Around to the first.
    press(&[], VK_DOWN);
    ui.settle();
    ui.wait_for("the first in view", || in_view(0));
}

#[test]
fn a_dialog_begins_at_the_chosen_option() {
    let ui = Ui::new();
    let empty = radio_group(&ui, &[], "");
    let group = radio_group(&ui, &["Yes", "No"], "No");
    let below = ui.text(WidgetKind::Button, "below");
    let (window, _) = ui.window(&[below]);
    ui.settle();
    bring_to_front(&ui, window);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    let ok = ui.text(WidgetKind::Button, "OK");
    for child in [empty, group, ok] {
        ui.app.append(column, child).unwrap();
    }
    ui.app.append(dialog, column).unwrap();
    ui.app.open(dialog, window).unwrap();
    ui.settle();
    ui.wait_for("the chosen option", || {
        focused(&ui, group).as_deref() == Some("No")
    });
    assert_eq!(ui.take_events(), []);
}

/// What a tool sees: a group with a name, and in it each option with its place and
/// whether it is chosen.
#[test]
fn ui_automation_has_the_group_and_its_options() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["Black & white", "Colour"], "Colour");
    ui.set(group, PropertyId::AccessibleLabel, "Ink");
    ui.window(&[group]);
    ui.settle();
    let text = |element: &IUIAutomationElement| {
        // SAFETY: the element is there.
        String::from_utf16_lossy(&unsafe { element.CurrentName() }.unwrap())
    };
    // SAFETY: the calls get the objects that they are made on, and a window that
    // is there.
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        let element = automation.ElementFromHandle(ui.handle(group)).unwrap();
        assert_eq!(text(&element), "Ink");
        assert_eq!(
            element.CurrentControlType().unwrap(),
            UIA_GroupControlTypeId
        );
        let everything = automation.CreateTrueCondition().unwrap();
        let options = || {
            let all = element.FindAll(TreeScope_Children, &everything).unwrap();
            (0..all.Length().unwrap())
                .map(|at| all.GetElement(at).unwrap())
                .collect::<Vec<_>>()
        };
        let number = |element: &IUIAutomationElement, property| {
            i32::try_from(&element.GetCurrentPropertyValue(property).unwrap()).unwrap()
        };
        let pattern = |element: &IUIAutomationElement| -> IUIAutomationSelectionItemPattern {
            element
                .GetCurrentPatternAs(UIA_SelectionItemPatternId)
                .unwrap()
        };
        let all = options();
        assert_eq!(all.len(), 2);
        let expected = [("Black & white", 1, false), ("Colour", 2, true)];
        for (option, (name, place, is_chosen)) in all.iter().zip(expected) {
            assert_eq!(text(option), name);
            assert_eq!(
                option.CurrentControlType().unwrap(),
                UIA_RadioButtonControlTypeId
            );
            assert_eq!(number(option, UIA_PositionInSetPropertyId), place);
            assert_eq!(number(option, UIA_SizeOfSetPropertyId), 2);
            assert_eq!(
                pattern(option).CurrentIsSelected().unwrap().as_bool(),
                is_chosen
            );
        }
        pattern(&all[0]).Select().unwrap();
        assert_eq!(ui.events(1), [chosen(group, "Black & white")]);
        assert!(pattern(&all[0]).CurrentIsSelected().unwrap().as_bool());
        assert!(!pattern(&all[1]).CurrentIsSelected().unwrap().as_bool());
        // Those of other options say the same of themselves.
        ui.set(group, PropertyId::Options, strings(&["a", "b", "c"]));
        ui.settle();
        let all = options();
        assert_eq!(all.len(), 3);
        assert_eq!(number(&all[2], UIA_PositionInSetPropertyId), 3);
        assert_eq!(number(&all[0], UIA_SizeOfSetPropertyId), 3);
        assert_eq!(text(&all[0]), "a");
    }
}

/// The text of an option is not a shortcut, whatever is in it.
#[test]
fn an_ampersand_is_shown() {
    let ui = Ui::new();
    let group = radio_group(&ui, &["R & D"], "");
    ui.window(&[group]);
    ui.settle();
    let button: HWND = buttons(&ui, group)[0];
    assert_eq!(crate::support::content(button), "R && D");
    assert_eq!(
        send(button, wm::WM_GETDLGCODE, 0, 0) & wm::DLGC_RADIOBUTTON as isize,
        0x40
    );
}
