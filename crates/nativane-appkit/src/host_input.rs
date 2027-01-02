//! The pointer and keys of a user for the widget in a NativeHost: section 7 of the
//! architecture document. How the events are made is in [`events`].
//!
//! What the pointer does is posted to the queue of this program, from which a control that is
//! being dragged takes it too. A key goes to the window, as AppKit gives those in the queue only
//! to the one in front. Each step waits until the one before it was taken and the application
//! has had its turn. Before a step AppKit is asked what is at the place, and when it comes back
//! out of the queue, once more: what would reach another view goes no further.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use nativane_core::{
    ActionError, HostKey, InputRequest, InputStep, Key, KeyPress, Modifiers, NodeId, PointerButton,
    Rect, clipboard_refused,
};
use objc2::MainThreadMarker;
use objc2::rc::{Retained, Weak as WeakView, autoreleasepool};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventMask, NSEventModifierFlags as Flags, NSEventType,
    NSSecureTextField, NSTextField, NSTextInputContext, NSTextView, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSWindow,
};
use objc2_foundation::{NSIntersectsRect, NSPoint, NSPointInRect, NSRect, NSString};

use crate::backend::Shared;
use crate::sys::events::{self, Begun, ButtonDown, FirstClick, Popovers, Pulse, Watch};
use crate::sys::{self, Alarm};

/// How long AppKit may take to hand an event on, and the application for its turns. A handler
/// that takes longer is waited for, as it runs in between.
const PATIENCE: Duration = Duration::from_secs(1);
/// How much of that a single round counts for at most: while an application is busy, nothing can
/// come.
const ROUND: Duration = Duration::from_millis(10);
/// How long a key that went down counts as held without another word of it. The slowest setting
/// of macOS for a key that repeats is shorter.
const HELD_FOR: Duration = Duration::from_secs(2);
/// Two pictures of a screen. A slider of macOS 27 takes the place of the pointer only with the
/// next picture, and would pass over one that the pointer leaves before.
const PICTURES: Duration = Duration::from_millis(34);
/// The numbers of the events that are made here, again and again. AppKit keeps 16 bits of one.
const NUMBERS: std::ops::Range<isize> = 0x4E00..0x7000;

type Running = Pin<Box<dyn Future<Output = ()>>>;

/// What the backend keeps for this.
pub(crate) struct HostInput {
    waiting: RefCell<VecDeque<(NodeId, InputRequest)>>,
    running: RefCell<Option<Running>>,
    is_busy: Cell<bool>,
    /// Has the loop go round while something is under way.
    alarm: RefCell<Option<Alarm>>,
    /// The areas that the pointer was brought into here.
    inside: RefCell<Vec<Inside>>,
    /// When a button went down last.
    pressed: Cell<Option<Instant>>,
    /// The key that the person holds.
    key: Cell<Option<Instant>>,
    has_ended: Cell<bool>,
    popovers: Popovers,
    _watch: Watch,
}

struct Inside {
    area: Retained<NSTrackingArea>,
    window: WeakView<NSWindow>,
}

thread_local! {
    static NEXT: Cell<isize> = const { Cell::new(NUMBERS.start) };
    /// What was posted and has not come, the last one at the end.
    static SENT: RefCell<VecDeque<(Sent, Allowed)>> = const { RefCell::new(VecDeque::new()) };
    /// What has come and was not asked for yet, and why it could not go on.
    static COME: RefCell<Vec<(Sent, Result<(), ActionError>)>> = const { RefCell::new(Vec::new()) };
    /// The button that is held here.
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    /// Whether something in the application handles what was made here, or the application has a
    /// turn for that.
    static IS_IN_HAND: Cell<bool> = const { Cell::new(false) };
    /// The application of this thread that gives something to a widget.
    static GIVES: RefCell<Weak<Shared>> = const { RefCell::new(Weak::new()) };
}

/// Whether an event may still go on, or nothing if it reaches nobody any more.
type Allowed = Option<Rc<dyn Fn() -> Result<(), ActionError>>>;

/// How an event is known again that was posted here.
#[derive(Clone, Copy, PartialEq)]
struct Sent {
    number: isize,
    time: f64,
}

impl Sent {
    /// Only one that [`is_of_pointer`] has a number.
    fn of(event: &NSEvent) -> Sent {
        Sent {
            number: event.eventNumber(),
            time: event.timestamp(),
        }
    }

    /// One of the person may have the same number. The queue rounds the time, and takes the number
    /// of those that come and go.
    fn is(&self, event: &NSEvent) -> bool {
        let other = Sent::of(event);
        let is_crossing = matches!(
            event.r#type(),
            NSEventType::MouseEntered | NSEventType::MouseExited
        );
        (is_crossing || self.number == other.number) && (self.time - other.time).abs() < 1e-6
    }

    /// Whether the program has taken it out of the queue last, be it in a loop of a control,
    /// which takes it past the watch.
    fn is_current(&self) -> bool {
        let app = MainThreadMarker::new().map(NSApplication::sharedApplication);
        let current = app.and_then(|app| app.currentEvent());
        current.is_some_and(|event| is_of_pointer(&event) && self.is(&event))
    }
}

fn is_of_pointer(event: &NSEvent) -> bool {
    matches!(
        event.r#type(),
        NSEventType::LeftMouseDown
            | NSEventType::LeftMouseDragged
            | NSEventType::LeftMouseUp
            | NSEventType::RightMouseDown
            | NSEventType::RightMouseDragged
            | NSEventType::RightMouseUp
            | NSEventType::MouseMoved
            | NSEventType::MouseEntered
            | NSEventType::MouseExited
    )
}

fn is_press(event: &NSEvent) -> bool {
    matches!(
        event.r#type(),
        NSEventType::LeftMouseDown | NSEventType::RightMouseDown
    )
}

/// A button that is down in the eyes of this program.
struct Held {
    window: Retained<NSWindow>,
    place: NSPoint,
    flags: Flags,
    is_right: bool,
    count: isize,
    /// Until AppKit has asked.
    first: Option<FirstClick>,
    /// Until the person has pressed one too.
    buttons: Option<ButtonDown>,
    /// How deep in the program the press was handed on to the widget.
    depth: Option<usize>,
    /// What the person has pressed since.
    presses: Vec<Press>,
    /// The steps that a control has left in the queue while it runs a loop.
    left: Vec<(Sent, InputStep)>,
    up: Option<Up>,
}

/// A button that the person has pressed.
struct Press {
    window: isize,
    is_right: bool,
    /// Whether the release has come too.
    is_over: bool,
}

/// How the button that is held here went up.
#[derive(Clone, Copy)]
enum Up {
    /// It waits in the queue.
    Posted(Sent),
    /// The window has it.
    Given,
}

impl Held {
    /// The button is up in the eyes of the program from now on. Until this goes, nothing that the
    /// widget begins takes the real pointer.
    fn release(&self) -> Option<Retained<NSEvent>> {
        if let Some(buttons) = &self.buttons {
            buttons.release();
        }
        let kind = match self.is_right {
            true => NSEventType::RightMouseUp,
            false => NSEventType::LeftMouseUp,
        };
        let (window, place, flags) = (&self.window, self.place, self.flags);
        events::pointer_event(kind, window, place, flags, next_number(), self.count)
    }

    /// AppKit gives a release to the view that was pressed last in the window with that button.
    fn is_taken_over(&self) -> bool {
        let window = self.window.windowNumber();
        let is_same = |press: &Press| press.window == window && press.is_right == self.is_right;
        !matches!(self.up, Some(Up::Given)) && self.presses.iter().any(is_same)
    }
}

const TAKEN_OVER: &str = "the widget has not got the release, as AppKit gives that to what the \
                          person has pressed in this window since, and may look pressed until it \
                          is pressed again";

