//! Events as those of a user, made in the process for the widget in a NativeHost. None of them
//! goes through macOS: they are posted to the queue of this program, or given to the window.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::ptr::{NonNull, null, null_mut};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use block2::RcBlock;
use objc2::encode::{Encoding, RefEncode};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Method, ProtocolObject, Sel};
use objc2::{ClassType, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSPopover,
    NSPopoverWillShowNotification, NSScreen, NSTrackingArea, NSView, NSWindow,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSObjectProtocol, NSPoint, NSProcessInfo, NSRect, NSSize,
    NSString,
};

use super::classes::{TabWindow, guard};
use super::run_loop::Call;

/// An event of Core Graphics.
#[repr(C)]
struct CGEvent([u8; 0]);

// SAFETY: the name is that which the framework has for the structure.
unsafe impl RefEncode for CGEvent {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateScrollWheelEvent2(
        source: *const c_void,
        unit: u32,
        wheels: u32,
        first: i32,
        second: i32,
        third: i32,
    ) -> *mut CGEvent;
    fn CGEventSetLocation(event: *mut CGEvent, place: NSPoint);
    fn CGEventSetFlags(event: *mut CGEvent, flags: u64);
    fn CGEventSetIntegerValueField(event: *mut CGEvent, field: u32, value: i64);
    fn CFRelease(object: *const c_void);
}

fn now() -> f64 {
    NSProcessInfo::processInfo().systemUptime()
}

/// An event of the pointer at a place in a window, the `count`th click in a row. Its `number` is
/// how it is known again.
pub(crate) fn pointer_event(
    kind: NSEventType,
    window: &NSWindow,
    place: NSPoint,
    held: NSEventModifierFlags,
    number: isize,
    count: isize,
) -> Option<Retained<NSEvent>> {
    // As with a mouse. A slider of macOS 27 does not follow one without pressure.
    let is_pressed = matches!(
        kind,
        NSEventType::LeftMouseDown | NSEventType::LeftMouseDragged | NSEventType::RightMouseDown
    );
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        place,
        held,
        now(),
        window.windowNumber(),
        None,
        number,
        count,
        if is_pressed { 1.0 } else { 0.0 },
    )
}

/// The same event of a drag, which also says how far the pointer has come since the last one,
/// to the right and down. Many a widget asks it for that (`deltaX`), and only Core Graphics can
/// put it in.
pub(crate) fn with_way(event: &NSEvent, right: f64, down: f64) -> Option<Retained<NSEvent>> {
    // `kCGMouseEventDeltaX` and `kCGMouseEventDeltaY`, in whole points.
    const WAY: [u32; 2] = [4, 5];
    // SAFETY: AppKit makes an event of Core Graphics from its own, which lives as long as the
    // pool around this, and another event from that one. Neither goes to anybody here.
    unsafe {
        let made: *mut CGEvent = msg_send![event, CGEvent];
        if made.is_null() {
            return None;
        }
        for (field, points) in WAY.into_iter().zip([right, down]) {
            CGEventSetIntegerValueField(made, field, points as i64);
        }
        msg_send![NSEvent::class(), eventWithCGEvent: made.cast_const()]
    }
}

/// The pointer comes into an area of a view or leaves it. AppKit hands it to the owner of the
/// area. `None` if this AppKit does not find the area by its address, which is nowhere promised.
pub(crate) fn crossing(
    is_in: bool,
    area: &NSTrackingArea,
    window: &NSWindow,
    place: NSPoint,
    number: isize,
) -> Option<Retained<NSEvent>> {
    let kind = match is_in {
        true => NSEventType::MouseEntered,
        false => NSEventType::MouseExited,
    };
    // SAFETY: there is no data of the user, and the area is alive.
    let event = unsafe {
        NSEvent::enterExitEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_trackingNumber_userData(
            kind,
            place,
            NSEventModifierFlags::empty(),
            now(),
            window.windowNumber(),
            None,
            number,
            std::ptr::from_ref(area) as isize,
            null_mut(),
        )
    }?;
    let found = event.trackingArea();
    found
        .is_some_and(|found| std::ptr::eq(&*found, area))
        .then_some(event)
}

