//! TRIAL.
use std::cell::{Cell, RefCell};

use nativane_appkit::attach;
use nativane_appkit::objc2_app_kit::{
    NSCursor, NSEvent, NSEventModifierFlags, NSEventType, NSSlider, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSApplication,
};
use nativane_core::{NodeId, WidgetKind};
use objc2::rc::Retained;
use objc2::{AnyThread, ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSPoint, NSProcessInfo, NSRect, NSSize};

use crate::support::{Ui, main_thread, others_behind, platform};

crate::tests![trial_a_hover, trial_b_press, trial_c_slider, trial_d_wheel, trial_e_menu, trial_f_active, trial_g_stack, trial_h_first, trial_i_popover, trial_j_slider_button];

#[derive(Default)]
struct Log {
    lines: RefCell<Vec<String>>,
    first: Cell<bool>,
}

define_class!(
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Log]
    struct Recorder;

    impl Recorder {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool { true }
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts(&self) -> bool { true }
        #[unsafe(method(acceptsFirstMouse:))]
        fn first(&self, _: Option<&NSEvent>) -> bool { self.note_text("acceptsFirstMouse?"); stack("first mouse"); self.ivars().first.get() }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) { self.note("down", e) }
        #[unsafe(method(mouseUp:))]
        fn up(&self, e: &NSEvent) { self.note("up", e) }
        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, e: &NSEvent) { self.note("dragged", e) }
        #[unsafe(method(rightMouseDown:))]
        fn rdown(&self, e: &NSEvent) { self.note("right down", e) }
        #[unsafe(method(rightMouseUp:))]
        fn rup(&self, e: &NSEvent) { self.note("right up", e) }
        #[unsafe(method(mouseMoved:))]
        fn moved(&self, e: &NSEvent) { self.note("moved", e) }
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, e: &NSEvent) { self.note("entered", e) }
        #[unsafe(method(mouseExited:))]
        fn exited(&self, e: &NSEvent) { self.note("exited", e) }
        #[unsafe(method(cursorUpdate:))]
        fn cursor(&self, e: &NSEvent) { self.note("cursor", e) }
        #[unsafe(method(scrollWheel:))]
        fn wheel(&self, e: &NSEvent) { self.note("wheel", e) }
        #[unsafe(method(keyDown:))]
        fn key(&self, e: &NSEvent) { self.note("key", e) }
    }
);

impl Recorder {
    fn new(width: f64, height: f64) -> Retained<Recorder> {
        let this = Recorder::alloc(main_thread()).set_ivars(Log::default());
        let area = NSRect::new(NSPoint::ZERO, NSSize::new(width, height));
        unsafe { msg_send![super(this), initWithFrame: area] }
    }
    fn note_text(&self, text: &str) { self.ivars().lines.borrow_mut().push(text.into()); }
    fn note(&self, what: &str, e: &NSEvent) {
        let p = self.convertPoint_fromView(e.locationInWindow(), None);
        let mut line = format!("{what} {},{} held {:x}", p.x, p.y, e.modifierFlags().0);
        if what == "wheel" {
            line += &format!(" dy {} precise {}", e.scrollingDeltaY(), e.hasPreciseScrollingDeltas());
        }
        if matches!(what, "entered" | "exited" | "cursor") {
            line += &format!(" area {}", e.trackingArea().is_some());
        } else if what != "wheel" && what != "key" {
            line += &format!(" count {} dx {} dy {} button {}", e.clickCount(), e.deltaX(), e.deltaY(), e.buttonNumber());
        }
        self.note_text(&line);
    }
    fn take(&self) -> Vec<String> { self.ivars().lines.take() }
    fn track(&self, options: NSTrackingAreaOptions) {
        let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(), self.bounds(), options, Some(self), None) };
        self.addTrackingArea(&area);
    }
}

fn mouse(kind: NSEventType, place: NSPoint, window: isize, count: isize) -> Retained<NSEvent> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind, place, NSEventModifierFlags::empty(), NSProcessInfo::processInfo().systemUptime(), window, None, 0, count, 0.0).unwrap()
}