fn check_release() -> Result<(), ActionError> {
    match HELD.with_borrow(|held| held.as_ref().is_some_and(Held::is_taken_over)) {
        true => Err(failed(TAKEN_OVER)),
        false => Ok(()),
    }
}

/// How deep in the program this is: the address of something on the stack, which grows down.
#[inline(never)]
fn depth() -> usize {
    let here = 0_u8;
    std::ptr::from_ref(std::hint::black_box(&here)).addr()
}

/// The person presses a button, and the program is about to hand that on.
fn person_presses(event: &NSEvent, depth: usize) {
    let press = Press {
        window: event.windowNumber(),
        is_right: event.r#type() == NSEventType::RightMouseDown,
        is_over: false,
    };
    let release = HELD.with_borrow_mut(|held| {
        let held = held.as_mut()?;
        held.presses.push(press);
        // Otherwise the widget is still in the handler of its press. That may wait for the
        // release in the queue.
        let has_returned = held.depth.is_some_and(|own| depth >= own);
        if held.up.is_some() || !has_returned {
            return None;
        }
        let event = held.release()?;
        held.up = Some(Up::Given);
        Some((held.window.clone(), event))
    });
    if let Some((window, event)) = release {
        // While AppKit still has the widget for the pressed view.
        IS_IN_HAND.set(true);
        window.sendEvent(&event);
        IS_IN_HAND.set(false);
    }
    // Theirs is a real one, and may drag something out.
    drop(HELD.with_borrow_mut(|held| {
        let held = held.as_mut().filter(|held| held.up.is_some())?;
        held.buttons.take()
    }));
}

/// The person has let go, and something in the program has got that.
fn person_releases(event: &NSEvent) {
    let is_right = match event.r#type() {
        NSEventType::LeftMouseUp => false,
        NSEventType::RightMouseUp => true,
        _ => return,
    };
    HELD.with_borrow_mut(|held| {
        let presses = held.iter_mut().flat_map(|held| &mut held.presses);
        presses
            .filter(|press| press.is_right == is_right)
            .for_each(|press| press.is_over = true);
    });
}

/// A control of the person's may take it out of the queue, past the watch.
fn look_for_release_of_person() {
    let is_awaited = |held: &Held| held.up.is_none() && held.presses.iter().any(|one| !one.is_over);
    if HELD.with_borrow(|held| held.as_ref().is_some_and(is_awaited)) {
        let app = MainThreadMarker::new().map(NSApplication::sharedApplication);
        if let Some(event) = app.and_then(|app| app.currentEvent()) {
            person_releases(&event);
        }
    }
}

/// Releases what is held here, if anything is. A control that follows the pointer takes it out
/// of the queue, whatever else has happened.
pub(crate) fn let_go() {
    let up = HELD.try_with(|held| held.borrow().as_ref().map(|held| held.up));
    let Ok(Some(up)) = up else {
        return;
    };
    if let Some(Up::Posted(sent)) = up {
        // It still arrives.
        forget(&sent);
    }
    give_all_up();
    release();
    HELD.take();
}

/// Returns whether it goes before all that is in the queue, too.
fn release() -> Option<(Sent, bool)> {
    HELD.with_borrow_mut(|held| {
        let held = held.as_mut().filter(|held| held.up.is_none())?;
        let is_person_pressing = events::real_buttons() != 0;
        let is_open = held.presses.iter().any(|press| !press.is_over);
        if is_open || !held.presses.is_empty() && is_person_pressing {
            // What follows their pointer would take it for its end.
            return None;
        }
        if held.is_taken_over() {
            return None;
        }
        let event = held.release()?;
        // Before their press, should that be in the queue.
        post(&held.window, &event, is_person_pressing);
        let sent = Sent::of(&event);
        held.up = Some(Up::Posted(sent));
        Some((sent, is_person_pressing))
    })
}

/// Until the person holds no button that something else has got the press of. macOS says that
/// they have let go before the program has the event, and what follows their pointer would take
/// ours for it.
async fn until_person_lets_go() {
    let is_open = || {
        HELD.with_borrow(|held| {
            let held = held.as_ref().filter(|held| held.up.is_none());
            held.map(|held| held.presses.iter().any(|press| !press.is_over))
        })
    };
    if HELD.with_borrow(|held| held.as_ref().is_none_or(|held| held.presses.is_empty())) {
        return;
    }
    let mut left = PATIENCE;
    while let Some(is_open) = is_open() {
        if events::real_buttons() != 0 {
            left = PATIENCE;
        } else if !is_open || left.is_zero() {
            break;
        }
        let since = Instant::now();
        round().await;
        left = left.saturating_sub(since.elapsed().min(ROUND));
    }
    HELD.with_borrow_mut(|held| {
        let presses = held.iter_mut().flat_map(|held| &mut held.presses);
        presses.for_each(|press| press.is_over = true);
    });
}

/// The same, once the person has let go too. An error if the widget has not got the release, or
/// not all that was left in the queue before it.
async fn release_in_time(request: &InputRequest) -> Result<(), ActionError> {
    let is_pressed = |held: &Held| !held.presses.is_empty();
    // Theirs is a real one, and may drag something out.
    drop(HELD.with_borrow_mut(|held| {
        let held = held.as_mut().filter(|held| is_pressed(held))?;
        held.buttons.take()
    }));
    until_person_lets_go().await;
    let mut is_released = check_release();
    let (mut has_come, mut is_first) = (false, false);
    if let Some((sent, goes_first)) = release() {
        is_first = goes_first;
        let may_stay = HELD.with_borrow(|held| held.as_ref().is_none_or(|h| h.left.is_empty()));
        let arrived = arrived(sent, may_stay, check_release, request).await;
        has_come = arrived.is_some();
        is_released = arrived.unwrap_or(Ok(()));
        // The widget waits for it, also if it comes late.
        forget(&sent);
    }
    // What a control has left in the queue until now is not for it any more.
    give_all_up();
    let left = HELD.take().map(|held| held.left);
    for (sent, step) in left.into_iter().flatten() {
        match take_come(&sent) {
            Some(result) => result?,
            None if is_first => return Err(failed(HOLDS_BUTTON)),
            // A control has taken it past the watch, or the release alone.
            None if has_come => {}
            None => return Err(failed(NOT_TAKEN)),
        }
        request.given(step);
    }
    is_released
}

/// Whether the release is still in the queue, so that all that comes before it was sent before.
/// Nothing runs in this mode.
fn is_in_queue(release: &Sent, is_right: bool) -> bool {
    let kind = match is_right {
        true => NSEventMask::RightMouseUp,
        false => NSEventMask::LeftMouseUp,
    };
    let app = MainThreadMarker::new().map(NSApplication::sharedApplication);
    let first = app.and_then(|app| {
        let mode = NSString::from_str("NativaneLook");
        app.nextEventMatchingMask_untilDate_inMode_dequeue(kind, None, &mode, false)
    });
    // One of the person's may be before it.
    first.is_some_and(|event| event.timestamp() < release.time + 1e-6)
}

/// Whether a control has taken the release alone out of the queue, past the watch, and left this
/// step there.
fn is_after_release(sent: &Sent) -> bool {
    let up = HELD.with_borrow(|held| held.as_ref().map(|held| (held.up, held.is_right)));
    let Some((Some(Up::Posted(release)), is_right)) = up else {
        return false;
    };
    if release == *sent || is_in_queue(&release, is_right) {
        return false;
    }
    forget(&release);
    COME.with_borrow_mut(|come| come.push((release, Ok(()))));
    true
}

fn take_come(sent: &Sent) -> Option<Result<(), ActionError>> {
    COME.with_borrow_mut(|come| {
        let found = come.iter().position(|(one, _)| one == sent)?;
        Some(come.remove(found).1)
    })
}

