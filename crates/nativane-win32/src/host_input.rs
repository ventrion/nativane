//! The pointer and keys of a user for the widget in a NativeHost: section 7 of the
//! architecture document. What is asked of Windows is in [`sys::host_input`].
//!
//! Each event is a message that is posted to the window that a user would reach, and the next
//! one waits until that is handled and the application has had its turn, as between two events
//! of a user. Before it is posted Windows is asked what is there, and when a loop takes it out
//! of the queue, once more: one that would reach another window by then goes no further.
//!
//! The steps are a future, which the messages of the hub drive, so they also go on in a loop
//! that is not ours, such as that of a menu or of a scroll bar. One that takes only some
//! messages out of the queue does not take those: then another thread drives them, see
//! [`Beat`].

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use nativane_core::{
    ActionError, HostKey, InputRequest, InputStep, Key, KeyPress, Modifiers, NodeId, PointerButton,
    Rect, clipboard_refused,
};
use windows::Win32::Foundation::HWND;

use crate::backend::{Shared, all_backends};
use crate::event_loop::{BEAT, INPUT};
use crate::scale::Scale;
use crate::sys::{
    self,
    host_input::{
        self as calls, Alone, Beat, Button, Event, Found, Held, Joined, KeyboardAt, Press,
    },
};

/// How long Windows may take to pass an event on and to draw the window, the application for
/// its turns, and the person to let go of a key. A handler that takes longer is waited for, as
/// it runs in between.
const PATIENCE: Duration = Duration::from_secs(1);

type Running = Pin<Box<dyn Future<Output = ()>>>;

/// What the backend keeps for this.
#[derive(Default)]
pub(crate) struct HostInput {
    waiting: RefCell<VecDeque<(NodeId, InputRequest)>>,
    /// What gives them. Nothing while it is at work right now.
    running: RefCell<Option<Running>>,
    is_busy: Cell<bool>,
    is_over: Cell<bool>,
    /// How many messages the hub was sent for this, and how many of them have come.
    sent: Cell<u64>,
    come: Cell<u64>,
    /// What goes on while the thread is in a loop that leaves those in the queue, and how often
    /// it has come.
    beat: RefCell<Option<Beat>>,
    beats: Cell<u64>,
    /// Whether the thread is in such a loop, as far as is known.
    is_loop_choosy: Cell<bool>,
    /// When a button went down last.
    pressed: Cell<Option<Instant>>,
}

impl HostInput {
    /// Has the input go on, if there is any.
    pub fn wake(&self, hub: HWND) {
        if self.is_busy.get() && sys::post(hub, INPUT) {
            self.sent.set(self.sent.get() + 1);
        }
    }

    /// The application ends. What is pressed is released by the `Drop` of [`Pointer`].
    pub fn end(&self) {
        self.is_over.set(true);
        self.rest();
        let running = self.running.take();
        drop(running);
        let waiting = self.waiting.take();
        drop(waiting);
    }

    /// Has the steps go on soon in a loop that takes only some messages. Each needs three.
    fn hurry(&self) {
        if let Some(beat) = &*self.beat.borrow() {
            beat.hurry(3);
        }
    }

    fn rest(&self) {
        let beat = self.beat.take();
        drop(beat);
        self.is_loop_choosy.set(false);
    }
}

/// What has told the hub that the input may go on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Woken {
    /// A message that [`HostInput::wake`] has posted.
    Posted,
    Timer,
    /// Another thread, in whatever loop this one is.
    Sent,
}

/// Should the input panic, the next one can still be given.
struct Ready<'a>(&'a HostInput);

impl Drop for Ready<'_> {
    fn drop(&mut self) {
        self.0.is_busy.set(false);
    }
}

impl Shared {
    /// Carries the request out when those before it are.
    pub fn begin_input(&self, node: NodeId, request: InputRequest) {
        let input = &self.host_input;
        input.waiting.borrow_mut().push_back((node, request));
        if !input.is_busy.replace(true) {
            input.running.replace(Some(Box::pin(give_all(self.id))));
            calls::start_timer(self.hub);
            input.beat.replace(Beat::new(self.hub, BEAT));
            input.wake(self.hub);
        }
    }

    /// The hub was told that the input may go on.
    pub fn go_on_with_input(&self, woken: Woken) {
        let input = &self.host_input;
        if let Some(beat) = &*input.beat.borrow() {
            match woken {
                Woken::Sent => beat.come(),
                Woken::Posted | Woken::Timer => beat.heard(),
            }
        }
        match woken {
            Woken::Posted => {
                input.come.set(input.come.get() + 1);
                input.is_loop_choosy.set(false);
            }
            Woken::Timer => {}
            Woken::Sent => {
                input.beats.set(input.beats.get() + 1);
                if input.come.get() < input.sent.get() && !input.is_loop_choosy.replace(true) {
                    input.hurry();
                }
            }
        }
        // What is sent also comes while something waits for another thread.
        if self.busy.get() > 0 || self.nodes.try_borrow_mut().is_err() {
            // The timer or the other thread comes again.
            return;
        }
        let Some(mut running) = input.running.take() else {
            if !input.is_busy.get() {
                // A panic has ended it.
                calls::stop_timer(self.hub);
                input.rest();
            }
            return;
        };
        let ready = Ready(input);
        let mut context = Context::from_waker(Waker::noop());
        if running.as_mut().poll(&mut context).is_ready() {
            drop(ready);
            calls::stop_timer(self.hub);
            input.rest();
            return;
        }
        std::mem::forget(ready);
        if !input.is_over.get() {
            input.running.replace(Some(running));
        }
    }
}

