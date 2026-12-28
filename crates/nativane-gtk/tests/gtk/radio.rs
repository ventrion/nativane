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