/// Goes on in a loop that does not fall asleep, or not where the turns are.
fn beat() {
    let shared = GIVES.with_borrow(Weak::upgrade);
    // Not in the middle of what is under way.
    if let Some(shared) = shared.filter(|shared| !shared.is_following.get()) {
        autoreleasepool(|_| shared.go_on_with_input());
    }
}

/// Whether what happens now is what a widget does with the input.
pub(crate) fn is_in_hand() -> bool {
    IS_IN_HAND.get()
}

/// It has come, or is not looked at any more.
fn forget(sent: &Sent) {
    SENT.with_borrow_mut(|all| all.retain(|(one, _)| one != sent));
}

/// Whether nobody has seen it yet.
fn is_waiting(sent: &Sent) -> bool {
    SENT.with_borrow(|all| all.iter().any(|(one, _)| one == sent))
}

/// What has not come until now is too late.
fn give_all_up() {
    SENT.with_borrow_mut(|all| {
        all.iter_mut()
            .for_each(|(_, is_allowed)| *is_allowed = None)
    });
}

fn next_number() -> isize {
    let number = NEXT.get();
    let next = number + 1;
    NEXT.set(if NUMBERS.contains(&next) {
        next
    } else {
        NUMBERS.start
    });
    number
}

fn post(window: &NSWindow, event: &NSEvent, at_start: bool) {
    use objc2::MainThreadOnly as _;
    NSApplication::sharedApplication(window.mtm()).postEvent_atStart(event, at_start);
}

/// The one input that is under way in this thread. Lets go however it ends.
struct Giving {
    _pulse: Pulse,
}

impl Giving {
    /// Waits for that of another application, as there is one pointer.
    async fn begin(shared: &Rc<Shared>) -> Giving {
        while GIVES.with_borrow(|one| one.strong_count() > 0) {
            round().await;
        }
        GIVES.set(Rc::downgrade(shared));
        let _pulse = Pulse::new(beat);
        Giving { _pulse }
    }
}

impl Drop for Giving {
    fn drop(&mut self) {
        let_go();
        give_all_up();
        COME.take();
        IS_IN_HAND.set(false);
        GIVES.take();
    }
}

fn is_key(event: &NSEvent) -> bool {
    matches!(event.r#type(), NSEventType::KeyDown | NSEventType::KeyUp)
}

impl HostInput {
    pub fn new(shared: Weak<Shared>) -> HostInput {
        let takes = move |event: &NSEvent| {
            let depth = depth();
            if is_key(event) {
                // Those that are made here go to the window. A page hands what it does not
                // take to `NSApplication`, which would give it to whatever window is in front.
                if events::is_made_here(event) {
                    return true;
                }
                if let Some(shared) = shared.upgrade() {
                    let is_down = event.r#type() == NSEventType::KeyDown;
                    shared.host_input.key.set(is_down.then(Instant::now));
                }
                return false;
            }
            let sent = SENT.with_borrow_mut(|all| {
                let found = all.iter().position(|(one, _)| one.is(event))?;
                all.remove(found)
            });
            let has_come =
                || COME.with_borrow(|come| come.last().is_some_and(|(one, _)| one.is(event)));
            if sent.is_none() && has_come() {
                // The watch of another backend has just let it through.
                return false;
            }
            let Some((sent, is_allowed)) = sent else {
                // One of a person, or a release that nobody waits for.
                IS_IN_HAND.set(false);
                match is_press(event) {
                    true => person_presses(event, depth),
                    false => person_releases(event),
                }
                return false;
            };
            let Some(is_allowed) = is_allowed.filter(|_| !is_after_release(&sent)) else {
                return true;
            };
            let result = is_allowed();
            let is_refused = result.is_err();
            IS_IN_HAND.set(!is_refused);
            COME.with_borrow_mut(|come| come.push((sent, result)));
            if is_press(event) {
                HELD.with_borrow_mut(|held| {
                    if let Some(held) = held {
                        held.depth = Some(depth);
                        // Ours is the last one now.
                        held.presses.clear();
                    }
                });
            }
            is_refused
        };
        HostInput {
            waiting: RefCell::default(),
            running: RefCell::default(),
            is_busy: Cell::new(false),
            alarm: RefCell::default(),
            inside: RefCell::default(),
            pressed: Cell::default(),
            key: Cell::default(),
            has_ended: Cell::default(),
            popovers: Popovers::new(),
            _watch: Watch::new(takes),
        }
    }

    /// The application ends.
    pub fn end(&self) {
        self.has_ended.set(true);
        self.running.take();
        self.waiting.take();
        self.alarm.take();
        self.inside.take();
    }
}

impl Shared {
    /// Carries the request out when those before it are.
    pub fn begin_input(&self, node: NodeId, request: InputRequest) {
        let input = &self.host_input;
        input.waiting.borrow_mut().push_back((node, request));
        if !input.is_busy.replace(true) {
            let own = self.own.clone();
            let all = async move {
                while let Some(shared) = own.upgrade() {
                    let next = shared.host_input.waiting.borrow_mut().pop_front();
                    let Some((node, request)) = next else {
                        shared.host_input.is_busy.set(false);
                        return;
                    };
                    let result = give(&shared, node, &request).await;
                    request.answer(result);
                }
            };
            input.running.replace(Some(Box::pin(all)));
        }
        sys::wake();
    }

    /// The loop is about to sleep: whatever was sent is taken, if anybody wants it.
    pub fn go_on_with_input(&self) {
        let Some(mut running) = self.host_input.running.take() else {
            return;
        };
        events::note_going_on();
        if sys::is_outermost() {
            IS_IN_HAND.set(false);
        }
        look_for_release_of_person();
        let mut context = Context::from_waker(Waker::noop());
        let is_over = running.as_mut().poll(&mut context) == Poll::Ready(());
        if !is_over && !self.host_input.has_ended.get() {
            self.host_input.running.replace(Some(running));
            let soon = Alarm::after(self.main, Duration::from_millis(1));
            self.host_input.alarm.replace(Some(soon));
        } else {
            self.host_input.alarm.take();
        }
    }
}

fn failed(reason: impl Into<String>) -> ActionError {
    ActionError::Failed(reason.into())
}

/// Until the loop is about to sleep the next time.
async fn round() {
    let mut is_over = false;
    poll_fn(|_| match std::mem::replace(&mut is_over, true) {
        true => Poll::Ready(()),
        false => Poll::Pending,
    })
    .await;
}

/// Waits until this is so, but not for ever. Returns whether it is.
async fn until(mut is_so: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if is_so() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        round().await;
    }
}

/// The widget in the host, and the window that it is in.
#[derive(Clone)]
struct Target {
    shared: Rc<Shared>,
    node: NodeId,
    content: Retained<NSView>,
    host: Retained<NSView>,
    window: Retained<NSWindow>,
}

/// Where the pointer is to go, in the host and in the window.
#[derive(Clone, Copy)]
struct Spot {
    x: f64,
    y: f64,
    in_window: NSPoint,
}

impl Target {
    fn of(shared: &Rc<Shared>, node: NodeId) -> Result<Target, ActionError> {
        let content = shared.content(node).ok_or(ActionError::Hidden)?;
        let host = sys::around(&content).ok_or(ActionError::Hidden)?;
        let window = content.window().ok_or(ActionError::Hidden)?;
        Ok(Target {
            shared: Rc::clone(shared),
            node,
            content,
            host,
            window,
        })
    }

    fn is_there(&self) -> bool {
        let content = self.shared.content(self.node);
        content.is_some_and(|content| std::ptr::eq(&*content, &*self.content))
            && self.content.window().is_some()
    }

