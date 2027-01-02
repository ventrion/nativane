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
//! A loop that polls never falls asleep, so in one that is not that of [`run`] a turn
//! also runs when a run of the loop ends.
//!
//! A request only wakes the loop. It cannot get lost: the loop does not fall asleep
//! without asking the observer, which looks at a variable.

use std::cell::{Cell, RefCell};
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use nativane_core::{Application, TurnError};
use objc2::MainThreadMarker;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSApplication, NSMenu};

use crate::backend::Shared;
use crate::sys::{self, Alarm, LAST, Observer};

/// How long the event that ends a step may take, before another one is sent.
const AGAIN: Duration = Duration::from_millis(100);

/// The requests for turns of one backend, from all threads.
#[derive(Default)]
pub(crate) struct Requests(AtomicBool);

impl Requests {
    pub fn ask(&self) {
        self.0.store(true, Ordering::SeqCst);
        sys::wake();
    }

    pub fn is_asked(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    fn take(&self) -> bool {
        self.0.swap(false, Ordering::SeqCst)
    }
}

thread_local! {
    /// How many times [`run`] is under way.
    static RUNNING: Cell<u32> = const { Cell::new(0) };
    /// The menu that was open when the innermost [`run`] began, whose loop is below
    /// that of `run`.
    static MENU_BELOW: RefCell<Option<Retained<NSMenu>>> = const { RefCell::new(None) };
    /// How many turns have run to their end, of all applications.
    static TURNS_RUN: Cell<u64> = const { Cell::new(0) };
    /// How many turns are under way, one in the loop that a handler of the other runs.
    static TURNS_UNDER_WAY: Cell<u32> = const { Cell::new(0) };
    /// Whether "Quit" waits for the application that runs.
    static IS_QUIT_ASKED: Cell<bool> = const { Cell::new(false) };
}

impl Shared {
    /// The loop is about to sleep, or a run of a foreign one ends.
    pub fn pass(&self) {
        if self.is_following.get() {
            // A sheet slides, in the middle of what is under way.
            return;
        }
        // Turns may follow each other without an event, after which AppKit empties
        // its pool. macOS 15 and 26 empty one between two turns already, which is
        // nowhere promised.
        autoreleasepool(|_| {
            self.release_the_dead();
            self.close_lost();
            self.look_at_contents();
            self.take_pictures();
            self.flush();
            self.run_requested_turn();
            self.follow_embedded();
            self.tell_drawn();
            #[cfg(feature = "host-input")]
            self.go_on_with_input();
        });
        if self.after_turn.borrow().is_some() {
            // The end of the application is that of what has called this.
            let own = self.own.clone();
            if self.sink.is_finished() || self.has_failed.get() {
                sys::later(move || {
                    if let Some(shared) = own.upgrade() {
                        shared.after_turn();
                    }
                });
            }
        }
    }

    /// Without the loop: what waits for it, and then the turns that are asked for.
    pub fn run_turns_now(&self) {
        // One more for the sizes that the first one has given, and so on, but not for ever.
        const MOST: usize = 4;
        autoreleasepool(|_| {
            self.close_lost();
            self.flush();
            for _ in 0..MOST {
                if !self.requests.is_asked() || !self.run_requested_turn() {
                    break;
                }
                self.follow_embedded();
            }
        });
        self.after_turn();
    }

    /// Once it has said that the application is over, it is not called again: the loop would
    /// wake for it for ever, as long as somebody keeps the application.
    fn after_turn(&self) {
        let after = self.after_turn.borrow().clone();
        if after.is_some_and(|after| after()) {
            self.after_turn.take();
        }
    }

    /// The program ends without a loop that would run another turn.
    pub fn end_as_guest(&self) {
        if self.is_guest.get() {
            self.sink.quit();
            self.run_turns_now();
        }
    }

