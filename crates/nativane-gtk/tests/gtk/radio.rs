//! A RadioGroup with what its buttons show, where the keys go and what
//! assistive technology is told, which the conformance suite cannot read.

use gtk4::glib::translate::IntoGlib;
use gtk4::prelude::*;
use nativane_core::{
    Action, ActionError, EventKind, NodeId, PropertyId, Strings, Value, WidgetKind,
};

use crate::appearance::{has, has_state, relation};
use crate::support::{Ui, gtk_test, text, wait_until};
use crate::x11::{DOWN, LEFT, RETURN, SPACE, TAB, User};

const UP: u32 = 0xff52;
const RIGHT: u32 = 0xff53;

fn list(texts: &[&str]) -> Value {
    texts.iter().copied().collect::<Strings>().into()
}

fn buttons(ui: &Ui, group: NodeId) -> Vec<gtk4::CheckButton> {
    let outer: gtk4::Box = ui.widget(group);
    std::iter::successors(outer.first_child(), WidgetExt::next_sibling)
        .map(|child| child.downcast().unwrap())
        .collect()
}

/// The texts of the options that show their dot.
fn active(ui: &Ui, group: NodeId) -> Vec<String> {
    let all = buttons(ui, group).into_iter();
    all.filter(CheckButtonExt::is_active)
        .map(|button| button.label().unwrap().into())
        .collect()
}

/// The place of the option with the keyboard focus.
fn focused(ui: &Ui, group: NodeId) -> Option<usize> {
    buttons(ui, group).iter().position(WidgetExt::has_focus)
}

struct Scene {
    ui: Ui,
    window: NodeId,
    above: NodeId,
    group: NodeId,
    below: NodeId,
    primary: NodeId,
}

/// A button, a RadioGroup, another button and the primary one.
fn scene(options: &[&str], value: &str) -> Scene {
    let ui = Ui::new();
    let window = ui.window(300.0, 300.0);
    // By which the user of the tests finds it.
    ui.set(window, PropertyId::Title, "Sides");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let above = ui.add(
        column,
        WidgetKind::Button,
        &[(PropertyId::Text, text("Above"))],
    );
    let set = [
        (PropertyId::Options, list(options)),
        (PropertyId::Value, text(value)),
    ];
    let group = ui.add(column, WidgetKind::RadioGroup, &set);
    let below = ui.add(
        column,
        WidgetKind::Button,
        &[(PropertyId::Text, text("Below"))],
    );
    let set = [
        (PropertyId::Text, text("OK")),
        (PropertyId::Primary, true.into()),
    ];
    let primary = ui.add(column, WidgetKind::Button, &set);
    ui.listen(group, EventKind::Change);
    ui.listen(primary, EventKind::Click);
    ui.settle();
    Scene {
        ui,
        window,
        above,
        group,
        below,
        primary,
    }
}

fn chosen(node: NodeId, text: &str) -> (NodeId, EventKind, Option<Value>) {
    (node, EventKind::Change, Some(text.into()))
}

impl Scene {
    fn user(&self) -> User {
        User::at(&self.ui.gtk_window(self.window))
    }

    fn focus(&self, node: NodeId) {
        self.ui.app.perform(node, &Action::Focus).unwrap();
        self.ui.settle();
    }

    fn has_focus(&self, node: NodeId) -> bool {
        self.ui.widget::<gtk4::Widget>(node).has_focus()
    }

    fn wait_focused(&self, place: usize) {
        wait_until(&format!("the focus on option {place}"), || {
            focused(&self.ui, self.group) == Some(place)
        });
        self.ui.settle();
    }
}

#[test]
fn tab_goes_to_the_chosen_option_and_on_out_of_the_group() {
    gtk_test(|| {
        for (value, place) in [("Two", 1), ("", 0), ("None of them", 0)] {
            let scene = scene(&["One", "Two", "Three"], value);
            let user = scene.user();
            scene.focus(scene.above);
            user.press(TAB);
            scene.wait_focused(place);
            user.press(TAB);
            wait_until("the button below", || scene.has_focus(scene.below));
            user.shift_press(TAB);
            scene.wait_focused(place);
            user.shift_press(TAB);
            wait_until("the button above", || scene.has_focus(scene.above));
            // The same one as Tab.
            scene.focus(scene.group);
            scene.wait_focused(place);
            assert_eq!(scene.ui.take_events(), []);
        }
    });
}

