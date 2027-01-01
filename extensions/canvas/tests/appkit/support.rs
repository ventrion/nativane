//! A canvas in a window of Nativane, its pixels, and events for it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use nativane::{App, Column, Running, State, Ui};
use nativane_canvas::{Canvas, Pen, canvas};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{AnyThread, ClassType, MainThreadMarker, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSApplication, NSBitmapImageRep, NSColorSpace,
    NSDeviceRGBColorSpace, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSView,
    NSWindow, NSWorkspace,
};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize, NSString};

pub type Rgb = [u8; 3];
pub type Draw = Box<dyn FnMut(&mut Pen)>;

/// What the process finds instead of what the user has, or does.
pub static IS_VISIBLE: AtomicBool = AtomicBool::new(true);
pub static LESS_MOTION: AtomicBool = AtomicBool::new(false);
pub static ALL_KEYS: AtomicBool = AtomicBool::new(false);
/// How often the clock of a canvas has come.
pub static TICKS: AtomicUsize = AtomicUsize::new(0);
/// How often somebody has asked for another picture of a canvas.
pub static ASKED: AtomicUsize = AtomicUsize::new(0);
/// How often the clock of the screen has come, as against the timer.
pub static LINKED: AtomicUsize = AtomicUsize::new(0);
/// What a screen reader has been told of.
pub static POSTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Has this process alone find other settings, and its windows visible, which they are not
/// where the screen is locked.
pub fn replace_what_the_user_has_set() {
    extern "C-unwind" fn occlusion(_: *const AnyObject, _: Sel) -> usize {
        usize::from(IS_VISIBLE.load(Ordering::Relaxed)) << 1
    }
    extern "C-unwind" fn less_motion(_: *const AnyObject, _: Sel) -> Bool {
        LESS_MOTION.load(Ordering::Relaxed).into()
    }
    extern "C-unwind" fn all_keys(_: *const AnyObject, _: Sel) -> Bool {
        ALL_KEYS.load(Ordering::Relaxed).into()
    }
    type Getter<T> = extern "C-unwind" fn(*const AnyObject, Sel) -> T;
    type Truth = Getter<Bool>;
    // SAFETY: each function has the signature of the method that it takes the place of, and
    // this is for the process alone.
    unsafe {
        let occlusion = std::mem::transmute::<Getter<usize>, Imp>(occlusion);
        let less_motion = std::mem::transmute::<Truth, Imp>(less_motion);
        let all_keys = std::mem::transmute::<Truth, Imp>(all_keys);
        replace(NSWindow::class(), sel!(occlusionState), occlusion);
        let motion = sel!(accessibilityDisplayShouldReduceMotion);
        replace(NSWorkspace::class(), motion, less_motion);
        let keys = sel!(isFullKeyboardAccessEnabled);
        replace(NSApplication::class(), keys, all_keys);
    }
}

/// Gives a class another method, and returns the one that it had, maybe from the class above.
unsafe fn replace(class: &AnyClass, method: Sel, new: Imp) -> Option<Imp> {
    let class = std::ptr::from_ref(class).cast_mut();
    // SAFETY: the caller has the right signature, and the types of the method stay.
    unsafe {
        let old = objc2::ffi::class_getInstanceMethod(class, method);
        let (before, types) = (
            objc2::ffi::method_getImplementation(old),
            objc2::ffi::method_getTypeEncoding(old),
        );
        objc2::ffi::class_replaceMethod(class, method, new, types);
        before
    }
}

