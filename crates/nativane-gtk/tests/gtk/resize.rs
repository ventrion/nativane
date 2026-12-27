//! The action `resize`, which does what a user does with the border of a
//! window. The answer of the inspection is what GTK shows when it has drawn
//! for the first time with no turn left to run.

use std::time::{Duration, Instant};

use gtk4::prelude::*;
use nativane_core::{Action, NodeId, PropertyId, WidgetKind};

use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::User;

/// How long the inspection waits for a picture before it answers without one.
const PATIENCE_OF_AN_ANSWER: Duration = Duration::from_secs(1);

/// Resizes a window and waits as the inspection does. Returns the size that
/// the answer has.
#[track_caller]
fn resize(ui: &Ui, window: NodeId, width: Option<f64>, height: Option<f64>) -> [f64; 2] {
    let start = Instant::now();
    ui.app
        .perform(window, &Action::Resize { width, height })
        .unwrap();
    ui.app.request_drawing(window).unwrap();
    wait_until("the answer", || {
        !ui.app.is_turn_requested() && ui.app.is_current(window).unwrap()
    });
    assert!(
        start.elapsed() < PATIENCE_OF_AN_ANSWER,
        "{:?}",
        start.elapsed()
    );
    let frame = ui.app.observe(window).unwrap().unwrap().frame;
    assert_eq!(ui.gtk.take_errors(), Vec::new(), "turn errors");
    [frame.width, frame.height]
}

/// A window with a wrapping text of several lines and three buttons.
fn form(ui: &Ui) -> (NodeId, NodeId, [NodeId; 3]) {
    let window = ui.window(300.0, 200.0);
    ui.set(window, PropertyId::Title, "Resized");
    let column = ui.add(window, WidgetKind::Column, &[]);
    let words = "a few words that need more lines the narrower they get ".repeat(3);
    let wrapping = [
        (PropertyId::Text, text(&words)),
        (PropertyId::Wrap, true.into()),
    ];
    let label = ui.add(column, WidgetKind::Label, &wrapping);
    let buttons = ["One", "Two", "Three"].map(|label| {
        let set = [(PropertyId::Text, text(label))];
        ui.add(column, WidgetKind::Button, &set)
    });
    ui.settle();
    (window, label, buttons)
}

/// Everything in the window is where the core has put it, and inside it.
#[track_caller]
fn assert_laid_out(ui: &Ui, window: NodeId, label: NodeId, buttons: [NodeId; 3]) {
    let [first, second, third] = buttons;
    ui.assert_placed(window, &[label, first, second, third]);
    let [_, top, _, height] = ui.place(window, third);
    let [width, bottom] = ui.content_size(window).map(f64::from);
    assert!(top + height <= bottom + 1.0, "{top} + {height} > {bottom}");
    assert!(ui.place(window, label)[2] <= width + 1.0);
}

#[test]
fn the_answer_to_resize_has_the_new_size() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, label, buttons) = form(&ui);
        for (width, height, got) in [
            (Some(500.0), Some(350.0), [500.0, 350.0]),
            // One of the two may be left out, and a fraction is rounded.
            (Some(400.4), None, [400.0, 350.0]),
            (None, Some(280.0), [400.0, 280.0]),
            // The size that it has already.
            (Some(400.0), Some(280.0), [400.0, 280.0]),
            (None, Some(280.0), [400.0, 280.0]),
        ] {
            assert_eq!(resize(&ui, window, width, height), got);
            assert_laid_out(&ui, window, label, buttons);
        }
        assert_eq!(ui.value(window, PropertyId::Width), px(300.0));
        assert_eq!(ui.value(window, PropertyId::Height), px(200.0));
        // The application asks for a size as before.
        ui.set(window, PropertyId::Width, px(350.0));
        wait_until("its width", || ui.content_size(window) == [350, 280]);
    });
}

#[test]
fn resize_answers_with_the_size_that_a_window_is_no_smaller_than() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, label, buttons) = form(&ui);
        let smallest = resize(&ui, window, Some(1.0), Some(1.0));
        assert!(smallest[0] > 20.0 && smallest[0] < 300.0, "{smallest:?}");
        assert!(smallest[1] > 100.0, "{smallest:?}");
        assert_laid_out(&ui, window, label, buttons);
        // Nothing is left to wait for.
        assert_eq!(resize(&ui, window, Some(1.0), Some(1.0)), smallest);
        assert_eq!(resize(&ui, window, Some(1.0), None), smallest);
    });
}

/// The minimum height at a width is known only once the window has it.
#[test]
fn the_answer_to_resize_is_right_after_narrowing_and_widening() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, label, buttons) = form(&ui);
        for _ in 0..3 {
            // The text takes more lines than the height has room for.
            let [width, height] = resize(&ui, window, Some(150.0), Some(160.0));
            assert_eq!(width, 150.0);
            assert!(height > 160.0, "{height}");
            assert_laid_out(&ui, window, label, buttons);
            // And fewer again, so that it takes any height.
            let [width, lower] = resize(&ui, window, Some(900.0), Some(10.0));
            assert_eq!(width, 900.0);
            assert!(lower < height, "{lower}");
            assert_laid_out(&ui, window, label, buttons);
        }
    });
}

#[test]
fn a_widened_window_answers_with_a_minimum_height_that_has_not_changed() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(100.0, 120.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        for label in ["One", "Two", "Three"] {
            let set = [(PropertyId::Text, text(label))];
            ui.add(column, WidgetKind::Button, &set);
        }
        ui.settle();
        let min = ui.tap.min_sizes.borrow()[&window].height.ceil();
        assert_eq!(resize(&ui, window, Some(600.0), Some(10.0)), [600.0, min]);
        assert_eq!(resize(&ui, window, Some(700.0), Some(10.0)), [700.0, min]);
    });
}

#[test]
fn resize_leaves_a_maximized_window_as_it_is() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, ..) = form(&ui);
        let gtk_window = ui.gtk_window(window);
        User::maximize(&gtk_window);
        assert_eq!(
            resize(&ui, window, Some(500.0), Some(400.0)),
            [300.0, 200.0]
        );
        assert!(gtk_window.is_maximized());
        assert_eq!(gtk_window.default_size(), (300, 200));
    });
}

#[test]
fn resize_answers_at_once_if_the_window_manager_refuses() {
    gtk_test(|| {
        let ui = Ui::new();
        let (window, label, buttons) = form(&ui);
        let manager = User::refuse_sizes();
        assert_eq!(
            resize(&ui, window, Some(500.0), Some(400.0)),
            [300.0, 200.0]
        );
        assert!(manager.has_refused());
        assert_laid_out(&ui, window, label, buttons);
    });
}
