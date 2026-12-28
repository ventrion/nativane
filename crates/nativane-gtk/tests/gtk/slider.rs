//! A Slider and a ProgressBar.

use gtk4::prelude::*;
use nativane_core::{Action, EventKind, NodeId, PropertyId, Value, WidgetKind};

use crate::appearance::has;
use crate::support::{Ui, gtk_test, px, take_warnings, text, wait_until};
use crate::x11::User;

/// Keys, as X11 names them.
const HOME: u32 = 0xff50;
const LEFT: u32 = 0xff51;
const UP: u32 = 0xff52;
const RIGHT: u32 = 0xff53;
const DOWN: u32 = 0xff54;
const PAGE_UP: u32 = 0xff55;
const PAGE_DOWN: u32 = 0xff56;
const END: u32 = 0xff57;

/// A window with one Slider, 200 wide.
fn slider(set: &[(PropertyId, Value)]) -> (Ui, NodeId, NodeId) {
    let ui = Ui::new();
    let window = ui.window(300.0, 200.0);
    ui.set(window, PropertyId::Title, "Slider");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let slider = ui.add(column, WidgetKind::Slider, set);
    ui.set(slider, PropertyId::Width, px(200.0));
    ui.listen(slider, EventKind::Change);
    ui.settle();
    (ui, window, slider)
}

/// The numbers of the events that have arrived.
fn changes(ui: &Ui) -> Vec<f64> {
    let events = ui.take_events().into_iter();
    let number = |(_, _, value)| match value {
        Some(Value::F64(number)) => number,
        other => panic!("{other:?}"),
    };
    events.map(number).collect()
}

fn number(number: f64) -> Value {
    Value::F64(number)
}

#[test]
fn the_keys_move_a_slider_by_a_step_a_tenth_and_to_its_limits() {
    gtk_test(|| {
        let (ui, window, node) = slider(&[(PropertyId::Number, number(30.0))]);
        let scale: gtk4::Scale = ui.widget(node);
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);
        ui.app.perform(node, &Action::Focus).unwrap();
        wait_until("the focus", || scale.has_focus());
        assert!(ui.app.observe(node).unwrap().unwrap().focused);
        for (key, value) in [
            (RIGHT, 31.0),
            (UP, 32.0),
            (LEFT, 31.0),
            (DOWN, 30.0),
            (PAGE_UP, 40.0),
            (PAGE_DOWN, 30.0),
            (END, 100.0),
            (HOME, 0.0),
        ] {
            user.press(key);
            wait_until("the event", || !ui.events.borrow().is_empty());
            ui.settle();
            assert_eq!(changes(&ui), [value], "after {key:x}");
            assert_eq!(ui.value(node, PropertyId::Number), number(value));
            assert_eq!(scale.value(), value);
        }
        // At the limit there is nowhere to go, and nothing to tell.
        user.press(LEFT);
        user.press(RIGHT);
        wait_until("the event", || !ui.events.borrow().is_empty());
        ui.settle();
        assert_eq!(changes(&ui), [1.0]);
    });
}

#[test]
fn a_drag_tells_of_every_step_that_it_passes() {
    gtk_test(|| {
        let step = [(PropertyId::Step, number(25.0))];
        let (ui, window, node) = slider(&step);
        let scale: gtk4::Scale = ui.widget(node);
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);
        // From the handle at the left end to the right one and back a bit.
        let places = [0.04, 0.3, 0.5, 0.52, 0.75, 1.0, 0.75];
        let values = [0.0, 25.0, 50.0, 50.0, 75.0, 100.0, 75.0];
        user.drag(&gtk, &scale, &places, |place| {
            wait_until("the handle", || scale.value() == values[place]);
            ui.settle();
        });
        assert_eq!(changes(&ui), [25.0, 50.0, 75.0, 100.0, 75.0]);
        ui.settle();
        assert_eq!(ui.value(node, PropertyId::Number), number(75.0));
        assert_eq!(scale.value(), 75.0);
    });
}

fn window_column(ui: &Ui, window: NodeId) -> NodeId {
    ui.app.children(window).unwrap()[0]
}

/// A Button below a Slider. Its click comes after all that the pointer did
/// before, so what has not happened by then does not happen.
fn button_below(ui: &Ui, window: NodeId) -> NodeId {
    let column = window_column(ui, window);
    let button = ui.add(
        column,
        WidgetKind::Button,
        &[(PropertyId::Text, text("Go"))],
    );
    ui.listen(button, EventKind::Click);
    ui.settle();
    button
}

fn click(ui: &Ui, user: &User, window: NodeId, button: NodeId) {
    let gtk = ui.gtk_window(window);
    let widget: gtk4::Widget = ui.widget(button);
    user.click(&gtk, &widget);
    let is_there = || {
        ui.events
            .borrow()
            .last()
            .is_some_and(|last| last.node == button)
    };
    wait_until("the click", is_there);
    ui.settle();
    assert_eq!(ui.events.borrow_mut().pop().unwrap().kind, EventKind::Click);
}

