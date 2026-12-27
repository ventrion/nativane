//! How a turn finds its place in the loop of AppKit.
//!
//! The run loop of the main thread tells its observers before it falls asleep, when
//! it has handled the timers and the events that have come, and Core Animation has
//! brought to the screen what was drawn. That is where a turn runs, so it never goes
//! before the user or before a picture, however fast turns follow each other. The
//! observer belongs to the common modes, so turns also run in the loops in which
//! AppKit follows the mouse, as while the user resizes a window or has a menu open,
//! and in that of a modal window.
//!
//! A request only wakes the loop. It cannot get lost: the loop does not fall asleep
//! without asking the observer, which looks at a variable.

use std::cell::{Cell, RefCell};
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicBool, Ordering};

use nativane_core::{Application, TurnError};
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSApplication;

use crate::backend::Shared;
use crate::sys::{self, LAST, Observer};

/// The requests for turns of one backend, from all threads.
#[derive(Default)]
pub(crate) struct Requests(AtomicBool);

impl Requests {
    pub fn ask(&self) {
        self.0.store(true, Ordering::SeqCst);
        sys::wake();
    }

    fn take(&self) -> bool {
        self.0.swap(false, Ordering::SeqCst)
    }
}

thread_local! {
    /// How many times [`run`] is under way.
    static RUNNING: Cell<u32> = const { Cell::new(0) };
}

impl Shared {
    /// The loop is about to sleep.
    pub fn pass(&self) {
        self.release_the_dead();
        self.flush();
        if self.requests.take() {
            match self.sink.run_turn() {
                // A handler runs a loop of its own. The core asks again afterwards.
                Ok(()) | Err(TurnError::Reentrant) => {}
                Err(error) => self.report(error),
            }
            self.keep_minimum_sizes();
        }
        self.tell_drawn();
    }
}

/// Runs `NSApplication` until `is_over`.
pub(crate) fn run(main: MainThreadMarker, app: &Application, is_over: impl FnMut() -> bool) {
    let is_over = RefCell::new(is_over);
    let is_done = Cell::new(false);
    let look = || {
        // Not from within itself, as with a loop in a handler.
        if let Ok(mut is_over) = is_over.try_borrow_mut() {
            is_done.set(is_over());
        }
        is_done.get()
    };
    let platform = NSApplication::sharedApplication(main);
    let _running = Running::new();
    let stop = || {
        if look() {
            sys::stop(&platform);
        }
    };
    let panic = autoreleasepool(|_| {
        Observer::during(main, LAST, &stop, || {
            while !look() {
                platform.run();
                if let Some(panic) = sys::take_panic() {
                    return Some(panic);
                }
                // Somebody else has stopped it, a library for example.
                if !look() {
                    app.quit();
                }
            }
            None
        })
    });
    if let Some(panic) = panic {
        resume_unwind(panic);
    }
}

/// Counts for as long as it is there, also if a panic ends it.
struct Running;

impl Running {
    fn new() -> Running {
        RUNNING.set(RUNNING.get() + 1);
        Running
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.set(RUNNING.get() - 1);
    }
}

/// Whether somebody goes on with a panic that has reached AppKit: [`run`] does. In a
/// loop of somebody else nobody could, so there it was only printed.
pub(crate) fn takes_panics() -> bool {
    RUNNING.get() > 0
}

/// Ends the loop because of a panic.
pub(crate) fn stop() {
    if let Some(main) = MainThreadMarker::new() {
        sys::stop(&NSApplication::sharedApplication(main));
    }
}