    fn spot(&self, x: f64, y: f64) -> Spot {
        let in_window = self.host.convertPoint_toView(NSPoint::new(x, y), None);
        Spot { x, y, in_window }
    }

    /// What AppKit finds at this place of the window, also in its frame.
    fn at(&self, spot: Spot) -> Option<Retained<NSView>> {
        let content = self.window.contentView()?;
        sys::around(&content)?.hitTest(spot.in_window)
    }

    /// Whether the user can do something to the widget at all now.
    fn check_window(&self) -> Result<(), ActionError> {
        if !self.is_there() {
            return Err(failed(GONE));
        }
        if self.content.isHiddenOrHasHiddenAncestor() || !self.window.isVisible() {
            return Err(ActionError::Hidden);
        }
        let shared = &self.shared;
        let node = self.node;
        if shared.with_node(node, |node| node.is_enabled()) == Some(false)
            || !shared.is_reachable(node)
        {
            return Err(ActionError::Disabled);
        }
        let root = Shared::top(&shared.nodes.borrow(), node).ok_or(ActionError::Hidden)?;
        shared.check_place(root, false)?;
        if let Some(sheet) = self.window.attachedSheet() {
            return Err(match shared.node_of(&sheet) {
                Some(dialog) => ActionError::Covered(dialog),
                None => ActionError::Behind("a sheet is in front of the NativeHost".into()),
            });
        }
        if crate::embedded::is_behind_modal(shared.main, &self.window) {
            let reason = "a modal window of the application is in front of the NativeHost";
            return Err(ActionError::Behind(reason.into()));
        }
        Ok(())
    }

    /// Those that are open over the window, and whether the widget has opened each one.
    fn popovers(&self) -> Vec<(Retained<NSWindow>, bool)> {
        self.shared.host_input.popovers.over(&self.window)
    }

    /// The windows over this one, each with the one that it belongs to before it.
    fn children(&self) -> Vec<Retained<NSWindow>> {
        let mut found = Vec::new();
        let mut waiting = vec![self.window.clone()];
        while let Some(window) = waiting.pop() {
            let children = window.childWindows();
            let children = children.iter().flat_map(|all| all.iter());
            let children: Vec<_> = children.filter(|child| child.isVisible()).collect();
            waiting.extend(children.iter().cloned());
            found.extend(children);
        }
        found
    }

    /// The same while the widget holds the pointer, which then goes on over a popover.
    fn check_menu(&self) -> Result<(), ActionError> {
        match sys::open_menu() {
            Some(_) => self.check_popovers(false),
            None => Ok(()),
        }
    }

    /// Whether a menu or a popover is open. Of its own, the widget may get the key that closes it.
    /// Any other one may be of the person.
    fn check_popovers(&self, is_closing: bool) -> Result<(), ActionError> {
        let menu = sys::open_menu().map(|_| ("menu", sys::is_menu_of_input()));
        let popovers = self.popovers();
        let popovers = popovers.iter().map(|(_, is_own)| ("popover", *is_own));
        let all: Vec<_> = menu.into_iter().chain(popovers).collect();
        let reason = match all.iter().find(|(_, is_own)| !is_own).or(all.first()) {
            None => return Ok(()),
            Some((_, true)) if is_closing => return Ok(()),
            Some((what, true)) => format!(
                "a {what} is open, and has to be closed first; the key Escape closes this one, \
                 which the widget in the NativeHost has opened"
            ),
            Some((what, false)) => format!(
                "a {what} is open that does not come from the widget in the NativeHost; it may be \
                 one of the person at the computer, and has to be closed first"
            ),
        };
        Err(ActionError::Behind(reason))
    }

    /// Nobody knows what a window over the host is for that is neither a popover nor one of the
    /// backend. It may take the keys, or close with the next press.
    fn check_strangers(&self) -> Result<(), ActionError> {
        let on_screen = |area: NSRect| self.window.convertRectToScreen(area);
        let host = on_screen(self.host.convertRect_toView(self.host.bounds(), None));
        let popovers = self.popovers();
        let is_known = |window: &NSWindow| {
            window.ignoresMouseEvents()
                || events::is_of_backend(window)
                || popovers.iter().any(|(one, _)| std::ptr::eq(&**one, window))
        };
        let app = NSApplication::sharedApplication(self.shared.main);
        let above = app.windows().into_iter().filter(|one| {
            one.isVisible() && one.canBecomeKeyWindow() && one.level() > self.window.level()
        });
        let mut all = self.children().into_iter().chain(above);
        match all.find(|one| !is_known(one) && NSIntersectsRect(host, one.frame())) {
            Some(window) => Err(ActionError::Behind(format!(
                "a window that is unknown here is over the NativeHost: a {}",
                sys::class_name(&window)
            ))),
            None => Ok(()),
        }
    }

    /// Whether the widget is what is at the place.
    fn check_place(&self, spot: Spot) -> Result<Retained<NSView>, ActionError> {
        self.check_window()?;
        self.check_popovers(false)?;
        self.check_strangers()?;
        let Spot { x, y, in_window } = spot;
        let on_screen = self.window.convertPointToScreen(in_window);
        let app = NSApplication::sharedApplication(self.shared.main);
        let above = (app.windows().into_iter())
            .filter(|one| one.isVisible() && one.level() > self.window.level());
        let is_at = |one: Retained<NSWindow>| {
            !one.ignoresMouseEvents() && NSPointInRect(on_screen, one.frame())
        };
        if self.children().into_iter().chain(above).any(is_at) {
            let reason = format!("at the place {x},{y} another window is on top of the NativeHost");
            return Err(ActionError::Behind(reason));
        }
        match self.at(spot) {
            Some(found) if found.isDescendantOf(&self.content) => {
                check_process(&found)?;
                Ok(found)
            }
            Some(found) if !self.content.isDescendantOf(&found) => {
                Err(ActionError::Behind(format!(
                    "at the place {x},{y} something else is on top of the NativeHost: a {}",
                    sys::class_name(&found)
                )))
            }
            _ => Err(failed(format!(
                "at the place {x},{y} the widget takes no input, or it is out of view there"
            ))),
        }
    }

    /// Whether the widget may get a press here, or the beginning of a drag. What it does with
    /// the real pointer then, the person would notice.
    fn check_press(&self, found: &NSView, is_drag: bool) -> Result<(), ActionError> {
        let app = NSApplication::sharedApplication(self.shared.main);
        let key = app.keyWindow().filter(|_| app.isActive());
        if key.is_some_and(|key| !std::ptr::eq(&*key, &*self.window)) {
            let reason = "another window of the application has the keyboard, and the person at \
                          the computer may be typing there; a press would bring this one in front \
                          of it";
            return Err(failed(reason));
        }
        if self.window.isMovable()
            && self.window.isMovableByWindowBackground()
            && found.mouseDownCanMoveWindow()
        {
            let reason = "here a press would move the window (mouseDownCanMoveWindow), for which \
                          macOS takes the real pointer";
            return Err(ActionError::NotPossible(reason.into()));
        }
        if is_drag && self.drags_out(found) {
            let reason = "a drag would begin to drag something out of the widget, for which macOS \
                          takes the real pointer";
            return Err(ActionError::NotPossible(reason.into()));
        }
        Ok(())
    }

    /// Whether AppKit or the widget would begin to drag something out of the window from here.
    fn drags_out(&self, found: &NSView) -> bool {
        let inside = |view: &Retained<NSView>| view.isDescendantOf(&self.content);
        let views = std::iter::successors(Some(crate::backend::retain(found)), |view| {
            sys::around(view).filter(inside)
        });
        let mut views = views;
        views.any(|view| match view.downcast_ref::<NSTextView>() {
            // It is a source only of what is selected.
            Some(text) => text.selectedRange().length > 0,
            // Only the engine knows where a page has a link or a picture.
            None => events::is_kind_of(&view, c"WKWebView") || events::is_source_of_drags(&view),
        })
    }