/// Counts from now on how often the clock comes, how often a picture is asked for, and what a
/// screen reader is told.
fn count_calls() {
    static BEFORE: std::sync::OnceLock<[Imp; 3]> = std::sync::OnceLock::new();
    type Tick = unsafe extern "C-unwind" fn(*const AnyObject, Sel, *const AnyObject);
    type Ask = unsafe extern "C-unwind" fn(*const AnyObject, Sel, Bool);
    unsafe extern "C-unwind" fn tick(view: *const AnyObject, name: Sel, clock: *const AnyObject) {
        TICKS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the clock is an object.
        if unsafe { clock.as_ref() }.is_some_and(is_link) {
            LINKED.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: the method that was there, with what this one was called with.
        unsafe { std::mem::transmute::<Imp, Tick>(BEFORE.get().unwrap()[0])(view, name, clock) };
    }
    unsafe extern "C-unwind" fn ask(view: *const AnyObject, name: Sel, is_wanted: Bool) {
        ASKED.fetch_add(1, Ordering::Relaxed);
        // SAFETY: as above.
        unsafe { std::mem::transmute::<Imp, Ask>(BEFORE.get().unwrap()[1])(view, name, is_wanted) };
    }
    type Post =
        unsafe extern "C-unwind" fn(*const AnyObject, Sel, *const NSString, *const AnyObject);
    unsafe extern "C-unwind" fn post(
        view: *const AnyObject,
        name: Sel,
        what: *const NSString,
        from: *const AnyObject,
    ) {
        // SAFETY: a text.
        let told = unsafe { &*what }.to_string();
        POSTED.lock().unwrap().push(told);
        // SAFETY: as above.
        unsafe {
            std::mem::transmute::<Imp, Post>(BEFORE.get().unwrap()[2])(view, name, what, from)
        };
    }
    BEFORE.get_or_init(|| {
        let class = AnyClass::get(c"NativaneCanvas").unwrap();
        // SAFETY: each has the signature of the method.
        unsafe {
            let tick = std::mem::transmute::<Tick, Imp>(tick);
            let ask = std::mem::transmute::<Ask, Imp>(ask);
            [
                replace(class, sel!(nativaneTick:), tick).unwrap(),
                replace(class, sel!(setNeedsDisplay:), ask).unwrap(),
                replace(
                    class,
                    sel!(nativanePost:from:),
                    std::mem::transmute::<Post, Imp>(post),
                )
                .unwrap(),
            ]
        }
    });
}

/// Whether the clock that a tick comes from is that of the screen.
fn is_link(clock: &AnyObject) -> bool {
    clock
        .class()
        .name()
        .to_string_lossy()
        .contains("DisplayLink")
}

pub fn application() -> Retained<NSApplication> {
    NSApplication::sharedApplication(MainThreadMarker::new().unwrap())
}

/// Lets the loop do what it has to do now, or waits a moment for something.
pub fn turn() {
    for wait in [0.005, 0.0, 0.0] {
        let until = NSDate::dateWithTimeIntervalSinceNow(wait);
        // SAFETY: a constant of the system.
        let mode = unsafe { NSDefaultRunLoopMode };
        let app = application();
        let event = app.nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&until),
            mode,
            true,
        );
        if let Some(event) = event {
            app.sendEvent(&event);
        }
    }
}

#[track_caller]
pub fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_so() {
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        turn();
    }
}

/// Until nothing has been drawn for some turns.
pub fn settle(drawn: &Cell<usize>) {
    let (mut before, mut calm) = (drawn.get(), 0);
    wait_until("nothing more is drawn", || {
        calm = if drawn.replace(before) == before {
            calm + 1
        } else {
            0
        };
        before = drawn.get();
        calm > 5
    });
}

pub fn window(title: &str) -> Option<Retained<NSWindow>> {
    let windows = application().windows();
    let mut windows = windows.iter();
    windows.find(|window| window.title().to_string() == title && window.isVisible())
}

/// The first view in a view whose class has this in its name.
pub fn find(within: &NSView, class: &str) -> Option<Retained<NSView>> {
    within.subviews().iter().find_map(|view| {
        // macOS puts something before the name of one that somebody watches, and `objc2` what
        // a class of Rust is in.
        let is_it = view.class().name().to_string_lossy().contains(class);
        if is_it {
            Some(view)
        } else {
            find(&view, class)
        }
    })
}

pub struct Shown {
    pub ui: Ui,
    pub canvas: Canvas,
    pub view: Retained<NSView>,
    pub window: Retained<NSWindow>,
    pub drawn: Rc<Cell<usize>>,
    pub value: State<String>,
    pub is_enabled: State<bool>,
    pub width: State<i32>,
    heard: Rc<RefCell<Vec<String>>>,
    draw: Rc<RefCell<Draw>>,
    again: State<u32>,
    running: Option<Running>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        if let Some(running) = self.running.take() {
            running.quit();
            for _ in 0..5 {
                turn();
            }
        }
    }
}

