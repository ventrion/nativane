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

use std::cell::Cell;
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use nativane_core::{Application, TurnError};
use windows::Win32::Foundation::HWND;

use crate::backend::{Shared, all_backends};
use crate::focus::TabWay;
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

/// Something has become of a window that may be around an embedded Window.
pub(crate) const FOLLOW: u32 = 5;

/// The loop of a program has got Tab, and has done with it what it does.
pub(crate) const TABBED: u32 = 6;

/// The user has let go of what the groups for screen readers waited for.
pub(crate) const GROUPS: u32 = 7;

/// The pointer and keys of an agent may go on, see [`host_input`](crate::host_input).
#[cfg(feature = "host-input")]
pub(crate) const INPUT: u32 = 8;

/// The same, sent by another thread, as nothing that is posted or a timer has come for a while.
#[cfg(feature = "host-input")]
pub(crate) const BEAT: u32 = 9;

/// How long messages may hold up a turn, if there is no end of them: a control
/// that draws itself whenever it has done so, for example. Input alone comes no
/// faster than a user makes it.
const PATIENCE: Duration = Duration::from_millis(16);

thread_local! {
    /// How many loops of ours are running, one in the other.
    static RUNNING: Cell<usize> = const { Cell::new(0) };
}

/// Whether a loop of ours takes the messages of this thread, or will again.
pub(crate) fn is_running() -> bool {
    RUNNING.try_with(Cell::get).unwrap_or(0) > 0
}

/// Counts a loop for as long as it lives.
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
            self.is_losing.set(false);
            self.drop_unused_embedded();
            self.follow_sizes();
            // Returns once that is closed.
            self.open_asked_menu();
            #[cfg(feature = "host-input")]
            self.host_input.wake(self.hub);
            // The last, as the application may end with it.
            let after = self.after_turn.borrow().clone();
            after.into_iter().for_each(|after| after());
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
    // Also between two steps.
    let _running = Running::new();
    while step(app, &mut is_done, None) {}
}

/// One round of [`run`]: waits for a message or a turn if there is none, at most for
/// `timeout`, and handles what there is. Returns whether it is to go on.
pub(crate) fn step(
    app: &Application,
    mut is_done: impl FnMut() -> bool,
    timeout: Option<Duration>,
) -> bool {
    let _running = Running::new();
    if is_done() {
        return false;
    }
    // The wait is for what comes after the last look, so that is right before it.
    if !handle_messages(app) && !is_done() && !is_any_requested() {
        sys::wait(timeout);
        handle_messages(app);
    }
    for shared in all_backends() {
        shared.run_requested_turn();
        go_on_panicking();
    }
    !is_done()
}

/// Handles the messages that wait, but not for ever. Returns whether there was one.
fn handle_messages(app: &Application) -> bool {
    let since = Instant::now();
    let mut is_any = false;
    while let Some(message) = sys::next_message() {
        is_any = true;
        if message.is_quit() {
            app.quit();
        } else {
            handle(&message);
            go_on_panicking();
        }
        if since.elapsed() > PATIENCE {
            break;
        }
    }
    is_any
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
    #[cfg(feature = "host-input")]
    let _keys = sys::host_input::KeysAfter;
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
    if shared.is_key_of_window(message, target, window) {
        return true;
    }
    if !message.is_tab() {
        return message.is_for_dialog(window);
    }
    shared.move_with_tab(message, target, window)
}