#[test]
fn a_drag_ends_where_the_slider_is_disabled_hidden_or_destroyed() {
    for how in ["disabled", "hidden", "destroyed"] {
        gtk_test(move || {
            let (ui, window, node) = slider(&[(PropertyId::Step, number(25.0))]);
            let button = button_below(&ui, window);
            let scale: gtk4::Scale = ui.widget(node);
            let gtk = ui.gtk_window(window);
            let user = User::at(&gtk);
            user.drag(&gtk, &scale, &[0.04, 0.5, 0.75], |place| {
                if place == 1 {
                    wait_until("the handle", || scale.value() == 50.0);
                    ui.settle();
                    match how {
                        "disabled" => ui.set(node, PropertyId::Enabled, false),
                        "hidden" => ui.set(node, PropertyId::Visible, false),
                        _ => ui.app.destroy(node).unwrap(),
                    }
                }
                ui.settle();
            });
            click(&ui, &user, window, button);
            assert_eq!(changes(&ui), [50.0], "{how}");
            if how == "destroyed" {
                return;
            }
            ui.set(node, PropertyId::Enabled, true);
            ui.set(node, PropertyId::Visible, true);
            ui.settle();
            assert_eq!(scale.value(), 50.0, "{how}");
            assert_eq!(ui.value(node, PropertyId::Number), number(50.0));
            ui.app.perform(node, &Action::Focus).unwrap();
            wait_until("the focus", || scale.has_focus());
            user.press(RIGHT);
            wait_until("the event", || !ui.events.borrow().is_empty());
            assert_eq!(changes(&ui), [75.0], "{how}");
        });
    }
}

#[test]
fn a_value_can_be_corrected_during_a_drag() {
    gtk_test(|| {
        let (ui, window, node) = slider(&[(PropertyId::Step, number(25.0))]);
        let button = button_below(&ui, window);
        let app = ui.app.clone();
        let handler = move |event: &nativane_core::Event| {
            if let Some(Value::F64(value)) = event.value {
                app.set(node, PropertyId::Number, value.min(50.0)).unwrap();
            }
        };
        ui.app
            .set_handler(node, EventKind::Change, handler)
            .unwrap();
        let scale: gtk4::Scale = ui.widget(node);
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);
        user.drag(&gtk, &scale, &[0.04, 0.3, 1.0, 0.75, 0.3, 1.0], |place| {
            let shown = [0.0, 25.0, 50.0, 50.0, 25.0, 50.0][place];
            wait_until("the handle", || scale.value() == shown);
            ui.settle();
        });
        click(&ui, &user, window, button);
        assert_eq!(scale.value(), 50.0);
        assert_eq!(ui.value(node, PropertyId::Number), number(50.0));
    });
}

#[test]
fn the_wheel_does_not_move_a_slider_but_scrolls_the_view_it_is_in() {
    gtk_test(|| {
        let (ui, window, node) = slider(&[(PropertyId::Number, number(30.0))]);
        let button = button_below(&ui, window);
        let scale: gtk4::Scale = ui.widget(node);
        let gtk = ui.gtk_window(window);
        let user = User::at(&gtk);
        ui.app.perform(node, &Action::Focus).unwrap();
        user.point(&gtk, &scale);
        user.turn_wheel();
        click(&ui, &user, window, button);
        assert_eq!(changes(&ui), Vec::<f64>::new());
        assert_eq!(scale.value(), 30.0);

        let view = ui.add(window_column(&ui, window), WidgetKind::ScrollView, &[]);
        ui.set(view, PropertyId::Height, px(100.0));
        let column = ui.add(view, WidgetKind::Column, &[]);
        ui.app.append(column, node).unwrap();
        ui.add(
            column,
            WidgetKind::Label,
            &[(PropertyId::Height, px(1000.0))],
        );
        ui.settle();
        let scrolled: gtk4::ScrolledWindow = ui.widget(view);
        user.point(&gtk, &scale);
        user.turn_wheel();
        wait_until("the view to scroll", || {
            scrolled.vadjustment().value() > 0.0
        });
        ui.settle();
        assert_eq!(changes(&ui), Vec::<f64>::new());
        assert_eq!(scale.value(), 30.0);
    });
}