struct Trial { ui: Ui, window: NodeId, view: Retained<Recorder> }

impl Trial {
    fn new(options: NSTrackingAreaOptions) -> Trial {
        let ui = Ui::new();
        let host = ui.app.create(WidgetKind::NativeHost).unwrap();
        let view = Recorder::new(120.0, 80.0);
        attach(&ui.app, host, &view).unwrap();
        let other = ui.app.create(WidgetKind::Button).unwrap();
        let (window, _) = ui.window(&[host, other]);
        ui.settle();
        ui.wait_for_mouse(window);
        if !options.is_empty() { view.track(options); }
        ui.settle();
        Trial { ui, window, view }
    }
    fn at(&self, x: f64, y: f64) -> NSPoint { self.view.convertPoint_toView(NSPoint::new(x, y), None) }
    fn post(&self, kind: NSEventType, x: f64, y: f64) {
        let number = self.ui.native(self.window).windowNumber();
        platform().postEvent_atStart(&mouse(kind, self.at(x, y), number, 1), false);
    }
    fn say(&self, what: &str) {
        self.ui.settle();
        (0..4).for_each(|_| self.ui.pass());
        let w = self.ui.native(self.window);
        println!("  {what}: {:#?}", self.view.take());
        println!("    key {} main {} active {} behind {} mouse {:?}", w.isKeyWindow(), w.isMainWindow(), platform().isActive(),
            others_behind(w.windowNumber()), NSEvent::mouseLocation());
    }
}

#[repr(C)]
pub struct CGEvent([u8; 0]);
unsafe impl objc2::encode::RefEncode for CGEvent {
    const ENCODING_REF: objc2::encode::Encoding = objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("__CGEvent", &[]));
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateMouseEvent(source: *const std::ffi::c_void, kind: u32, place: NSPoint, button: u32) -> *mut CGEvent;
    fn CGEventCreateScrollWheelEvent2(source: *const std::ffi::c_void, unit: u32, wheels: u32, a: i32, b: i32, c: i32) -> *mut CGEvent;
    fn CGEventSetIntegerValueField(event: *mut CGEvent, field: u32, value: i64);
    fn CGEventSetLocation(event: *mut CGEvent, place: NSPoint);
}
fn cg(t: &Trial, kind: u32, x: f64, y: f64, fields: &[u32]) -> Retained<NSEvent> {
    let w = t.ui.native(t.window);
    let at = w.convertPointToScreen(t.at(x, y));
    let top = objc2_app_kit_screen();
    let at = NSPoint::new(at.x, top - at.y);
    unsafe {
        let e = if kind == 22 { let e = CGEventCreateScrollWheelEvent2(std::ptr::null(), 1, 1, -1, 0, 0); CGEventSetLocation(e, at); e }
            else { CGEventCreateMouseEvent(std::ptr::null(), kind, at, 0) };
        for f in fields { CGEventSetIntegerValueField(e, *f, w.windowNumber() as i64); }
        msg_send![objc2::class!(NSEvent), eventWithCGEvent: e.cast_const()]
    }
}
fn objc2_app_kit_screen() -> f64 {
    nativane_appkit::objc2_app_kit::NSScreen::screens(main_thread()).objectAtIndex(0).frame().size.height
}
fn all_base() -> NSTrackingAreaOptions {
    NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::CursorUpdate
}

fn enter(t: &Trial, kind: NSEventType, area: &NSTrackingArea, x: f64, y: f64) {
    let w = t.ui.native(t.window);
    let number = std::ptr::from_ref(area) as isize;
    let e = unsafe { NSEvent::enterExitEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_trackingNumber_userData(
        kind, t.at(x, y), NSEventModifierFlags::empty(), NSProcessInfo::processInfo().systemUptime(), w.windowNumber(), None, 0, number, std::ptr::null_mut()) }.unwrap();
    platform().postEvent_atStart(&e, false);
}