/// Gives the input that waits, and ends when there is none.
async fn give_all(id: u64) {
    loop {
        let all = all_backends();
        let Some(shared) = all.into_iter().find(|shared| shared.id == id) else {
            return;
        };
        let next = shared.host_input.waiting.borrow_mut().pop_front();
        let Some((node, request)) = next else {
            return;
        };
        let result = give(&shared, node, &request).await;
        request.answer(result);
    }
}

fn failed(reason: impl Into<String>) -> ActionError {
    ActionError::Failed(reason.into())
}

/// Waits until this is so, but not for ever. Returns whether it is.
async fn until(mut is_so: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + PATIENCE;
    poll_fn(|_| match is_so() {
        true => Poll::Ready(true),
        false if Instant::now() >= deadline => Poll::Ready(false),
        false => Poll::Pending,
    })
    .await
}

/// The widget in the host, and the window that it is in.
#[derive(Clone)]
struct Target {
    shared: Rc<Shared>,
    node: NodeId,
    host: HWND,
    content: HWND,
    /// The window on the screen, which may be one of a program around.
    root: HWND,
}

/// Where the pointer is to go, in the host and on the screen.
#[derive(Clone, Copy, Debug)]
struct Spot {
    x: f64,
    y: f64,
    on_screen: (i32, i32),
}

/// A window of the widget, and the part of it that is meant.
type Place = (HWND, u32);

impl Target {
    fn of(shared: &Rc<Shared>, node: NodeId) -> Result<Target, ActionError> {
        let host = shared.control(node).ok_or(ActionError::Hidden)?.handle;
        let content = shared.content(node).ok_or(ActionError::Hidden)?;
        Ok(Target {
            shared: Rc::clone(shared),
            node,
            host,
            content,
            root: sys::top(host),
        })
    }

    fn is_there(&self) -> bool {
        let host = self.shared.control(self.node).map(|control| control.handle);
        host == Some(self.host) && self.shared.content(self.node) == Some(self.content)
    }

    fn has(&self, window: HWND) -> bool {
        sys::contains(self.content, window)
    }

    fn spot(&self, x: f64, y: f64) -> Spot {
        let dpi = self.shared.control(self.node).map(|control| control.dpi);
        let scale = Scale::of(dpi.unwrap_or_else(|| sys::dpi(self.host)));
        let (width, height) = sys::client_size(self.host);
        // The frame of the host is rounded, so the last place in it may be a pixel further.
        let pixel = |at: f64, size: i32| match scale.pixel(at) {
            pixel if pixel == size => size - 1,
            pixel => pixel,
        };
        let on_screen = calls::on_screen(self.host, (pixel(x, width), pixel(y, height)));
        Spot { x, y, on_screen }
    }

    /// Whether the user can do something to the widget at all now.
    fn check_window(&self) -> Result<(), ActionError> {
        if !self.is_there() {
            return Err(failed("the widget is no longer in the NativeHost"));
        }
        let top = Shared::top(&self.shared.nodes.borrow(), self.node);
        if let Some(top) = top {
            // The core has looked before the first step only.
            self.check_front(top)?;
        }
        if !sys::is_enabled(self.root) {
            let reason = "a modal window of the application, or a dialog of Windows, is in front \
                          of the NativeHost";
            return Err(ActionError::Behind(reason.into()));
        }
        if !sys::is_visible(self.content) {
            return Err(ActionError::Hidden);
        }
        if sys::is_minimized(self.root) {
            return Err(failed("the window of the NativeHost is minimized"));
        }
        if !sys::is_enabled_within(self.host) {
            return Err(ActionError::Disabled);
        }
        match calls::joined(self.root) {
            None => Ok(()),
            Some(Joined::Over) => {
                let reason = "a dialog of Windows, or another window of another process or \
                              thread, is over one of the application and has the same keys and \
                              the same focus; it has to be closed first";
                Err(ActionError::Behind(reason.into()))
            }
            Some(Joined::Otherwise) => {
                let reason = "in a window of the application is one of another process or \
                              thread, such as that of WebView2, which would get the same keys; \
                              or the two were joined otherwise (AttachThreadInput)";
                Err(ActionError::NotPossible(reason.into()))
            }
        }
    }

    fn check_front(&self, top: NodeId) -> Result<(), ActionError> {
        self.shared.check_place(top, false)?;
        match self.shared.front_of(top) {
            Some(front) => Err(ActionError::Covered(front)),
            None => Ok(()),
        }
    }

    /// Windows gives a menu that is open all keys and the pointer, and a combo box its list.
    fn check_menus(&self) -> Result<(), ActionError> {
        if !sys::has_windows_the_keys() && !calls::is_a_list_open() {
            return Ok(());
        }
        if calls::moving().is_some() {
            let reason = "a window of the application is being moved or sized";
            return Err(ActionError::Behind(reason.into()));
        }
        let reason = "a menu or a list is open, and has to be closed first; the key Escape closes \
                      one of the widget in the NativeHost";
        Err(ActionError::Behind(reason.into()))
    }

    /// The window of the widget that the user reaches at a place.
    fn check_place(&self, spot: Spot) -> Result<Place, ActionError> {
        self.check_window()?;
        self.check_menus()?;
        if calls::capture().is_some_and(|window| !self.has(window)) {
            return Err(taken());
        }
        let Spot { x, y, on_screen } = spot;
        let behind = |window: HWND| {
            ActionError::Behind(format!(
                "at the place {x},{y} something else is on top of the NativeHost: a window of \
                 the class {}",
                sys::class_name(window)
            ))
        };
        if let Some(popup) = calls::popup_over(self.root, on_screen) {
            return Err(behind(popup));
        }
        match calls::window_at(self.root, on_screen) {
            Found::Window(window, part) if self.has(window) => Ok((window, part)),
            Found::Foreign(window) if self.has(window) => {
                let reason = "a window of another process or thread is there, which gets nothing \
                              from here";
                Err(ActionError::NotPossible(reason.into()))
            }
            Found::Nothing => Err(self.nothing_at(spot)),
            Found::Window(window, _) | Found::Foreign(window) | Found::Disabled(window) => {
                // One around the widget is no more on top than one that is disabled in it.
                match self.has(window) || sys::contains(window, self.content) {
                    true => Err(self.nothing_at(spot)),
                    false => Err(behind(window)),
                }
            }
        }
    }