    /// What has the focus of the window, if it is in the host. That of a text field is the
    /// field.
    fn focus(&self) -> Option<Retained<NSView>> {
        let focus = self.window.firstResponder()?.downcast::<NSView>().ok()?;
        focus.isDescendantOf(&self.content).then_some(focus)
    }

    /// Whether the focus is in a popover over the window, which has it instead of the window.
    fn is_focus_in_popover(&self) -> bool {
        let focus = self.window.firstResponder();
        let focus = focus.and_then(|focus| focus.downcast::<NSView>().ok()?.window());
        let popovers = self.popovers();
        focus.is_some_and(|focus| {
            popovers
                .iter()
                .any(|(one, _)| std::ptr::eq(&**one, &*focus))
        })
    }

    /// Whether a key may go to what has the focus now. `elsewhere` is the error if that is not
    /// the widget.
    fn check_focus(&self, elsewhere: &ActionError, is_closing: bool) -> Result<(), ActionError> {
        self.check_window()?;
        let is_in_popover = self.is_focus_in_popover();
        let focus = self.focus();
        if focus.is_none() && !is_in_popover {
            return Err(elsewhere.clone());
        }
        self.check_popovers(is_closing)?;
        if sys::open_menu().is_none() {
            self.check_strangers()?;
        }
        // Escape is for the popover.
        let Some(focus) = focus.filter(|_| !is_in_popover) else {
            return Ok(());
        };
        if is_password(&focus) {
            let reason = "the focus is in a field for a password, which gets no keys from here";
            return Err(ActionError::NotPossible(reason.into()));
        }
        check_process(&focus)
    }
}

/// What another process draws gets nothing: AppKit would hand it on to that.
fn check_process(view: &NSView) -> Result<(), ActionError> {
    let mut around = std::iter::successors(Some(crate::backend::retain(view)), |v| sys::around(v));
    match around.any(|view| events::is_kind_of(&view, c"NSRemoteView")) {
        true => {
            let reason = "this part of the widget belongs to another process (NSRemoteView)";
            Err(ActionError::NotPossible(reason.into()))
        }
        false => Ok(()),
    }
}

fn is_in_page(view: &NSView) -> bool {
    let mut around = std::iter::successors(Some(crate::backend::retain(view)), |v| sys::around(v));
    around.any(|view| events::is_kind_of(&view, c"WKWebView"))
}

/// Whether what is typed here is hidden: a field for it, or the editor that it has while it
/// has the focus.
fn is_password(focus: &NSView) -> bool {
    let is_secure = |view: &NSView| view.downcast_ref::<NSSecureTextField>().is_some();
    let editor = focus.downcast_ref::<NSTextView>();
    is_secure(focus)
        || events::is_kind_of(focus, c"NSSecureTextView")
        || editor.is_some_and(|editor| {
            editor.isFieldEditor()
                && std::iter::successors(sys::around(focus), |view| sys::around(view))
                    .take_while(|view| view.downcast_ref::<NSWindow>().is_none())
                    .find(|view| view.downcast_ref::<NSTextField>().is_some())
                    .is_some_and(|field| is_secure(&field))
        })
}

const HOLDS_BUTTON: &str = "the person at the computer holds a button of the pointer";

/// Whether the person does not need the pointer and the keyboard.
fn check_person(shared: &Shared) -> Result<(), ActionError> {
    if events::real_buttons() != 0 {
        return Err(failed(HOLDS_BUTTON));
    }
    let modifiers = Flags::Shift | Flags::Control | Flags::Option | Flags::Command;
    let key = shared.host_input.key.get();
    let is_held = key.is_some_and(|since| since.elapsed() < HELD_FOR);
    if is_held || NSEvent::modifierFlags_class().intersects(modifiers) {
        return Err(failed("the person at the computer holds a key"));
    }
    Ok(())
}

/// Whether the widget still has the pointer since the button went down here. If the person has
/// pressed something else meanwhile, AppKit gives the rest to that.
fn check_hold() -> Result<(), ActionError> {
    match HELD.with_borrow(|held| held.as_ref().is_some_and(|held| !held.presses.is_empty())) {
        true => Err(failed(
            "the person at the computer has pressed a button meanwhile",
        )),
        false => Ok(()),
    }
}

/// Whether all steps before this one could go on that a control had left in the queue.
fn check_left() -> Result<(), ActionError> {
    let refused = |come: &Vec<(Sent, Result<(), ActionError>)>| {
        let mut all = come.iter().filter_map(|(_, result)| result.clone().err());
        all.next()
    };
    COME.with_borrow(refused).map_or(Ok(()), Err)
}

/// Whether the widget has begun what macOS does with the real pointer. It has not come to that.
fn check_begun() -> Result<(), ActionError> {
    let reason = match events::take_begun() {
        None => return Ok(()),
        Some(Begun::Drag) => {
            "the widget has begun to drag something out of itself, for which macOS takes the real \
             pointer; that was stopped"
        }
        Some(Begun::Window) => {
            "the widget has begun to move its window (performWindowDragWithEvent), for which macOS \
             takes the real pointer; that was stopped"
        }
    };
    Err(ActionError::NotPossible(reason.into()))
}

/// Until the screen has shown what the last event has done.
async fn pictures() {
    let end = Instant::now() + PICTURES;
    while Instant::now() < end {
        round().await;
    }
}

const GONE: &str = "the widget is no longer in the NativeHost";
const NOT_TAKEN: &str = "AppKit has not handed the event on: something in the application has \
                         taken the pointer or the keys";

fn flags_of(with: Modifiers) -> Flags {
    let held = [
        (with.shift, Flags::Shift),
        (with.ctrl, Flags::Command),
        (with.alt, Flags::Option),
    ];
    held.iter()
        .filter(|(is_held, _)| *is_held)
        .fold(Flags::empty(), |all, (_, flag)| all | *flag)
}

/// Gives the widget all steps, one after the other.
async fn give(
    shared: &Rc<Shared>,
    node: NodeId,
    request: &InputRequest,
) -> Result<(), ActionError> {
    let _giving = Giving::begin(shared).await;
    let target = Target::of(shared, node)?;
    target.check_window()?;
    check_person(shared)?;
    if matches!(request.steps().first(), Some(InputStep::Key(_))) {
        return give_keys(&target, request).await;
    }
    let result = give_pointer(&target, request).await;
    // Before the next request.
    let released = release_in_time(request).await;
    match (result, released) {
        (Ok(()), released) => released,
        (Err(error), Err(ActionError::Failed(also))) if also == TAKEN_OVER => {
            Err(failed(format!("{error}; {TAKEN_OVER}")))
        }
        (Err(error), _) => Err(error),
    }
}

/// Waits until this event is taken, and then for the turns that it has asked for. Returns
/// whether it could go on, or nothing if it has not come. One that `may_stay` in the queue, as
/// a control follows the pointer that has no use for it, counts as taken then.
async fn arrived(
    sent: Sent,
    may_stay: bool,
    is_allowed: impl Fn() -> Result<(), ActionError> + 'static,
    request: &InputRequest,
) -> Option<Result<(), ActionError>> {
    SENT.with_borrow_mut(|all| {
        all.push_back((sent, Some(Rc::new(is_allowed))));
        if all.len() > NUMBERS.len() {
            all.pop_front();
        }
    });
    let mut result = None;
    // A control that follows the pointer may take it out of the queue, past the watch. One that
    // wants the release alone leaves the rest there, as with a user. If it is taken before that
    // all the same, it is still looked at.
    const LEFT: Duration = Duration::from_millis(100);
    let (since, mut rounds) = (Instant::now(), 0);
    until(|| {
        result = take_come(&sent);
        if result.is_none() && sent.is_current() {
            forget(&sent);
            result = Some(Ok(()));
        }
        rounds = if sys::is_outermost() { 0 } else { rounds + 1 };
        if may_stay && rounds > 2 && since.elapsed() > LEFT {
            result.get_or_insert(Ok(()));
        }
        result.is_some()
    })
    .await;
    if result.is_none() {
        SENT.with_borrow_mut(|all| {
            let found = all.iter_mut().find(|(one, _)| *one == sent);
            found.map(|(_, is_allowed)| is_allowed.take())
        });
    }
    // An application that always has more to do is not waited for.
    until(|| !request.is_turn_wanted()).await;
    result
}

