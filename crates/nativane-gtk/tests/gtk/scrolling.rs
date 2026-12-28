//! ScrollViews with a real `GtkScrolledWindow`: where their content is, how far
//! it may reach, and what scrolls it.

use gtk4::prelude::*;
use nativane_core::{Action, Align, EventKind, NodeId, PropertyId, ScrollAxis, Value, WidgetKind};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::{TAB, User};

fn stretch() -> (PropertyId, Value) {
    (PropertyId::Align, Align::Stretch.into())
}

/// A ScrollView that fills a window of 300 x 200, with a column of buttons, each
/// 50 high.
fn list(ui: &Ui, count: usize) -> (NodeId, NodeId, NodeId, Vec<NodeId>) {
    let window = ui.window(300.0, 200.0);
    ui.set(window, PropertyId::Title, "List");
    let view = ui.add(window, WidgetKind::ScrollView, &[]);
    let column = ui.add(view, WidgetKind::Column, &[]);
    let button = |index| {
        let set = [
            (PropertyId::Text, text(&format!("Button {index}"))),
            (PropertyId::Height, px(50.0)),
        ];
        ui.add(column, WidgetKind::Button, &set)
    };
    (window, view, column, (0..count).map(button).collect())
}

/// How far a vertical ScrollView is scrolled.
fn position(ui: &Ui, view: NodeId) -> f64 {
    ui.widget::<gtk4::ScrolledWindow>(view)
        .vadjustment()
        .value()
}

#[test]
fn the_content_is_where_it_is_scrolled_to() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, view, column, buttons) = list(&ui, 20);
        ui.settle();
        ui.assert_placed(window, &[view, column, buttons[0], buttons[3], buttons[19]]);
        // The theme of the tests has bars that lie over the content.
        assert_eq!(ui.core_place(column), [0.0, 0.0, 300.0, 1000.0]);

        let scrolled: gtk4::ScrolledWindow = ui.widget(view);
        assert_eq!(scrolled.vadjustment().upper(), 1000.0);
        scrolled.vadjustment().set_value(320.0);
        ui.settle();
        let observed = ui.app.observe(buttons[7]).unwrap().unwrap();
        assert_eq!(observed.frame.y, 350.0);
        assert_eq!(observed.window_frame.y, 30.0);
        assert!(!ui.app.is_out_of_view(buttons[6]).unwrap());
        assert!(ui.app.is_out_of_view(buttons[5]).unwrap());

        // The position stays while there is something, and else goes to the end.
        ui.set(buttons[19], PropertyId::Height, px(500.0));
        ui.settle();
        assert_eq!(position(&ui, view), 320.0);
        for button in &buttons[8..] {
            ui.app.destroy(*button).unwrap();
        }
        ui.settle();
        assert_eq!(position(&ui, view), 200.0);
        // Hidden and shown again.
        ui.set(view, PropertyId::Visible, false);
        ui.settle();
        ui.set(view, PropertyId::Visible, true);
        ui.settle();
        assert_eq!(position(&ui, view), 200.0);
    });
}

#[test]
fn a_bar_that_takes_room_takes_it_always() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, view, column, buttons) = list(&ui, 1);
        ui.settle();
        let settings = gtk4::Settings::default().unwrap();
        struct Reset(gtk4::Settings);
        impl Drop for Reset {
            fn drop(&mut self) {
                self.0.set_gtk_overlay_scrolling(true);
            }
        }
        let _reset = Reset(settings.clone());
        settings.set_gtk_overlay_scrolling(false);
        ui.settle();
        let bar = ui.app.computed_frame(column).unwrap().unwrap();
        let room = 300.0 - bar.width;
        assert!(room > 5.0, "{room}");
        ui.assert_placed(window, &[view, column, buttons[0]]);
        for _ in 0..10 {
            ui.add(
                column,
                WidgetKind::Button,
                &[(PropertyId::Height, px(50.0))],
            );
        }
        ui.settle();
        // Now there is a bar, just in this room.
        let after = ui.app.computed_frame(column).unwrap().unwrap();
        assert_eq!(after.width, bar.width);
        ui.assert_placed(window, &[view, column, buttons[0]]);
        let widget: gtk4::ScrolledWindow = ui.widget(view);
        let viewport = widget.child().unwrap();
        wait_until("the bar to grow", || {
            widget.width() - viewport.width() == room as i32
        });

        ui.set(view, PropertyId::Axis, ScrollAxis::Horizontal);
        ui.set(column, PropertyId::Width, px(900.0));
        ui.settle();
        ui.assert_placed(window, &[view, column, buttons[0]]);
        wait_until("the other bar", || {
            widget.height() - viewport.height() == room as i32
        });
        settings.set_gtk_overlay_scrolling(true);
        ui.settle();
        ui.assert_placed(window, &[view, column, buttons[0]]);
    });
}

