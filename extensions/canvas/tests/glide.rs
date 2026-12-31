//! What moves by itself on the clock of GTK4, and that nothing does without a reason.
#![cfg(all(target_os = "linux", feature = "widget"))]
#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane::App;
use nativane::gtk::gtk4::glib::{self, MainContext};
use nativane::gtk::gtk4::prelude::*;
use nativane::gtk::gtk4::{Settings, Window};
use nativane_canvas::{Rect, canvas};

/// Lets GTK work until this breaks with a result.
fn wait<T>(what: &str, mut ask: impl FnMut() -> ControlFlow<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    // So that the loop wakes to look at the time.
    let alarm = glib::timeout_add_local(Duration::from_millis(100), || glib::ControlFlow::Continue);
    loop {
        if let ControlFlow::Break(result) = ask() {
            alarm.remove();
            return result;
        }
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        MainContext::default().iteration(true);
    }
}

/// Lets the clock of the window make so many pictures.
fn pictures(count: usize) {
    let window = Window::list_toplevels().into_iter().find(|w| w.is_mapped());
    let made = Rc::new(Cell::new(0));
    let now = Rc::clone(&made);
    let tick = window.unwrap().add_tick_callback(move |_, _| {
        now.set(now.get() + 1);
        glib::ControlFlow::Continue
    });
    wait("pictures", || match made.get() >= count {
        true => ControlFlow::Break(()),
        false => ControlFlow::Continue(()),
    });
    tick.remove();
    while MainContext::default().iteration(false) {}
}

// One test, as GTK is for one thread, and the clock for one window at a time.
#[test]
fn a_value_glides_with_the_pictures_and_then_all_is_still() {
    let drawn: Rc<RefCell<Vec<f64>>> = Rc::default();
    let log = Rc::clone(&drawn);
    let mut made = None;
    let running = App::new("dev.nativane.Glide")
        .on_error(|error| panic!("{error}"))
        .start(|ui| {
            let level = ui.state(0.0);
            let is_seen = ui.state(true);
            let gauge = canvas(ui, level, move |pen, level| {
                let now = pen.glide("level", *level, 0.15);
                pen.part("level", "", Rect::new(0.0, 0.0, now, 10.0));
                log.borrow_mut().push(now);
            });
            gauge.width(100).height(20).visible(is_seen);
            ui.window()
                .width(200)
                .height(100)
                .child(ui.column().child(gauge));
            made = Some((level, is_seen));
        })
        .unwrap();
    let (level, is_seen) = made.unwrap();
    let arrives = |at: f64| {
        wait("the end of the way", || match drawn.borrow().last() {
            Some(last) if *last == at => ControlFlow::Break(()),
            _ => ControlFlow::Continue(()),
        });
    };
    let is_still = || {
        drawn.take();
        pictures(5);
        assert_eq!(drawn.take(), [0.0; 0], "nothing has changed");
    };
    arrives(0.0);
    // It may have been drawn before the first layout too, for whoever asks for the focus.
    pictures(2);
    is_still();

    // From picture to picture, and exactly there at the end.
    level.set(0.1);
    arrives(0.1);
    let way = drawn.take();
    assert!(way.len() > 3 && way.is_sorted(), "{way:?}");
    assert!(way[..way.len() - 1].iter().all(|at| *at < 0.1), "{way:?}");
    is_still();

    // Another value on the way goes on from where it was.
    level.set(100.0);
    wait("the middle", || match drawn.borrow().last() {
        Some(last) if *last > 20.0 => ControlFlow::Break(()),
        _ => ControlFlow::Continue(()),
    });
    let top = drawn.take().into_iter().next_back().unwrap();
    level.set(0.0);
    arrives(0.0);
    let back = drawn.take();
    let is_near = back[0] <= 100.0 && back[0] >= top - 1.0;
    assert!(
        is_near && back.is_sorted_by(|a, b| a >= b || *a == top),
        "{top} {back:?}"
    );
    is_still();

    // Out of view it is there at once, and nothing goes on.
    level.set(100.0);
    wait("the middle", || match drawn.borrow().last() {
        Some(last) if *last > 0.0 && *last < 90.0 => ControlFlow::Break(()),
        _ => ControlFlow::Continue(()),
    });
    is_seen.set(false);
    arrives(100.0);
    let jump = drawn.take();
    assert!(jump.len() < 5, "{jump:?}");
    is_still();
    level.set(50.0);
    arrives(50.0);
    assert_eq!(drawn.take(), [50.0]);
    is_seen.set(true);
    is_still();

    // So it is without animations.
    let settings = Settings::default().unwrap();
    settings.set_gtk_enable_animations(false);
    level.set(10.0);
    arrives(10.0);
    assert_eq!(drawn.take(), [10.0]);
    settings.set_gtk_enable_animations(true);
    is_still();
    running.quit();
}