fn check_arrived(
    target: &Target,
    arrived: Option<Result<(), ActionError>>,
    request: &InputRequest,
    step: InputStep,
) -> Result<(), ActionError> {
    match arrived {
        Some(Ok(())) => {
            request.given(step);
            Ok(())
        }
        Some(Err(error)) => Err(error),
        None => {
            target.check_window()?;
            target.check_popovers(false)?;
            Err(failed(NOT_TAKEN))
        }
    }
}

/// The widget is not at the place any more when the event comes there.
fn has_changed(error: ActionError) -> ActionError {
    ActionError::Behind(format!(
        "something else has come to this place, and the widget has not got the event: {error}"
    ))
}

async fn give_pointer(target: &Target, request: &InputRequest) -> Result<(), ActionError> {
    let shared = &target.shared;
    let steps = request.steps();
    let moves = steps.iter().filter(|s| matches!(s, InputStep::Move { .. }));
    let is_drag = moves.count() > 1;
    let flags = flags_of(request.with());
    let mut spot = None;
    let mut count = 0;
    for (index, step) in steps.iter().enumerate() {
        if !matches!(step, InputStep::Up(_)) {
            check_person(shared)?;
        }
        match *step {
            InputStep::Move { x, y } => {
                if index == 0 {
                    // A host may be larger than what it is in. At the edge of a window the
                    // pointer is for its border.
                    const AROUND: f64 = 8.0;
                    let size = target.host.bounds().size;
                    let (left, top) = ((x - AROUND).max(0.0), (y - AROUND).max(0.0));
                    let place = Rect {
                        x: left,
                        y: top,
                        width: (x + AROUND).min(size.width) - left,
                        height: (y + AROUND).min(size.height) - top,
                    };
                    shared.show_part(target.node, Some(place));
                }
                target.check_window()?;
                let to = target.spot(x, y);
                let from = spot.replace(to).unwrap_or(to).in_window;
                if HELD.with_borrow(Option::is_some) {
                    check_hold()?;
                    // It follows the pointer too, and may choose an item at the release.
                    target.check_menu()?;
                }
                let held = HELD.with_borrow_mut(|held| {
                    held.as_mut().map(|held| {
                        held.place = to.in_window;
                        held.is_right
                    })
                });
                let kind = match held {
                    Some(true) => NSEventType::RightMouseDragged,
                    Some(false) => NSEventType::LeftMouseDragged,
                    None => NSEventType::MouseMoved,
                };
                if held.is_none() {
                    let found = target.check_place(to)?;
                    // Before the widget hears that the pointer comes.
                    match steps.get(index + 1) {
                        None => check_hover(target, to)?,
                        Some(InputStep::Down(_)) => target.check_press(&found, is_drag)?,
                        Some(_) => {}
                    }
                    cross(target, Some(to), request).await?;
                }
                if held.is_none() && !target.window.acceptsMouseMovedEvents() {
                    // AppKit drops it in such a window, which those are as a rule.
                    request.given(*step);
                    continue;
                }
                let number = next_number();
                let event =
                    events::pointer_event(kind, &target.window, to.in_window, flags, number, count);
                let mut event = event.ok_or_else(|| failed(NOT_TAKEN))?;
                if held.is_some() {
                    let right = to.in_window.x.round() - from.x.round();
                    let down = from.y.round() - to.in_window.y.round();
                    event = events::with_way(&event, right, down).unwrap_or(event);
                }
                post(&target.window, &event, false);
                let there = target.clone();
                let is_allowed = move || {
                    check_person(&there.shared)?;
                    match held {
                        Some(_) if there.is_there() => check_hold().and_then(|()| check_left()),
                        Some(_) => Err(failed(GONE)),
                        None => there.check_place(to).map(drop).map_err(has_changed),
                    }
                };
                let sent = Sent::of(&event);
                let arrived = arrived(sent, held.is_some(), is_allowed, request).await;
                match arrived {
                    // The answer waits for what becomes of it.
                    Some(Ok(())) if is_waiting(&sent) => HELD.with_borrow_mut(|held| {
                        let left = held.as_mut().map(|held| &mut held.left);
                        left.into_iter().for_each(|left| left.push((sent, *step)));
                    }),
                    arrived => check_arrived(target, arrived, request, *step)?,
                }
                if held.is_some() {
                    pictures().await;
                    check_begun()?;
                }
            }
            InputStep::Down(button) => {
                let spot = spot.ok_or(ActionError::NotReady)?;
                // Two actions are two clicks, and no double click.
                if index == 1
                    && let Some(last) = shared.host_input.pressed.get()
                {
                    let time = Duration::try_from_secs_f64(NSEvent::doubleClickInterval());
                    let time = time.unwrap_or_default().min(Duration::from_secs(5));
                    while last.elapsed() < time {
                        round().await;
                    }
                }
                // All that was waited for takes time.
                check_person(shared)?;
                let found = target.check_place(spot)?;
                target.check_press(&found, is_drag)?;
                count += 1;
                let is_right = button == PointerButton::Secondary;
                let kind = match is_right {
                    true => NSEventType::RightMouseDown,
                    false => NSEventType::LeftMouseDown,
                };
                let (window, place) = (&target.window, spot.in_window);
                let number = next_number();
                let event = events::pointer_event(kind, window, place, flags, number, count)
                    .ok_or_else(|| failed(NOT_TAKEN))?;
                HELD.set(Some(Held {
                    window: window.clone(),
                    place,
                    flags,
                    is_right,
                    count,
                    first: Some(FirstClick::on(&found)),
                    buttons: Some(ButtonDown::new(is_right)),
                    depth: None,
                    presses: Vec::new(),
                    left: Vec::new(),
                    up: None,
                }));
                shared.host_input.pressed.set(Some(Instant::now()));
                post(window, &event, false);
                let there = target.clone();
                let is_allowed = move || {
                    check_person(&there.shared)?;
                    let found = there.check_place(spot).map_err(has_changed)?;
                    there.check_press(&found, is_drag)
                };
                let arrived = arrived(Sent::of(&event), false, is_allowed, request).await;
                HELD.with_borrow_mut(|held| held.as_mut().and_then(|held| held.first.take()));
                if arrived != Some(Ok(())) {
                    // Nobody has it, so nobody waits for its end.
                    HELD.take();
                }
                check_arrived(target, arrived, request, *step)?;
                check_begun()?;
            }
            InputStep::Up(_) => {
                check_hold()?;
                release_in_time(request).await?;
                check_begun()?;
                pictures().await;
                if target.is_there() {
                    // While a button was held, AppKit tells of no area.
                    cross(target, spot, request).await?;
                }
            }
            InputStep::Wheel(notches) => {
                let spot = spot.ok_or(ActionError::NotReady)?;
                for _ in 0..notches.unsigned_abs() {
                    check_person(shared)?;
                    target.check_place(spot)?;
                    let there = target.clone();
                    let main = shared.main;
                    let is_given = on_the_loop(move || {
                        check_person(&there.shared)?;
                        there.check_place(spot).map_err(has_changed)?;
                        let (window, place) = (&there.window, spot.in_window);
                        match events::give_wheel(main, window, place, notches > 0) {
                            true => Ok(()),
                            false => Err(failed(NOT_TAKEN)),
                        }
                    });
                    check_arrived(target, is_given.await, request, *step)?;
                    until(|| !request.is_turn_wanted()).await;
                }
            }
            InputStep::Key(_) => return Err(ActionError::Unsupported),
        }
    }
    Ok(())
}