define_class!(
    /// An event of the wheel. Only Core Graphics makes one, and that one knows of no window.
    // SAFETY: both methods only tell what they are asked for, and there is no `Drop`.
    #[unsafe(super = NSEvent)]
    struct WheelEvent;

    impl WheelEvent {
        #[unsafe(method(windowNumber))]
        fn window_number(&self) -> isize {
            WHEEL_IN.get()
        }

        #[unsafe(method_id(window))]
        fn own_window(&self) -> Option<Retained<NSWindow>> {
            let app = MainThreadMarker::new().map(NSApplication::sharedApplication);
            app.and_then(|app| app.windowWithWindowNumber(WHEEL_IN.get()))
        }
    }
);

thread_local! {
    /// The number of the window that a [`WheelEvent`] is for.
    static WHEEL_IN: Cell<isize> = const { Cell::new(0) };
}

/// Gives a window one notch of the wheel at this place, down or up.
pub(crate) fn give_wheel(
    main: MainThreadMarker,
    window: &NSWindow,
    place: NSPoint,
    is_down: bool,
) -> bool {
    const LINES: u32 = 1;
    // Core Graphics counts from the top of the first screen. Without a window, AppKit takes
    // the place on the screen for that in the window, so it is made the same.
    let Some(screen) = NSScreen::screens(main).firstObject() else {
        return false;
    };
    let place = NSPoint::new(place.x, screen.frame().size.height - place.y);
    WHEEL_IN.set(window.windowNumber());
    let lines = if is_down { -1 } else { 1 };
    // SAFETY: makes an event for one wheel, which goes to nobody here and is released once.
    let event: Option<Retained<NSEvent>> = unsafe {
        let made = CGEventCreateScrollWheelEvent2(null(), LINES, 1, lines, 0, 0);
        if made.is_null() {
            return false;
        }
        CGEventSetLocation(made, place);
        // Else those that are held on the real keyboard.
        CGEventSetFlags(made, 0);
        let event = msg_send![WheelEvent::class(), eventWithCGEvent: made.cast_const()];
        CFRelease(made.cast());
        event
    };
    event.inspect(|event| window.sendEvent(event)).is_some()
}

thread_local! {
    /// The times of the last keys that were made here, by which they are known again.
    static MADE: RefCell<VecDeque<f64>> = const { RefCell::new(VecDeque::new()) };
}

/// A key that goes to a window here is known again if it comes back.
pub(crate) fn note_made(key: &NSEvent) {
    // A page that is slow has so many before it gives one back.
    const MOST: usize = 256;
    MADE.with_borrow_mut(|made| {
        made.truncate(MOST - 1);
        made.push_front(key.timestamp());
    });
}

/// Whether this is a key that was made here, and not one of the person.
pub(crate) fn is_made_here(key: &NSEvent) -> bool {
    // The queue rounds the time.
    let is_it = |made: &f64| (made - key.timestamp()).abs() < 1e-6;
    MADE.with_borrow(|made| made.iter().any(is_it))
}

/// An event of a key, or with [`NSEventType::FlagsChanged`] of a modifier.
pub(crate) fn key_event(
    kind: NSEventType,
    window: isize,
    held: NSEventModifierFlags,
    characters: &str,
    unmodified: &str,
    code: u16,
) -> Option<Retained<NSEvent>> {
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::ZERO,
        held,
        now(),
        window,
        None,
        &NSString::from_str(characters),
        &NSString::from_str(unmodified),
        false,
        code,
    )
}

/// What the key with this number types in the layout that is on, with these modifiers.
pub(crate) fn typed_by(code: u16, held: NSEventModifierFlags) -> Option<String> {
    let none = NSEventModifierFlags::empty();
    let event = key_event(NSEventType::KeyDown, 0, none, "", "", code)?;
    let typed = event.charactersByApplyingModifiers(held)?;
    Some(typed.to_string()).filter(|typed| !typed.is_empty())
}

/// How a window of the backend takes a key that is given to it here.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Given {
    /// It is none.
    No,
    /// What no view takes goes on, but never to a menu.
    Plain,
    /// The same with Command, which means nothing to a window.
    Command,
}

thread_local! {
    /// The one that is under way, by its time, and how.
    static GIVEN: Cell<(Given, f64)> = const { Cell::new((Given::No, 0.0)) };
}

