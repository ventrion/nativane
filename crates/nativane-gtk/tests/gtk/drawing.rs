//! When GTK shows what a turn has changed, and how the backend says so.

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;

use gtk4::prelude::*;
use nativane_core::{Action, Moment, NodeId, PropertyId, Rect, WidgetKind};

use crate::appearance::decode;
use crate::support::{Ui, gtk_test, px, text, wait_until};
use crate::x11::User;

/// What the platform showed of a node each time that it had drawn.
fn seen(ui: &Ui, node: NodeId) -> Rc<RefCell<Vec<Option<Rect>>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let frames = Rc::clone(&seen);
    ui.app.watch(move |app, moment| {
        if moment == Moment::Drawn {
            let observed = app.observe(node).unwrap();
            frames.borrow_mut().push(observed.map(|o| o.frame));
        }
        ControlFlow::Continue(())
    });
    seen
}

fn width(frame: Option<Rect>) -> f64 {
    frame.map_or(0.0, |frame| frame.width)
}

fn is_current(ui: &Ui, window: NodeId) -> bool {
    ui.app.is_current(window).unwrap()
}

/// Waits for one drawing and returns the width of the node in it.
fn next_width(ui: &Ui, window: NodeId, seen: &RefCell<Vec<Option<Rect>>>) -> f64 {
    ui.app.run_turn().unwrap();
    assert!(!is_current(ui, window));
    ui.app.request_drawing(window).unwrap();
    // Not out of the request.
    assert_eq!(seen.borrow().len(), 0);
    wait_until("a picture", || !seen.borrow().is_empty());
    let frames = seen.take();
    assert_eq!(frames.len(), 1);
    assert!(is_current(ui, window));
    width(frames[0])
}

#[test]
fn the_first_picture_after_a_change_shows_it() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let fixed = [(PropertyId::Width, px(100.0))];
        let node = ui.add(column, WidgetKind::Column, &fixed);
        let seen = seen(&ui, node);
        assert_eq!(next_width(&ui, window, &seen), 100.0);
        for step in 1..=20 {
            let next = 100.0 + 10.0 * f64::from(step);
            ui.set(node, PropertyId::Width, px(next));
            assert_eq!(next_width(&ui, window, &seen), next);
        }
        // Nothing to wait for, and nobody is told of pictures nobody wants.
        ui.app.request_drawing(window).unwrap();
        ui.settle();
        assert!(is_current(&ui, window) && seen.borrow().is_empty());
    });
}

#[test]
fn a_window_has_its_last_size_when_it_is_current() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 200.0);
        ui.add(window, WidgetKind::Column, &[]);
        let seen = seen(&ui, window);
        assert_eq!(next_width(&ui, window, &seen), 400.0);
        for step in 0..10 {
            let last = 300.0 + 10.0 * f64::from(step);
            for next in [last, 500.0, last] {
                ui.set(window, PropertyId::Width, px(next));
                ui.app.run_turn().unwrap();
            }
            ui.set(window, PropertyId::Height, px(210.0 + f64::from(step)));
            assert_eq!(next_width(&ui, window, &seen), last);
        }

        // Nothing of a hidden one is shown. It comes back as it is by then.
        ui.set(window, PropertyId::Visible, false);
        ui.app.run_turn().unwrap();
        assert!(is_current(&ui, window));
        ui.set(window, PropertyId::Width, px(350.0));
        ui.app.run_turn().unwrap();
        assert!(is_current(&ui, window));
        ui.set(window, PropertyId::Visible, true);
        assert_eq!(next_width(&ui, window, &seen), 350.0);
    });
}

#[test]
fn a_window_that_gtk_does_not_draw_is_not_current() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 200.0);
        ui.set(window, PropertyId::Title, "Away");
        let column = ui.add(window, WidgetKind::Column, &[]);
        let node = ui.add(
            column,
            WidgetKind::Column,
            &[(PropertyId::Width, px(100.0))],
        );
        let other = ui.window(300.0, 100.0);
        ui.add(other, WidgetKind::Column, &[]);
        let seen = seen(&ui, node);
        ui.settle();

        let bring_back = User::minimize(&ui.gtk_window(window));
        // What was drawn before is still true.
        assert!(is_current(&ui, window));
        ui.set(node, PropertyId::Width, px(150.0));
        ui.app.run_turn().unwrap();
        ui.app.request_drawing(window).unwrap();
        // Meanwhile another window is drawn many times.
        for step in 0..10 {
            ui.set(other, PropertyId::Width, px(310.0 + f64::from(step)));
            ui.app.run_turn().unwrap();
            ui.app.request_drawing(other).unwrap();
            wait_until("the other window", || is_current(&ui, other));
        }
        assert!(!is_current(&ui, window));
        assert_eq!(width(ui.app.observe(node).unwrap().map(|o| o.frame)), 100.0);
        seen.take();

        bring_back();
        wait_until("a picture", || is_current(&ui, window));
        assert_eq!(seen.take().last().copied().map(width), Some(150.0));
    });
}