    fn nothing_at(&self, Spot { x, y, .. }: Spot) -> ActionError {
        failed(format!(
            "at the place {x},{y} the widget takes no input, or it is out of view there"
        ))
    }

    /// What has the focus of the window, if it is in the host.
    fn focus(&self) -> Option<HWND> {
        let focus = match sys::has_keyboard(self.root) {
            true => Some(sys::focus()),
            false => {
                let top = Shared::top(&self.shared.nodes.borrow(), self.node)?;
                self.shared.focus_in(top)
            }
        };
        focus.filter(|focus| !focus.is_invalid() && self.has(*focus))
    }

    /// Whether what has the focus is in the host and may get the next key. Nothing of a menu of
    /// the widget gets one, such as the command "Paste" of its context menu, but `is_closing`
    /// says that the key is the one that closes it.
    fn check_focus(&self, request: &InputRequest, is_closing: bool) -> Result<HWND, ActionError> {
        self.check_window()?;
        let focus = self.focus().ok_or_else(|| request.focus_is_elsewhere())?;
        if !is_closing {
            self.check_menus()?;
        }
        if calls::is_password(focus) {
            let reason = "the focus is in a field for a password, which gets no keys from here";
            return Err(ActionError::NotPossible(reason.into()));
        }
        Ok(focus)
    }

    /// Gives the widget the focus that it has once the user comes back to the window. Only
    /// while another program is in front, as the person may be typing otherwise. A moment is
    /// waited while Windows brings a window to the front, as it may be this one.
    async fn take_keyboard(
        &self,
        request: &InputRequest,
        is_closing: bool,
    ) -> Result<(), ActionError> {
        let mut keyboard = KeyboardAt::Changing;
        until(|| {
            keyboard = calls::keyboard_at(self.root);
            keyboard != KeyboardAt::Changing
        })
        .await;
        // The window may have given the focus to something else as it came.
        let focus = self.check_focus(request, is_closing)?;
        match keyboard {
            KeyboardAt::Here => return Ok(()),
            KeyboardAt::Away => {}
            KeyboardAt::Beside => {
                let reason = "another window of the application has the keyboard, and the person \
                              at the computer may be typing there; a \"press\" in the widget \
                              brings this one in front of it";
                return Err(failed(reason));
            }
            KeyboardAt::Changing => {
                let reason = "a window of the application is coming to the front, and Windows \
                              does not say yet that it has the keyboard";
                return Err(failed(reason));
            }
        }
        sys::set_focus(focus);
        match self.focus() {
            Some(_) => Ok(()),
            None => Err(failed("Windows did not give the widget the focus")),
        }
    }
}

fn taken() -> ActionError {
    let reason = "another window of the application has taken the pointer";
    ActionError::Behind(reason.into())
}

/// Whether the person needs the pointer and the keys themselves. A moment is waited, as
/// somebody who types lets go of each key.
async fn check_person() -> Result<(), ActionError> {
    match until(|| !calls::is_anything_held()).await {
        true => Ok(()),
        false => Err(failed(
            "the person at the computer holds a button of the mouse or a key",
        )),
    }
}

/// The widget has Windows move or size a window with a press, as one does that draws the title
/// of its window itself.
fn moves() -> ActionError {
    let reason = "the widget moves or sizes a window with this (WM_NCLBUTTONDOWN or \
                  WM_SYSCOMMAND), for which Windows follows the real pointer; it was ended as \
                  with Escape";
    ActionError::NotPossible(reason.into())
}

const NOT_TAKEN: &str = "Windows has not passed the input on: no loop of the application has \
                         taken it out of the queue";

/// Gives the events of one request.
struct Giving<'a> {
    target: &'a Target,
    request: &'a InputRequest,
    alone: Alone,
}

/// A button that is held, and where it was pressed.
#[derive(Clone, Copy)]
struct Pressed {
    button: Button,
    window: HWND,
    part: u32,
}

impl Pressed {
    fn release(&self, part: u32, spot: Spot) -> Event {
        Event::Button {
            button: self.button,
            press: Press::Up,
            part,
            at: spot.on_screen,
        }
    }
}

/// What the pointer does, in the eyes of the widget. Dropping it releases the button.
struct Pointer {
    target: Target,
    /// The modifiers, and the button once it is pressed.
    held: Held,
    pressed: Option<Pressed>,
    /// Whether the widget has the press and not yet the release. Either may still be on its
    /// way as the application ends, and nobody gets it then.
    is_down: Rc<Cell<bool>>,
    /// Where it was last that the widget has heard of.
    spot: Option<Spot>,
}

impl Pointer {
    /// Whom a user would release the button over: who has the pointer, or is there, or if
    /// nobody of the widget is, who has got the press.
    fn receiver(&self) -> Option<(Event, HWND)> {
        let pressed = self.pressed?;
        let (target, spot) = (&self.target, self.spot?);
        let (window, part) = match (taker(), calls::window_at(target.root, spot.on_screen)) {
            (Some(window), _) => (window, calls::CLIENT),
            _ if is_menu_open() => return None,
            // Nobody else may get it then, as they would end what the person does.
            _ if calls::has_person_the_pointer() => (pressed.window, pressed.part),
            (None, Found::Window(window, part)) if target.is_there() && target.has(window) => {
                (window, part)
            }
            // Also if the widget is the application's again, and still waits for it.
            _ => (pressed.window, pressed.part),
        };
        let event = pressed.release(part, spot);
        may_release(target, pressed.window, window).then_some((event, window))
    }
}