/// How this key is given. A loop that a view runs for it may bring others, of the person.
pub(super) fn given(key: &NSEvent) -> Given {
    match GIVEN.get() {
        (given, time) if key.timestamp() == time => given,
        _ => Given::No,
    }
}

/// Gives a key to what has the focus, as the window does, but without the menus: `NSWindow`
/// would ask the bar before.
pub(crate) fn give_key(window: &NSWindow, event: &NSEvent, has_command: bool) {
    struct Before((Given, f64));
    impl Drop for Before {
        fn drop(&mut self) {
            GIVEN.set(self.0);
        }
    }
    let given = match has_command {
        true => Given::Command,
        false => Given::Plain,
    };
    let _before = Before(GIVEN.replace((given, event.timestamp())));
    window.sendEvent(event);
}

/// Whether the window is one of the backend, which keeps a key that is given from the bar.
pub(crate) fn is_of_backend(window: &NSWindow) -> bool {
    window.downcast_ref::<TabWindow>().is_some()
}

/// Whether the object is of a class with this name, or of one that is made from it.
pub(crate) fn is_kind_of(object: &AnyObject, name: &std::ffi::CStr) -> bool {
    AnyClass::get(name).is_some_and(|class| {
        let mut all = std::iter::successors(Some(object.class()), |class| class.superclass());
        all.any(|one| std::ptr::eq(one, class))
    })
}

// ------------------------------------------------------ the held button -----

/// What takes the place of a method here. It is a block, as it has to know what it hands on to.
#[derive(Clone, Copy)]
struct Answer {
    method: *const Method,
    /// What it has found there, and hands on to whenever nothing is held.
    own: Imp,
    new: Imp,
}

thread_local! {
    /// All that were made. None ever goes, as somebody who replaces the method as well keeps
    /// what was there and calls it, and no method has the same one twice. So there are as many
    /// as others have put something there.
    static ANSWERS: RefCell<Vec<Answer>> = const { RefCell::new(Vec::new()) };
}

/// Makes the answer that hands on to this.
type Make = fn(Imp) -> Imp;

/// Another implementation of a method of AppKit, for as long as this is there.
struct Instead(Answer);

impl Instead {
    /// `make` is given what the method has.
    ///
    /// # Safety
    ///
    /// The implementation that `make` returns has the signature of the method.
    unsafe fn new(class: &AnyClass, name: Sel, make: Make) -> Option<Instead> {
        let method = class.instance_method(name)?;
        let now = method.implementation();
        let answer = ANSWERS.with_borrow_mut(|all| {
            let of_it = || all.iter().filter(|one| std::ptr::eq(one.method, method));
            // One that is there already was put back by somebody who had found it.
            let found = of_it().find(|one| is_same(one.new, now));
            let found = found.or_else(|| of_it().find(|one| is_same(one.own, now)));
            found.copied().unwrap_or_else(|| {
                let (own, new) = (now, make(now));
                let answer = Answer { method, own, new };
                all.push(answer);
                answer
            })
        });
        // SAFETY: the method is there, and the caller sees to the signature.
        unsafe { objc2::ffi::method_setImplementation(answer.method.cast_mut(), answer.new) };
        Some(Instead(answer))
    }
}

impl Drop for Instead {
    fn drop(&mut self) {
        let Answer { method, own, new } = self.0;
        // SAFETY: a method of a class, which never goes.
        let now = unsafe { &*method }.implementation();
        // What somebody else has put there meanwhile stays, and the answer hands on from there.
        if is_same(now, new) {
            // SAFETY: what the method had before.
            unsafe { objc2::ffi::method_setImplementation(method.cast_mut(), own) };
        }
    }
}

fn is_same(one: Imp, other: Imp) -> bool {
    one as usize == other as usize
}

/// A block for the place of a method. It is called with the object and the arguments, without
/// the name of the method.
fn implementation<F: ?Sized>(block: &RcBlock<F>) -> Imp {
    // SAFETY: a block, of which the runtime keeps a copy for ever.
    unsafe { objc2::ffi::imp_implementationWithBlock(RcBlock::as_ptr(block).cast()) }
}

/// Has a view take the click that comes next, also in a window that is not in front. AppKit
/// asks a view for that (`acceptsFirstMouse:`) and keeps the click if it says no, and most
/// have never thought of it. The answer is for this view and the one question: any other gets
/// what the view says itself.
pub(crate) struct FirstClick {
    _answer: Option<Instead>,
}