define_class!(
    // SAFETY: trial.
    #[unsafe(super = NSEvent)]
    #[ivars = ()]
    struct Placed;
    impl Placed {
        #[unsafe(method(windowNumber))]
        fn number(&self) -> isize { NUMBER.get() }
        #[unsafe(method_id(window))]
        fn own_window(&self) -> Option<Retained<nativane_appkit::objc2_app_kit::NSWindow>> {
            platform().windowWithWindowNumber(NUMBER.get())
        }
    }
);
thread_local! { static NUMBER: Cell<isize> = const { Cell::new(0) }; }

fn is_ci() -> bool { std::env::var("CI").is_ok_and(|v| !v.is_empty()) }

fn to_front(t: &Trial) {
    use nativane_appkit::objc2_app_kit::NSApplicationActivationPolicy;
    platform().setActivationPolicy(NSApplicationActivationPolicy::Regular);
    #[allow(deprecated)]
    platform().activateIgnoringOtherApps(true);
    t.ui.native(t.window).makeKeyAndOrderFront(None);
    (0..200).for_each(|_| t.ui.pass());
}

fn trial_a_hover() {
    for (name, accepts, front, options) in [("plain", false, 0, NSTrackingAreaOptions::ActiveAlways), ("accepts", true, 0, NSTrackingAreaOptions::ActiveAlways),
        ("says it is key", false, 1, NSTrackingAreaOptions::ActiveInKeyWindow), ("in front", false, 2, NSTrackingAreaOptions::ActiveInKeyWindow), ("in front always", false, 2, NSTrackingAreaOptions::ActiveAlways)] {
        if front == 2 && !is_ci() { continue; }
        println!("== {name}");
        let t = Trial::new(all_base() | options);
        let w = t.ui.native(t.window);
        let _front = (front == 1).then(|| crate::support::Front::new(&t.ui, t.window));
        if front == 2 { to_front(&t); }
        w.makeFirstResponder(None);
        w.setAcceptsMouseMovedEvents(accepts);
        t.view.take();
        t.post(NSEventType::MouseMoved, 30.0, 20.0);
        t.say("moved without entered");
        platform().postEvent_atStart(&cg(&t, 5, 40.0, 20.0, &[51]), false);
        t.say("moved by cg");
        let areas = t.view.trackingAreas();
        enter(&t, NSEventType::MouseEntered, &areas.objectAtIndex(0), 20.0, 20.0);
        t.post(NSEventType::MouseMoved, 30.0, 20.0);
        t.say("entered, moved");
        enter(&t, NSEventType::MouseExited, &areas.objectAtIndex(0), 50.0, 100.0);
        t.say("exited");
        enter(&t, NSEventType::MouseEntered, &areas.objectAtIndex(0), 20.0, 20.0);
        t.view.updateTrackingAreas();
        t.view.setNeedsDisplay(true);
        t.say("entered, updated");
        enter(&t, NSEventType::MouseExited, &areas.objectAtIndex(0), 50.0, 100.0);
        t.say("exited");
        enter(&t, NSEventType::MouseEntered, &areas.objectAtIndex(0), 20.0, 20.0);
        enter(&t, NSEventType::MouseEntered, &areas.objectAtIndex(0), 21.0, 20.0);
        t.say("entered twice");
    }
}

fn trial_b_press() {
    for (name, first, front) in [("plain", false, 0), ("says it is key", false, 1), ("in front", false, 2)] {
        if front == 2 && !is_ci() { continue; }
        println!("== {name}");
        let t = Trial::new(NSTrackingAreaOptions::empty());
        let _front = (front == 1).then(|| crate::support::Front::new(&t.ui, t.window));
        if front == 2 { to_front(&t); }
        t.view.ivars().first.set(first);
        t.view.take();
        t.post(NSEventType::LeftMouseDown, 20.0, 20.0);
        t.post(NSEventType::LeftMouseDragged, 300.0, 250.0);
        t.post(NSEventType::LeftMouseUp, 300.0, 250.0);
        t.say("drag");
    }
}