impl Shown {
    /// A canvas with 20 pixels around it, and what comes below it.
    pub fn with(size: [i32; 2], draw: Draw, more: impl FnOnce(Ui, Column)) -> Shown {
        let (drawn, heard) = (Rc::new(Cell::new(0)), Rc::<RefCell<Vec<String>>>::default());
        let draw = Rc::new(RefCell::new(draw));
        let (count, log, own) = (drawn.clone(), heard.clone(), draw.clone());
        let mut made = None;
        let running = App::new("dev.nativane.Canvas")
            .on_error(|error| panic!("{error}"))
            .start(|ui| {
                let (again, value) = (ui.state(0), ui.state(String::new()));
                let (is_enabled, width) = (ui.state(true), ui.state(size[0]));
                let new = canvas(ui, again, move |pen, _| {
                    count.set(count.get() + 1);
                    (own.borrow_mut())(pen);
                });
                let new = new
                    .value(value)
                    .enabled(is_enabled)
                    .width(width)
                    .height(size[1]);
                let new = new.accessible_label("Sold").on_change(move |name| {
                    log.borrow_mut().push(name.clone());
                    value.set(name);
                });
                let all = ui
                    .column()
                    .padding(20)
                    .gap(10)
                    .align(nativane::Align::Start);
                all.child(new);
                more(ui, all);
                ui.window()
                    .title("Canvas")
                    .width(400)
                    .height(300)
                    .child(all);
                made = Some((ui, new, value, is_enabled, width, again));
            })
            .unwrap();
        wait_until("the window", || window("Canvas").is_some());
        let window = window("Canvas").unwrap();
        let view = find(&window.contentView().unwrap(), "NativaneCanvas").unwrap();
        settle(&drawn);
        count_calls();
        let (ui, canvas, value, is_enabled, width, again) = made.unwrap();
        Shown {
            ui,
            canvas,
            view,
            window,
            drawn,
            value,
            is_enabled,
            width,
            heard,
            draw,
            again,
            running: Some(running),
        }
    }

    pub fn new(size: [i32; 2], draw: impl FnMut(&mut Pen) + 'static) -> Shown {
        Shown::with(size, Box::new(draw), |_, _| {})
    }

    /// Shows another drawing, which may go on by itself.
    pub fn begin(&self, draw: impl FnMut(&mut Pen) + 'static) {
        drop(self.draw.replace(Box::new(draw)));
        self.drawn.set(0);
        self.again.set(self.again.get() + 1);
        wait_until("the drawing", || self.drawn.get() > 0);
    }

    /// The same, until all that it causes is drawn.
    pub fn draw(&self, draw: impl FnMut(&mut Pen) + 'static) {
        self.begin(draw);
        settle(&self.drawn);
    }

    pub fn choices(&self) -> Vec<String> {
        for _ in 0..3 {
            turn();
        }
        self.heard.take()
    }

    pub fn look(&self, name: &str) {
        let look = NSAppearance::appearanceNamed(&NSString::from_str(name));
        self.window.setAppearance(Some(&look.unwrap()));
        turn();
    }

    /// What is seen of the canvas and of this many pixels around it.
    pub fn picture(&self, scale: usize, around: f64) -> Picture {
        let mut area = self.view.bounds();
        area.origin.x -= around;
        area.origin.y -= around;
        area.size.width += 2.0 * around;
        area.size.height += 2.0 * around;
        picture(&self.view, area, scale)
    }

    pub fn has_focus(&self) -> bool {
        let focus = self.window.firstResponder();
        focus.is_some_and(|focus| std::ptr::addr_eq(Retained::as_ptr(&focus), &*self.view))
    }

    pub fn focus(&self) {
        self.canvas.focus();
        wait_until("the focus", || self.has_focus());
        turn();
    }