/// Whether the release is for this window, at the moment, or still for the one that was pressed.
fn may_release(target: &Target, pressed: HWND, window: HWND) -> bool {
    if calls::moving().is_some() || is_menu_open() || is_person_at_work() {
        return false;
    }
    if let Some(taker) = taker() {
        return taker == window;
    }
    if calls::has_person_the_pointer() && window != pressed {
        return false;
    }
    let is_waiting = !target.is_there() || sys::is_enabled_within(window);
    sys::is_own_window(window) && target.has(window) && is_waiting
}

/// Whether the person is in the middle of something that the release could end: they hold a
/// button, and the loop of a control may take any release for theirs, or Windows has a loop for
/// what they do.
fn is_person_at_work() -> bool {
    calls::is_person_pressing() || calls::is_person_in_a_loop()
}

/// Windows has the keys and the pointer then, and its loop ends as the user chooses something.
fn is_menu_open() -> bool {
    sys::has_windows_the_keys() && calls::moving().is_none()
}

/// The window that has taken the pointer since the press, as nobody else had it before. It
/// hears of the release wherever it is, as from a user: one that the widget has opened, or one
/// in a host that was disabled meanwhile. Else it would keep the pointer, and the next click
/// with it. A menu has the pointer as well, but no use for the release. Not one that has it for
/// what the person does: a control that they hold, or a list that they have opened.
fn taker() -> Option<HWND> {
    let is_for_us = |window: &HWND| {
        sys::is_own_window(*window) && !is_menu_open() && !calls::has_person_the_pointer()
    };
    calls::capture().filter(is_for_us)
}

impl Drop for Pointer {
    fn drop(&mut self) {
        // The application ends. In all other cases it is released before.
        let (true, Some(pressed), Some(spot)) = (self.is_down.get(), self.pressed, self.spot)
        else {
            return;
        };
        let held = Held {
            button: None,
            ..self.held
        };
        if is_person_at_work() {
            // That may take it for theirs, and nobody is left to wait for the end of it.
        } else if let Some(window) = calls::moving() {
            // Nobody else gets the next one, as the loop ends with this.
            calls::post_plain(window, escape(), Held::default());
            calls::post_plain(pressed.window, pressed.release(pressed.part, spot), held);
        } else if let Some((event, window)) = self.receiver() {
            calls::post_plain(window, event, held);
        }
    }
}

/// What ends the loops of Windows that follow the real pointer.
fn escape() -> Event {
    Event::Key {
        key: calls::Key::of(number::ESCAPE),
        is_down: true,
    }
}