#[test]
fn the_arrows_choose_and_stay_in_the_group_at_its_ends() {
    gtk_test(|| {
        let scene = scene(&["One", "Two", "Three"], "One");
        let (ui, group) = (&scene.ui, scene.group);
        let user = scene.user();
        scene.focus(group);
        for (key, place, option) in [(DOWN, 1, "Two"), (RIGHT, 2, "Three"), (UP, 1, "Two")] {
            user.press(key);
            scene.wait_focused(place);
            wait_until("the event", || !ui.events.borrow().is_empty());
            assert_eq!(ui.take_events(), [chosen(group, option)]);
            assert_eq!(active(ui, group), [option]);
            assert_eq!(ui.value(group, PropertyId::Value), text(option));
        }
        user.press(LEFT);
        scene.wait_focused(0);
        ui.take_events();
        user.press(UP);
        ui.settle();
        assert_eq!(focused(ui, group), Some(0));
        assert_eq!(ui.take_events(), []);
    });
}

#[test]
fn space_chooses_the_option_with_the_focus_and_enter_presses_the_primary_button() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"], "");
        let (ui, group) = (&scene.ui, scene.group);
        let user = scene.user();
        scene.focus(group);
        user.press(RETURN);
        wait_until("the click", || !ui.events.borrow().is_empty());
        ui.settle();
        assert_eq!(ui.take_events(), [(scene.primary, EventKind::Click, None)]);
        assert_eq!(active(ui, group), <[&str; 0]>::default());
        user.press(SPACE);
        wait_until("the choice", || !ui.events.borrow().is_empty());
        ui.settle();
        assert_eq!(ui.take_events(), [chosen(group, "One")]);
        user.press(SPACE);
        ui.settle();
        assert_eq!(ui.take_events(), []);
        assert_eq!(active(ui, group), ["One"]);
    });
}

#[test]
fn a_click_chooses_once_and_what_the_application_sets_is_shown_in_silence() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"], "One");
        let (ui, group) = (&scene.ui, scene.group);
        let user = scene.user();
        let window = ui.gtk_window(scene.window);
        user.click(&window, &buttons(ui, group)[1]);
        wait_until("the choice", || !ui.events.borrow().is_empty());
        ui.settle();
        assert_eq!(ui.take_events(), [chosen(group, "Two")]);
        user.click(&window, &buttons(ui, group)[1]);
        ui.settle();
        assert_eq!(ui.take_events(), []);
        for (value, shown) in [("", None), ("One", Some("One")), ("Three", None)] {
            ui.set(group, PropertyId::Value, value);
            ui.settle();
            assert_eq!(active(ui, group), Vec::from_iter(shown), "{value:?}");
            assert_eq!(ui.take_events(), []);
        }
        // What had nothing chosen can be chosen again.
        ui.app
            .perform(group, &Action::SetValue("Two".into()))
            .unwrap();
        ui.settle();
        assert_eq!(ui.take_events(), [chosen(group, "Two")]);
    });
}

#[test]
fn the_focus_stays_in_a_group_with_other_options() {
    gtk_test(|| {
        let scene = scene(&["One", "Two", "Three"], "One");
        let (ui, group) = (&scene.ui, scene.group);
        let _user = scene.user();
        scene.focus(group);
        // Fewer, more and others, with the chosen one elsewhere and nowhere.
        for (options, value, place) in [
            (&["Three", "Two", "One"][..], "One", 2),
            (&["One"][..], "One", 0),
            (&["Four", "Five", "One", "Six"][..], "One", 2),
            (&["Four", "Five"][..], "One", 0),
        ] {
            ui.set(group, PropertyId::Options, list(options));
            ui.set(group, PropertyId::Value, value);
            ui.settle();
            assert_eq!(focused(ui, group), Some(place), "{options:?}");
            assert_eq!(buttons(ui, group).len(), options.len());
            assert_eq!(ui.take_events(), []);
        }
        ui.set(group, PropertyId::Options, list(&[]));
        ui.settle();
        let window = ui.gtk_window(scene.window);
        assert_eq!(gtk4::prelude::GtkWindowExt::focus(&window), None);
        let refused = ui.app.perform(group, &Action::Focus);
        assert!(
            matches!(refused, Err(ActionError::Failed(_))),
            "{refused:?}"
        );
    });
}