/// GTK draws only what is in view, so X11 and cairo never see the size of the
/// content, which is far above that of any window.
#[test]
fn the_content_can_be_far_larger_than_any_control() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let view = ui.add(window, WidgetKind::ScrollView, &[]);
        let column = ui.add(view, WidgetKind::Column, &[]);
        let row = ui.add(
            column,
            WidgetKind::Row,
            &[(PropertyId::Height, px(3_000_000.0))],
        );
        let lines = (0..2000).map(|line| line.to_string()).collect::<Vec<_>>();
        let label = ui.add(
            column,
            WidgetKind::Label,
            &[(PropertyId::Text, text(&lines.join("\n")))],
        );
        let last = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Text, text("Last"))],
        );
        ui.listen(last, EventKind::Click);
        ui.settle();
        let frame = |node| ui.app.computed_frame(node).unwrap().unwrap();
        assert!(frame(label).height > 20_000.0);
        assert_eq!(ui.widget::<gtk4::Widget>(row).height(), 3_000_000);
        assert_eq!(
            f64::from(ui.widget::<gtk4::Widget>(label).height()),
            frame(label).height
        );

        ui.app.scroll_into_view(last).unwrap();
        ui.settle();
        assert_eq!(position(&ui, view), frame(column).height - 200.0);
        let [_, y, _, height] = ui.place(window, last);
        assert_eq!(y + height, 200.0);
        assert!(!ui.app.is_out_of_view(last).unwrap());
        for node in [window, view, column, label, last] {
            assert!(!ui.app.capture(node).unwrap().png.is_empty());
        }
        assert!(ui.app.capture(row).is_err());

        let user = User::at(&{
            ui.set(window, PropertyId::Title, "Far away");
            ui.settle();
            ui.gtk_window(window)
        });
        user.click(&ui.gtk_window(window), &ui.widget::<gtk4::Widget>(last));
        wait_until("the click", || !ui.events.borrow().is_empty());
    });
}

#[test]
fn a_node_is_shown_before_gtk_has_laid_it_out() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, view, column, buttons) = list(&ui, 20);
        // Before the window is on the screen, where GTK gives the first button the
        // focus.
        ui.app.scroll_into_view(buttons[10]).unwrap();
        ui.settle();
        assert_eq!(position(&ui, view), 350.0);
        let last = ui.add(
            column,
            WidgetKind::TextInput,
            &[(PropertyId::Height, px(50.0))],
        );
        ui.app.focus(last).unwrap();
        ui.settle();
        assert_eq!(position(&ui, view), 850.0);
        ui.assert_shown(window, last, 150.0);
        // Together with a change of the size of all that is above.
        ui.set(buttons[0], PropertyId::Height, px(400.0));
        ui.app.scroll_into_view(buttons[19]).unwrap();
        ui.app.scroll_into_view(buttons[1]).unwrap();
        ui.settle();
        assert_eq!(position(&ui, view), 400.0);
        ui.assert_shown(window, buttons[1], 0.0);
    });
}

