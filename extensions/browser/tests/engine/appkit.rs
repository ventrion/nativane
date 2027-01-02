//! A window of AppKit with a view in it, and its user: events within the process, as the
//! window stays behind those of others and does not come to the front.
#![allow(unsafe_code)]

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::{Duration, Instant};

use objc2::ffi::{objc_autoreleasePoolPop, objc_autoreleasePoolPush};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Imp, NSObject, Sel};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSButton, NSDragOperation,
    NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSPasteboard, NSView, NSWindow,
    NSWindowOcclusionState, NSWindowStyleMask,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGRectNull,
    CGWindowImageOption, CGWindowListOption,
};
use objc2_foundation::{
    NSArray, NSBundle, NSDate, NSDefaultRunLoopMode, NSInteger, NSPoint, NSProcessInfo, NSRect,
    NSSize, NSString, ns_string,
};

pub type Widget = Retained<NSView>;

/// What a key types, and its number.
pub type Key = (&'static str, u16);
pub const RETURN: Key = ("\r", 36);
pub const TAB: Key = ("\t", 48);

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().unwrap()
}

fn platform() -> Retained<NSApplication> {
    NSApplication::sharedApplication(main_thread())
}

/// Whether this is an application with a bundle, as only `scripts/macos/speech.sh` makes one,
/// on a machine of CI. macOS does not draw for it unless its window is in front.
fn is_application() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

pub fn start() {
    end_turn();
    let platform = platform();
    platform.setActivationPolicy(match is_application() {
        true => NSApplicationActivationPolicy::Regular,
        false => NSApplicationActivationPolicy::Prohibited,
    });
    platform.finishLaunching();
    // Has the windows of this process alone say that they get the keys, and that the user
    // sees them. In one that does not, a page has no focus, and WebKit drops all clicks.
    extern "C-unwind" fn is_key(_: *mut AnyObject, _: Sel) -> Bool {
        Bool::YES
    }
    extern "C-unwind" fn occlusion(_: *mut AnyObject, _: Sel) -> NSWindowOcclusionState {
        NSWindowOcclusionState::Visible
    }
    let class = std::ptr::from_ref(NSWindow::class()).cast_mut();
    // SAFETY: the methods have these signatures.
    unsafe {
        let is_key = is_key as extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool;
        let is_key =
            std::mem::transmute::<extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool, Imp>(is_key);
        objc2::ffi::class_replaceMethod(class, sel!(isKeyWindow), is_key, c"B@:".as_ptr());
        type Occlusion = extern "C-unwind" fn(*mut AnyObject, Sel) -> NSWindowOcclusionState;
        let occlusion = std::mem::transmute::<Occlusion, Imp>(occlusion as Occlusion);
        let types = c"Q@:".as_ptr();
        objc2::ffi::class_replaceMethod(class, sel!(occlusionState), occlusion, types);
    }
}

/// Lets go of what AppKit and WebKit have put off since the last turn of the loop, as the loop
/// of an application does. Without that, a view that was given up is never gone, and its page
/// goes on beside all that come after it.
fn end_turn() {
    thread_local!(static POOL: Cell<*mut c_void> = const { Cell::new(null_mut()) });
    let before = POOL.replace(null_mut());
    // SAFETY: the pool of the turn before, which ends here only. Nobody runs this loop from
    // inside another pool, so none that was begun later is still there.
    unsafe {
        if !before.is_null() {
            objc_autoreleasePoolPop(before);
        }
        POOL.set(objc_autoreleasePoolPush());
    }
}

/// Runs the loop until something is so.
#[track_caller]
pub fn wait_until(what: impl std::fmt::Display, mut is_so: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    let platform = platform();
    while !is_so() {
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        end_turn();
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.005);
        // SAFETY: a constant of Foundation.
        let mode = unsafe { NSDefaultRunLoopMode };
        let event = platform.nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&soon),
            mode,
            true,
        );
        if let Some(event) = event {
            platform.sendEvent(&event);
        }
    }
}

pub fn is_shown(widget: &Widget) -> bool {
    widget.window().is_some() && !widget.isHiddenOrHasHiddenAncestor()
}

/// The processes of WKWebView are always in one, which nobody can change.
pub fn check_sandbox() {}