thread_local! {
    /// Who is to take the first click, until it was asked.
    static FIRST: Cell<Option<*const NSView>> = const { Cell::new(None) };
}

impl FirstClick {
    pub fn on(view: &NSView) -> FirstClick {
        fn answer(own: Imp) -> Imp {
            type TakesFirst = extern "C-unwind" fn(Object, Sel, Object) -> Bool;
            implementation(&RcBlock::new(move |view: Object, event: Object| {
                let is_it = |one: *const NSView| std::ptr::eq(one.cast(), view);
                if FIRST.get().is_some_and(is_it) {
                    FIRST.set(None);
                    return Bool::YES;
                }
                // SAFETY: what the method had before, called as this was.
                let own = unsafe { std::mem::transmute::<Imp, TakesFirst>(own) };
                own(view, sel!(acceptsFirstMouse:), event)
            }))
        }
        FIRST.set(Some(view));
        // SAFETY: the block takes an event, and returns what the method does. It is called on
        // the main thread, where this is.
        let answer = unsafe { Instead::new(view.class(), sel!(acceptsFirstMouse:), answer) };
        FirstClick { _answer: answer }
    }
}

impl Drop for FirstClick {
    fn drop(&mut self) {
        FIRST.set(None);
    }
}

/// Has this process find a button down while it is held here. Up to macOS 26 a slider asks
/// for that, and ends a drag that nobody makes with a real mouse. What would follow the real
/// pointer with it, a drag out of the window or one of the window itself, does not begin.
pub(crate) struct ButtonDown {
    _answers: Vec<Option<Instead>>,
}

/// Those that are held here, as AppKit counts them. Any thread may ask.
static BUTTONS: AtomicUsize = AtomicUsize::new(0);
/// Whether nothing may take the real pointer. That ends after the release was handed on, and the
/// button is up before.
static IS_KEPT: AtomicBool = AtomicBool::new(false);
/// When the input has gone on last, in the time of the system.
static WENT_ON: AtomicU64 = AtomicU64::new(0);
/// How long a button stays down without a word of whoever holds it. A control may do nothing
/// else than to ask for it, and the input waits for that control.
const HELD_ALONE: f64 = 3.0;

thread_local! {
    /// Whether those of the person are asked for.
    static IS_REAL: Cell<bool> = const { Cell::new(false) };
}

/// The input goes on.
pub(crate) fn note_going_on() {
    WENT_ON.store(now().to_bits(), Ordering::Relaxed);
}

/// For how many seconds the input has not gone on.
fn waiting_since() -> f64 {
    now() - f64::from_bits(WENT_ON.load(Ordering::Relaxed))
}

/// The buttons that the person holds.
pub(crate) fn real_buttons() -> usize {
    let before = IS_REAL.replace(true);
    let buttons = NSEvent::pressedMouseButtons();
    IS_REAL.set(before);
    buttons
}

/// Whether what a widget begins now comes from a button that is held here, or was.
fn is_kept() -> bool {
    IS_KEPT.load(Ordering::Relaxed)
}

/// What a widget has begun while a button was held here, and macOS would do with the real
/// pointer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Begun {
    /// To drag something out of the window.
    Drag,
    /// To move the window.
    Window,
}

thread_local! {
    static BEGUN: Cell<Option<Begun>> = const { Cell::new(None) };
    /// The session that never begins, for all that would. AppKit complains when such a one goes.
    static SESSION: OnceCell<ManuallyDrop<Retained<AnyObject>>> = const { OnceCell::new() };
}

/// What was begun since the last call.
pub(crate) fn take_begun() -> Option<Begun> {
    BEGUN.take()
}

type Object = *mut AnyObject;