impl Giving<'_> {
    /// Waits until all that is in the queue now is handled, or a loop is in the middle of it.
    /// One that takes only some messages leaves the one that tells so. Then it has to be enough
    /// that it has asked Windows for the next one again.
    async fn round(&self) {
        let input = &self.target.shared.host_input;
        input.wake(self.target.shared.hub);
        let (last, beats) = (input.sent.get(), input.beats.get());
        if input.is_loop_choosy.get() {
            input.hurry();
        }
        let has_looked = || input.is_loop_choosy.get() && input.beats.get() > beats + 1;
        until(|| input.come.get() >= last || has_looked()).await;
    }

    /// Gives an event to a window, and waits until it is handled, and the turns that it has
    /// asked for. Returns whether it could go on, and nothing if it has not come.
    async fn give(
        &self,
        window: HWND,
        event: Event,
        held: Held,
        is_allowed: impl FnOnce() -> bool + 'static,
    ) -> Option<bool> {
        if self.alone.post(window, event, held, is_allowed) {
            self.round().await;
            until(|| self.alone.come().is_some()).await;
            // What Windows makes of it, such as a character, and what the widget has sent
            // itself come before the next input of a user.
            self.round().await;
        }
        self.alone.forget();
        // An application that always has more to do is not waited for, nor one that has no
        // turns now.
        let input = &self.target.shared.host_input;
        until(|| input.is_loop_choosy.get() || !self.request.is_turn_wanted()).await;
        self.alone.come()
    }

    /// Whether the event of this step has reached the widget, which the request then notes.
    fn check_arrived(&self, arrived: Option<bool>, step: InputStep) -> Result<(), ActionError> {
        if arrived == Some(true) {
            // Also if it has done with it what cannot go on.
            self.request.given(step);
        }
        if self.alone.has_dragged_out() {
            let reason = "the widget has begun to drag something out of itself (DoDragDrop), which \
                          follows the real pointer; it was ended as with Escape";
            return Err(ActionError::NotPossible(reason.into()));
        }
        if calls::moving_from_here().is_some() {
            return Err(moves());
        }
        match arrived {
            Some(true) => Ok(()),
            Some(false) => {
                // A Dialog or a menu that has come first is the better reason.
                self.target.check_window()?;
                self.target.check_menus()?;
                let reason =
                    "something else has come to this place, and the widget has not got the event";
                Err(ActionError::Behind(reason.into()))
            }
            None => {
                self.target.check_window()?;
                Err(failed(NOT_TAKEN))
            }
        }
    }

    /// The pointer is in this window of the widget now. The one that it was in hears that it
    /// has left, if it has asked for that.
    async fn enter(&self, window: Option<HWND>) {
        if let Some((last, left)) = self.alone.enter(window) {
            let target = self.target.clone();
            let held = Held::default();
            let is_there = move || target.has(last);
            self.give(last, Event::Leave(left), held, is_there).await;
        }
    }

    async fn go_to(
        &self,
        pointer: &mut Pointer,
        step: InputStep,
        (x, y): (f64, f64),
    ) -> Result<(), ActionError> {
        let target = self.target;
        target.check_window()?;
        let spot = target.spot(x, y);
        let captured = calls::capture().filter(|_| pointer.pressed.is_some());
        let (window, part) = match captured {
            // The place may be outside of it.
            Some(window) if target.has(window) => {
                target.check_menus()?;
                if !sys::is_enabled_within(window) {
                    return Err(ActionError::Disabled);
                }
                (window, calls::CLIENT)
            }
            _ => match target.check_place(spot) {
                Err(ActionError::Behind(_) | ActionError::Failed(_))
                    if pointer.pressed.is_some()
                        && calls::capture().is_none()
                        && target.check_menus().is_ok()
                        && target.check_window().is_ok() =>
                {
                    return Err(failed(format!(
                        "the place {x},{y} is not over the widget, which hears nothing of the \
                         pointer there, as it has not taken that when the button went down \
                         (SetCapture)"
                    )));
                }
                found => found?,
            },
        };
        if captured.is_none() {
            self.enter(Some(window)).await;
        }
        let there = target.clone();
        let is_allowed = move || match captured {
            Some(_) => there.is_there() && calls::capture() == Some(window),
            None => there.check_place(spot).ok() == Some((window, part)),
        };
        let event = Event::Move {
            part,
            at: spot.on_screen,
        };
        let arrived = self.give(window, event, pointer.held, is_allowed).await;
        if arrived == Some(true) {
            pointer.spot = Some(spot);
        }
        self.check_arrived(arrived, step)
    }

    async fn press(
        &self,
        pointer: &mut Pointer,
        step: InputStep,
        button: PointerButton,
        last: Option<Pressed>,
    ) -> Result<(), ActionError> {
        let target = self.target;
        let spot = pointer.spot.ok_or(ActionError::NotReady)?;
        let (window, part) = target.check_place(spot)?;
        if !calls::is_for_content(part) {
            let reason = "here the widget moves, sizes or closes a window (WM_NCHITTEST), for \
                          which Windows follows the real pointer";
            return Err(ActionError::NotPossible(reason.into()));
        }
        let button = match button {
            PointerButton::Primary => Button::Left,
            PointerButton::Secondary => Button::Right,
        };
        let at = spot.on_screen;
        if !self
            .alone
            .announce_press(window, part, button, at, pointer.held)
        {
            let reason = "the widget has refused the press (WM_MOUSEACTIVATE)";
            return Err(failed(reason));
        }
        let is_second = last.is_some_and(|last| last.window == window)
            && calls::takes_double_clicks(window, part);
        let event = Event::Button {
            button,
            press: if is_second { Press::Again } else { Press::Down },
            part,
            at: spot.on_screen,
        };
        let held = Held {
            button: Some(button),
            ..pointer.held
        };
        let there = target.clone();
        let is_down = Rc::clone(&pointer.is_down);
        let is_allowed = move || {
            let is_there = there.check_place(spot).ok() == Some((window, part));
            is_down.set(is_there);
            is_there
        };
        // Held from the moment that the widget gets it, also if its handler never returns.
        self.alone.hold(Some((target.content, held)));
        let pressed = Pressed {
            button,
            window,
            part,
        };
        (pointer.pressed, pointer.held) = (Some(pressed), held);
        target.shared.host_input.pressed.set(Some(Instant::now()));
        let arrived = self.give(window, event, held, is_allowed).await;
        if arrived != Some(true) && !self.alone.has_dragged_out() {
            self.let_go(pointer);
        }
        self.check_arrived(arrived, step)
    }

    /// Nothing is held any more, and nobody is told.
    fn let_go(&self, pointer: &mut Pointer) {
        self.alone.hold(None);
        pointer.pressed = None;
        pointer.held.button = None;
    }

    /// Ends the loop of Windows in which a window follows the real pointer, if the press of this
    /// request has begun one. The window goes back to its place. Returns whether there was one.
    async fn end_move(&self, pointer: &Pointer) -> bool {
        let moving = calls::moving_from_here().filter(|_| pointer.pressed.is_some());
        let Some(window) = moving else {
            return false;
        };
        while calls::moving() == Some(window) && calls::is_button_held() {
            // The person ends it as they let go.
            pause().await;
        }
        let held = Held {
            button: pointer.held.button,
            ..Held::default()
        };
        let is_moving =
            move || calls::moving_from_here() == Some(window) && !calls::is_button_held();
        self.give(window, escape(), held, is_moving).await;
        until(|| calls::moving().is_none()).await;
        true
    }

    /// Waits while the person does something that a loop would end with the release, as it takes
    /// that for theirs: a window or something that is dragged would be let go of.
    async fn let_person_finish(&self) {
        let (mut since, mut looks) = (Instant::now(), 0);
        while is_person_at_work() {
            if calls::is_button_held() || calls::is_person_in_a_loop() {
                (since, looks) = (Instant::now(), 0);
            } else if looks > 3 && since.elapsed() > PATIENCE {
                // They have let go, and the loop has looked for messages several times since
                // without taking that: it is one for those of another window or kind, which
                // nothing of the person ends.
                calls::forget_press_of_person();
            }
            looks += 1;
            pause().await;
        }
    }

    /// Releases the button, if one is held. An error says what else the press has led to.
    async fn release(&self, pointer: &mut Pointer) -> Result<(), ActionError> {
        if self.alone.has_dragged_out() {
            // With the button up it would drop what it drags.
            until(|| !self.alone.is_dragging_out()).await;
        }
        let has_moved = self.end_move(pointer).await;
        let pressed = pointer.pressed.map(|pressed| pressed.window);
        if pressed.is_some() {
            self.let_person_finish().await;
        }
        self.alone.hold(None);
        pointer.held.button = None;
        let mut is_lost = false;
        // Who has the pointer may be another one by the time that the release comes.
        for _ in 0..3 {
            let (Some(pressed), Some((event, window))) = (pressed, pointer.receiver()) else {
                is_lost = pressed.is_some() && is_person_at_work();
                if is_lost {
                    // They have begun something this very moment.
                    self.let_person_finish().await;
                    continue;
                }
                break;
            };
            let there = self.target.clone();
            let is_down = Rc::clone(&pointer.is_down);
            let is_allowed = move || {
                let is_receiver = may_release(&there, pressed, window);
                is_down.set(!is_receiver);
                is_receiver
            };
            let arrived = self.give(window, event, pointer.held, is_allowed).await;
            is_lost = arrived != Some(true);
            if arrived.is_none() && pointer.receiver().is_some() {
                // Whenever a loop takes it, so that it does not stay pressed for ever.
                let is_allowed = || calls::moving().is_none() && !is_person_at_work();
                self.alone
                    .post_late(window, event, pointer.held, is_allowed);
            }
            if arrived != Some(false) {
                break;
            }
            self.let_person_finish().await;
        }
        let has_moved = self.end_move(pointer).await || has_moved;
        let is_held = pointer.pressed.is_some();
        self.let_go(pointer);
        self.leave(pointer, is_held).await;
        match (has_moved, is_lost) {
            (true, _) => Err(moves()),
            (false, true) => Err(failed(
                "the widget has not got the release of the button yet: no loop of the \
                 application has taken it out of the queue",
            )),
            (false, false) => Ok(()),
        }
    }

    /// The widget had the pointer wherever it was while the button was held, and has it no more.
    async fn leave(&self, pointer: &Pointer, was_held: bool) {
        let Some(spot) = pointer.spot.filter(|_| was_held) else {
            return;
        };
        let found = calls::window_at(self.target.root, spot.on_screen);
        let is_over = matches!(found, Found::Window(window, _) if self.target.has(window));
        if !is_over && calls::capture().is_none() {
            self.enter(None).await;
        }
    }

    async fn give_pointer(&self, pointer: &mut Pointer) -> Result<(), ActionError> {
        let Giving {
            target, request, ..
        } = self;
        let shared = &target.shared;
        let mut last = None;
        for (index, step) in request.steps().iter().enumerate() {
            if !matches!(step, InputStep::Up(_)) {
                check_person().await?;
            }
            match *step {
                InputStep::Move { x, y } => {
                    if index == 0 {
                        // A host may be larger than what it is in.
                        let place = Rect {
                            x,
                            y,
                            width: 1.0,
                            height: 1.0,
                        };
                        shared.show_part(target.node, Some(place));
                        self.drawn().await;
                    }
                    self.go_to(pointer, *step, (x, y)).await?;
                }
                InputStep::Down(button) => {
                    // Two actions are two clicks, and no double click.
                    let before = shared.host_input.pressed.get().filter(|_| index == 1);
                    if let Some(before) = before {
                        let time = Duration::from_millis(sys::double_click().0.into());
                        while before.elapsed() <= time {
                            pause().await;
                        }
                    }
                    self.press(pointer, *step, button, last).await?;
                    last = pointer.pressed;
                }
                InputStep::Up(_) => self.release(pointer).await?,
                InputStep::Wheel(notches) => {
                    let spot = pointer.spot.ok_or(ActionError::NotReady)?;
                    for _ in 0..notches.unsigned_abs() {
                        check_person().await?;
                        let (window, part) = target.check_place(spot)?;
                        let event = Event::Wheel {
                            is_down: notches > 0,
                            at: spot.on_screen,
                        };
                        let there = (*target).clone();
                        let is_allowed =
                            move || there.check_place(spot).ok() == Some((window, part));
                        let arrived = self.give(window, event, pointer.held, is_allowed).await;
                        self.check_arrived(arrived, *step)?;
                    }
                }
                InputStep::Key(_) => return Err(ActionError::Unsupported),
            }
        }
        Ok(())
    }

    /// Waits until the window is drawn: it has been scrolled, or has changed in this turn.
    async fn drawn(&self) {
        let shared = &self.target.shared;
        let top = Shared::top(&shared.nodes.borrow(), self.target.node);
        if let Some(top) = top {
            until(|| shared.is_drawn(top)).await;
        }
    }

    async fn give_keys(&self) -> Result<(), ActionError> {
        let Giving {
            target,
            request,
            alone,
        } = self;
        let steps = request.steps();
        target.check_focus(request, steps.first().is_some_and(is_closing))?;
        // All of them first: nothing is typed of a text that cannot be typed.
        let mut keys = Vec::new();
        for step in steps {
            let InputStep::Key(press) = step else {
                return Err(ActionError::Unsupported);
            };
            keys.push((step, strokes_of(*press)?));
        }
        for (step, strokes) in &keys {
            let is_closing = is_closing(step);
            check_person().await?;
            target.take_keyboard(request, is_closing).await?;
            let mut is_given = false;
            for stroke in strokes {
                is_given |= self.give_stroke(stroke, is_closing).await?;
                if target.check_focus(request, is_closing).is_err() {
                    // The release after a Tab is nobody's business, nor what comes after a key
                    // that is another one.
                    break;
                }
            }
            alone.end_typing();
            if !is_given {
                request.begun();
                target.check_focus(request, is_closing)?;
                return Err(failed("the focus was elsewhere when the key came"));
            }
            request.given(**step);
        }
        Ok(())
    }

    /// Returns whether the key itself has reached the widget, and not only a modifier.
    async fn give_stroke(&self, stroke: &Stroke, is_closing: bool) -> Result<bool, ActionError> {
        let Giving {
            target,
            request,
            alone,
        } = self;
        let focus = target.check_focus(request, is_closing)?;
        if stroke.is_main {
            alone.expect(focus, stroke.held, stroke.types);
        }
        let give = async |event: Event| {
            let there = (*target).clone();
            let is_allowed = move || {
                there.is_there()
                    && there.focus() == Some(focus)
                    && !calls::is_password(focus)
                    && (is_closing || there.check_menus().is_ok())
                    && calls::joined(there.root).is_none()
            };
            self.give(focus, event, stroke.held, is_allowed).await
        };
        let arrived = give(Event::Key {
            key: stroke.key,
            is_down: stroke.is_down,
        })
        .await;
        match arrived {
            Some(true) if !stroke.is_main => {
                if stroke.is_down {
                    request.begun();
                }
                return Ok(false);
            }
            Some(true) => {}
            Some(false) => return Ok(false),
            None => {
                target.check_focus(request, is_closing)?;
                return Err(failed(NOT_TAKEN));
            }
        }
        let (count, is_other) = alone.typed();
        if is_other {
            request.begun();
            return Err(failed(
                "Windows types something else with this key, such as an input method does",
            ));
        }
        if let Some(unit) = stroke.types.filter(|_| stroke.is_packet && count == 0) {
            give(Event::Character(unit)).await;
        }
        Ok(true)
    }
}

