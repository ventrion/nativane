//! What macOS has composed of a window of this process. Some of that is only there: what
//! the graphics card or another process draws, and in macOS 26 the rows of a table and
//! the bar of a ProgressBar without an end. Views draw nothing of it when they are asked
//! to draw themselves into a picture.

use std::ffi::{c_char, c_void};

use objc2::encode::{Encoding, RefEncode};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{AnyThread, msg_send};
use objc2_app_kit::{NSBitmapImageRep, NSCompositingOperation, NSView, NSWindow};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize};

/// An opaque type of Core Graphics.
#[repr(C)]
struct CGImage([u8; 0]);

// SAFETY: that is the name of the type that a `CGImageRef` points to.
unsafe impl RefEncode for CGImage {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
}

/// The bounds of the picture, the windows that are in it, the number of the window, and
/// what the picture is to have.
type CreateImage = unsafe extern "C" fn(NSRect, u32, u32, u32) -> *mut CGImage;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// Whether something in a view is drawn elsewhere, as far as that can be told: with
/// Metal or OpenGL, by a player for videos, or by WebKit.
pub(crate) fn is_drawn_elsewhere(view: &NSView) -> bool {
    // By their names, as the libraries that they are in may not even be loaded.
    let classes = [
        c"CAMetalLayer",
        c"CAOpenGLLayer",
        c"AVPlayerLayer",
        c"AVSampleBufferDisplayLayer",
        c"NSOpenGLView",
        c"WKWebView",
    ];
    let classes: Vec<_> = classes.into_iter().filter_map(AnyClass::get).collect();
    let mut waiting: Vec<Retained<AnyObject>> = vec![view.into()];
    while let Some(object) = waiting.pop() {
        // SAFETY: a method of every object.
        let is_one = |class: &&AnyClass| unsafe { msg_send![&*object, isKindOfClass: *class] };
        if classes.iter().any(is_one) {
            return true;
        }
        if let Some(view) = object.downcast_ref::<NSView>() {
            waiting.extend(view.subviews().to_vec().into_iter().map(Into::into));
            // SAFETY: a view has this method.
            let layer: Option<Retained<AnyObject>> = unsafe { msg_send![view, layer] };
            waiting.extend(layer);
        } else {
            // SAFETY: anything else here is a layer, which has this method.
            let inside: Option<Retained<NSArray>> = unsafe { msg_send![&*object, sublayers] };
            waiting.extend(inside.into_iter().flat_map(|layers| layers.to_vec()));
        }
    }
    false
}

/// The picture that the window server has of a window, with its frame. It needs no
/// permission, as the window belongs to this process. `None` if the window is not on
/// the screen; it may be behind others. With a locked screen it has nothing in it.
pub(crate) fn composed(window: &NSWindow) -> Option<Retained<NSBitmapImageRep>> {
    /// `kCGWindowListOptionIncludingWindow`.
    const THIS_WINDOW: u32 = 8;
    /// `kCGWindowImageBoundsIgnoreFraming`: without the shadow.
    const WITHOUT_SHADOW: u32 = 1;
    /// `RTLD_DEFAULT`.
    const EVERYWHERE: *mut c_void = -2_isize as *mut c_void;

    if !window.isVisible() {
        return None;
    }
    let number = u32::try_from(window.windowNumber()).ok()?;
    // Deprecated since macOS 14, and what replaces it asks the user for the permission
    // to record the screen, also for the windows of the process itself. So it is looked
    // for, and may be missing one day.
    // SAFETY: the name is a string that ends with 0.
    let found = unsafe { dlsym(EVERYWHERE, c"CGWindowListCreateImage".as_ptr()) };
    if found.is_null() {
        return None;
    }
    // SAFETY: the function has this signature.
    let create = unsafe { std::mem::transmute::<*mut c_void, CreateImage>(found) };
    // What has changed is drawn and handed to the server first.
    window.displayIfNeeded();
    if let Some(changes) = AnyClass::get(c"CATransaction") {
        // SAFETY: a method of that class.
        let () = unsafe { msg_send![changes, flush] };
    }
    // `CGRectNull`: the bounds of the window.
    let corner = NSPoint::new(f64::INFINITY, f64::INFINITY);
    let whole = NSRect::new(corner, NSSize::ZERO);
    // SAFETY: called with what it expects.
    let image = unsafe { create(whole, THIS_WINDOW, number, WITHOUT_SHADOW) };
    // SAFETY: the function gives a new image, which the caller releases like any object.
    let image: Retained<AnyObject> = unsafe { Retained::from_raw(image.cast()) }?;
    let picture = NSBitmapImageRep::alloc();
    let picture = init_with(picture, &image)?;
    picture.setSize(window.frame().size);
    Some(picture)
}

fn init_with(
    picture: Allocated<NSBitmapImageRep>,
    image: &AnyObject,
) -> Option<Retained<NSBitmapImageRep>> {
    let image: *const CGImage = std::ptr::from_ref(image).cast();
    // SAFETY: the pointer is that of an image.
    unsafe { msg_send![picture, initWithCGImage: image] }
}

/// Draws a part of a picture over what is in the current graphics context. Both
/// rectangles are in points and count from below.
pub(crate) fn draw_over(picture: &NSBitmapImageRep, from: NSRect, to: NSRect) {
    // SAFETY: there are no hints of a wrong type.
    unsafe {
        picture.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
            to,
            from,
            NSCompositingOperation::SourceOver,
            1.0,
            false,
            None,
        );
    }
}