/// For `beginDraggingSessionWithItems:event:source:`. The session that it returns never begins,
/// and its source hears that it has ended with nothing, as of one that the user has given up.
fn begin_session(source: Object) -> Object {
    BEGUN.set(Some(Begun::Drag));
    guard(|| {
        let class = AnyClass::get(c"NSDraggingSession")?;
        let session = SESSION.with(|session| {
            // SAFETY: a class of AppKit, whose objects can be made like this.
            let made = || ManuallyDrop::new(unsafe { msg_send![class, new] });
            Retained::clone(session.get_or_init(made))
        });
        // SAFETY: AppKit gives an object or none.
        if let Some(source) = unsafe { Retained::retain(source) } {
            let session = session.clone();
            super::later(move || {
                let ended = sel!(draggingSession:endedAtPoint:operation:);
                if source.class().responds_to(ended) {
                    let (place, none) = (NSEvent::mouseLocation(), 0_usize);
                    // SAFETY: a method of `NSDraggingSource` with this signature, for the
                    // object that the widget has given as one.
                    let () = unsafe {
                        msg_send![&*source, draggingSession: &*session,
                            endedAtPoint: place, operation: none]
                    };
                }
            });
        }
        NonNull::new(Retained::autorelease_return(session))
    })
    .map_or(null_mut(), NonNull::as_ptr)
}

/// The answers for the methods that begin what follows the real pointer.
mod begins {
    use super::*;

    pub fn session(own: Imp) -> Imp {
        type Own = extern "C-unwind" fn(Object, Sel, Object, Object, Object) -> Object;
        implementation(&RcBlock::new(
            move |this: Object, items: Object, event: Object, source: Object| {
                if is_kept() {
                    return begin_session(source);
                }
                let name = sel!(beginDraggingSessionWithItems:event:source:);
                // SAFETY: what the method had before, called as this was.
                let own = unsafe { std::mem::transmute::<Imp, Own>(own) };
                own(this, name, items, event, source)
            },
        ))
    }

    pub fn image(own: Imp) -> Imp {
        type Own = extern "C-unwind" fn(
            Object,
            Sel,
            Object,
            NSPoint,
            NSSize,
            Object,
            Object,
            Object,
            Bool,
        );
        implementation(&RcBlock::new(
            move |this: Object,
                  image: Object,
                  at: NSPoint,
                  offset: NSSize,
                  event: Object,
                  board: Object,
                  source: Object,
                  slides: Bool| {
                if is_kept() {
                    return BEGUN.set(Some(Begun::Drag));
                }
                let name = sel!(dragImage:at:offset:event:pasteboard:source:slideBack:);
                // SAFETY: as above.
                let own = unsafe { std::mem::transmute::<Imp, Own>(own) };
                own(this, name, image, at, offset, event, board, source, slides);
            },
        ))
    }

    pub fn file(own: Imp) -> Imp {
        type Own = extern "C-unwind" fn(Object, Sel, Object, NSRect, Bool, Object) -> Bool;
        implementation(&RcBlock::new(
            move |this: Object, file: Object, from: NSRect, slides: Bool, event: Object| {
                if is_kept() {
                    BEGUN.set(Some(Begun::Drag));
                    return Bool::NO;
                }
                let name = sel!(dragFile:fromRect:slideBack:event:);
                // SAFETY: as above.
                let own = unsafe { std::mem::transmute::<Imp, Own>(own) };
                own(this, name, file, from, slides, event)
            },
        ))
    }

    pub fn promised(own: Imp) -> Imp {
        type Own = extern "C-unwind" fn(Object, Sel, Object, NSRect, Object, Bool, Object) -> Bool;
        implementation(&RcBlock::new(
            move |this: Object,
                  types: Object,
                  from: NSRect,
                  source: Object,
                  slides: Bool,
                  event: Object| {
                if is_kept() {
                    BEGUN.set(Some(Begun::Drag));
                    return Bool::NO;
                }
                let name = sel!(dragPromisedFilesOfTypes:fromRect:source:slideBack:event:);
                // SAFETY: as above.
                let own = unsafe { std::mem::transmute::<Imp, Own>(own) };
                own(this, name, types, from, source, slides, event)
            },
        ))
    }

    pub fn window(own: Imp) -> Imp {
        type Own = extern "C-unwind" fn(Object, Sel, Object);
        implementation(&RcBlock::new(move |this: Object, event: Object| {
            if is_kept() {
                return BEGUN.set(Some(Begun::Window));
            }
            // SAFETY: as above.
            let own = unsafe { std::mem::transmute::<Imp, Own>(own) };
            own(this, sel!(performWindowDragWithEvent:), event);
        }))
    }
}