    /// Returns whether it was not refused, as within another one.
    fn run_requested_turn(&self) -> bool {
        self.end_places();
        if !self.requests.take() {
            return true;
        }
        let turn = Turn::new();
        let result = self.sink.run_turn();
        drop(turn);
        // A handler runs a loop of its own. The core asks again afterwards.
        let is_refused = matches!(result, Err(TurnError::Reentrant));
        if let Err(error) = result
            && !is_refused
        {
            self.report(error);
        }
        // What was destroyed before its first turn the core has not mentioned.
        self.release_destroyed();
        if !is_refused {
            self.drop_unused_embedded();
        }
        self.keep_minimum_sizes();
        if !is_refused {
            self.open_asked_menu();
        }
        !is_refused
    }
}

/// Runs `NSApplication` until `is_over`.
pub(crate) fn run(main: MainThreadMarker, app: &Application, is_over: impl FnMut() -> bool) {
    // A window that was destroyed before this call, outside of any loop, is still to
    // be closed: by a turn, which the loop runs.
    let is_owed = app.is_finished() && app.is_turn_requested();
    go_round(main, app, is_owed, is_over, None);
}

/// [`run`] until a turn has run, whichever application it is of, or until `timeout`: the loop
/// handles what there is, and sleeps if that was no reason for a turn. Returns whether it is to
/// go on. To leave `NSApplication::run` and to enter it again changes nothing for the
/// application, which keeps its windows, its menu and the focus.
pub(crate) fn step(
    main: MainThreadMarker,
    app: &Application,
    is_over: impl Fn() -> bool,
    timeout: Option<Duration>,
) -> bool {
    let is_owed = !is_over() || app.is_turn_requested();
    let turns = TURNS_RUN.get();
    let end = timeout.and_then(|timeout| Instant::now().checked_add(timeout));
    // Without it the loop would sleep on.
    let _alarm = timeout.map(|timeout| Alarm::after(main, timeout));
    let is_time = || end.is_some_and(|end| Instant::now() >= end);
    let is_enough = || TURNS_RUN.get() != turns || is_time();
    go_round(main, app, is_owed, &is_over, Some(&is_enough));
    !is_over()
}

/// Runs `NSApplication` until `is_over`, or in a step until it `is_enough` for now. Both are
/// asked whenever the loop is about to sleep, and before it begins, unless a round `is_owed`.
///
/// The end closes a menu that is open, as its loop would go on. That it is enough for now is
/// no reason for that, nor to let go of what the user drags, so it counts only when the loop
/// of `NSApplication` itself goes on.
fn go_round(
    main: MainThreadMarker,
    app: &Application,
    mut is_owed: bool,
    is_over: impl FnMut() -> bool,
    is_enough: Option<&dyn Fn() -> bool>,
) {
    let is_step = is_enough.is_some();
    let is_enough = || is_enough.is_some_and(|is_enough| is_enough());
    let is_over = RefCell::new(is_over);
    let is_done = Cell::new(false);
    let has_ended_it = Cell::new(false);
    // Whether the loop of `NSApplication` that is begun here is under way, and the event that
    // ends it on its way.
    let is_inside = Cell::new(false);
    let on_its_way: RefCell<Option<Alarm>> = RefCell::new(None);
    let look = || {
        // Not from within itself, as with a loop in a handler.
        if let Ok(mut is_over) = is_over.try_borrow_mut() {
            is_done.set(is_over());
        }
        is_done.get()
    };
    let platform = NSApplication::sharedApplication(main);
    let _running = Running::new();
    // Those around this loop are none of its own.
    let around = TURNS_UNDER_WAY.get();
    let is_in_turn = || TURNS_UNDER_WAY.get() > around;
    let stop = || {
        if IS_QUIT_ASKED.take() {
            app.quit();
        }
        // A handler may run a loop in the same mode, which would take the event that ends
        // this one. It is looked at again after the turn.
        if !look() {
            // Something may run a loop in the mode of `NSApplication` while a menu is open.
            let is_outermost = sys::is_outermost() && menu_above().is_none();
            if is_in_turn() || !is_enough() || !is_outermost {
                return;
            }
        }
        let is_running = platform.isRunning();
        if is_running {
            has_ended_it.set(true);
        }
        end_loop(&platform);
        // Another loop in a handler would take the event, and a menu has to close first.
        if !is_step || !is_inside.get() || is_in_turn() || platform.isRunning() {
            return;
        }
        // macOS 26 goes round many times before it hands the event out. One from each round
        // would keep it going round, and all of them what the user does waiting.
        let mut on_its_way = on_its_way.borrow_mut();
        if on_its_way.as_ref().is_some_and(|event| !event.has_rung()) {
            return;
        }
        // It was stopped before, and would sleep on: somebody else has done it without an
        // event, or another loop has taken that.
        if !is_running {
            sys::post_nothing(&platform);
        }
        *on_its_way = Some(Alarm::after(main, AGAIN));
    };
    let panic = autoreleasepool(|_| {
        let panic = Observer::during(main, LAST, &stop, || {
            while std::mem::take(&mut is_owed) || !(look() || is_enough()) {
                has_ended_it.set(false);
                on_its_way.take();
                is_inside.set(true);
                platform.run();
                is_inside.set(false);
                if let Some(panic) = sys::take_panic() {
                    return Some(panic);
                }
                // Somebody else has stopped it, a library for example. Not if the
                // loop did that itself, and what is asked holds no more: AppKit runs
                // the loop while a sheet slides, in the middle of what is under way.
                if !has_ended_it.get() && !look() {
                    app.quit();
                }
                // It may have come after the loop was told to end.
                if IS_QUIT_ASKED.take() {
                    app.quit();
                }
            }
            None
        });
        // Nobody may run the loop from now on, and macOS 26 takes the window that
        // was closed last off the screen only when the loop goes round again.
        sys::pass_once();
        panic
    });
    if let Some(panic) = panic {
        resume_unwind(panic);
    }
}

/// Ends the loop of the innermost [`run`], unless a menu is open whose loop runs in
/// it. That one would go on until the user closes the menu, and take the event with
/// which the outer one stops. So it is closed, and the call has to come again.
fn end_loop(platform: &NSApplication) {
    match menu_above() {
        Some(menu) => menu.cancelTrackingWithoutAnimation(),
        None => sys::stop(platform),
    }
}

/// The menu that is open and whose loop runs in that of the innermost [`run`].
fn menu_above() -> Option<Retained<NSMenu>> {
    sys::open_menu().filter(|open| {
        MENU_BELOW.with(|below| {
            let below = below.borrow();
            !below
                .as_deref()
                .is_some_and(|below| std::ptr::eq(below, &**open))
        })
    })
}

/// A turn that is under way, also if a panic ends it.
struct Turn;

impl Turn {
    fn new() -> Turn {
        TURNS_UNDER_WAY.set(TURNS_UNDER_WAY.get() + 1);
        Turn
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        TURNS_UNDER_WAY.set(TURNS_UNDER_WAY.get() - 1);
        TURNS_RUN.set(TURNS_RUN.get() + 1);
    }
}

/// Counts for as long as it is there, also if a panic ends it.
struct Running {
    /// The [`MENU_BELOW`] of the loop around this one.
    outer: Option<Retained<NSMenu>>,
}

impl Running {
    fn new() -> Running {
        RUNNING.set(RUNNING.get() + 1);
        Running {
            outer: MENU_BELOW.replace(sys::open_menu()),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.set(RUNNING.get() - 1);
        MENU_BELOW.set(self.outer.take());
        // A panic may have ended it before it has seen that.
        IS_QUIT_ASKED.set(false);
    }
}

/// Whether the loop is that of [`run`]. It goes on with a panic that has reached
/// AppKit, which nobody else could, so elsewhere that is only printed.
pub(crate) fn is_running() -> bool {
    RUNNING.get() > 0
}

/// Ends the application whose loop runs, like [`Application::quit`], the next time
/// that the loop is about to sleep.
pub(crate) fn ask_to_quit() {
    IS_QUIT_ASKED.set(true);
    sys::wake();
}

/// Ends the loop because of a panic.
pub(crate) fn stop() {
    // A control that follows the pointer would wait for the end of that.
    #[cfg(feature = "host-input")]
    crate::host_input::let_go();
    if let Some(main) = MainThreadMarker::new() {
        end_loop(&NSApplication::sharedApplication(main));
    }
}
