//! The icon of the application, which is asked for on a thread of its own. macOS has it
//! from a service, the one of IconServices. Where that does not answer, as on a virtual
//! Mac with an Intel processor and macOS 26, the call for any icon never returns, and
//! neither does a later one on another thread, which waits for the first.

use std::cell::RefCell;
use std::sync::mpsc::{self, SendError};
use std::time::Duration;

use objc2::AllocAnyThread;
use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2_app_kit::{NSImage, NSImageNameApplicationIcon, NSImageView};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSPoint, NSRect, NSSize};

/// How long the main thread waits, so that the icon is there with the Message where the
/// service answers as usual.
const PATIENCE: Duration = Duration::from_millis(100);
/// The size of an icon in an alert, in points, and in the pixels of a screen with two.
const POINTS: f64 = 64.0;
const PIXELS: f64 = 2.0 * POINTS;

/// The pixels of the icon. An `NSImage` of the service would ask it again when drawn.
struct Bitmap(Retained<CGImage>);

// SAFETY: a CGImage cannot be changed, and its references are counted from any thread.
unsafe impl Send for Bitmap {}

/// The views that wait for the icon, and whether a thread asks for it.
#[derive(Default)]
struct Waiting {
    views: Vec<Weak<NSImageView>>,
    is_asked_for: bool,
}

thread_local! {
    static WAITING: RefCell<Waiting> = RefCell::default();
}

/// Has a view show the icon of the application, or the one that macOS has for a program
/// without a bundle: at once if the service answers soon, later if it takes long, and
/// never if it does not answer.
pub(crate) fn show_application_icon(view: &NSImageView) {
    let ask = WAITING.with_borrow_mut(|waiting| {
        waiting.views.retain(|view| view.load().is_some());
        waiting.views.push(Weak::from(view));
        !std::mem::replace(&mut waiting.is_asked_for, true)
    });
    if !ask {
        return;
    }
    // Without room, so that the icon goes to one of the two: to the thread that waits,
    // or through the loop of the main thread.
    let (answer, answered) = mpsc::sync_channel(0);
    let spawned = std::thread::Builder::new()
        .name("nativane-icon".into())
        .spawn(move || {
            let icon = autoreleasepool(|_| ask_for_icon());
            if let Err(SendError(icon)) = answer.send(icon) {
                super::later(move || show(icon));
            }
        });
    if spawned.is_err() {
        show(None);
    } else if let Ok(icon) = answered.recv_timeout(PATIENCE) {
        show(icon);
    }
}

/// Waits for the service, for good if it does not answer.
fn ask_for_icon() -> Option<Bitmap> {
    // SAFETY: a constant of the system.
    let icon = NSImage::imageNamed(unsafe { NSImageNameApplicationIcon })?;
    let mut area = NSRect::new(NSPoint::ZERO, NSSize::new(PIXELS, PIXELS));
    // SAFETY: the rectangle lives during the call, and there are no hints.
    let pixels = unsafe { icon.CGImageForProposedRect_context_hints(&mut area, None, None) };
    pixels.map(Bitmap)
}

/// On the main thread.
fn show(icon: Option<Bitmap>) {
    let image = icon.map(|Bitmap(pixels)| {
        let size = NSSize::new(POINTS, POINTS);
        NSImage::initWithCGImage_size(NSImage::alloc(), &pixels, size)
    });
    let views = WAITING.with_borrow_mut(|waiting| {
        waiting.is_asked_for = false;
        std::mem::take(&mut waiting.views)
    });
    for view in views.iter().filter_map(Weak::load) {
        view.setImage(image.as_deref());
    }
}