#[test]
fn the_focus_goes_to_the_value_that_comes_with_or_after_the_options() {
    gtk_test(|| {
        let scene = scene(&["One", "Two"], "One");
        let (ui, group) = (&scene.ui, scene.group);
        let user = scene.user();
        scene.focus(group);
        // In one turn, the options first.
        ui.set(group, PropertyId::Options, list(&["Four", "Five"]));
        ui.set(group, PropertyId::Value, "Five");
        ui.settle();
        assert_eq!(focused(ui, group), Some(1));
        // The value alone, and one that no option has moves nothing.
        ui.set(group, PropertyId::Value, "Four");
        ui.settle();
        assert_eq!(focused(ui, group), Some(0));
        ui.set(group, PropertyId::Value, "");
        ui.settle();
        assert_eq!(focused(ui, group), Some(0));
        assert_eq!(ui.take_events(), []);
        // Tab goes on out of the group from there, and comes back to what the
        // user's tools have chosen meanwhile.
        ui.app
            .perform(group, &Action::SetValue("Five".into()))
            .unwrap();
        ui.settle();
        user.press(TAB);
        wait_until("the button below", || scene.has_focus(scene.below));
        user.shift_press(TAB);
        scene.wait_focused(1);
        scene.focus(scene.above);
        ui.app
            .perform(group, &Action::SetValue("Four".into()))
            .unwrap();
        ui.settle();
        assert!(scene.has_focus(scene.above));
        user.press(TAB);
        scene.wait_focused(0);
    });
}

#[test]
fn a_focused_group_that_moves_and_gets_other_options_keeps_the_focus() {
    gtk_test(|| {
        // With the button that had it and without.
        for (options, value, place) in [
            (&["Two", "One"][..], "Two", 0),
            (&["Two", "One"][..], "One", 1),
            (&["Six"][..], "One", 0),
        ] {
            let scene = scene(&["Three", "One"], "One");
            let (ui, group) = (&scene.ui, scene.group);
            let _user = scene.user();
            scene.focus(group);
            let column = ui.app.parent(group).unwrap().unwrap();
            ui.app.detach(group).unwrap();
            ui.app.insert(column, group, 0).unwrap();
            ui.set(group, PropertyId::Value, value);
            ui.set(group, PropertyId::Options, list(options));
            ui.settle();
            assert_eq!(focused(ui, group), Some(place), "{options:?} {value}");
            assert_eq!(ui.take_events(), []);
        }
    });
}

#[test]
fn a_group_that_is_disabled_or_hidden_loses_the_focus_and_takes_it_again_later() {
    gtk_test(|| {
        for property in [PropertyId::Enabled, PropertyId::Visible] {
            let scene = scene(&["One", "Two"], "Two");
            let (ui, group) = (&scene.ui, scene.group);
            let user = scene.user();
            scene.focus(group);
            ui.set(group, property, false);
            ui.settle();
            assert_eq!(focused(ui, group), None, "{property:?}");
            ui.set(group, property, true);
            ui.settle();
            scene.focus(scene.above);
            user.press(TAB);
            scene.wait_focused(1);
            assert_eq!(ui.take_events(), [], "{property:?}");
        }
    });
}

/// A group that is higher than the ScrollView that it is in: what has the focus
/// is in view, as that is what the arrows choose.
#[test]
fn the_option_with_the_focus_is_in_view() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.set(window, PropertyId::Title, "Sides");
        let view = ui.add(window, WidgetKind::ScrollView, &[]);
        let column = ui.add(view, WidgetKind::Column, &[]);
        let texts: Vec<String> = (0..40).map(|n| format!("Option {n}")).collect();
        let options: Vec<&str> = texts.iter().map(String::as_str).collect();
        let set = [
            (PropertyId::Options, list(&options)),
            (PropertyId::Value, text("Option 25")),
        ];
        let group = ui.add(column, WidgetKind::RadioGroup, &set);
        ui.settle();
        let user = User::at(&ui.gtk_window(window));
        let is_in_view = |place: usize| {
            let view: gtk4::Widget = ui.widget(view);
            let button = buttons(&ui, group)[place].clone();
            let at = button.compute_bounds(&view).unwrap();
            at.y() >= 0.0 && at.y() + at.height() <= view.height() as f32
        };
        assert!(!is_in_view(25));
        ui.app.perform(group, &Action::Focus).unwrap();
        ui.settle();
        assert!(is_in_view(25), "after the action");
        for place in 26..36 {
            user.press(DOWN);
            wait_until("the next option", || focused(&ui, group) == Some(place));
            ui.settle();
            assert!(is_in_view(place), "{place}");
        }
    });
}