fn trial_c_slider() {
    for held in [false, true] { for front in [false, true] {
        let ui = Ui::new();
        let host = ui.app.create(WidgetKind::NativeHost).unwrap();
        let slider = NSSlider::initWithFrame(NSSlider::alloc(main_thread()), NSRect::new(NSPoint::ZERO, NSSize::new(200.0, 30.0)));
        slider.setMaxValue(100.0);
        attach(&ui.app, host, &slider).unwrap();
        let (window, _) = ui.window(&[host]);
        ui.settle();
        ui.wait_for_mouse(window);
        let _front = front.then(|| crate::support::Front::new(&ui, window));
        let number = ui.native(window).windowNumber();
        let middle = slider.bounds().size.height / 2.0;
        let at = |x: f64| slider.convertPoint_toView(NSPoint::new(x, middle), None);
        platform().postEvent_atStart(&mouse(NSEventType::LeftMouseDown, at(8.0), number, 1), false);
        crate::support::click_held(held);
        let n = Cell::new(0);
        let seen = RefCell::new(Vec::new());
        ui.wait_for("all", || {
            n.set(n.get() + 1);
            seen.borrow_mut().push((crate::support::is_tracking(), slider.doubleValue() as i32));
            let x = if n.get() < 30 { 60.0 } else { 160.0 };
            if n.get() % 5 == 0 && n.get() < 60 { platform().postEvent_atStart(&mouse(NSEventType::LeftMouseDragged, at(x), number, 1), false); }
            if n.get() == 60 { crate::support::click_held(false); platform().postEvent_atStart(&mouse(NSEventType::LeftMouseUp, at(x), number, 1), false); }
            n.get() > 80
        });
        let mut seen = seen.take(); seen.dedup();
        println!("held {held} front {front}: {seen:?} at the end {}", slider.doubleValue());
    } }
}

fn trial_d_wheel() {
    let t = Trial::new(NSTrackingAreaOptions::empty());
    let w = t.ui.native(t.window);
    t.view.take();
    let to = t.at(20.0, 30.0);
    NUMBER.set(w.windowNumber());
    for placed in [false, true] {
        let class: &objc2::runtime::AnyClass = if placed { Placed::class() } else { objc2::class!(NSEvent) };
        let e: Retained<NSEvent> = unsafe {
            let e = CGEventCreateScrollWheelEvent2(std::ptr::null(), 1, 1, -1, 0, 0);
            CGEventSetLocation(e, NSPoint::new(to.x, objc2_app_kit_screen() - to.y));
            msg_send![class, eventWithCGEvent: e.cast_const()]
        };
        println!("== placed {placed}: class {:?} at {:?} want {to:?} window {}", e.class().name(), e.locationInWindow(), e.window(main_thread()).is_some());
        w.sendEvent(&e);
        t.say("window");
        platform().postEvent_atStart(&e, false);
        t.say("posted");
    }
}

fn trial_e_menu() {
    if !is_ci() { return; }
    use nativane_appkit::objc2_app_kit::NSPopUpButton;
    use objc2_foundation::NSString;
    let ui = Ui::new();
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    let popup = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(main_thread()), NSRect::new(NSPoint::ZERO, NSSize::new(120.0, 30.0)), false);
    for name in ["one", "two", "three"] { popup.addItemWithTitle(&NSString::from_str(name)); }
    attach(&ui.app, host, &popup).unwrap();
    let (window, _) = ui.window(&[host]);
    ui.settle();
    ui.wait_for_mouse(window);
    let number = ui.native(window).windowNumber();
    let middle = ui.middle(host);
    let n = Cell::new(0);
    let seen = RefCell::new(Vec::new());
    ui.wait_for("the menu", || {
        n.set(n.get() + 1);
        let mut line = (crate::support::is_tracking(), platform().windows().iter().filter(|w| w.isVisible()).count(), 0);
        for (at, kind) in [(5, NSEventType::LeftMouseDown), (100, NSEventType::LeftMouseUp)] {
            if n.get() == at { line.2 = at; platform().postEvent_atStart(&mouse(kind, middle, number, 1), false); }
        }
        if n.get() == 200 { line.2 = 200; crate::support::press_in_menu(NSEventModifierFlags::empty(), crate::support::ESCAPE); }
        seen.borrow_mut().push(line);
        n.get() > 300
    });
    let mut seen = seen.take(); seen.dedup();
    println!("== the menu {seen:?}");
}