/// How many windows the program shows.
pub fn windows() -> usize {
    let all = platform().windows();
    all.iter().filter(|window| window.isVisible()).count()
}

/// There is none that a page could be given, as macOS would ask the user for it.
pub fn give_camera(_: &Widget) {}

/// Whether a view that shows nothing is as it was made: no page was ever in it.
pub fn is_empty(widget: &Widget) -> bool {
    let web = widget.subviews().firstObject().unwrap();
    // SAFETY: the methods of `WKWebView`, which this view is.
    unsafe {
        let title: Option<Retained<NSString>> = msg_send![&*web, title];
        let list: Retained<AnyObject> = msg_send![&*web, backForwardList];
        let item: Option<Retained<AnyObject>> = msg_send![&*list, currentItem];
        title.is_none_or(|title| title.is_empty()) && item.is_none()
    }
}

/// Whether the user sees the page, and can do something in it.
pub fn is_page_shown(widget: &Widget) -> bool {
    let web = widget.subviews().firstObject().unwrap();
    !web.isHidden() && widget.alphaValue() == 1.0
}

/// Whether neither the pointer, the keys nor a screen reader reach the page.
pub fn is_kept_from_input(widget: &Widget) -> bool {
    let web = widget.subviews().firstObject().unwrap();
    if web.isHiddenOrHasHiddenAncestor() {
        return true;
    }
    let bounds = widget.bounds();
    let middle = NSPoint::new(bounds.size.width / 2.0, bounds.size.height / 2.0);
    // SAFETY: it is in a window.
    let around = unsafe { widget.superview() }.unwrap();
    let hit = around.hitTest(widget.convertPoint_toView(middle, Some(&around)));
    let is_hit = hit.is_some_and(|hit| hit.isDescendantOf(&web));
    // SAFETY: a method that every view has.
    let children: Option<Retained<NSArray>> =
        unsafe { msg_send![&**widget, accessibilityChildren] };
    let is_read = children.is_some_and(|children| !children.is_empty());
    !is_hit && !is_read && !web.acceptsFirstResponder()
}

/// Where the focus of a window is, seen from the view in it.
pub fn focus(window: &NSWindow) -> &'static str {
    let holder = window.firstResponder();
    let holder = holder.and_then(|holder| holder.downcast::<NSView>().ok());
    let (Some(holder), Some(view)) = (holder, view_in(window)) else {
        return "nowhere";
    };
    let top = |view: &NSView| view.convertRect_toView(view.bounds(), None).origin.y;
    let place = top(&holder) - top(&view);
    match place {
        _ if holder.isDescendantOf(&view) => "in it",
        above if above > 0.0 => "before it",
        _ => "behind it",
    }
}

/// The only window of an application.
pub fn window_of_the_application() -> Retained<NSWindow> {
    let all = platform().windows();
    all.iter().find(|window| window.isVisible()).unwrap()
}

/// The view, wherever in the window it is.
pub fn view_in(window: &NSWindow) -> Option<Widget> {
    fn look(view: &NSView) -> Option<Widget> {
        view.subviews().iter().find_map(|one| {
            match one.class().name().to_str() == Ok("NativaneBrowser") {
                true => Some(one),
                false => look(&one),
            }
        })
    }
    look(&*window.contentView()?)
}

pub fn size(widget: &Widget) -> (i32, i32) {
    let size = widget.frame().size;
    (size.width as i32, size.height as i32)
}

define_class!(
    /// What the default button calls.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<Cell<u32>>]
    struct Presses;

    impl Presses {
        #[unsafe(method(pressed:))]
        fn pressed(&self, _: Option<&AnyObject>) {
            self.ivars().set(self.ivars().get() + 1);
        }
    }
);