/// What any loop of the thread has taken out of the queue, before it gets it. Returns whether
/// that was all. Else the program goes on with what is in `message` then: it may be addressed
/// to another control, from which Tab leads out of an embedded Window. Most programs have a
/// loop of their own, which knows nothing of the keys of an embedded Window, nor of those of
/// the Dialogs over it.
pub(crate) fn is_taken(message: &mut sys::Taken) -> bool {
    let Some(target) = message.input_target() else {
        return false;
    };
    if crate::embedded::is_kept_out(target) {
        return true;
    }
    if sys::has_windows_the_keys() {
        return false;
    }
    let backends = all_backends();
    if clicks::is_astray(message, &backends) {
        return true;
    }
    if message.key_target().is_none() {
        return false;
    }
    for shared in &backends {
        let content = shared.embedded_around(target);
        let own = Some(sys::top(target));
        let own = own.filter(|window| shared.is_guest.get() && shared.has_window(*window));
        let Some(window) = content.or(own) else {
            continue;
        };
        let focus = sys::focus();
        let is_taken = match content {
            Some(content) => shared.is_key_taken_in_shell(message, target, content),
            None => shared.is_key_taken(message, target, window),
        };
        if focus != sys::focus() {
            shared.show_focus();
        }
        return is_taken;
    }
    if message.is_tab() {
        // It may lead into a tree.
        let around = sys::top(target);
        let shared = backends
            .iter()
            .filter(|shared| shared.embedded_in(around).is_some());
        shared.for_each(|shared| {
            shared.focus_is_around(around);
            shared.choose_tab_stops();
            sys::post(shared.hub, TABBED);
        });
    }
    false
}

impl Shared {
    /// The keys of a window of the backend that a loop of a program has taken.
    fn is_key_taken(&self, message: &sys::Taken, target: HWND, window: HWND) -> bool {
        if self.is_key_of_window(message, target, window) {
            return true;
        }
        if message.is_tab() {
            return self.move_with_tab(message, target, window);
        }
        message.operates_dialog() && message.is_for_dialog(window)
    }

    /// The same in an embedded Window. What the tree has no use for, such as Escape and the
    /// shortcuts of the program, goes on to that. So does Tab, for which the program asks
    /// `IsDialogMessage`, as for its own controls.
    fn is_key_taken_in_shell(&self, message: &mut sys::Taken, target: HWND, content: HWND) -> bool {
        if let Some(tab) = message.unused_tab() {
            // This program does not. The focus goes around in the tree then. If nothing has
            // it, the key may be for the control that it was to go on from.
            let is_lost = sys::focus() == content;
            let target = if is_lost { content } else { target };
            return tab.is_tab_for_dialog(target) && self.move_with_tab(&tab, target, content);
        }
        if self.is_key_of_window(message, target, content) {
            return true;
        }
        if message.is_tab() {
            self.choose_tab_stops();
            let way = self.way_from_place(message, content);
            let is_taken = match way {
                Some(TabWay::To(stop)) => {
                    sys::tab_to(content, stop);
                    true
                }
                Some(TabWay::OnFrom(end)) => {
                    *message = message.as_if_for(end);
                    false
                }
                None => self.tab_in_list(message, target, sys::top(target), false),
            };
            sys::post(self.hub, TABBED);
            return is_taken;
        }
        // Enter does not reach the default button of the window around.
        message.stays_in_dialog() && message.is_for_dialog(content)
    }

    fn is_key_of_window(&self, message: &sys::Taken, target: HWND, window: HWND) -> bool {
        let scrolls = |key| self.scroll_by_key(target, key);
        self.shortcut_pressed(message, target, window)
            || self.page_key_pressed(message, target)
            || self.is_key_handled(message, target, window)
            || message.scroll_key().is_some_and(scrolls)
    }

    fn move_with_tab(&self, message: &sys::Taken, target: HWND, window: HWND) -> bool {
        self.choose_tab_stops();
        let is_handled = match self.way_from_place(message, window) {
            Some(TabWay::To(stop)) => {
                sys::tab_to(window, stop);
                true
            }
            Some(TabWay::OnFrom(end)) => message.as_if_for(end).is_for_dialog(window),
            None => {
                self.tab_in_list(message, target, window, true) || message.is_for_dialog(window)
            }
        };
        self.forget_list_stops();
        is_handled
    }
}