extern "C-unwind" fn yes(_: *mut objc2::runtime::AnyObject, _: objc2::runtime::Sel) -> objc2::runtime::Bool { objc2::runtime::Bool::YES }
extern "C-unwind" fn key_window(_: *mut objc2::runtime::AnyObject, _: objc2::runtime::Sel) -> *mut objc2::runtime::AnyObject {
    let w = platform().windowWithWindowNumber(NUMBER.get());
    w.map_or(std::ptr::null_mut(), |w| Retained::autorelease_ptr(w).cast())
}
struct Swizzled(&'static objc2::runtime::AnyClass, objc2::runtime::Sel, objc2::runtime::Imp);
impl Swizzled {
    fn new(class: &'static objc2::runtime::AnyClass, name: objc2::runtime::Sel, new: objc2::runtime::Imp, types: &std::ffi::CStr) -> Swizzled {
        let own = class.instance_method(name).unwrap().implementation();
        unsafe { objc2::ffi::class_replaceMethod(std::ptr::from_ref(class).cast_mut(), name, new, types.as_ptr()); }
        Swizzled(class, name, own)
    }
}
impl Drop for Swizzled {
    fn drop(&mut self) { unsafe { objc2::ffi::class_replaceMethod(std::ptr::from_ref(self.0).cast_mut(), self.1, self.2, c"@@:".as_ptr()); } }
}
fn trial_f_active() {
    use objc2::sel;
    let yes_imp: objc2::runtime::Imp = unsafe { std::mem::transmute(yes as extern "C-unwind" fn(_, _) -> _) };
    let key_imp: objc2::runtime::Imp = unsafe { std::mem::transmute(key_window as extern "C-unwind" fn(_, _) -> _) };
    for (name, is_active, has_key, is_key) in [("active", true, false, false), ("active, key", true, false, true), ("active, keyWindow", true, true, false), ("keyWindow, key", false, true, true), ("all", true, true, true)] {
        println!("== {name}");
        let t = Trial::new(all_base() | NSTrackingAreaOptions::ActiveAlways);
        NUMBER.set(t.ui.native(t.window).windowNumber());
        let class = platform().class();
        println!("   app class {:?} window class {:?}", class.name(), t.ui.native(t.window).class().name());
        let _a = is_active.then(|| Swizzled::new(class, sel!(isActive), yes_imp, c"B@:"));
        let _b = has_key.then(|| Swizzled::new(class, sel!(keyWindow), key_imp, c"@@:"));
        let _c = is_key.then(|| crate::support::Front::new(&t.ui, t.window));
        t.view.take();
        t.post(NSEventType::LeftMouseDown, 20.0, 20.0);
        t.post(NSEventType::LeftMouseUp, 20.0, 20.0);
        t.say("press");
        t.post(NSEventType::MouseMoved, 30.0, 20.0);
        t.say("moved");
        enter(&t, NSEventType::MouseEntered, &t.view.trackingAreas().objectAtIndex(0), 20.0, 20.0);
        t.say("entered");
        t.post(NSEventType::MouseMoved, 30.0, 20.0);
        t.say("moved");
    }
}

fn stack(what: &str) {
    if !STACKS.get() { return; }
    let all: Retained<objc2_foundation::NSArray<objc2_foundation::NSString>> = unsafe { msg_send![objc2::class!(NSThread), callStackSymbols] };
    println!("-- {what}");
    for line in all.iter().skip(3).take(14) { println!("   {}", line.to_string().split_whitespace().skip(1).collect::<Vec<_>>().join(" ")); }
}
thread_local! { static STACKS: Cell<bool> = const { Cell::new(false) }; }
fn trial_g_stack() {
    STACKS.set(true);
    let t = Trial::new(NSTrackingAreaOptions::empty());
    t.post(NSEventType::LeftMouseDown, 20.0, 20.0);
    t.post(NSEventType::LeftMouseUp, 20.0, 20.0);
    t.say("press");
    // The same as AppKit gives it to a window that never becomes the one in front.
    let w = t.ui.native(t.window);
    println!("can become key {} main {} level {} mask {:?}", w.canBecomeKeyWindow(), w.canBecomeMainWindow(), w.level(), w.styleMask());
    STACKS.set(false);
}

/// Another implementation of a method while this is there.
struct Patched(*const objc2::runtime::Method, objc2::runtime::Imp);
impl Patched {
    fn new(class: &objc2::runtime::AnyClass, name: objc2::runtime::Sel, new: objc2::runtime::Imp) -> Patched {
        let method: *const objc2::runtime::Method = class.instance_method(name).unwrap();
        let old = unsafe { objc2::ffi::method_setImplementation(method.cast_mut(), new) };
        Patched(method, old.unwrap())
    }
}
impl Drop for Patched {
    fn drop(&mut self) { unsafe { objc2::ffi::method_setImplementation(self.0.cast_mut(), self.1); } }
}
extern "C-unwind" fn first(_: *mut objc2::runtime::AnyObject, _: objc2::runtime::Sel, _: *mut objc2::runtime::AnyObject) -> objc2::runtime::Bool { objc2::runtime::Bool::YES }
fn first_imp() -> objc2::runtime::Imp { unsafe { std::mem::transmute(first as extern "C-unwind" fn(_, _, _) -> _) } }

fn trial_h_first() {
    use objc2::sel;
    let t = Trial::new(all_base() | NSTrackingAreaOptions::ActiveAlways);
    t.view.take();
    let patched = Patched::new(t.view.class(), sel!(acceptsFirstMouse:), first_imp());
    t.post(NSEventType::LeftMouseDown, 20.0, 20.0);
    t.post(NSEventType::LeftMouseDragged, 30.0, 20.0);
    t.post(NSEventType::LeftMouseUp, 30.0, 20.0);
    t.say("patched");
    drop(patched);
    t.post(NSEventType::LeftMouseDown, 20.0, 20.0);
    t.post(NSEventType::LeftMouseUp, 30.0, 20.0);
    t.say("no longer");
}

fn trial_i_popover() {
    use nativane_appkit::objc2_app_kit::{NSPopover, NSPopoverBehavior, NSViewController};
    use objc2_foundation::NSRectEdge;
    for to_popover in [true, false] {
        let t = Trial::new(NSTrackingAreaOptions::empty());
        let pop = NSPopover::new(main_thread());
        let inside = NSViewController::new(main_thread());
        let content = Recorder::new(60.0, 40.0);
        inside.setView(&content);
        pop.setContentViewController(Some(&inside));
        pop.setBehavior(NSPopoverBehavior::Transient);
        pop.setAnimates(false);
        pop.showRelativeToRect_ofView_preferredEdge(t.view.bounds(), &t.view, NSRectEdge::MaxY);
        t.say("shown");
        let w = t.ui.native(t.window);
        for child in w.childWindows().iter().flat_map(|all| all.iter()) {
            println!("   child {:?} visible {} key {} can {} level {}", child.class().name(), child.isVisible(), child.isKeyWindow(), child.canBecomeKeyWindow(), child.level());
        }
        let target = if to_popover { content.window().unwrap() } else { w.clone() };
        for e in crate::support::key_events(target.windowNumber(), NSEventModifierFlags::empty(), crate::support::ESCAPE, false) { target.sendEvent(&e); }
        t.say("escape");
        println!("  to the popover {to_popover}: shown {} children {}", pop.isShown(), w.childWindows().map_or(0, |all| all.count()));
        pop.close();
        t.say("closed");
    }
}

fn trial_j_slider_button() {
    extern "C-unwind" fn one(_: *mut objc2::runtime::AnyObject, _: objc2::runtime::Sel) -> usize { 1 }
    let one: objc2::runtime::Imp = unsafe { std::mem::transmute(one as extern "C-unwind" fn(_, _) -> _) };
    let class = objc2::class!(NSEvent).metaclass();
    let patched = Patched::new(class, objc2::sel!(pressedMouseButtons), one);
    println!("pressed {}", NSEvent::pressedMouseButtons());
    drop(patched);
    println!("pressed {}", NSEvent::pressedMouseButtons());
}
