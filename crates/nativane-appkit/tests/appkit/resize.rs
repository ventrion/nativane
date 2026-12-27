//! The user, or somebody else, changes the size of a window.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use nativane_appkit::objc2_app_kit::NSEventType;
use nativane_core::{Action, Align, NodeId, PropertyId, WidgetKind};
use objc2_foundation::{NSPoint, NSSize};

use crate::support::{Ui, is_tracking, repeat};

crate::tests![
    a_window_is_never_smaller_than_its_content_needs,
    a_window_that_is_too_large_reports_what_it_gets,
    the_interface_goes_on_while_the_user_drags_the_border,
    the_user_cannot_make_a_window_too_small,
    a_panic_while_the_user_drags_the_border_leaves_run,
    a_minimized_window_keeps_its_content_and_can_be_looked_at,
];

const WORDS: &str = "words that fit in one line only if the window is wide enough for them";

/// A window with a text that wraps, and a button below it.
fn wrapping(ui: &Ui) -> (NodeId, NodeId, NodeId) {
    let label = ui.text(WidgetKind::Label, WORDS);
    let button = ui.text(WidgetKind::Button, "Below");
    let (window, column) = ui.window(&[label, button]);
    ui.set(column, PropertyId::Align, Align::Stretch);
    ui.length(window, PropertyId::Width, 200.0);
    ui.settle();
    (window, label, button)
}

fn bottom(ui: &Ui, node: NodeId) -> f64 {
    let frame = ui.observe(node).window_frame;
    frame.y + frame.height
}

fn a_window_is_never_smaller_than_its_content_needs() {
    let ui = Ui::new();
    let (window, label, button) = wrapping(&ui);
    // Asks for a size as programs that arrange windows do.
    let ask = |width, height| {
        ui.native(window).setContentSize(NSSize::new(width, height));
        ui.settle();
    };
    ask(10.0, 10.0);
    let (width, height) = ui.content(window);
    assert!((50.0..200.0).contains(&width), "{width}");
    assert_eq!(height, bottom(&ui, button));
    let wrapped = ui.observe(label).frame.height;

    // Wider and lower in one step: the old minimum height does not hold.
    ask(900.0, 10.0);
    assert!(ui.observe(label).frame.height < wrapped);
    assert_eq!(ui.content(window), (900.0, bottom(&ui, button)));
    // Without another width the minimum height does not change, but holds.
    ask(950.0, 10.0);
    assert_eq!(ui.content(window), (950.0, bottom(&ui, button)));

    // The content grows, and the window with it.
    let more = format!("{WORDS}\n\n\n{WORDS}");
    ui.set(label, PropertyId::Text, more.as_str());
    ui.settle();
    assert_eq!(ui.content(window).1, bottom(&ui, button));
}

/// AppKit has a limit, and lets no window open larger than the screen.
fn a_window_that_is_too_large_reports_what_it_gets() {
    let ui = Ui::new();
    let (window, column) = ui.window(&[]);
    ui.length(window, PropertyId::Width, 20_000.0);
    ui.length(window, PropertyId::Height, 5_000.0);
    ui.settle();
    let size = ui.content(window);
    assert!(size.0 <= 10_000.0 && size.1 < 5_000.0, "{size:?}");
    let frames = [window, column].map(|node| ui.observe(node).frame);
    assert_eq!(frames.map(|frame| (frame.width, frame.height)), [size; 2]);
}

/// The corner at the bottom right, inside of the window.
fn corner(ui: &Ui, window: NodeId) -> NSPoint {
    NSPoint::new(ui.content(window).0 - 1.0, 1.0)
}

fn moved(place: NSPoint, x: f64, y: f64) -> NSPoint {
    NSPoint::new(place.x + x, place.y + y)
}