/// Lets the loop do something else.
async fn pause() {
    let mut is_over = false;
    poll_fn(|_| match std::mem::replace(&mut is_over, true) {
        true => Poll::Ready(()),
        false => Poll::Pending,
    })
    .await;
}

/// Gives the widget all steps, one after the other.
async fn give(
    shared: &Rc<Shared>,
    node: NodeId,
    request: &InputRequest,
) -> Result<(), ActionError> {
    let alone = loop {
        match Alone::new() {
            Some(alone) => break alone,
            None => pause().await,
        }
    };
    if !alone.is_possible() {
        let reason = match cfg!(target_pointer_width = "64") {
            true => "Windows does not let the program see its own messages (WH_GETMESSAGE)",
            false => "a program for 32-bit Windows cannot tell this input from that of the person",
        };
        return Err(ActionError::NotPossible(reason.into()));
    }
    let target = Target::of(shared, node)?;
    // One that has just been closed is gone in a moment.
    until(|| calls::joined(target.root) != Some(Joined::Over)).await;
    target.check_window()?;
    let giving = Giving {
        target: &target,
        request,
        alone,
    };
    giving.drawn().await;
    check_person().await?;
    if let Some(InputStep::Key(_)) = request.steps().first() {
        return giving.give_keys().await;
    }
    let mut pointer = Pointer {
        target: target.clone(),
        held: held(request.with()),
        pressed: None,
        is_down: Rc::default(),
        spot: None,
    };
    let result = giving.give_pointer(&mut pointer).await;
    // Whatever has failed. What the press has led to says more than that.
    giving.release(&mut pointer).await.and(result)
}