#[test]
fn tab_shows_what_gets_the_focus() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, view, _, buttons) = list(&ui, 20);
        ui.settle();
        let user = User::at(&ui.gtk_window(window));
        ui.app.focus(buttons[3]).unwrap();
        ui.settle();
        assert_eq!(position(&ui, view), 0.0);
        user.press(TAB);
        let is_focused = |node| ui.app.observe(node).unwrap().unwrap().focused;
        wait_until("the next button", || is_focused(buttons[4]));
        assert_eq!(position(&ui, view), 50.0);
        user.shift_press(TAB);
        wait_until("the button before", || is_focused(buttons[3]));
        assert_eq!(position(&ui, view), 50.0);
        ui.app.perform(buttons[19], &Action::Focus).unwrap();
        assert_eq!(position(&ui, view), 800.0);
        // The focus that a moved node keeps does not scroll.
        let widget: gtk4::ScrolledWindow = ui.widget(view);
        widget.vadjustment().set_value(0.0);
        let column = ui.app.parent(buttons[19]).unwrap().unwrap();
        ui.app.insert(column, buttons[19], 18).unwrap();
        ui.settle();
        assert!(is_focused(buttons[19]));
        assert_eq!(position(&ui, view), 0.0);
    });
}

#[test]
fn the_wheel_scrolls_the_view_but_first_what_is_hosted_in_it() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        ui.set(window, PropertyId::Title, "Wheel");
        let view = ui.add(window, WidgetKind::ScrollView, &[]);
        let column = ui.add(view, WidgetKind::Column, &[stretch()]);
        let size = [(PropertyId::Height, px(150.0))];
        let host = ui.add(column, WidgetKind::NativeHost, &size);
        let below = ui.add(
            column,
            WidgetKind::Button,
            &[(PropertyId::Height, px(1000.0))],
        );
        let inner = gtk4::ScrolledWindow::new();
        inner.set_child(Some(&gtk4::Label::new(Some(&"line\n".repeat(100)))));
        nativane_gtk::attach(&ui.app, host, &inner).unwrap();
        ui.settle();

        let user = User::at(&ui.gtk_window(window));
        user.point(&ui.gtk_window(window), &inner);
        user.turn_wheel();
        wait_until("the hosted view to scroll", || {
            inner.vadjustment().value() > 0.0
        });
        ui.settle();
        assert_eq!(position(&ui, view), 0.0);

        // The host moves with the content, and is cut off at the edge.
        let widget: gtk4::ScrolledWindow = ui.widget(view);
        widget.vadjustment().set_value(140.0);
        ui.settle();
        assert_eq!(ui.place(window, host)[1], -140.0);
        let content = ui.content(window);
        let picked = content.pick(100.0, 20.0, gtk4::PickFlags::DEFAULT).unwrap();
        let button: gtk4::Widget = ui.widget(below);
        assert!(picked == button || picked.is_ancestor(&button));
        user.point(&ui.gtk_window(window), &widget);
        user.turn_wheel();
        wait_until("the view to scroll", || position(&ui, view) > 140.0);
    });
}

/// A size that GTK does not want for a `GtkScrolledWindow`.
#[test]
fn a_view_can_be_lower_than_its_bar() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let view = ui.add(
            column,
            WidgetKind::ScrollView,
            &[(PropertyId::Height, px(10.0))],
        );
        let content = ui.add(view, WidgetKind::Button, &[(PropertyId::Height, px(500.0))]);
        let below = ui.add(column, WidgetKind::Button, &[]);
        ui.settle();
        ui.assert_placed(window, &[view, content, below]);
        assert_eq!(ui.place(window, view)[3], 10.0);
    });
}

/// The width decides the height, and the height how far GTK can scroll, all while
/// GTK allocates the window.
#[test]
fn a_text_wraps_anew_when_the_window_is_resized() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let view = ui.add(window, WidgetKind::ScrollView, &[]);
        let words = "word ".repeat(400);
        let label = ui.add(view, WidgetKind::Label, &[(PropertyId::Text, text(&words))]);
        ui.settle();
        let widget: gtk4::ScrolledWindow = ui.widget(view);
        for (width, height) in [(500, 150), (200, 300), (450, 120)] {
            ui.resize(window, width, height);
            ui.settle();
            assert_eq!(ui.content_size(window), [width, height]);
            ui.assert_placed(window, &[view, label]);
            let frame = ui.app.computed_frame(label).unwrap().unwrap();
            assert!(frame.height > f64::from(height));
            assert_eq!(widget.vadjustment().upper(), frame.height.round());
        }
        let natural = ui.widget::<gtk4::Label>(label);
        assert!(natural.measure(gtk4::Orientation::Horizontal, -1).1 > 450);
    });
}
