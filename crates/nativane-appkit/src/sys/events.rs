//! Events as those of a user, made in the process for the widget in a NativeHost. None of them
//! goes through macOS: they are posted to the queue of this program, or given to the window.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::ptr::{NonNull, null, null_mut};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    MADE.with_borrow(|made| made.contains(&key.timestamp()))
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
    static GIVEN: Cell<Given> = const { Cell::new(Given::No) };
}

pub(super) fn given() -> Given {
    GIVEN.get()
}

/// Gives a key to what has the focus, as the window does, but without the menus: `NSWindow`
/// would ask the bar before.
pub(crate) fn give_key(window: &NSWindow, event: &NSEvent, has_command: bool) {
    struct Before(Given);
    impl Drop for Before {
        fn drop(&mut self) {
            GIVEN.set(self.0);
        }
    }
    let given = match has_command {
        true => Given::Command,
        false => Given::Plain,
    };
    let _before = Before(GIVEN.replace(given));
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

/// Another implementation of a method of AppKit, for as long as this is there.
struct Instead {
    method: *const Method,
    own: Option<Imp>,
}

impl Instead {
    /// # Safety
    ///
    /// `new` has the signature of the method.
    unsafe fn new(class: &AnyClass, name: Sel, new: Imp) -> Option<Instead> {
        let method: *const Method = class.instance_method(name)?;
        // SAFETY: the method is there, and the caller sees to its signature.
        let own = unsafe { objc2::ffi::method_setImplementation(method.cast_mut(), new) };
        Some(Instead { method, own })
    }
}

impl Drop for Instead {
    fn drop(&mut self) {
        if let Some(own) = self.own {
            // SAFETY: what the method had before.
            unsafe { objc2::ffi::method_setImplementation(self.method.cast_mut(), own) };
        }
    }
}

/// Has a view take the click that comes next, also in a window that is not in front. AppKit
/// asks a view for that (`acceptsFirstMouse:`) and keeps the click if it says no, and most
/// have never thought of it. The answer is for this view and the one question: any other gets
/// what the view says itself.
pub(crate) struct FirstClick {
    _answer: Option<Instead>,
}

/// Who is to take the first click, until it was asked, and what its class says itself.
struct Asked {
    view: Option<*const AnyObject>,
    own: Imp,
}

thread_local! {
    static FIRST: RefCell<Option<Asked>> = const { RefCell::new(None) };
}

type TakesFirst = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> Bool;

impl FirstClick {
    pub fn on(view: &NSView) -> FirstClick {
        extern "C-unwind" fn takes_first(
            view: *mut AnyObject,
            name: Sel,
            event: *mut AnyObject,
        ) -> Bool {
            let own = FIRST.with_borrow_mut(|first| {
                let first = first.as_mut()?;
                let is_it = first.view.is_some_and(|one| std::ptr::eq(one, view));
                if is_it {
                    first.view = None;
                }
                Some((is_it, first.own))
            });
            match own {
                Some((true, _)) => Bool::YES,
                // SAFETY: what the method had before, called as this was.
                Some((false, own)) => unsafe {
                    std::mem::transmute::<Imp, TakesFirst>(own)(view, name, event)
                },
                None => Bool::NO,
            }
        }
        let (class, name) = (view.class(), sel!(acceptsFirstMouse:));
        let Some(method) = class.instance_method(name) else {
            return FirstClick { _answer: None };
        };
        let view: *const NSView = view;
        FIRST.set(Some(Asked {
            view: Some(view.cast()),
            own: method.implementation(),
        }));
        // SAFETY: a pointer to a function, which the method has with this signature. It is
        // called on the main thread, where this is.
        let answer = unsafe {
            let new = std::mem::transmute::<TakesFirst, Imp>(takes_first);
            Instead::new(class, name, new)
        };
        FirstClick { _answer: answer }
    }
}

/// Has this process find a button down while it is held here. Up to macOS 26 a slider asks
/// for that, and ends a drag that nobody makes with a real mouse. What would follow the real
/// pointer with it, a drag out of the window or one of the window itself, does not begin.
pub(crate) struct ButtonDown {
    answers: Vec<Option<Instead>>,
}

/// Those that are held here, as AppKit counts them. Any thread may ask.
static BUTTONS: AtomicUsize = AtomicUsize::new(0);
/// What AppKit has for the question, while another answer has its place.
static OWN_BUTTONS: Mutex<Option<Imp>> = Mutex::new(None);

type Pressed = extern "C-unwind" fn(*const AnyClass, Sel) -> usize;

/// The buttons that the person holds.
pub(crate) fn real_buttons() -> usize {
    let own = match OWN_BUTTONS.lock() {
        Ok(own) => *own,
        Err(own) => *own.into_inner(),
    };
    match own {
        // SAFETY: the method of AppKit has this signature, and does not look at its class.
        Some(own) => unsafe {
            std::mem::transmute::<Imp, Pressed>(own)(NSEvent::class(), sel!(pressedMouseButtons))
        },
        None => NSEvent::pressedMouseButtons(),
    }
}

fn set_own_buttons(own: Option<Imp>) {
    match OWN_BUTTONS.lock() {
        Ok(mut before) => *before = own,
        Err(before) => *before.into_inner() = own,
    }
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

/// Takes the place of `beginDraggingSessionWithItems:event:source:`. The session that it
/// returns never begins, and its source hears that it has ended with nothing, as of one that
/// the user has given up.
extern "C-unwind" fn begin_session(
    _: Object,
    _: Sel,
    _: Object,
    _: Object,
    source: Object,
) -> Object {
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

/// Takes the place of `dragImage:at:offset:event:pasteboard:source:slideBack:`.
#[allow(clippy::too_many_arguments)]
extern "C-unwind" fn drag_image(
    _: Object,
    _: Sel,
    _: Object,
    _: NSPoint,
    _: NSSize,
    _: Object,
    _: Object,
    _: Object,
    _: Bool,
) {
    BEGUN.set(Some(Begun::Drag));
}

/// Takes the place of `dragFile:fromRect:slideBack:event:`.
extern "C-unwind" fn drag_file(
    _: Object,
    _: Sel,
    _: Object,
    _: NSRect,
    _: Bool,
    _: Object,
) -> Bool {
    BEGUN.set(Some(Begun::Drag));
    Bool::NO
}

/// Takes the place of `dragPromisedFilesOfTypes:fromRect:source:slideBack:event:`.
extern "C-unwind" fn drag_promised(
    _: Object,
    _: Sel,
    _: Object,
    _: NSRect,
    _: Object,
    _: Bool,
    _: Object,
) -> Bool {
    BEGUN.set(Some(Begun::Drag));
    Bool::NO
}

/// Takes the place of `performWindowDragWithEvent:`.
extern "C-unwind" fn drag_window(_: Object, _: Sel, _: Object) {
    BEGUN.set(Some(Begun::Window));
}

impl ButtonDown {
    pub fn new(is_right: bool) -> ButtonDown {
        extern "C-unwind" fn pressed(_: *const AnyClass, _: Sel) -> usize {
            real_buttons() | BUTTONS.load(Ordering::Relaxed)
        }
        let events = NSEvent::class().metaclass();
        let name = sel!(pressedMouseButtons);
        let own = events.instance_method(name);
        set_own_buttons(own.map(|own| own.implementation()));
        BUTTONS.store(if is_right { 2 } else { 1 }, Ordering::Relaxed);
        BEGUN.set(None);
        // SAFETY: pointers to functions, which are only called as what they are: each of the
        // methods below has the signature of its function.
        let (pressed, session, image, file, promised, move_window) = unsafe {
            (
                std::mem::transmute::<Pressed, Imp>(pressed),
                std::mem::transmute::<*const (), Imp>(begin_session as *const ()),
                std::mem::transmute::<*const (), Imp>(drag_image as *const ()),
                std::mem::transmute::<*const (), Imp>(drag_file as *const ()),
                std::mem::transmute::<*const (), Imp>(drag_promised as *const ()),
                std::mem::transmute::<*const (), Imp>(drag_window as *const ()),
            )
        };
        let (view, window) = (NSView::class(), NSWindow::class());
        let begin = sel!(beginDraggingSessionWithItems:event:source:);
        let drag = sel!(dragImage:at:offset:event:pasteboard:source:slideBack:);
        let of_types = sel!(dragPromisedFilesOfTypes:fromRect:source:slideBack:event:);
        let all = [
            (events, name, pressed),
            (view, begin, session),
            // Only newer ones of macOS have it.
            (window, begin, session),
            (view, drag, image),
            (window, drag, image),
            (view, sel!(dragFile:fromRect:slideBack:event:), file),
            (view, of_types, promised),
            (window, sel!(performWindowDragWithEvent:), move_window),
        ];
        // SAFETY: as above. All but the first are called on the main thread, where this is.
        let answers = all.map(|(class, name, new)| unsafe { Instead::new(class, name, new) });
        ButtonDown {
            answers: answers.into(),
        }
    }
}

impl Drop for ButtonDown {
    fn drop(&mut self) {
        BUTTONS.store(0, Ordering::Relaxed);
        self.answers.clear();
        // Who asks now has the method itself again.
        set_own_buttons(None);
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

/// Knows the popovers of the program since this is there.
pub(crate) struct Popovers {
    all: Rc<RefCell<Vec<Weak<NSPopover>>>>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Popovers {
    pub fn new() -> Popovers {
        let all: Rc<RefCell<Vec<Weak<NSPopover>>>> = Rc::default();
        let own = Rc::clone(&all);
        let handler = RcBlock::new(move |notification: NonNull<NSNotification>| {
            guard(|| {
                // SAFETY: AppKit gives a notification, which lives longer than this call.
                let object = unsafe { notification.as_ref() }.object();
                let Some(popover) = object.and_then(|one| one.downcast::<NSPopover>().ok()) else {
                    return;
                };
                let mut all = own.borrow_mut();
                all.retain(|one| {
                    one.load()
                        .is_some_and(|one| !std::ptr::eq(&*one, &*popover))
                });
                all.push(Weak::new(&*popover));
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

    /// The windows of those that are open over this one.
    pub fn over(&self, window: &NSWindow) -> Vec<Retained<NSWindow>> {
        let shown = self.all.borrow();
        let shown = shown
            .iter()
            .filter_map(Weak::load)
            .filter(|one| one.isShown());
        let windows = shown.filter_map(|one| one.contentViewController()?.view().window());
        let is_over = |one: &Retained<NSWindow>| {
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