#[test]
fn a_dialog_gives_its_first_focus_to_the_option_that_tab_goes_to() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 300.0);
        let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
        let column = ui.add(dialog, WidgetKind::Column, &[]);
        ui.add(column, WidgetKind::RadioGroup, &[]);
        let set = [
            (PropertyId::Options, list(&["One", "Two"])),
            (PropertyId::Value, text("Two")),
        ];
        let group = ui.add(column, WidgetKind::RadioGroup, &set);
        let set = [
            (PropertyId::Text, text("OK")),
            (PropertyId::Primary, true.into()),
        ];
        ui.add(column, WidgetKind::Button, &set);
        ui.app.open(dialog, window).unwrap();
        ui.settle();
        // Which of its own has the focus, whether or not the Dialog has the keyboard.
        let kept = gtk4::prelude::GtkWindowExt::focus(&ui.gtk_window(dialog));
        assert_eq!(kept, Some(buttons(&ui, group)[1].clone().upcast()));
    });
}

#[test]
fn tab_passes_over_a_group_without_options() {
    gtk_test(|| {
        let scene = scene(&[], "");
        let user = scene.user();
        scene.focus(scene.above);
        user.press(TAB);
        wait_until("the button below", || scene.has_focus(scene.below));
        assert_eq!(scene.ui.widget::<gtk4::Widget>(scene.group).height(), 0);
    });
}

#[test]
fn two_groups_know_nothing_of_each_other() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 300.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let set = [
            (PropertyId::Options, list(&["One", "Two"])),
            (PropertyId::Value, text("One")),
        ];
        let first = ui.add(column, WidgetKind::RadioGroup, &set);
        let second = ui.add(column, WidgetKind::RadioGroup, &set);
        ui.settle();
        ui.app
            .perform(second, &Action::SetValue("Two".into()))
            .unwrap();
        ui.settle();
        assert_eq!(active(&ui, first), ["One"]);
        assert_eq!(active(&ui, second), ["Two"]);
    });
}

#[test]
fn the_group_has_the_name_and_each_option_its_text_place_and_state() {
    use gtk4::AccessibleProperty::{Description, Label};
    use gtk4::AccessibleRelation::{PosInSet, SetSize};
    gtk_test(|| {
        let scene = scene(&["One", "Two"], "Two");
        let (ui, group) = (&scene.ui, scene.group);
        ui.set(group, PropertyId::AccessibleLabel, "Sides");
        ui.set(group, PropertyId::AccessibleDescription, "Of the paper");
        ui.settle();
        let outer: gtk4::Widget = ui.widget(group);
        assert_eq!(outer.accessible_role(), gtk4::AccessibleRole::RadioGroup);
        assert!(has(&outer, Label, c"Sides"));
        assert!(has(&outer, Description, c"Of the paper"));
        for (place, (button, option)) in (1..).zip(buttons(ui, group).iter().zip([c"One", c"Two"]))
        {
            assert_eq!(button.accessible_role(), gtk4::AccessibleRole::Radio);
            assert!(has(button, Label, option));
            assert_eq!(relation(button.upcast_ref(), PosInSet), Some(place));
            assert_eq!(relation(button.upcast_ref(), SetSize), Some(2));
            let state = gtk4::AccessibleState::Checked;
            let checked = gtk4::AccessibleTristate::True.into_glib();
            let is_checked = has_state(button.upcast_ref(), state, checked);
            assert_eq!(is_checked, place == 2, "{option:?}");
        }
    });
}

#[test]
fn a_single_option_is_a_radio_button_too() {
    gtk_test(|| {
        let scene = scene(&["Only"], "");
        let only = &buttons(&scene.ui, scene.group)[0];
        assert_eq!(only.accessible_role(), gtk4::AccessibleRole::Radio);
        let name = only.first_child().map(|child| child.css_name());
        assert_eq!(name.as_deref(), Some("radio"));
    });
}

/// The options lie one below the other, and a frame that is too small for them
/// does to the group what it does to a Checkbox: GTK keeps its size.
#[test]
fn the_options_lie_below_each_other_and_keep_their_size() {
    gtk_test(|| {
        let scene = scene(&["One", "A much longer option"], "One");
        let (ui, group) = (&scene.ui, scene.group);
        let outer: gtk4::Widget = ui.widget(group);
        let [first, second] = [0, 1].map(|place| {
            let button = buttons(ui, group)[place].clone();
            button.compute_bounds(&outer).unwrap()
        });
        assert_eq!(first.y(), 0.0);
        assert_eq!(second.y(), first.height());
        assert_eq!(second.x(), first.x());
        assert_eq!(outer.height() as f32, first.height() + second.height());
        let natural = (outer.width(), outer.height());
        ui.set(group, PropertyId::Width, crate::support::px(40.0));
        ui.set(group, PropertyId::Height, crate::support::px(10.0));
        ui.settle();
        assert_eq!(outer.width(), natural.0);
        assert_eq!(outer.height(), natural.1);
        assert_eq!(ui.core_place(group)[2..], [40.0, 10.0]);
    });
}