/// For `pressedMouseButtons`. Any thread may ask, so the block has nothing but a function.
fn pressed(own: Imp) -> Imp {
    type Own = extern "C-unwind" fn(*const AnyClass, Sel) -> usize;
    implementation(&RcBlock::new(move |class: *const AnyClass| {
        // SAFETY: what the method had before, called as this was.
        let own = unsafe { std::mem::transmute::<Imp, Own>(own) };
        let real = own(class, sel!(pressedMouseButtons));
        let is_alone = || waiting_since() > HELD_ALONE;
        let held = BUTTONS.load(Ordering::Relaxed);
        match held == 0 || IS_REAL.get() || is_alone() {
            true => real,
            false => real | held,
        }
    }))
}

impl ButtonDown {
    pub fn new(is_right: bool) -> ButtonDown {
        note_going_on();
        BUTTONS.store(if is_right { 2 } else { 1 }, Ordering::Relaxed);
        IS_KEPT.store(true, Ordering::Relaxed);
        BEGUN.set(None);
        let events = NSEvent::class().metaclass();
        let (view, window) = (NSView::class(), NSWindow::class());
        let begin = sel!(beginDraggingSessionWithItems:event:source:);
        let drag = sel!(dragImage:at:offset:event:pasteboard:source:slideBack:);
        let of_types = sel!(dragPromisedFilesOfTypes:fromRect:source:slideBack:event:);
        let all: [(&AnyClass, Sel, Make); 8] = [
            (events, sel!(pressedMouseButtons), pressed),
            (view, begin, begins::session),
            // Only newer ones of macOS have it.
            (window, begin, begins::session),
            (view, drag, begins::image),
            (window, drag, begins::image),
            (view, sel!(dragFile:fromRect:slideBack:event:), begins::file),
            (view, of_types, begins::promised),
            (window, sel!(performWindowDragWithEvent:), begins::window),
        ];
        // SAFETY: each block takes the arguments of its method, and returns what that does. All
        // but the first are called on the main thread, where this is.
        let answers = all.map(|(class, name, make)| unsafe { Instead::new(class, name, make) });
        ButtonDown {
            _answers: answers.into(),
        }
    }

    /// The button is up, and the widget may not have got that yet.
    pub fn release(&self) {
        BUTTONS.store(0, Ordering::Relaxed);
    }
}

impl Drop for ButtonDown {
    fn drop(&mut self) {
        self.release();
        IS_KEPT.store(false, Ordering::Relaxed);
    }
}

// ------------------------------------------------------------ the pulse -----

/// Has the input go on, whatever loop a control runs until the release. One may ask for events
/// again and again, and never sleep, or have a mode of its own, in which no observer and no
/// timer is. So another thread looks whether it goes on, and if it does not, has the loop
/// call it in the mode that it is in.
pub(crate) struct Pulse {
    is_over: Arc<AtomicBool>,
    thread: Option<std::thread::Thread>,
    call: Arc<Call>,
}

impl Pulse {
    /// `beat` is called on the main thread, which this is.
    pub fn new(beat: fn()) -> Pulse {
        const PACE: Duration = Duration::from_millis(10);
        /// In a loop that sleeps it goes on each millisecond.
        const LONG: f64 = 0.03;
        note_going_on();
        let is_over = Arc::new(AtomicBool::new(false));
        let call = Arc::new(Call::new(beat));
        let own = Arc::clone(&call);
        let ends = Arc::clone(&is_over);
        let run = move || {
            while !ends.load(Ordering::Relaxed) {
                std::thread::park_timeout(PACE);
                if waiting_since() > LONG && !ends.load(Ordering::Relaxed) {
                    own.ask();
                }
            }
        };
        let name = "nativane-input".to_owned();
        // Without it only a control with a loop like those above would wait for ever.
        let thread = std::thread::Builder::new().name(name).spawn(run).ok();
        let thread = thread.map(|thread| thread.thread().clone());
        Pulse {
            is_over,
            thread,
            call,
        }
    }
}

impl Drop for Pulse {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
        // The thread may still have it.
        self.call.end();
        if let Some(thread) = &self.thread {
            thread.unpark();
        }
    }
}

// ------------------------------------------------------------ the watch -----

/// Is shown the keys and what the pointer does before `NSApplication` hands it on.
pub(crate) struct Watch(Option<Retained<AnyObject>>);