/// GTK takes a widget only from its main loop, and the widget may change by
/// itself after that.
#[test]
fn a_platform_widget_is_in_the_picture_that_was_waited_for() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 200.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let host = ui.add(column, WidgetKind::NativeHost, &[]);
        let seen = seen(&ui, host);
        assert_eq!(next_width(&ui, window, &seen), 0.0);
        let area = gtk4::DrawingArea::new();
        area.set_content_width(70);
        area.set_content_height(20);
        nativane_gtk::attach(&ui.app, host, &area).unwrap();
        assert!(!is_current(&ui, window));
        ui.app.request_drawing(window).unwrap();
        // The picture may come before the turn that gives it its frame.
        wait_until("the widget", || {
            seen.borrow().last().copied().map(width) == Some(70.0)
        });
        assert!(ui.app.observe(host).unwrap().is_some());

        // GTK asks for the size of the widget in the next picture, and what has
        // changed then needs a turn, for which the inspection waits.
        ui.settle();
        seen.take();
        area.set_content_width(90);
        ui.app.request_drawing(window).unwrap();
        let mut had_turn = false;
        ui.app.watch(move |app, moment| {
            assert!(had_turn || moment == Moment::Turn || app.is_turn_requested());
            had_turn |= moment == Moment::Turn;
            ControlFlow::Continue(())
        });
        wait_until("a picture", || !seen.borrow().is_empty());
        ui.settle();
        seen.take();
        ui.app.request_drawing(window).unwrap();
        wait_until("a picture", || !seen.borrow().is_empty());
        assert_eq!(seen.borrow().last().copied().map(width), Some(90.0));
        seen.take();

        // One that the backend does not hear of is waited for on suspicion.
        let has_drawn = Rc::new(Cell::new(false));
        let drawn = Rc::clone(&has_drawn);
        ui.settle();
        area.set_draw_func(move |_, _, _, _| drawn.set(true));
        assert!(!has_drawn.get() && is_current(&ui, window));
        ui.app.request_drawing(window).unwrap();
        assert!(!is_current(&ui, window));
        wait_until("a picture", || !seen.borrow().is_empty());
        assert!(has_drawn.get());
    });
}

/// The minimum height follows only once the window has another width, and GTK
/// takes it later than that.
#[test]
fn a_window_is_not_current_before_it_has_grown_to_its_minimum() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(400.0, 100.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let words = "a few words that need more lines the narrower they get ".repeat(6);
        let wrapping = [
            (PropertyId::Text, text(&words)),
            (PropertyId::Wrap, true.into()),
        ];
        let label = ui.add(column, WidgetKind::Label, &wrapping);
        ui.settle();
        let (seen, content) = (seen(&ui, label), seen(&ui, window));
        ui.set(window, PropertyId::Width, px(200.0));
        ui.set(window, PropertyId::Height, px(50.0));
        assert_eq!(next_width(&ui, window, &seen), 200.0);
        // A turn may still follow, for which the inspection waits.
        while ui.app.is_turn_requested() {
            content.take();
            ui.app.run_turn().unwrap();
            ui.app.request_drawing(window).unwrap();
            wait_until("a picture", || is_current(&ui, window));
        }
        let [label, window] = [label, window].map(|node| ui.app.observe(node).unwrap().unwrap());
        assert!(label.frame.height <= window.frame.height + 1.0);
        assert!(window.frame.height > 100.0);
    });
}

/// The pixels of a picture, as blue, green, red and alpha.
fn pixels(ui: &Ui, node: NodeId) -> Vec<[u8; 4]> {
    let (_, _, bytes) = decode(&ui.app.capture(node).unwrap().png);
    bytes.as_chunks().0.to_vec()
}

fn is_red([blue, green, red, _]: &[u8; 4]) -> bool {
    *red > 200 && *green < 50 && *blue < 50
}

fn paint_red(area: &gtk4::DrawingArea) {
    area.set_draw_func(|_, cairo, _, _| {
        cairo.set_source_rgb(1.0, 0.0, 0.0);
        cairo.paint().unwrap();
    });
}