// ------------------------------------------------------------ the keys -----

fn held(with: Modifiers) -> Held {
    Held {
        shift: with.shift,
        ctrl: with.ctrl,
        alt: with.alt,
        ..Held::default()
    }
}

/// Whether it is the key that closes a menu.
fn is_closing(step: &InputStep) -> bool {
    let escape = KeyPress {
        with: Modifiers::default(),
        key: HostKey::Escape,
    };
    *step == InputStep::Key(escape)
}

/// A key that goes down or up.
struct Stroke {
    key: calls::Key,
    is_down: bool,
    /// What is held once it has.
    held: Held,
    /// Whether this is the press of the key that was asked for, and no modifier.
    is_main: bool,
    /// The character that Windows has to make of it, if that was asked for.
    types: Option<u16>,
    /// Whether it stands for a character that is on no key.
    is_packet: bool,
}

/// The numbers of Windows for the keys.
mod number {
    use windows::Win32::UI::Input::KeyboardAndMouse as keys;

    pub(super) const TAB: u16 = keys::VK_TAB.0;
    pub(super) const ESCAPE: u16 = keys::VK_ESCAPE.0;
    pub(super) const BACKSPACE: u16 = keys::VK_BACK.0;
    pub(super) const ENTER: u16 = keys::VK_RETURN.0;
    pub(super) const DELETE: u16 = keys::VK_DELETE.0;
    pub(super) const INSERT: u16 = keys::VK_INSERT.0;
    pub(super) const UP: u16 = keys::VK_UP.0;
    pub(super) const DOWN: u16 = keys::VK_DOWN.0;
    pub(super) const LEFT: u16 = keys::VK_LEFT.0;
    pub(super) const RIGHT: u16 = keys::VK_RIGHT.0;
    pub(super) const HOME: u16 = keys::VK_HOME.0;
    pub(super) const END: u16 = keys::VK_END.0;
    pub(super) const PAGE_UP: u16 = keys::VK_PRIOR.0;
    pub(super) const PAGE_DOWN: u16 = keys::VK_NEXT.0;
    pub(super) const F1: u16 = keys::VK_F1.0;
    pub(super) const SHIFT: u16 = keys::VK_SHIFT.0;
    pub(super) const CONTROL: u16 = keys::VK_CONTROL.0;
    pub(super) const ALT: u16 = keys::VK_MENU.0;
    pub(super) const ALT_GR: u16 = keys::VK_RMENU.0;
}

