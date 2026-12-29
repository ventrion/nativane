//! The message loop, and how a turn finds its place in it.
//!
//! Windows gives a thread the messages that were posted first, then the input,
//! then what is to be drawn, and timers last. A turn that came as a posted
//! message would so go before input and drawing, and turns that follow each other
//! without end would let nothing else happen. So the message only wakes the loop:
//! it handles everything that waits, and then runs the turn.
//!
//! While the user moves or resizes a window, or has a menu open, Windows runs a
//! loop of its own, as a message box of the application does. There the message
//! arrives in the [`hub`](Shared::hub), which starts a timer, and the turn runs
//! when that comes. Such a loop can also begin after our loop has taken the
//! message and before it has run the turn, with whatever it does meanwhile. So
//! the timer is started then too, and stopped by the turn.

use std::panic::resume_unwind;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use nativane_core::{Application, TurnError};
use windows::Win32::Foundation::HWND;

use crate::backend::{Shared, all_backends};
use crate::{clicks, sys};

/// Wakes the loop for a turn.
pub(crate) const TURN: u32 = 0;
/// Input that was held can be pushed.
pub(crate) const FLUSH: u32 = 1;
/// Somebody waits for a window to be drawn.
pub(crate) const LOOK: u32 = 2;
/// A window has got the keyboard, and may be behind a Dialog.
pub(crate) const COVER: u32 = 3;

/// Another thread has decoded a picture.
pub(crate) const PICTURE: u32 = 4;

/// How long messages may hold up a turn, if there is no end of them: a control
/// that draws itself whenever it has done so, for example. Input alone comes no
/// faster than a user makes it.
const PATIENCE: Duration = Duration::from_millis(16);

/// The requests for turns of one backend, from all threads.
pub(crate) struct Requests {
    /// The handle of the hub, as a number, which other threads can have. `None`
    /// once the backend is gone, as Windows may use the number again.
    hub: Mutex<Option<isize>>,
    is_requested: AtomicBool,
}

impl Requests {
    pub fn new(hub: HWND) -> Requests {
        Requests {
            hub: Mutex::new(Some(hub.0 as isize)),
            is_requested: AtomicBool::new(false),
        }
    }

    pub fn ask(&self) {
        self.is_requested.store(true, Ordering::SeqCst);
        let hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(hub) = *hub {
            // It fails if the queue is full, 10,000 messages by default. Then the
            // loop is not asleep, and looks at the variable before it is.
            sys::post(HWND(hub as *mut _), TURN);
        }
    }

    /// Has the hub told something by another thread, unless the backend is gone.
    pub fn tell(&self, message: u32) {
        let is_told = || {
            let hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.is_none_or(|hub| sys::post(HWND(hub as *mut _), message))
        };
        // While the queue is full, the thread of the backend is busy with it.
        while !is_told() {
            std::thread::sleep(PATIENCE);
        }
    }

    fn is_requested(&self) -> bool {
        self.is_requested.load(Ordering::SeqCst)
    }

    pub fn end(&self) {
        *self.hub.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Shared {
    /// Runs the turn that was requested, if any. Returns whether there was one.
    pub fn run_requested_turn(&self) -> bool {
        if !self.requests.is_requested.swap(false, Ordering::SeqCst) {
            return false;
        }
        sys::stop_timer(self.hub);
        self.flush();
        let result = self.sink.run_turn();
        // A handler runs a loop of its own. The core asks again afterwards.
        let is_refused = matches!(result, Err(TurnError::Reentrant));
        if let Err(error) = result
            && !is_refused
        {
            self.report(error);
        }
        // What was destroyed before its first turn the core has not mentioned.
        self.release_destroyed();
        self.keep_minimum_sizes();
        if !is_refused {
            // Returns once that is closed.
            self.open_asked_menu();
        }
        true
    }

    /// Whether something that the user has done waits for a turn.
    pub fn is_input_waiting(&self) -> bool {
        self.requests.is_requested() || !self.held.borrow().is_empty()
    }
}

/// Handles the messages of the thread and runs the turns of its applications
/// until `is_done`.
pub(crate) fn run(app: &Application, mut is_done: impl FnMut() -> bool) {
    while !is_done() {
        let since = Instant::now();
        let mut is_empty = true;
        while let Some(message) = sys::next_message() {
            if message.is_quit() {
                app.quit();
            } else {
                handle(&message);
                go_on_panicking();
            }
            if since.elapsed() > PATIENCE {
                is_empty = false;
                break;
            }
        }
        let mut has_run = false;
        for shared in all_backends() {
            has_run |= shared.run_requested_turn();
            go_on_panicking();
        }
        if !has_run && is_empty && !is_done() && !is_any_requested() {
            sys::wait();
        }
    }
}

fn is_any_requested() -> bool {
    all_backends()
        .iter()
        .any(|shared| shared.requests.is_requested())
}

/// A panic that Windows was in the way of.
fn go_on_panicking() {
    if let Some(panic) = sys::take_panic() {
        resume_unwind(panic);
    }
}

fn handle(message: &sys::Taken) {
    let backends = all_backends();
    let mut all = backends.iter();
    if let Some(shared) = all.find(|shared| message.was_posted_to(shared.hub, TURN)) {
        // The core does not ask again before the turn has started. If a loop
        // that is not ours begins first, the timer stands in for the message.
        if shared.requests.is_requested() {
            sys::start_timer(shared.hub);
        }
        return;
    }
    let focus = message.key_target().map(|_| sys::focus());
    let is_astray = clicks::is_astray(message, &backends);
    if !is_astray && !is_key_handled(message, &backends) {
        message.dispatch();
    }
    if focus.is_some_and(|focus| focus != sys::focus()) {
        // With Tab, in most cases.
        backends.iter().for_each(|shared| shared.show_focus());
    }
    backends.iter().for_each(|shared| shared.tell_drawn());
}

/// The keys that operate a window rather than the control that has the focus.
fn is_key_handled(message: &sys::Taken, backends: &[std::rc::Rc<Shared>]) -> bool {
    let Some(target) = message.key_target() else {
        return false;
    };
    let window = sys::top(target);
    let Some(shared) = backends.iter().find(|shared| shared.has_window(window)) else {
        return false;
    };
    if shared.shortcut_pressed(message, target, window)
        || shared.page_key_pressed(message, target)
        || shared.is_key_handled(message, target, window)
    {
        return true;
    }
    if let Some(key) = message.scroll_key()
        && shared.scroll_by_key(target, key)
    {
        return true;
    }
    if !message.is_tab() {
        return message.is_for_dialog(window);
    }
    shared.choose_tab_stops();
    let is_handled = shared.tab_in_list(message, target, window) || message.is_for_dialog(window);
    shared.forget_list_stops();
    is_handled
}