define_class!(
    /// A drag from another program, with a pasteboard of its own: what WebKit asks of an
    /// `NSDraggingInfo`.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = (Retained<NSWindow>, Retained<NSPasteboard>, NSPoint)]
    struct Drag;

    impl Drag {
        #[unsafe(method_id(draggingDestinationWindow))]
        fn window(&self) -> Option<Retained<NSWindow>> {
            Some(self.ivars().0.clone())
        }

        #[unsafe(method(draggingSourceOperationMask))]
        fn operations(&self) -> NSDragOperation {
            NSDragOperation::Copy | NSDragOperation::Link | NSDragOperation::Generic
        }

        #[unsafe(method(draggingLocation))]
        fn location(&self) -> NSPoint {
            self.ivars().2
        }

        #[unsafe(method(draggedImageLocation))]
        fn image_location(&self) -> NSPoint {
            self.ivars().2
        }

        #[unsafe(method_id(draggingPasteboard))]
        fn pasteboard(&self) -> Retained<NSPasteboard> {
            self.ivars().1.clone()
        }

        #[unsafe(method_id(draggingSource))]
        fn source(&self) -> Option<Retained<AnyObject>> {
            None
        }

        #[unsafe(method(draggingSequenceNumber))]
        fn number(&self) -> NSInteger {
            1
        }

        #[unsafe(method(numberOfValidItemsForDrop))]
        fn count(&self) -> NSInteger {
            1
        }

        #[unsafe(method(setNumberOfValidItemsForDrop:))]
        fn set_count(&self, _: NSInteger) {}

        #[unsafe(method(enumerateDraggingItemsWithOptions:forView:classes:searchOptions:usingBlock:))]
        fn enumerate(
            &self,
            _: usize,
            _: Option<&AnyObject>,
            _: &AnyObject,
            _: &AnyObject,
            _: &AnyObject,
        ) {
        }

        #[unsafe(method_id(draggedImage))]
        fn image(&self) -> Option<Retained<AnyObject>> {
            None
        }

        #[unsafe(method(slideDraggedImageTo:))]
        fn slide(&self, _: NSPoint) {}

        #[unsafe(method(draggingFormation))]
        fn formation(&self) -> NSInteger {
            0
        }

        #[unsafe(method(setDraggingFormation:))]
        fn set_formation(&self, _: NSInteger) {}

        #[unsafe(method(animatesToDestination))]
        fn is_animated(&self) -> bool {
            false
        }

        #[unsafe(method(setAnimatesToDestination:))]
        fn set_animated(&self, _: bool) {}

        #[unsafe(method(springLoadingHighlight))]
        fn highlight(&self) -> NSInteger {
            0
        }

        #[unsafe(method(resetSpringLoading))]
        fn reset_spring(&self) {}

        /// Says what another version of WebKit wants to know too.
        #[unsafe(method(doesNotRecognizeSelector:))]
        fn is_missing(&self, name: Sel) {
            eprintln!("  the drag of the test has no {name:?}");
            std::process::abort();
        }
    }
);

/// A place in a window, of which the window server has the picture.
#[derive(Clone, Copy)]
pub struct Screen {
    window: u32,
    /// From the left and from below, as parts of the window.
    x: f64,
    y: f64,
}

impl Screen {
    pub fn color(self) -> Option<[u8; 3]> {
        // What replaces it does not look at a window that is behind others, and answers later.
        #[allow(deprecated)]
        let picture = objc2_core_graphics::CGWindowListCreateImage(
            // SAFETY: a constant of Core Graphics: as large as the window.
            unsafe { CGRectNull },
            CGWindowListOption::OptionIncludingWindow,
            self.window,
            CGWindowImageOption::BoundsIgnoreFraming,
        )?;
        let width = CGImage::width(Some(&picture)) as f64;
        let height = CGImage::height(Some(&picture)) as f64;
        let mut pixel = [0_u8; 4];
        {
            let space = CGColorSpace::new_device_rgb();
            // SAFETY: room for one pixel, which nobody else uses until the context ends.
            let context = unsafe {
                CGBitmapContextCreate(
                    pixel.as_mut_ptr().cast(),
                    1,
                    1,
                    8,
                    4,
                    space.as_deref(),
                    CGImageAlphaInfo::PremultipliedLast.0,
                )
            };
            let corner = NSPoint::new(-(width * self.x).floor(), -(height * self.y).floor());
            let all = NSRect::new(corner, NSSize::new(width, height));
            CGContext::draw_image(context.as_deref(), all, Some(&picture));
        }
        let [red, green, blue, _] = pixel;
        Some([red, green, blue])
    }
}

pub struct Desk {
    pub window: Retained<NSWindow>,
    presses: Cell<Option<Retained<Presses>>>,
    is_own: bool,
}

