//! A Toggle, which GTK has no single widget for, and a Separator.

use gtk4::prelude::*;
use nativane_core::{Action, EventKind, PropertyId, Value, WidgetKind};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::User;

/// The space, as X11 names it.
const SPACE: u32 = 0x20;

/// The label and the switch of a Toggle.
fn parts(ui: &Ui, node: nativane_core::NodeId) -> (gtk4::Label, gtk4::Switch) {
    let toggle: gtk4::Box = ui.widget(node);
    let label = toggle.first_child().and_downcast::<gtk4::Label>().unwrap();
    let switch = toggle.last_child().and_downcast::<gtk4::Switch>().unwrap();
    (label, switch)
}

#[test]
fn the_pointer_on_the_switch_or_its_text_and_the_space_switch_a_toggle() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.set(window, PropertyId::Title, "Settings");
        let column = ui.add(window, WidgetKind::Column, &[]);
        let set = [(PropertyId::Text, text("Dark mode"))];
        let toggle = ui.add(column, WidgetKind::Toggle, &set);
        ui.listen(toggle, EventKind::Change);
        ui.settle();
        let (label, switch) = parts(&ui, toggle);
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);
        let is_now = |on: bool| {
            wait_until("the event", || !ui.events.borrow().is_empty());
            ui.settle();
            let event = (toggle, EventKind::Change, Some(on.into()));
            assert_eq!(ui.take_events(), [event]);
            assert_eq!(ui.value(toggle, PropertyId::Checked), Value::Bool(on));
            assert_eq!(switch.is_active(), on);
        };
        user.click(&gtk, &switch);
        is_now(true);
        user.click(&gtk, &label);
        is_now(false);
        ui.app.perform(toggle, &Action::Focus).unwrap();
        wait_until("the focus", || switch.has_focus());
        assert!(ui.app.observe(toggle).unwrap().unwrap().focused);
        user.press(SPACE);
        is_now(true);
        ui.app.perform(toggle, &Action::Toggle).unwrap();
        is_now(false);
    });
}

#[test]
fn a_toggle_has_its_text_at_the_left_and_its_switch_at_the_right_end() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let wide = [(PropertyId::Width, px(260.0))];
        let toggle = ui.add(column, WidgetKind::Toggle, &wide);
        ui.set(toggle, PropertyId::Text, "Dark mode");
        let bare = ui.add(column, WidgetKind::Toggle, &[]);
        ui.settle();
        let outer: gtk4::Widget = ui.widget(toggle);
        let (label, switch) = parts(&ui, toggle);
        let place = |part: &gtk4::Widget| part.compute_bounds(&outer).unwrap();
        assert_eq!(place(label.upcast_ref()).x(), 0.0);
        let end = place(switch.upcast_ref());
        assert_eq!(end.x() + end.width(), 260.0);

        // Without a text it is as wide as its switch.
        let outer: gtk4::Widget = ui.widget(bare);
        let (label, switch) = parts(&ui, bare);
        assert!(!label.is_visible());
        let width = switch.compute_bounds(&outer).unwrap().width();
        assert_eq!(outer.compute_bounds(&outer).unwrap().width(), width);
    });
}

#[test]
fn a_separator_is_a_line_across_its_container() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let label = [(PropertyId::Text, text("abc"))];
        ui.add(column, WidgetKind::Label, &label);
        let line = ui.add(column, WidgetKind::Separator, &[]);
        let row = ui.add(column, WidgetKind::Row, &[]);
        ui.add(row, WidgetKind::Label, &label);
        ui.settle();
        let separator: gtk4::Separator = ui.widget(line);
        assert_eq!(separator.orientation(), gtk4::Orientation::Horizontal);
        assert_eq!((separator.width(), separator.height()), (300, 1));

        // The same one in a Row.
        ui.app.append(row, line).unwrap();
        ui.settle();
        assert_eq!(separator.orientation(), gtk4::Orientation::Vertical);
        let height = ui.widget::<gtk4::Widget>(row).height();
        assert!(height > 1);
        assert_eq!((separator.width(), separator.height()), (1, height));
    });
}
