//! A screen with two pixels for each point, which the test adds to the Mac.

use std::ffi::{CStr, c_void};

use nativane_appkit::objc2_app_kit::{NSScreen, NSView, NSWindow};
use nativane_core::{Insets, NodeId, PropertyId, WidgetKind};
use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSSize, NSString, NSValue};

use crate::support::{Ui, in_its_own_process, main_thread};

/// Set where macOS gives a virtual screen. It disturbs whoever works there.
pub const VIRTUAL_SCREEN: &str = "NATIVANE_TEST_VIRTUAL_SCREEN";

crate::tests![a_screen_with_two_pixels_for_a_point_has_half_points];

/// The screen goes with the process.
pub const CHILDREN: &[crate::support::Test] = &[("two_pixels_for_a_point", two_pixels_for_a_point)];

unsafe extern "C" {
    /// The queue of the main thread.
    static _dispatch_main_q: c_void;
}

fn class(name: &CStr) -> &'static AnyClass {
    AnyClass::get(name).expect("a class of Core Graphics")
}

fn new_object(name: &CStr) -> Retained<AnyObject> {
    // SAFETY: the classes used have this initializer.
    unsafe { msg_send![class(name), new] }
}

fn put(object: &AnyObject, key: &str, value: &AnyObject) {
    let key = NSString::from_str(key);
    // SAFETY: Key-Value Coding, which unpacks numbers and structures.
    let () = unsafe { msg_send![object, setValue: value, forKey: &*key] };
}

/// A screen of 640 by 400 points with twice as many pixels, there as long as the
/// object is. These are private classes of Core Graphics, which the tests of
/// browsers use for the same.
fn new_screen() -> Retained<AnyObject> {
    let descriptor = new_object(c"CGVirtualDisplayDescriptor");
    // SAFETY: it is an object of Objective-C, and lives as long as the process.
    let queue = unsafe { &*(&raw const _dispatch_main_q).cast::<AnyObject>() };
    put(&descriptor, "dispatchQueue", queue);
    put(&descriptor, "name", &NSString::from_str("Nativane test"));
    let number = NSNumber::new_u32;
    put(&descriptor, "maxPixelsWide", &number(2560));
    put(&descriptor, "maxPixelsHigh", &number(1600));
    // SAFETY: a size is what the key takes.
    let size = unsafe { NSValue::valueWithSize(NSSize::new(300.0, 190.0)) };
    put(&descriptor, "sizeInMillimeters", &size);
    put(&descriptor, "productID", &number(1));
    put(&descriptor, "vendorID", &number(1));
    put(&descriptor, "serialNum", &number(1));

    let mode = class(c"CGVirtualDisplayMode");
    // SAFETY: an object of this class is allocated.
    let allocated: Allocated<AnyObject> = unsafe { msg_send![mode, alloc] };
    let initializer = mode.instance_method(objc2::sel!(initWithWidth:height:refreshRate:));
    let width = initializer.and_then(|method| method.argument_type(2));
    // The versions of macOS do not all take numbers of the same width.
    // SAFETY: the initializer of the class, with the types that it has.
    let mode: Retained<AnyObject> = unsafe {
        if width.is_some_and(|width| width.to_bytes() == b"Q") {
            msg_send![allocated, initWithWidth: 1280u64, height: 800u64, refreshRate: 60.0]
        } else {
            msg_send![allocated, initWithWidth: 1280u32, height: 800u32, refreshRate: 60.0]
        }
    };

    // SAFETY: as above.
    let allocated: Allocated<AnyObject> = unsafe { msg_send![class(c"CGVirtualDisplay"), alloc] };
    // SAFETY: the initializer of the class.
    let screen: Option<Retained<AnyObject>> =
        unsafe { msg_send![allocated, initWithDescriptor: &*descriptor] };
    let screen = screen.expect("a virtual screen");
    let settings = new_object(c"CGVirtualDisplaySettings");
    put(&settings, "hiDPI", &number(1));
    put(&settings, "modes", &NSArray::from_retained_slice(&[mode]));
    // SAFETY: a method of the class.
    let is_applied: bool = unsafe { msg_send![&screen, applySettings: &*settings] };
    assert!(is_applied);
    screen
}

/// The screen with this many pixels for a point.
fn screen(scale: f64) -> Option<Retained<NSScreen>> {
    let all = NSScreen::screens(main_thread());
    let mut all = (0..all.count()).map(|index| all.objectAtIndex(index));
    all.find(|screen| screen.backingScaleFactor() == scale)
}

#[track_caller]
fn move_to(ui: &Ui, window: &NSWindow, scale: f64) {
    ui.wait_for("such a screen", || screen(scale).is_some());
    let origin = screen(scale).unwrap().frame().origin;
    window.setFrameOrigin(NSPoint::new(origin.x + 40.0, origin.y + 40.0));
    ui.wait_for("the window is there", || {
        window.backingScaleFactor() == scale
    });
    ui.settle();
}

/// Where AppKit has a control, and how wide it is.
fn across(view: &NSView) -> (f64, f64) {
    let area = view.alignmentRectForFrame(view.frame());
    (area.origin.x, area.size.width)
}

fn a_screen_with_two_pixels_for_a_point_has_half_points() {
    in_its_own_process("two_pixels_for_a_point", true);
}

fn two_pixels_for_a_point() {
    let _screen = new_screen();
    let ui = Ui::new();
    let label = ui.text(WidgetKind::Label, "Half a point");
    ui.length(label, PropertyId::Width, 100.5);
    let (window, column) = ui.window(&[label]);
    let padding = Insets::new(10.5, 10.5, 10.5, 10.5).unwrap();
    ui.set(column, PropertyId::Padding, padding);
    ui.settle();
    let native = ui.native(window);

    let pixels = |node: NodeId| {
        let picture = ui.picture(node);
        (picture[0].len() as f64, picture.len() as f64)
    };
    let check = |scale: f64, x: f64, width: f64| {
        move_to(&ui, &native, scale);
        ui.wait_for("the frames of this screen", || {
            ui.observe(label).window_frame.x == x
        });
        let frame = ui.observe(label).window_frame;
        assert_eq!((frame.x, frame.width), (x, width), "{scale}x");
        assert_eq!(across(&ui.view(label)), (x, width), "{scale}x");
        let size = (width * scale, frame.height * scale);
        assert_eq!(pixels(label), size, "{scale}x");
        let (wide, high) = ui.content(window);
        assert_eq!(pixels(window), (wide * scale, high * scale), "{scale}x");
    };
    check(1.0, 11.0, 100.0);
    check(2.0, 10.5, 100.5);
    // And back again.
    check(1.0, 11.0, 100.0);
    drop(ui);
    // A widget in a NativeHost has the pointer and keys there as anywhere.
    #[cfg(feature = "host-input")]
    crate::host_input::hears_the_same(|ui, window| move_to(ui, window, 2.0));
}