impl Desk {
    /// A window that shows a view.
    pub fn new(view: &Widget) -> Desk {
        let area = NSRect::new(NSPoint::new(100.0, 100.0), NSSize::new(400.0, 300.0));
        // SAFETY: the initializer of `NSWindow`; `Desk` holds it, and it is not released
        // when it closes.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(main_thread()),
                area,
                NSWindowStyleMask::Titled,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        let desk = Desk {
            window,
            presses: Cell::default(),
            is_own: true,
        };
        desk.add(view);
        match is_application() {
            true => desk.window.makeKeyAndOrderFront(None),
            false => desk.window.orderBack(None),
        }
        wait_until("the window", || desk.window.isVisible());
        desk
    }

    fn add(&self, view: &Widget) {
        view.setFrame(NSRect::new(
            NSPoint::new(0.0, 40.0),
            NSSize::new(400.0, 260.0),
        ));
        self.window.contentView().unwrap().addSubview(view);
    }

    /// Gives the view this size, as a container does that has no more room, or all of it again.
    pub fn give(&self, view: &Widget, size: Option<(i32, i32)>) {
        let (width, height) = size.unwrap_or((400, 260));
        view.setFrameSize(NSSize::new(width.into(), height.into()));
    }

    /// The window of an application that has a view in it.
    pub fn at(window: Retained<NSWindow>) -> Desk {
        Desk {
            window,
            presses: Cell::default(),
            is_own: false,
        }
    }

    /// Puts a default button below the view, and counts how often it is pressed.
    pub fn add_default_button(&self) -> Rc<Cell<u32>> {
        let count = Rc::<Cell<u32>>::default();
        let presses = Presses::alloc(main_thread()).set_ivars(Rc::clone(&count));
        // SAFETY: the initializer of `NSObject`, and a method of this object, which `Desk`
        // holds as long as the button.
        let (presses, button) = unsafe {
            let presses: Retained<Presses> = msg_send![super(presses), init];
            let button = NSButton::buttonWithTitle_target_action(
                ns_string!("Default"),
                Some(&presses),
                Some(sel!(pressed:)),
                main_thread(),
            );
            (presses, button)
        };
        button.setKeyEquivalent(ns_string!("\r"));
        self.window.contentView().unwrap().addSubview(&button);
        self.presses.set(Some(presses));
        count
    }

    /// The color in the middle of a view, as the window server shows it.
    pub fn color(&self, view: &Widget) -> Option<[u8; 3]> {
        self.screen(view)?.color()
    }

    /// The place of a view on the screen, of which another thread can see the color. To look at
    /// the screen needs a permission of macOS, which only the machines of CI have.
    pub fn screen(&self, view: &Widget) -> Option<Screen> {
        std::env::var_os("CI")?;
        let bounds = view.bounds();
        let middle = NSPoint::new(bounds.size.width / 2.0, bounds.size.height / 2.0);
        let middle = view.convertPoint_toView(middle, None);
        let size = self.window.frame().size;
        Some(Screen {
            window: self.window.windowNumber() as u32,
            x: middle.x / size.width,
            y: middle.y / size.height,
        })
    }

    /// Drags an address from elsewhere into the middle of a view. The answer is whether that
    /// can be done here: somebody who is only connected with SSH has no pasteboards.
    pub fn drop_into(&self, view: &Widget, address: &str) -> bool {
        self.drag(view, address, 100).is_some()
    }

    /// The same where nothing is to take it, and whether something did.
    pub fn is_dropped(&self, view: &Widget, address: &str) -> Option<bool> {
        self.drag(view, address, 1)
    }