impl Watch {
    /// `takes` says whether an event goes no further.
    pub fn new(takes: impl Fn(&NSEvent) -> bool + 'static) -> Watch {
        let handler = RcBlock::new(move |event: NonNull<NSEvent>| {
            // SAFETY: AppKit gives an event, which lives longer than this call.
            let is_taken = guard(|| takes(unsafe { event.as_ref() }));
            if is_taken { null_mut() } else { event.as_ptr() }
        });
        let events = NSEventMask::KeyDown
            | NSEventMask::KeyUp
            | NSEventMask::LeftMouseDown
            | NSEventMask::LeftMouseDragged
            | NSEventMask::LeftMouseUp
            | NSEventMask::RightMouseDown
            | NSEventMask::RightMouseDragged
            | NSEventMask::RightMouseUp
            | NSEventMask::MouseMoved
            | NSEventMask::MouseEntered
            | NSEventMask::MouseExited;
        // SAFETY: the block returns the event that it got, or none. It is called on the main
        // thread, on which this is, as whoever makes one has a backend.
        let watch =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(events, &handler) };
        Watch(watch)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(watch) = &self.0 {
            // SAFETY: it is one of `addLocalMonitorForEventsMatchingMask`, and is removed once.
            unsafe { NSEvent::removeMonitor(watch) };
        }
    }
}

/// Whether a view begins to drag things out of the window itself.
pub(crate) fn is_source_of_drags(view: &NSView) -> bool {
    use objc2::runtime::AnyProtocol;
    let source = AnyProtocol::get(c"NSDraggingSource");
    let classes = std::iter::successors(Some(view.class()), |class| class.superclass());
    source.is_some_and(|source| {
        // `NSView` itself is none.
        let mut classes = classes.take_while(|class| !std::ptr::eq(*class, NSView::class()));
        classes.any(|class| class.conforms_to(source))
    })
}

// ---------------------------------------------------------- the popovers -----

/// A popover, and whether it was shown while something had the input of [`crate::host_input`].
type Shown = (Weak<NSPopover>, bool);

/// Knows the popovers of the program since this is there.
pub(crate) struct Popovers {
    all: Rc<RefCell<Vec<Shown>>>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Popovers {
    pub fn new() -> Popovers {
        let all: Rc<RefCell<Vec<Shown>>> = Rc::default();
        let own = Rc::clone(&all);
        let handler = RcBlock::new(move |notification: NonNull<NSNotification>| {
            guard(|| {
                // SAFETY: AppKit gives a notification, which lives longer than this call.
                let object = unsafe { notification.as_ref() }.object();
                let Some(popover) = object.and_then(|one| one.downcast::<NSPopover>().ok()) else {
                    return;
                };
                let mut all = own.borrow_mut();
                all.retain(|(one, _)| {
                    one.load()
                        .is_some_and(|one| !std::ptr::eq(&*one, &*popover))
                });
                all.push((Weak::new(&*popover), crate::host_input::is_in_hand()));
            });
        });
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: the name is a constant of AppKit, and the block takes the notification. No
        // queue is given, so it is called where AppKit sends it, on the main thread.
        let token = unsafe {
            let name = Some(NSPopoverWillShowNotification);
            center.addObserverForName_object_queue_usingBlock(name, None, None, &handler)
        };
        Popovers { all, token }
    }

    /// The windows of those that are open over this one, and whether each has come from what was
    /// made here, and not from the person.
    pub fn over(&self, window: &NSWindow) -> Vec<(Retained<NSWindow>, bool)> {
        let shown = self.all.borrow();
        let shown = (shown.iter()).filter_map(|(one, is_own)| Some((one.load()?, *is_own)));
        let windows = shown.filter_map(|(one, is_own)| {
            let content = one.isShown().then(|| one.contentViewController())??;
            Some((content.view().window()?, is_own))
        });
        let is_over = |(one, _): &(Retained<NSWindow>, bool)| {
            let mut below = std::iter::successors(one.parentWindow(), |one| one.parentWindow());
            below.any(|below| std::ptr::eq(&*below, window))
        };
        windows.filter(is_over).collect()
    }
}

impl Drop for Popovers {
    fn drop(&mut self) {
        // SAFETY: it is one of `addObserverForName`, and is removed once.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(self.token.as_ref()) };
    }
}
