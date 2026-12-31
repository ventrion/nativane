//! A double click stays in its window: its second click presses no button of
//! another one.
//!
//! The first click of a double click may open a Dialog or a Message, or answer a
//! Message, and then the second one falls on a button that the user has not seen.
//! GTK counts clicks for each widget, so it cannot tell, and Nativane keeps the
//! last press of the application.

use std::cell::Cell;
use std::rc::Weak;

use gtk4::prelude::*;
use nativane_core::NodeId;

use crate::backend::Shared;

/// The last press of a button of the pointer in a window of the application.
#[derive(Clone, Copy)]
struct Press {
    /// The window of the first click of this series of clicks.
    first: NodeId,
    time: u32,
    /// Where the pointer was first seen since, and in which window.
    seen: Option<(NodeId, f64, f64)>,
}

/// What tells a double click that began in another window.
#[derive(Default)]
pub(crate) struct Clicks {
    last: Cell<Option<Press>>,
    /// Whether the last press is the second half of a double click that began
    /// in another window.
    is_astray: Cell<bool>,
}

impl Clicks {
    fn press(&self, window: NodeId, time: u32, at: (f64, f64), double_click_time: u32) {
        let goes_on = self
            .last
            .get()
            .filter(|last| time.wrapping_sub(last.time) <= double_click_time);
        let first = goes_on.map_or(window, |last| last.first);
        self.is_astray.set(first != window);
        self.last.set(Some(Press {
            first,
            time,
            seen: Some((window, at.0, at.1)),
        }));
    }

    /// The pointer is at a place in a window. One that has moved on from where
    /// it was first seen there does not double click.
    fn moved(&self, window: NodeId, at: (f64, f64), distance: f64) {
        let Some(mut last) = self.last.get() else {
            return;
        };
        match last.seen {
            Some((seen, x, y)) if seen == window => {
                if (at.0 - x).abs() > distance || (at.1 - y).abs() > distance {
                    self.last.set(None);
                }
            }
            _ => {
                last.seen = Some((window, at.0, at.1));
                self.last.set(Some(last));
            }
        }
    }

    /// A key ends a series of clicks, and so does an action of the inspection
    /// that presses a button.
    pub fn end(&self) {
        self.last.set(None);
        self.is_astray.set(false);
    }

    /// Whether a button that is clicked now is to stay unpressed: the second
    /// click of a double click that began in another window. Once for each.
    pub fn take_astray(&self) -> bool {
        self.is_astray.take()
    }
}

/// Hears of the presses and moves of the pointer in the window of a node.
pub(crate) fn watch(shared: &Weak<Shared>, node: NodeId, window: &impl IsA<gtk4::Widget>) {
    let press = gtk4::GestureClick::new();
    press.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let pressed = shared.clone();
    press.connect_pressed(move |gesture, _, x, y| {
        if let (Some(shared), Some(settings)) = (pressed.upgrade(), gtk4::Settings::default()) {
            let time = gesture.current_event_time();
            let double = u32::try_from(settings.gtk_double_click_time()).unwrap_or(0);
            shared.clicks.press(node, time, (x, y), double);
        }
    });
    window.add_controller(press);
    let motion = gtk4::EventControllerMotion::new();
    motion.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let shared = shared.clone();
    let moved = move |x: f64, y: f64| {
        if let (Some(shared), Some(settings)) = (shared.upgrade(), gtk4::Settings::default()) {
            let distance = f64::from(settings.gtk_double_click_distance());
            shared.clicks.moved(node, (x, y), distance);
        }
    };
    motion.connect_motion(move |_, x, y| moved(x, y));
    window.add_controller(motion);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_is_astray_if_its_series_began_in_another_window() {
        let ids = [1, 2].map(NodeId::from_u64);
        let [Some(below), Some(above)] = ids else {
            return;
        };
        let clicks = Clicks::default();
        let is_astray = |window, time, at| {
            clicks.press(window, time, at, 400);
            clicks.is_astray.get()
        };
        assert!(!is_astray(below, 1000, (10.0, 10.0)));
        assert!(!is_astray(below, 1100, (10.0, 10.0)));
        assert!(is_astray(above, 1200, (50.0, 20.0)));
        // Also a third one.
        assert!(is_astray(above, 1300, (50.0, 20.0)));
        // Later, and after a key.
        assert!(!is_astray(below, 1800, (50.0, 20.0)));
        clicks.end();
        assert!(!is_astray(above, 1900, (50.0, 20.0)));
        // The pointer comes into the other window and goes on in it.
        assert!(!is_astray(below, 3000, (10.0, 10.0)));
        clicks.moved(above, (20.0, 20.0), 8.0);
        clicks.moved(above, (25.0, 20.0), 8.0);
        clicks.moved(above, (60.0, 20.0), 8.0);
        assert!(!is_astray(above, 3200, (60.0, 20.0)));
    }
}