#[test]
fn a_slider_shows_the_nearest_number_that_it_allows() {
    gtk_test(|| {
        // The value comes before the limits that make room for it.
        let set = [(PropertyId::Number, number(500.0))];
        let (ui, _, node) = slider(&set);
        let scale: gtk4::Scale = ui.widget(node);
        assert_eq!(scale.value(), 100.0);
        ui.set(node, PropertyId::Maximum, 1000.0);
        ui.settle();
        assert_eq!(scale.value(), 500.0);
        ui.set(node, PropertyId::Step, 300.0);
        ui.set(node, PropertyId::Minimum, 100.0);
        ui.settle();
        assert_eq!(scale.value(), 400.0);
        let adjustment = scale.adjustment();
        assert_eq!([adjustment.lower(), adjustment.upper()], [100.0, 1000.0]);
        // No room and no steps, limits further apart than any number.
        ui.set(node, PropertyId::Maximum, 0.0);
        ui.settle();
        assert_eq!(scale.value(), 100.0);
        ui.set(node, PropertyId::Minimum, f64::MIN);
        ui.set(node, PropertyId::Maximum, f64::MAX);
        ui.set(node, PropertyId::Step, 0.0);
        ui.set(node, PropertyId::Number, 0.0);
        ui.settle();
        assert_eq!(scale.value(), 0.0);
        assert!(adjustment.upper().is_finite() && adjustment.lower().is_finite());
        assert_eq!(changes(&ui), Vec::<f64>::new());
        assert_eq!(ui.value(node, PropertyId::Number), number(0.0));
    });
}

#[test]
fn a_slider_and_a_progress_bar_keep_the_frame_they_are_given() {
    gtk_test(|| {
        // No control of GTK is lower or narrower than its decoration.
        for [width, height] in [[60.0, 40.0], [60.0, 90.0], [280.0, 34.0]] {
            for kind in [WidgetKind::Slider, WidgetKind::ProgressBar] {
                let ui = Ui::new();
                let window = ui.window(300.0, 200.0);
                let column = ui.add(window, WidgetKind::Column, &[]);
                let size = [
                    (PropertyId::Width, px(width)),
                    (PropertyId::Height, px(height)),
                ];
                let node = ui.add(column, kind, &size);
                ui.settle();
                assert_eq!(ui.core_place(node)[2..], [width, height]);
                ui.assert_placed(window, &[node]);
                assert_eq!(take_warnings(), Vec::<String>::new(), "{kind:?}");
            }
        }
        // A frame smaller than its handle is overflowed by a Slider.
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let small = [(PropertyId::Width, px(5.0)), (PropertyId::Height, px(5.0))];
        let node = ui.add(column, WidgetKind::Slider, &small);
        ui.settle();
        let observed = ui.app.observe(node).unwrap().unwrap();
        assert!(observed.content_size.height > 5.0, "{observed:?}");
        assert_eq!(take_warnings(), Vec::<String>::new());
    });
}

#[test]
fn a_bar_is_named_and_as_wide_as_a_field_by_itself() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let name = [(PropertyId::AccessibleLabel, text("Volume"))];
        let slider = ui.add(column, WidgetKind::Slider, &name);
        let progress = ui.add(column, WidgetKind::ProgressBar, &name);
        ui.settle();
        assert_eq!(ui.core_place(slider)[2], 160.0);
        assert_eq!(ui.core_place(progress)[2], 160.0);
        ui.assert_placed(window, &[slider, progress]);
        let scale: gtk4::Scale = ui.widget(slider);
        let outer: gtk4::Box = ui.widget(progress);
        let bar = outer.first_child().and_downcast::<gtk4::ProgressBar>();
        let label = gtk4::AccessibleProperty::Label;
        assert!(has(&scale, label, c"Volume"));
        assert!(has(&bar.unwrap(), label, c"Volume"));
    });
}

#[test]
fn a_progress_bar_shows_its_part_and_moves_only_while_it_is_shown() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(300.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let set = [
            (PropertyId::Maximum, number(8.0)),
            (PropertyId::Number, number(2.0)),
        ];
        let node = ui.add(column, WidgetKind::ProgressBar, &set);
        ui.settle();
        let outer: gtk4::Box = ui.widget(node);
        let bar = outer.first_child().and_downcast::<gtk4::ProgressBar>();
        let bar = bar.unwrap();
        let pulsing = || outer.property::<bool>("pulsing");
        assert_eq!(bar.fraction(), 0.25);
        assert!(!pulsing());

        ui.set(node, PropertyId::Indeterminate, true);
        ui.settle();
        assert!(pulsing());
        ui.set(node, PropertyId::Visible, false);
        ui.settle();
        assert!(!pulsing(), "hidden");
        ui.set(node, PropertyId::Visible, true);
        ui.settle();
        assert!(pulsing(), "shown again");
        ui.set(column, PropertyId::Visible, false);
        ui.settle();
        assert!(!pulsing(), "in a hidden container");
        ui.set(column, PropertyId::Visible, true);
        ui.set(window, PropertyId::Visible, false);
        ui.settle();
        assert!(!pulsing(), "in a hidden window");
        ui.set(window, PropertyId::Visible, true);
        ui.settle();
        assert!(pulsing());

        ui.set(node, PropertyId::Indeterminate, false);
        ui.set(node, PropertyId::Number, 6.0);
        ui.settle();
        assert!(!pulsing());
        assert_eq!(bar.fraction(), 0.75);

        ui.set(node, PropertyId::Indeterminate, true);
        ui.settle();
        assert!(pulsing());
        // The test keeps the widget: destroyed, not merely forgotten.
        ui.app.destroy(node).unwrap();
        ui.settle();
        assert!(!pulsing(), "destroyed");
    });
}