    /// Whether the page took it, after so many looks.
    fn drag(&self, view: &Widget, address: &str, looks: u32) -> Option<bool> {
        let kind = match address.starts_with("file:") {
            true => ns_string!("public.file-url"),
            false => ns_string!("public.url"),
        };
        let bounds = view.bounds();
        let middle = NSPoint::new(bounds.size.width / 2.0, bounds.size.height / 2.0);
        // SAFETY: a method of the class.
        let pasteboard: Option<Retained<NSPasteboard>> =
            unsafe { msg_send![NSPasteboard::class(), pasteboardWithUniqueName] };
        let Some(pasteboard) = pasteboard else {
            assert!(std::env::var_os("CI").is_none(), "no pasteboard");
            return None;
        };
        assert!(pasteboard.setString_forType(&NSString::from_str(address), kind));
        let place = view.convertPoint_toView(middle, None);
        let drag = Drag::alloc(main_thread());
        let drag = drag.set_ivars((self.window.clone(), pasteboard.clone(), place));
        // SAFETY: the initializer of `NSObject`, and methods that every view has.
        let is_taken = unsafe {
            let drag: Retained<Drag> = msg_send![super(drag), init];
            let drag: &AnyObject = &drag;
            let web = view.subviews().firstObject().unwrap();
            let first: NSDragOperation = msg_send![&*web, draggingEntered: drag];
            // The page answers whether it takes it, which has to be there before the end. A
            // page that takes nothing never says so.
            let (mut turn, mut how) = (0, first);
            wait_until("the view to be reached", || {
                turn += 1;
                how = msg_send![&*web, draggingUpdated: drag];
                how != NSDragOperation::None || turn > looks
            });
            let is_done: bool = msg_send![&*web, performDragOperation: drag];
            let () = msg_send![&*pasteboard, releaseGlobally];
            is_done || how != NSDragOperation::None
        };
        Some(is_taken)
    }

    /// Whether the user is asked for a file.
    pub fn asks_for_file(&self) -> bool {
        self.window.attachedSheet().is_some()
    }

    /// Takes the focus away from the view.
    pub fn leave(&self) {
        self.window.makeFirstResponder(None);
    }

    pub fn hide_and_show(&self, widget: &Widget) {
        widget.setHidden(true);
        self.window.orderOut(None);
        wait_until("it to be hidden", || !self.window.isVisible());
        widget.setHidden(false);
        self.window.orderBack(None);
        wait_until("it to be shown", || self.window.isVisible());
    }

    /// Takes a view into another window, and back.
    pub fn move_to_another(&self, widget: &Widget) {
        widget.removeFromSuperview();
        let other = Desk::new(widget);
        widget.removeFromSuperview();
        self.add(widget);
        drop(other);
    }

    /// Clicks in the middle of a view. The first click into a window behind others only
    /// brings it to the front, so this one goes to what is there directly.
    pub fn click(&self, widget: &Widget) {
        let bounds = widget.bounds();
        let middle = NSPoint::new(bounds.size.width / 2.0, bounds.size.height / 2.0);
        let place = widget.convertPoint_toView(middle, None);
        // The frame of the window, whose coordinates are those of the window.
        // SAFETY: the content of a window is in it.
        let all = unsafe { self.window.contentView().unwrap().superview() }.unwrap();
        let hit = all.hitTest(place).unwrap();
        assert!(hit.isDescendantOf(widget), "something lies over the view");
        self.window.makeFirstResponder(Some(&hit));
        for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind,
                place,
                NSEventModifierFlags::empty(),
                NSProcessInfo::processInfo().systemUptime(),
                self.window.windowNumber(),
                None,
                0,
                1,
                1.0,
            );
            let event = event.unwrap();
            match kind {
                NSEventType::LeftMouseDown => hit.mouseDown(&event),
                _ => hit.mouseUp(&event),
            }
        }
    }

    /// A menu of macOS takes the loop until somebody closes it.
    pub fn menu_of(&self, _: &Widget) -> Option<Vec<String>> {
        None
    }

    /// Presses a key. macOS sends those of a user only to the window in front, so this one
    /// goes to the window directly.
    pub fn press(&self, key: Key, with_shift: bool) {
        let (text, held) = match with_shift {
            // What Tab types with Shift.
            true => ("\u{19}", NSEventModifierFlags::Shift),
            false => (key.0, NSEventModifierFlags::empty()),
        };
        let (text, plain) = (NSString::from_str(text), NSString::from_str(text));
        for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
            let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind,
                NSPoint::ZERO,
                held,
                NSProcessInfo::processInfo().systemUptime(),
                self.window.windowNumber(),
                None,
                &text,
                &plain,
                false,
                key.1,
            );
            self.window.sendEvent(&event.unwrap());
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        if self.is_own {
            self.window.close();
        }
    }
}