/// Does this when the loop goes on, and not in the middle of a turn. It looks itself whether it
/// still may, as other things happen before. It may run a loop of its own, which is not waited
/// for: then it has begun. What has not begun in time never does.
async fn on_the_loop(
    work: impl FnOnce() -> Result<(), ActionError> + 'static,
) -> Option<Result<(), ActionError>> {
    let result: Rc<RefCell<Option<Result<(), ActionError>>>> = Rc::default();
    let has_begun = Rc::new(Cell::new(false));
    // This holds it alone, and goes with the wait.
    let is_wanted = Rc::new(());
    let (own, begins, wanted) = (
        Rc::clone(&result),
        Rc::clone(&has_begun),
        Rc::downgrade(&is_wanted),
    );
    sys::later(move || {
        if wanted.strong_count() == 0 {
            return;
        }
        begins.set(true);
        IS_IN_HAND.set(true);
        let result = work();
        own.replace(Some(result));
    });
    sys::wake();
    until(|| result.borrow().is_some() || has_begun.get() && !sys::is_outermost()).await;
    drop(is_wanted);
    let result = result.take();
    result.or_else(|| has_begun.get().then_some(Ok(())))
}

/// The areas of the views in the host in which the pointer is. AppKit looks where the real one
/// is, so they are told from here.
fn areas_at(target: &Target, spot: Spot) -> Vec<Retained<NSTrackingArea>> {
    let mut found = Vec::new();
    let mut waiting = vec![target.content.clone()];
    while let Some(view) = waiting.pop() {
        if view.isHidden() {
            continue;
        }
        let place = view.convertPoint_fromView(spot.in_window, None);
        let seen = view.visibleRect();
        for area in view.trackingAreas() {
            let options = area.options();
            let is_whole = options.contains(NSTrackingAreaOptions::InVisibleRect);
            let is_told = options.contains(NSTrackingAreaOptions::MouseEnteredAndExited)
                && (!options.contains(NSTrackingAreaOptions::ActiveWhenFirstResponder)
                    || target
                        .focus()
                        .is_some_and(|focus| std::ptr::eq(&*focus, &*view)));
            let is_in =
                NSPointInRect(place, seen) && (is_whole || NSPointInRect(place, area.rect()));
            if is_told && is_in {
                found.push(area);
            }
        }
        waiting.extend(view.subviews().to_vec());
    }
    found
}

/// Whether a widget that is hovered here gets all that it wants. AppKit hands `mouseMoved:` to
/// an area only for the real pointer, of macOS 26 and 27 alike; that it comes and goes can be
/// made.
fn check_hover(target: &Target, spot: Spot) -> Result<(), ActionError> {
    let areas = areas_at(target, spot);
    let moves = NSTrackingAreaOptions::MouseMoved;
    if !areas.iter().any(|area| area.options().contains(moves)) {
        return Ok(());
    }
    let reason = "the widget follows the movements of the pointer here (NSTrackingArea with \
                  mouseMoved), which macOS tells only of the real one, so it cannot be hovered; \
                  only mouseEntered and mouseExited can be made. Try the rest with \"press\" and \
                  \"drag\"";
    Err(ActionError::NotPossible(reason.into()))
}

/// Tells the areas that the pointer has left, and then those that it has come into.
async fn cross(
    target: &Target,
    spot: Option<Spot>,
    request: &InputRequest,
) -> Result<(), ActionError> {
    let Some(spot) = spot else { return Ok(()) };
    let now = areas_at(target, spot);
    let inside = &target.shared.host_input.inside;
    let is_one_of = |all: &[Retained<NSTrackingArea>], area: &Retained<NSTrackingArea>| {
        all.iter().any(|one| std::ptr::eq(&**one, &**area))
    };
    let (stay, left): (Vec<_>, Vec<_>) =
        (inside.take().into_iter()).partition(|inside| is_one_of(&now, &inside.area));
    let before: Vec<_> = stay.iter().map(|inside| inside.area.clone()).collect();
    inside.replace(stay);
    let left = left.into_iter().filter_map(|inside| {
        let window = inside.window.load()?;
        Some((false, inside.area, window))
    });
    let come = now.into_iter().filter(|area| !is_one_of(&before, area));
    let come = come.map(|area| (true, area, target.window.clone()));
    for (is_in, area, window) in left.chain(come).collect::<Vec<_>>() {
        let number = next_number();
        let event = events::crossing(is_in, &area, &window, spot.in_window, number);
        let Some(event) = event else {
            let reason = "this AppKit does not take the movements of the pointer that are made in \
                          the process (NSTrackingArea), so a widget cannot be hovered";
            return Err(ActionError::NotPossible(reason.into()));
        };
        post(&window, &event, false);
        let there = target.clone();
        let is_allowed = move || if is_in { there.check_window() } else { Ok(()) };
        let arrived = arrived(Sent::of(&event), true, is_allowed, request).await;
        if is_in && arrived == Some(Ok(())) {
            let window = WeakView::new(&*window);
            inside.borrow_mut().push(Inside { area, window });
        }
    }
    Ok(())
}

/// A key of the keyboard, and what has to be held for it.
struct Found {
    code: u16,
    flags: Flags,
    characters: String,
    unmodified: String,
}

/// The keys that type something, by their place on the keyboard.
const TYPING: std::ops::RangeInclusive<u16> = 0..=94;
/// Enter, Tab, Backspace and Escape, and what is no key or one of the number pad.
fn types(code: u16) -> bool {
    !matches!(code, 36 | 48 | 51..=92)
}

fn named(key: HostKey) -> Option<(u16, char)> {
    // F1 to F12 are not in a row.
    const FUNCTIONS: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    Some(match key {
        HostKey::Tab => (48, '\t'),
        HostKey::Escape => (53, '\u{1b}'),
        HostKey::Backspace => (51, '\u{7f}'),
        HostKey::Named(Key::Enter) => (36, '\r'),
        HostKey::Named(Key::Delete) => (117, '\u{f728}'),
        HostKey::Named(Key::Up) => (126, '\u{f700}'),
        HostKey::Named(Key::Down) => (125, '\u{f701}'),
        HostKey::Named(Key::Left) => (123, '\u{f702}'),
        HostKey::Named(Key::Right) => (124, '\u{f703}'),
        HostKey::Named(Key::Home) => (115, '\u{f729}'),
        HostKey::Named(Key::End) => (119, '\u{f72b}'),
        HostKey::Named(Key::PageUp) => (116, '\u{f72c}'),
        HostKey::Named(Key::PageDown) => (121, '\u{f72d}'),
        HostKey::Named(Key::Function(number @ 1..=12)) => {
            let value = char::from_u32(0xf703 + u32::from(number))?;
            (FUNCTIONS[usize::from(number) - 1], value)
        }
        _ => return None,
    })
}

