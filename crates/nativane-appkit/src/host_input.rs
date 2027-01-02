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
use objc2::rc::{Retained, Weak as WeakView};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventModifierFlags as Flags, NSEventType, NSSecureTextField,
    NSTextField, NSTextInputContext, NSTextView, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSWindow,
};
use objc2_foundation::{NSIntersectsRect, NSPoint, NSPointInRect, NSRect};

use crate::backend::Shared;
use crate::sys::events::{self, Begun, ButtonDown, FirstClick, Popovers, Watch};
use crate::sys::{self, Alarm};

/// How long AppKit may take to hand an event on, and the application for its turns. A handler
/// that takes longer is waited for, as it runs in between.
const PATIENCE: Duration = Duration::from_secs(1);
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
    /// The event that is on its way through the queue, and whether it may go on.
    static AWAITED: RefCell<Option<(isize, Allowed)>> = const { RefCell::new(None) };
    /// The one that has come last, and whether it could go on.
    static COME: Cell<Option<(isize, bool)>> = const { Cell::new(None) };
    /// A press that has not come in time, and is to reach nobody any more.
    static LATE: Cell<Option<isize>> = const { Cell::new(None) };
    /// The button that is held here.
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    /// Whether an application of this thread gives something to a widget.
    static IS_GIVING: Cell<bool> = const { Cell::new(false) };
}

type Allowed = Rc<dyn Fn() -> bool>;

/// A button that is down in the eyes of this program.
struct Held {
    window: Retained<NSWindow>,
    place: NSPoint,
    flags: Flags,
    is_right: bool,
    count: isize,
    /// Until AppKit has asked.
    first: Option<FirstClick>,
    _buttons: ButtonDown,
}