/// GTK moves the focus after it has drawn, and then drops what it has drawn.
#[test]
fn a_window_is_not_current_while_gtk_moves_the_focus() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(200.0, 150.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let host = ui.add(column, WidgetKind::NativeHost, &[]);
        let input = ui.add(column, WidgetKind::TextInput, &[]);
        let area = gtk4::DrawingArea::new();
        area.set_content_width(40);
        area.set_content_height(40);
        area.set_focusable(true);
        paint_red(&area);
        nativane_gtk::attach(&ui.app, host, &area).unwrap();
        ui.settle();
        assert!(area.grab_focus());
        ui.settle();
        assert!(pixels(&ui, window).iter().any(is_red));

        // The first picture that the window is said to be current with.
        let first = Rc::new(RefCell::new(None));
        let taken = Rc::clone(&first);
        ui.app.watch(move |app, moment| {
            if moment == Moment::Drawn && taken.borrow().is_none() {
                *taken.borrow_mut() = Some(app.capture(window).unwrap());
            }
            ControlFlow::Continue(())
        });
        area.set_visible(false);
        ui.app.request_drawing(window).unwrap();
        wait_until("a picture", || first.borrow().is_some());
        assert!(ui.app.observe(input).unwrap().unwrap().focused);
        let (_, _, bytes) = decode(&first.take().unwrap().png);
        let shown = bytes.as_chunks().0;
        assert!(!shown.iter().any(is_red), "the hidden widget");
    });
}

/// GTK also draws on its own account, as for the cursor that blinks.
#[test]
fn a_node_that_gtk_draws_again_has_its_last_picture() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(200.0, 100.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let input = ui.add(
            column,
            WidgetKind::TextInput,
            &[(PropertyId::Value, text("Ada"))],
        );
        ui.settle();
        ui.app.perform(input, &Action::Focus).unwrap();
        ui.app.request_drawing(window).unwrap();
        wait_until("a picture", || is_current(&ui, window));
        let before = pixels(&ui, input);
        assert!(before.iter().any(|pixel| *pixel != before[0]));

        ui.widget::<gtk4::Widget>(input).queue_draw();
        assert!(is_current(&ui, window));
        let after = pixels(&ui, input);
        assert!(after.iter().any(|pixel| pixel[3] != 0), "transparent");
        assert!(after == before);
    });
}

#[test]
fn a_window_without_anything_to_draw_becomes_current() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(200.0, 100.0);
        ui.add(window, WidgetKind::Column, &[]);
        ui.settle();
        assert!(pixels(&ui, window).iter().all(|pixel| pixel[3] == 255));
        let provider = gtk4::CssProvider::new();
        provider.load_from_string("* { background: none; box-shadow: none; }");
        let display = gtk4::gdk::Display::default().unwrap();
        gtk4::style_context_add_provider_for_display(&display, &provider, 900);
        ui.set(window, PropertyId::Width, px(210.0));
        ui.app.run_turn().unwrap();
        ui.app.request_drawing(window).unwrap();
        wait_until("a picture", || is_current(&ui, window));
        assert!(pixels(&ui, window).iter().all(|pixel| *pixel == [0; 4]));
        gtk4::style_context_remove_provider_for_display(&display, &provider);
    });
}

/// So GTK never keeps what it has drawn.
#[test]
fn a_widget_that_changes_after_every_picture_does_not_keep_a_window_outdated() {
    gtk_test(|| {
        let ui = Ui::new();
        let window = ui.window(200.0, 100.0);
        let column = ui.add(window, WidgetKind::Column, &[]);
        let host = ui.add(column, WidgetKind::NativeHost, &[]);
        let area = gtk4::DrawingArea::new();
        area.set_content_width(40);
        area.set_content_height(40);
        nativane_gtk::attach(&ui.app, host, &area).unwrap();
        ui.settle();
        let is_on = Rc::new(Cell::new(true));
        let (is_changing, changed) = (Rc::clone(&is_on), area.clone());
        let clock = area.frame_clock().unwrap();
        clock.connect_after_paint(move |_| {
            if is_changing.get() {
                changed.queue_draw();
            }
        });
        paint_red(&area);
        ui.app.request_drawing(window).unwrap();
        assert!(!is_current(&ui, window));
        wait_until("a picture", || is_current(&ui, window));
        for node in [window, host] {
            assert!(pixels(&ui, node).iter().any(is_red));
        }
        is_on.set(false);
        ui.settle();
    });
}