fn no_key_types(character: char) -> ActionError {
    failed(format!("no key of the keyboard types {character:?}"))
}

/// What a user presses for a key: the modifiers first, and last they are released. For a
/// character that is on no key, what Windows makes of the panel with emoji.
fn strokes_of(press: KeyPress) -> Result<Vec<Stroke>, ActionError> {
    let is_plain = press.with == Modifiers::default();
    let mut held = held(press.with);
    let mut types = None;
    let number = match press.key {
        HostKey::Tab => number::TAB,
        HostKey::Escape => number::ESCAPE,
        HostKey::Backspace => number::BACKSPACE,
        HostKey::Named(key) => named(key)?,
        HostKey::Character(character) if character.is_control() => {
            return Err(no_key_types(character));
        }
        HostKey::Character(character) => match calls::key_for(character) {
            Some((number, needed)) => {
                held.shift |= needed.shift;
                held.ctrl |= needed.ctrl;
                held.alt |= needed.alt;
                held.is_alt_gr |= needed.is_alt_gr;
                let mut units = [0; 2];
                let unit = character.encode_utf16(&mut units).first().copied();
                types = unit.filter(|_| is_plain);
                number
            }
            None if is_plain => return Ok(packets(character)),
            // A layout of another script has the numbers of the Latin letters, by which
            // shortcuts are found.
            None if character.is_ascii_alphanumeric() => character.to_ascii_uppercase() as u16,
            None => return Err(no_key_types(character)),
        },
    };
    check_shortcut(press.with, number, held)?;
    let alt = if held.is_alt_gr {
        number::ALT_GR
    } else {
        number::ALT
    };
    let modifiers = [
        (held.ctrl, number::CONTROL),
        (held.alt, alt),
        (held.shift, number::SHIFT),
    ];
    let modifiers = modifiers.into_iter().filter(|(is_held, _)| *is_held);
    let modifiers: Vec<u16> = modifiers.map(|(_, number)| number).collect();
    let up_to = |count: usize| {
        let down = modifiers.get(..count).unwrap_or_default();
        Held {
            shift: down.contains(&number::SHIFT),
            ctrl: down.contains(&number::CONTROL),
            alt: down.contains(&alt),
            is_alt_gr: held.is_alt_gr,
            ..Held::default()
        }
    };
    let stroke = |number: u16, is_down: bool, held: Held| Stroke {
        key: calls::Key::of(number),
        is_down,
        held,
        is_main: false,
        types: None,
        is_packet: false,
    };
    let mut strokes = Vec::new();
    for (index, number) in modifiers.iter().enumerate() {
        strokes.push(stroke(*number, true, up_to(index + 1)));
    }
    let all = up_to(modifiers.len());
    let down = Held {
        key: Some(number),
        ..all
    };
    strokes.push(Stroke {
        is_main: true,
        types,
        ..stroke(number, true, down)
    });
    strokes.push(stroke(number, false, all));
    for (index, number) in modifiers.iter().enumerate().rev() {
        strokes.push(stroke(*number, false, up_to(index)));
    }
    Ok(strokes)
}

fn packets(character: char) -> Vec<Stroke> {
    let mut units = [0; 2];
    let key = calls::Key::without_a_key();
    let mut strokes = Vec::new();
    for unit in character.encode_utf16(&mut units) {
        let down = Held {
            key: Some(key.number),
            ..Held::default()
        };
        strokes.push(Stroke {
            key,
            is_down: true,
            held: down,
            is_main: true,
            types: Some(*unit),
            is_packet: true,
        });
        strokes.push(Stroke {
            key,
            is_down: false,
            held: Held::default(),
            is_main: false,
            types: None,
            is_packet: true,
        });
    }
    strokes
}

fn named(key: Key) -> Result<u16, ActionError> {
    Ok(match key {
        Key::Enter => number::ENTER,
        Key::Delete => number::DELETE,
        Key::Up => number::UP,
        Key::Down => number::DOWN,
        Key::Left => number::LEFT,
        Key::Right => number::RIGHT,
        Key::Home => number::HOME,
        Key::End => number::END,
        Key::PageUp => number::PAGE_UP,
        Key::PageDown => number::PAGE_DOWN,
        Key::Function(function @ 1..=12) => number::F1 + u16::from(function) - 1,
        // They come as characters.
        other => return Err(failed(format!("no key of the keyboard is {other:?}"))),
    })
}

/// Refuses what would use the clipboard, whatever the layout of the keyboard is, and what
/// belongs to Windows.
fn check_shortcut(with: Modifiers, key: u16, held: Held) -> Result<(), ActionError> {
    const COPIES: [u16; 3] = [b'C' as u16, b'V' as u16, b'X' as u16];
    /// What a text field gets for them: Ctrl+C, Ctrl+V and Ctrl+X.
    const CHARACTERS: [u16; 3] = [0x03, 0x16, 0x18];
    let is_copying = || {
        let typed = calls::typed(key, held);
        COPIES.contains(&key) || typed.iter().any(|unit| CHARACTERS.contains(unit))
    };
    let is_cutting = with.shift && key == number::DELETE;
    let is_inserting = (with.ctrl || with.shift) && key == number::INSERT;
    if with.ctrl && is_copying() || is_cutting || is_inserting {
        return Err(clipboard_refused());
    }
    let is_of_windows = with.alt && [number::TAB, number::ESCAPE].contains(&key)
        || with.ctrl && key == number::ESCAPE;
    if is_of_windows {
        let reason = "this key belongs to Windows, which goes to another program with it; no \
                      program gets it";
        return Err(ActionError::NotPossible(reason.into()));
    }
    Ok(())
}