    /// The way of a click of the user, from the queue of the application on, which tells
    /// AppKit what the current event is.
    fn mouse(&self, kind: NSEventType, x: f64, y: f64) {
        let place = self.view.convertPoint_toView(NSPoint::new(x, y), None);
        let (none, number) = (NSEventModifierFlags::empty(), self.window.windowNumber());
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, place, none, 0.0, number, None, 0, 1, 1.0,
        );
        let event = event.unwrap();
        application().postEvent_atStart(&event, false);
        turn();
    }

    pub fn press(&self, x: f64, y: f64) {
        self.mouse(NSEventType::LeftMouseDown, x, y);
    }

    pub fn release(&self, x: f64, y: f64) -> Vec<String> {
        self.mouse(NSEventType::LeftMouseUp, x, y);
        self.choices()
    }

    pub fn key(&self, code: u16, held: NSEventModifierFlags) -> Vec<String> {
        // The characters that AppKit has for these keys.
        let text = match code {
            123 => "\u{f702}",
            124 => "\u{f703}",
            125 => "\u{f701}",
            126 => "\u{f700}",
            36 => "\r",
            _ => " ",
        };
        let text = NSString::from_str(text);
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown, NSPoint::ZERO, held, 0.0, self.window.windowNumber(), None, &text, &text, false, code,
        );
        self.window.sendEvent(&event.unwrap());
        self.choices()
    }

    /// The elements that a screen reader finds in the canvas.
    pub fn elements(&self) -> Vec<Retained<AnyObject>> {
        // SAFETY: a method of every view, with its type.
        let all: Option<Retained<objc2_foundation::NSArray>> =
            unsafe { msg_send![&self.view, accessibilityChildren] };
        all.unwrap().to_vec()
    }
}

pub struct Picture {
    pixels: Vec<[u8; 4]>,
    width: usize,
}

/// Has the view around draw itself, as for a picture of the inspection. Nothing is behind it.
pub fn picture(view: &NSView, area: NSRect, scale: usize) -> Picture {
    // SAFETY: the view around everything in the window.
    let around = unsafe { view.window().unwrap().contentView().unwrap().superview() }.unwrap();
    let content = view.window().unwrap().contentView().unwrap();
    let _ = around;
    let area = view.convertRect_toView(area, Some(&content));
    let [width, height] = [area.size.width, area.size.height].map(|side| side as usize * scale);
    // SAFETY: AppKit makes the memory for the pixels, and the name is a constant of it.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), width as isize, height as isize,
            8, 4, true, false, NSDeviceRGBColorSpace, 4 * width as isize, 32,
        )
    };
    let bitmap = bitmap.unwrap();
    let bitmap = bitmap
        .bitmapImageRepByRetaggingWithColorSpace(&NSColorSpace::sRGBColorSpace())
        .unwrap();
    bitmap.setSize(NSSize::new(area.size.width, area.size.height));
    content.cacheDisplayInRect_toBitmapImageRep(area, &bitmap);
    // SAFETY: it has four bytes for each pixel, and lives until they are read.
    let pixels = unsafe {
        std::slice::from_raw_parts(bitmap.bitmapData().cast::<[u8; 4]>(), width * height).to_vec()
    };
    Picture { pixels, width }
}

impl Picture {
    /// The pixel over white.
    pub fn at(&self, x: usize, y: usize) -> Rgb {
        let [red, green, blue, alpha] = self.pixels[y * self.width + x];
        [red, green, blue].map(|part| part.saturating_add(255 - alpha))
    }

    /// How much of the pixel is covered.
    pub fn alpha(&self, x: usize, y: usize) -> u8 {
        self.pixels[y * self.width + x][3]
    }

    /// The pixels with something: left, top, right and bottom, the last two exclusive.
    pub fn ink(&self) -> [usize; 4] {
        let mut ink = [usize::MAX, usize::MAX, 0, 0];
        for (at, pixel) in self.pixels.iter().enumerate() {
            // The last trace of a smooth edge is none.
            if pixel[3] > 8 {
                let (x, y) = (at % self.width, at / self.width);
                let [left, top, right, bottom] = ink;
                ink = [left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)];
            }
        }
        ink
    }
}