/// Releases what is held here, if anything is. A control that follows the pointer takes it out
/// of the queue, whatever else has happened.
pub(crate) fn let_go() -> Option<isize> {
    let held = HELD.try_with(RefCell::take).ok().flatten()?;
    let kind = match held.is_right {
        true => NSEventType::RightMouseUp,
        false => NSEventType::LeftMouseUp,
    };
    let number = next_number();
    let (window, place, flags) = (&held.window, held.place, held.flags);
    let event = events::pointer_event(kind, window, place, flags, number, held.count)?;
    post(window, &event);
    Some(number)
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

fn post(window: &NSWindow, event: &NSEvent) {
    use objc2::MainThreadOnly as _;
    NSApplication::sharedApplication(window.mtm()).postEvent_atStart(event, false);
}

/// The one input that is under way in this thread. Lets go however it ends.
struct Giving;

impl Giving {
    /// Waits for that of another application, as there is one pointer.
    async fn begin() -> Giving {
        while IS_GIVING.replace(true) {
            round().await;
        }
        Giving
    }
}

impl Drop for Giving {
    fn drop(&mut self) {
        let_go();
        AWAITED.set(None);
        IS_GIVING.set(false);
    }
}

fn is_key(event: &NSEvent) -> bool {
    matches!(event.r#type(), NSEventType::KeyDown | NSEventType::KeyUp)
}

impl HostInput {
    pub fn new(shared: Weak<Shared>) -> HostInput {
        let takes = move |event: &NSEvent| {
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
            let number = event.eventNumber();
            if LATE.get() == Some(number) {
                LATE.set(None);
                return true;
            }
            let awaited = AWAITED.with_borrow(|awaited| {
                let found = awaited.as_ref().filter(|(one, _)| *one == number);
                found.map(|(_, is_allowed)| Rc::clone(is_allowed))
            });
            match awaited {
                Some(is_allowed) => {
                    AWAITED.set(None);
                    let is_allowed = is_allowed();
                    COME.set(Some((number, is_allowed)));
                    !is_allowed
                }
                // One of a person, or of another backend.
                None => false,
            }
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
            return Err(failed("the widget is no longer in the NativeHost"));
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

    fn popovers(&self) -> Vec<Retained<NSWindow>> {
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

    fn check_popovers(&self) -> Result<(), ActionError> {
        if sys::open_menu().is_none() && self.popovers().is_empty() {
            return Ok(());
        }
        let reason = "a menu or a popover is open in the window, and has to be closed first; the \
                      key Escape closes one of the widget in the NativeHost";
        Err(ActionError::Behind(reason.into()))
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
                || popovers.iter().any(|one| std::ptr::eq(&**one, window))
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
        self.check_popovers()?;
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
        focus.is_some_and(|focus| popovers.iter().any(|one| std::ptr::eq(&**one, &*focus)))
    }

    fn check_focus(&self, request: &InputRequest, is_closing: bool) -> Result<(), ActionError> {
        self.check_window()?;
        let is_in_popover = self.is_focus_in_popover();
        let focus = self.focus();
        if focus.is_none() && !is_in_popover {
            return Err(request.focus_is_elsewhere());
        }
        if !is_closing {
            self.check_popovers()?;
        }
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

/// Whether the person does not need the pointer and the keyboard.
fn check_person(shared: &Shared) -> Result<(), ActionError> {
    if events::real_buttons() != 0 {
        let reason = "the person at the computer holds a button of the pointer";
        return Err(failed(reason));
    }
    let modifiers = Flags::Shift | Flags::Control | Flags::Option | Flags::Command;
    let key = shared.host_input.key.get();
    let is_held = key.is_some_and(|since| since.elapsed() < HELD_FOR);
    if is_held || NSEvent::modifierFlags_class().intersects(modifiers) {
        return Err(failed("the person at the computer holds a key"));
    }
    Ok(())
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
    let _giving = Giving::begin().await;
    let target = Target::of(shared, node)?;
    target.check_window()?;
    check_person(shared)?;
    if matches!(request.steps().first(), Some(InputStep::Key(_))) {
        return give_keys(&target, request).await;
    }
    let result = give_pointer(&target, request).await;
    if let Some(number) = let_go() {
        // Before the next request.
        arrived(number, || true, request).await;
    }
    result
}

/// Waits until the event with this number is taken, and then for the turns that it has asked
/// for. Returns whether it could go on, or nothing if it has not come.
async fn arrived(
    number: isize,
    is_allowed: impl Fn() -> bool + 'static,
    request: &InputRequest,
) -> Option<bool> {
    AWAITED.set(Some((number, Rc::new(is_allowed))));
    // A control that follows the pointer takes it out of the queue, past the watch. When the
    // loop falls asleep in its mode the second time, it has had it.
    let mut rounds = 0;
    let come = || COME.get().filter(|(one, _)| *one == number);
    until(|| {
        rounds = if sys::is_outermost() { 0 } else { rounds + 1 };
        come().is_some() || rounds > 2
    })
    .await;
    let result = match come() {
        Some((_, is_allowed)) => Some(is_allowed),
        None => (rounds > 2).then_some(true),
    };
    AWAITED.set(None);
    // An application that always has more to do is not waited for.
    until(|| !request.is_turn_wanted()).await;
    result
}

fn check_arrived(
    target: &Target,
    arrived: Option<bool>,
    request: &InputRequest,
    step: InputStep,
) -> Result<(), ActionError> {
    match arrived {
        Some(true) => {
            request.given(step);
            Ok(())
        }
        Some(false) => {
            let reason =
                "something else has come to this place, and the widget has not got the event";
            Err(ActionError::Behind(reason.into()))
        }
        None => {
            target.check_window()?;
            target.check_popovers()?;
            Err(failed(NOT_TAKEN))
        }
    }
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
                post(&target.window, &event);
                let there = target.clone();
                let is_allowed = move || match held {
                    Some(_) => there.is_there(),
                    None => there.check_place(to).is_ok(),
                };
                let arrived = arrived(number, is_allowed, request).await;
                check_arrived(target, arrived, request, *step)?;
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
                    _buttons: ButtonDown::new(is_right),
                }));
                shared.host_input.pressed.set(Some(Instant::now()));
                post(window, &event);
                let there = target.clone();
                let is_allowed = move || there.check_place(spot).is_ok();
                let arrived = arrived(number, is_allowed, request).await;
                HELD.with_borrow_mut(|held| held.as_mut().and_then(|held| held.first.take()));
                if arrived != Some(true) {
                    // Nobody has it, so nobody waits for its end.
                    HELD.take();
                }
                if arrived.is_none() {
                    LATE.set(Some(number));
                }
                check_arrived(target, arrived, request, *step)?;
                check_begun()?;
            }
            InputStep::Up(_) => {
                if let Some(number) = let_go() {
                    arrived(number, || true, request).await;
                    pictures().await;
                }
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
                        there.check_place(spot).is_ok()
                            && events::give_wheel(main, &there.window, spot.in_window, notches > 0)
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

/// Does this when the loop goes on, and not in the middle of a turn. It may run a loop of its
/// own, which is not waited for: then it has begun.
async fn on_the_loop(work: impl FnOnce() -> bool + 'static) -> Option<bool> {
    let state: Rc<Cell<(bool, Option<bool>)>> = Rc::default();
    let own = Rc::clone(&state);
    sys::later(move || {
        own.set((true, None));
        own.set((true, Some(work())));
    });
    sys::wake();
    until(|| state.get().1.is_some() || state.get().0 && !sys::is_outermost()).await;
    match state.get() {
        (true, result) => Some(result.unwrap_or(true)),
        (false, _) => None,
    }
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
        post(&window, &event);
        arrived(number, || true, request).await;
        if is_in {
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

async fn give_keys(target: &Target, request: &InputRequest) -> Result<(), ActionError> {
    let is_closing = |step: &InputStep| {
        let with = Modifiers::default();
        let key = HostKey::Escape;
        *step == InputStep::Key(KeyPress { with, key })
    };
    target.check_focus(request, request.steps().first().is_some_and(is_closing))?;
    // All of them first: nothing is typed of a text that cannot be typed.
    let mut keys = Vec::new();
    for step in request.steps() {
        let InputStep::Key(press) = step else {
            return Err(ActionError::Unsupported);
        };
        let found = find_key(*press)?;
        let has_command = found.flags.contains(Flags::Command);
        if has_command && target.focus().is_some_and(|focus| is_in_page(&focus)) {
            let reason = "the menu bar gets a key with Ctrl (Command) that a page does not take";
            return Err(ActionError::NotPossible(reason.into()));
        }
        if has_command && !events::is_of_backend(&target.window) {
            let reason = "the window is one of the program around, whose menu bar would get a key \
                          with Ctrl (Command) that the widget does not take";
            return Err(ActionError::NotPossible(reason.into()));
        }
        keys.push((step, found));
    }
    for (step, found) in keys {
        let is_closing = is_closing(step);
        check_person(&target.shared)?;
        target.check_focus(request, is_closing)?;
        if !is_closing {
            check_input_method(target)?;
        }
        if is_closing && sys::open_menu().is_some() {
            // Its loop takes the keys of the program out of the queue.
            for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
                let none = Flags::empty();
                let (own, plain) = (&found.characters, &found.unmodified);
                if let Some(event) = events::key_event(kind, 0, none, own, plain, found.code) {
                    post(&target.window, &event);
                }
            }
            until(|| sys::open_menu().is_none()).await;
            request.given(*step);
            continue;
        }
        let window = target.popovers().pop();
        let window = window.unwrap_or_else(|| target.window.clone());
        let there = target.clone();
        let is_given = on_the_loop(move || give_key(&there, &window, &found));
        match is_given.await {
            Some(true) => request.given(*step),
            arrived => {
                target.check_focus(request, is_closing)?;
                check_arrived(target, arrived, request, *step)?;
            }
        }
        until(|| !request.is_turn_wanted()).await;
    }
    Ok(())
}

/// Presses and releases a key in this window, with what has to be held for it.
fn give_key(target: &Target, window: &NSWindow, found: &Found) -> bool {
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
    let changes = |flags: Flags, code: u16| {
        let event = events::key_event(NSEventType::FlagsChanged, number, flags, "", "", code);
        if let Some(event) = event {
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
    if let Some(event) = of(NSEventType::KeyDown) {
        // AppKit asks the views for a key with Command first, here those of the host alone.
        if !(has_command && target.host.performKeyEquivalent(&event)) {
            events::give_key(window, &event, has_command);
        }
    }
    // The release after a Tab is nobody's business.
    let is_ours = || target.is_there() && target.focus().is_some_and(|focus| !is_password(&focus));
    if is_ours()
        && let Some(event) = of(NSEventType::KeyUp)
    {
        window.sendEvent(&event);
    }
    for (flag, code) in codes.iter().rev() {
        flags &= !*flag;
        if is_ours() {
            changes(flags, *code);
        }
    }
    true
}
