//! The second click of a double click stays in its window: the first may have
//! opened the one that is under the pointer now, or uncovered it, so the user has
//! not seen what is there.
//!
//! Windows tells of a double click only if both clicks are in one window, so the
//! clicks are followed here, where the loop takes them. A loop that is not ours,
//! such as that of a message box of the application, is not followed.

use std::cell::Cell;
use std::rc::Rc;

use nativane_core::WidgetKind;

use crate::backend::Shared;
use crate::sys;

/// Clicks that follow each other fast and close.
#[derive(Clone, Copy)]
struct Series {
    /// Where the first one fell, as the number of the handle.
    window: isize,
    /// Of the last one.
    time: u32,
    at: (i32, i32),
}

thread_local! {
    static SERIES: Cell<Option<Series>> = const { Cell::new(None) };
}

fn is_near(at: (i32, i32), to: (i32, i32), (width, height): (i32, i32)) -> bool {
    2 * (at.0 - to.0).abs() <= width && 2 * (at.1 - to.1).abs() <= height
}

/// Takes note of what the user does, and says whether this is a later click of a
/// series that would press a Button, or answer a Message, in another window than
/// the one that the series began in.
pub(crate) fn is_astray(message: &sys::Taken, backends: &[Rc<Shared>]) -> bool {
    if message.is_key_press() {
        SERIES.set(None);
    }
    if let Some(pointer) = message.pointer() {
        let (_, area) = sys::double_click();
        SERIES.set(SERIES.get().filter(|last| is_near(pointer, last.at, area)));
    }
    let Some(click) = message.click() else {
        return false;
    };
    let window = sys::top(click.target);
    let (time, area) = sys::double_click();
    let continued = SERIES.get().filter(|last| {
        click.time.wrapping_sub(last.time) <= time && is_near(click.at, last.at, area)
    });
    let first = continued.map_or(window.0 as isize, |series| series.window);
    SERIES.set(Some(Series {
        window: first,
        time: click.time,
        at: click.at,
    }));
    if first == window.0 as isize {
        return false;
    }
    backends.iter().any(|shared| {
        let is_message = shared.kind_of(window) == Some(WidgetKind::Message);
        if click.is_on_close {
            return is_message;
        }
        // All the buttons of a Message are its answers.
        shared.kind_of(click.target) == Some(WidgetKind::Button)
            || is_message && sys::class_name(click.target) == "Button"
    })
}