fn find_key(press: KeyPress) -> Result<Found, ActionError> {
    let held = flags_of(press.with);
    if let Some((code, character)) = named(press.key) {
        let is_arrow = (123..=126).contains(&code);
        let is_function = ('\u{f700}'..='\u{f8ff}').contains(&character);
        let mut flags = held;
        flags.set(Flags::NumericPad, is_arrow);
        flags.set(Flags::Function, is_function);
        let is_back = code == 48 && press.with.shift;
        let characters = if is_back { '\u{19}' } else { character }.to_string();
        return Ok(Found {
            code,
            flags,
            unmodified: characters.clone(),
            characters,
        });
    }
    let character = match press.key {
        HostKey::Character(character) => character,
        other => return Err(failed(format!("no key of the keyboard types {other:?}"))),
    };
    let wanted = character.to_string();
    let levels = [
        Flags::empty(),
        Flags::Shift,
        Flags::Option,
        Flags::Option | Flags::Shift,
    ];
    let mut all = levels.iter().flat_map(|level| {
        let codes = TYPING.filter(|code| types(*code));
        codes.map(move |code| (code, *level))
    });
    let found = all.find(|(code, level)| events::typed_by(*code, *level).as_ref() == Some(&wanted));
    let Some((code, level)) = found else {
        return Err(failed(format!(
            "no key of the keyboard types {character:?}"
        )));
    };
    let flags = held | level;
    if press.with.ctrl {
        // The places of X, C and V on a keyboard of the USA, which a layout may keep for
        // Command, and wherever this one has them.
        let held = [Flags::empty(), Flags::Shift, Flags::Command];
        let mut typed = held.iter().filter_map(|held| events::typed_by(code, *held));
        let is_one = |typed: String| matches!(typed.to_lowercase().as_str(), "c" | "v" | "x");
        if matches!(code, 7..=9) || typed.any(is_one) {
            return Err(clipboard_refused());
        }
    }
    Ok(Found {
        code,
        flags,
        characters: events::typed_by(code, flags).unwrap_or_default(),
        unmodified: events::typed_by(code, flags & Flags::Shift).unwrap_or_default(),
    })
}

/// An input method is another process, and would begin to compose.
fn check_input_method(target: &Target) -> Result<(), ActionError> {
    let context = target.focus().and_then(|focus| focus.inputContext());
    let source = context
        .and_then(|context: Retained<NSTextInputContext>| context.selectedKeyboardInputSource());
    match source {
        Some(source) if source.to_string().contains(".inputmethod.") => {
            let reason = "an input method is on, which is another process and would get the keys; \
                          switch to a layout of the keyboard";
            Err(ActionError::NotPossible(reason.into()))
        }
        _ => Ok(()),
    }
}

/// Whether the widget may get a key with Command, which others would take if it does not.
fn check_command(target: &Target) -> Result<(), ActionError> {
    if target.focus().is_some_and(|focus| is_in_page(&focus)) {
        let reason = "the menu bar gets a key with Ctrl (Command) that a page does not take";
        return Err(ActionError::NotPossible(reason.into()));
    }
    if !events::is_of_backend(&target.window) {
        let reason = "the window is one of the program around, whose menu bar would get a key \
                      with Ctrl (Command) that the widget does not take";
        return Err(ActionError::NotPossible(reason.into()));
    }
    Ok(())
}

/// Whether this key may go to what has the focus now.
fn check_key(
    target: &Target,
    found: &Found,
    is_closing: bool,
    elsewhere: &ActionError,
) -> Result<(), ActionError> {
    check_person(&target.shared)?;
    target.check_focus(elsewhere, is_closing)?;
    if !is_closing {
        check_input_method(target)?;
    }
    if found.flags.contains(Flags::Command) {
        check_command(target)?;
    }
    Ok(())
}

async fn give_keys(target: &Target, request: &InputRequest) -> Result<(), ActionError> {
    let is_closing = |step: &InputStep| {
        let with = Modifiers::default();
        let key = HostKey::Escape;
        *step == InputStep::Key(KeyPress { with, key })
    };
    let is_first = request.steps().first().is_some_and(is_closing);
    target.check_focus(&request.focus_is_elsewhere(), is_first)?;
    // All of them first: nothing is typed of a text that cannot be typed.
    let mut keys = Vec::new();
    for step in request.steps() {
        let InputStep::Key(press) = step else {
            return Err(ActionError::Unsupported);
        };
        let found = find_key(*press)?;
        if found.flags.contains(Flags::Command) {
            check_command(target)?;
        }
        keys.push((step, found));
    }
    for (step, found) in keys {
        let is_closing = is_closing(step);
        let elsewhere = request.focus_is_elsewhere();
        check_key(target, &found, is_closing, &elsewhere)?;
        if is_closing && sys::open_menu().is_some() {
            // Its loop takes the keys of the program out of the queue.
            for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
                let none = Flags::empty();
                let (own, plain) = (&found.characters, &found.unmodified);
                if let Some(event) = events::key_event(kind, 0, none, own, plain, found.code) {
                    // What the menu leaves there is for nobody else.
                    events::note_made(&event);
                    post(&target.window, &event, false);
                }
            }
            until(|| sys::open_menu().is_none()).await;
            request.given(*step);
            continue;
        }
        let there = target.clone();
        let has_begun = Rc::new(Cell::new(false));
        let begins = Rc::clone(&has_begun);
        let is_given = on_the_loop(move || {
            let check = || check_key(&there, &found, is_closing, &elsewhere);
            give_key(&there, &found, check, &begins)
        });
        let is_given = is_given.await;
        if has_begun.get() {
            request.begun();
        }
        check_arrived(target, is_given, request, *step)?;
        until(|| !request.is_turn_wanted()).await;
    }
    Ok(())
}

/// Presses and releases a key in the window, or in the popover that it closes, with what has to
/// be held for it. Before each event that may type `check` says whether it still can, as the
/// widget may move the focus when it hears of the one before. `has_begun` if it has got any.
fn give_key(
    target: &Target,
    found: &Found,
    check: impl Fn() -> Result<(), ActionError>,
    has_begun: &Cell<bool>,
) -> Result<(), ActionError> {
    check()?;
    let window = target.popovers().pop().map(|(window, _)| window);
    let window = window.unwrap_or_else(|| target.window.clone());
    let number = window.windowNumber();
    let modifiers = Flags::Shift | Flags::Control | Flags::Option | Flags::Command;
    let held = found.flags & modifiers;
    // Left Command, Shift and Option.
    let codes = [
        (Flags::Command, 55),
        (Flags::Shift, 56),
        (Flags::Option, 58),
    ];
    let codes: Vec<_> = (codes.into_iter())
        .filter(|(flag, _)| held.contains(*flag))
        .collect();
    let has_command = held.contains(Flags::Command);
    // The release after a Tab is nobody's business.
    let is_ours = || target.is_there() && target.focus().is_some_and(|focus| !is_password(&focus));
    let changes = |flags: Flags, code: u16| {
        let event = events::key_event(NSEventType::FlagsChanged, number, flags, "", "", code);
        if let Some(event) = event.filter(|_| is_ours()) {
            has_begun.set(true);
            window.sendEvent(&event);
        }
    };
    let mut flags = Flags::empty();
    for (flag, code) in &codes {
        flags |= *flag;
        changes(flags, *code);
    }
    let of = |kind| {
        let (own, plain) = (&found.characters, &found.unmodified);
        events::key_event(kind, number, found.flags, own, plain, found.code)
            .inspect(|event| events::note_made(event))
    };
    let mut result = if codes.is_empty() { Ok(()) } else { check() };
    if result.is_ok()
        && let Some(event) = of(NSEventType::KeyDown)
    {
        // AppKit asks the views for a key with Command first, here those of the host alone.
        let is_taken = has_command && target.host.performKeyEquivalent(&event);
        if has_command && !is_taken {
            result = check();
        }
        if !is_taken && result.is_ok() {
            events::give_key(&window, &event, has_command);
        }
    }
    if result.is_ok()
        && is_ours()
        && let Some(event) = of(NSEventType::KeyUp)
    {
        window.sendEvent(&event);
    }
    for (flag, code) in codes.iter().rev() {
        flags &= !*flag;
        changes(flags, *code);
    }
    result
}
