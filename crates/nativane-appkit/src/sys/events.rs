//! Events as those of a user, made in the process for the widget in a NativeHost. None of them
//! goes through macOS: they are posted to the queue of this program, or given to the window.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{NonNull, null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use block2::RcBlock;
use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Method, Sel};
use objc2::{ClassType, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSScreen,
    NSTrackingArea, NSView, NSWindow,
};
use objc2_foundation::{NSPoint, NSProcessInfo, NSString};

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
/// have never thought of it. The answer is for this question alone.
pub(crate) struct FirstClick {
    _answer: Option<Instead>,
}

impl FirstClick {
    pub fn on(view: &NSView) -> FirstClick {
        extern "C-unwind" fn yes(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> Bool {
            Bool::YES
        }
        let yes: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> Bool = yes;
        // SAFETY: a pointer to a function, which the method has with this signature. It is
        // called on the main thread, where this is.
        let answer = unsafe {
            let yes = std::mem::transmute::<
                extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> Bool,
                Imp,
            >(yes);
            Instead::new(view.class(), sel!(acceptsFirstMouse:), yes)
        };
        FirstClick { _answer: answer }
    }
}

/// Has this process find a button down while it is held here. Up to macOS 26 a slider asks
/// for that, and ends a drag that nobody makes with a real mouse.
pub(crate) struct ButtonDown {
    _answer: Option<Instead>,
}

/// Those that are held here, as AppKit counts them. Any thread may ask.
static BUTTONS: AtomicUsize = AtomicUsize::new(0);
/// What AppKit has for the question.
static OWN_BUTTONS: OnceLock<Imp> = OnceLock::new();

fn asked_buttons(own: Imp) -> usize {
    // SAFETY: the method of AppKit has this signature, and does not look at its class.
    unsafe {
        let own =
            std::mem::transmute::<Imp, extern "C-unwind" fn(*const AnyClass, Sel) -> usize>(own);
        own(NSEvent::class(), sel!(pressedMouseButtons))
    }
}

/// The buttons that the person holds.
pub(crate) fn real_buttons() -> usize {
    match OWN_BUTTONS.get() {
        Some(own) => asked_buttons(*own),
        None => NSEvent::pressedMouseButtons(),
    }
}

impl ButtonDown {
    pub fn new(is_right: bool) -> ButtonDown {
        extern "C-unwind" fn pressed(_: *const AnyClass, _: Sel) -> usize {
            OWN_BUTTONS.get().map_or(0, |own| asked_buttons(*own)) | BUTTONS.load(Ordering::Relaxed)
        }
        let class = NSEvent::class().metaclass();
        if let Some(method) = class.instance_method(sel!(pressedMouseButtons)) {
            OWN_BUTTONS.get_or_init(|| method.implementation());
        }
        BUTTONS.store(if is_right { 2 } else { 1 }, Ordering::Relaxed);
        let pressed: extern "C-unwind" fn(*const AnyClass, Sel) -> usize = pressed;
        // SAFETY: a pointer to a function, which the method has with this signature.
        let answer = unsafe {
            let pressed = std::mem::transmute::<
                extern "C-unwind" fn(*const AnyClass, Sel) -> usize,
                Imp,
            >(pressed);
            Instead::new(class, sel!(pressedMouseButtons), pressed)
        };
        ButtonDown { _answer: answer }
    }
}

impl Drop for ButtonDown {
    fn drop(&mut self) {
        BUTTONS.store(0, Ordering::Relaxed);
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