/// Neither the layout nor the turns wait for the user to let go of the border.
fn the_interface_goes_on_while_the_user_drags_the_border() {
    const STEPS: u32 = 5;
    let ui = Ui::new();
    let (window, label, button) = wrapping(&ui);
    let native = ui.native(window);
    ui.wait_for_mouse(window);
    let before = native.frame();
    let start = corner(&ui, window);
    // Only sideways: a place counts from the bottom of the window, which would move.
    let place = |step: u32| moved(start, 20.0 * f64::from(step), 0.0);
    ui.mouse(window, NSEventType::LeftMouseDown, start);
    ui.drag(window, place(1));
    let turns = Arc::new(AtomicU32::new(0));
    let mut step = 1;
    ui.wait_for("the drag ends", || {
        // Whenever one looks, the text is as wide as the window.
        let width = ui.content(window).0;
        assert_eq!(ui.observe(label).frame.width, width);
        if !native.inLiveResize() {
            return step > STEPS;
        }
        let is_there = width == 200.0 + 20.0 * f64::from(step);
        if step <= STEPS && is_there && turns.load(Ordering::SeqCst) == step - 1 {
            // A turn that has to run in the loop of AppKit.
            let own = Arc::clone(&turns);
            let work = move |_: &_| {
                assert!(is_tracking(), "the turn has waited for the user");
                own.fetch_add(1, Ordering::SeqCst);
            };
            ui.app.poster().post(work).unwrap();
        } else if step <= STEPS && turns.load(Ordering::SeqCst) == step {
            step += 1;
            if step <= STEPS {
                ui.drag(window, place(step));
            } else {
                ui.mouse(window, NSEventType::LeftMouseUp, place(STEPS));
            }
        }
        false
    });
    ui.settle();
    let after = native.frame();
    assert_eq!(after.size.width, before.size.width + 100.0);
    assert_eq!(after.size.height, before.size.height);
    assert_eq!(after.origin.x, before.origin.x);
    assert!(bottom(&ui, button) < ui.content(window).1);
}

fn the_user_cannot_make_a_window_too_small() {
    let ui = Ui::new();
    let (window, _, button) = wrapping(&ui);
    let native = ui.native(window);
    ui.wait_for_mouse(window);
    let start = corner(&ui, window);
    let place = moved(start, -190.0, 300.0);
    ui.mouse(window, NSEventType::LeftMouseDown, start);
    ui.drag(window, place);
    let mut is_released = false;
    ui.wait_for("the drag ends", || {
        let (width, height) = ui.content(window);
        if !is_released && native.inLiveResize() && width < 200.0 {
            is_released = true;
            assert!(width >= 50.0, "{width}");
            assert_eq!(height, bottom(&ui, button));
            ui.mouse(window, NSEventType::LeftMouseUp, place);
        }
        is_released && !native.inLiveResize()
    });
    ui.settle();
    assert_eq!(ui.content(window).1, bottom(&ui, button));
}

/// A panic must not go through AppKit, but it is not lost either.
fn a_panic_while_the_user_drags_the_border_leaves_run() {
    let ui = Ui::new();
    let (window, _, _) = wrapping(&ui);
    let native = ui.native(window);
    ui.wait_for_mouse(window);
    let start = corner(&ui, window);
    ui.mouse(window, NSEventType::LeftMouseDown, start);
    ui.drag(window, moved(start, 20.0, 0.0));
    let (poster, resized) = (ui.app.poster(), native.clone());
    let is_posted = Cell::new(false);
    let up = {
        let ui = Rc::new(ui);
        let own = Rc::clone(&ui);
        let deadline = Instant::now() + Duration::from_secs(10);
        let timer = repeat(move || {
            if Instant::now() > deadline {
                own.app.quit();
                return;
            }
            if !resized.inLiveResize() {
                return;
            }
            if !is_posted.replace(true) {
                poster.post(|_| panic!("on purpose")).unwrap();
            } else if !own.app.is_behind() {
                // The user lets go some time later.
                own.mouse(window, NSEventType::LeftMouseUp, start);
            }
        });
        (ui, timer)
    };
    let (ui, timer) = up;
    let run = || nativane_appkit::run_application(&ui.app, &ui.appkit);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_err();
    timer.invalidate();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"on purpose"));
    assert!(!native.inLiveResize());
    // The application is as good as before.
    ui.settle();
}

fn a_minimized_window_keeps_its_content_and_can_be_looked_at() {
    let ui = Ui::new();
    let (window, label, _) = wrapping(&ui);
    let native = ui.native(window);
    let before = (ui.observe(window), ui.observe(label));
    let picture = ui.picture(window);
    native.miniaturize(None);
    ui.wait_for("it is minimized", || native.isMiniaturized());
    ui.settle();
    assert_eq!((ui.observe(window), ui.observe(label)), before);
    assert!(picture == ui.picture(window), "the window looks different");
    ui.length(window, PropertyId::Width, 320.0);
    ui.settle();
    assert_eq!(ui.observe(label).frame.width, 320.0);
    let action = Action::Resize {
        width: Some(340.0),
        height: None,
    };
    ui.app.perform(window, &action).unwrap();
    native.deminiaturize(None);
    ui.wait_for("it is back", || !native.isMiniaturized());
    ui.settle();
    assert_eq!(ui.content(window).0, 340.0);
    assert_eq!(ui.observe(label).frame.width, 340.0);
}
