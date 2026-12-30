//! The rating on macOS: a view of AppKit. To define a class is `unsafe`.
#![allow(unsafe_code)]

use std::cell::Cell;

use nativane::NativeHost;
use nativane::appkit::{HostContent, objc2, objc2_app_kit, objc2_foundation};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibilityLayoutChangedNotification, NSAccessibilityPostNotification,
    NSAccessibilitySliderRole, NSAccessibilityValueChangedNotification, NSBezierPath, NSColor,
    NSEvent, NSLineJoinStyle, NSView,
};
use objc2_foundation::{
    NSInsetRect, NSNumber, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};

// snippet: control
/// What the rest of the application has of the control.
#[derive(Clone)]
pub struct Stars(Option<Retained<View>>);

pub struct Own {
    name: Retained<NSString>,
    value: Cell<u32>,
    is_enabled: Cell<bool>,
    on_change: Box<dyn Fn(u32)>,
}

impl Stars {
    /// `on_change` is called when the user has changed the value.
    pub fn new(name: &str, on_change: impl Fn(u32) + 'static) -> Stars {
        // The interface is on the main thread, the only one with views.
        let view = MainThreadMarker::new().map(|main| {
            let view = View::alloc(main).set_ivars(Own {
                name: NSString::from_str(name),
                value: Cell::new(0),
                is_enabled: Cell::new(true),
                on_change: Box::new(on_change),
            });
            // SAFETY: the initializer of `NSView`.
            unsafe { msg_send![super(view), init] }
        });
        Stars(view)
    }

    pub fn put_into(&self, host: NativeHost) {
        if let Some(view) = &self.0 {
            host.content(view);
        }
    }

    /// Shows a value, without a call of `on_change`.
    pub fn show(&self, value: u32) {
        if let Some(view) = &self.0 {
            view.show(value);
        }
    }

    /// AppKit knows no disabled views, so the view has to be told.
    pub fn enable(&self, on: bool) {
        if let Some(view) = &self.0 {
            view.ivars().is_enabled.set(on);
            view.setNeedsDisplay(true);
            // SAFETY: a notification of AppKit about a view.
            unsafe {
                NSAccessibilityPostNotification(view, NSAccessibilityLayoutChangedNotification);
            }
        }
    }
}

define_class!(
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[name = "OwnStars"]
    #[ivars = Own]
    pub struct View;

    // SAFETY: it has no methods that are required.
    unsafe impl NSObjectProtocol for View {}

    impl View {
        /// It counts from the top.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            NSSize::new(136.0, 24.0)
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            self.ivars().is_enabled.get()
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
            let place = self.convertPoint_fromView(event.locationInWindow(), None);
            self.choose((place.x / 28.0) as i64 + 1);
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let now = i64::from(self.ivars().value.get());
            let digit = event.characters().and_then(|keys| keys.to_string().parse().ok());
            match (event.keyCode(), digit) {
                // Left and down, right and up, Home, End.
                (123 | 125, _) => self.choose(now - 1),
                (124 | 126, _) => self.choose(now + 1),
                (115, _) => self.choose(0),
                (119, _) => self.choose(5),
                (_, Some(digit)) => self.choose(digit),
                // Tab and the shortcuts are for others.
                // SAFETY: with what this method was called with.
                _ => unsafe { msg_send![super(self), keyDown: event] },
            }
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            draw(self.ivars().value.get(), self.ivars().is_enabled.get());
        }

        /// AppKit draws the ring around this, while the view has the focus.
        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            let area = self.focusRingMaskBounds();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, 4.0, 4.0).fill();
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            NSInsetRect(self.bounds(), -3.0, -3.0)
        }

        // For VoiceOver.
        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            true
        }

        #[unsafe(method(isAccessibilityEnabled))]
        fn is_accessibility_enabled(&self) -> bool {
            self.ivars().is_enabled.get()
        }

        #[unsafe(method_id(accessibilityRole))]
        fn accessibility_role(&self) -> Option<Retained<NSString>> {
            // SAFETY: a constant of AppKit.
            Some(unsafe { NSAccessibilitySliderRole }.to_owned())
        }

        #[unsafe(method_id(accessibilityLabel))]
        fn accessibility_label(&self) -> Option<Retained<NSString>> {
            Some(self.ivars().name.clone())
        }

        #[unsafe(method_id(accessibilityValue))]
        fn accessibility_value(&self) -> Option<Retained<AnyObject>> {
            Some(NSNumber::new_u32(self.ivars().value.get()).into())
        }

        #[unsafe(method_id(accessibilityValueDescription))]
        fn accessibility_value_description(&self) -> Option<Retained<NSString>> {
            Some(NSString::from_str(&format!("{} of 5", self.ivars().value.get())))
        }

        #[unsafe(method(accessibilityPerformIncrement))]
        fn accessibility_perform_increment(&self) -> bool {
            self.choose(i64::from(self.ivars().value.get()) + 1);
            true
        }

        #[unsafe(method(accessibilityPerformDecrement))]
        fn accessibility_perform_decrement(&self) -> bool {
            self.choose(i64::from(self.ivars().value.get()) - 1);
            true
        }
    }
);

impl View {
    fn show(&self, value: u32) {
        self.ivars().value.set(value);
        self.setNeedsDisplay(true);
        // SAFETY: a notification of AppKit about a view.
        unsafe { NSAccessibilityPostNotification(self, NSAccessibilityValueChangedNotification) };
    }

    /// The user wants this value.
    fn choose(&self, wanted: i64) {
        let wanted = wanted.clamp(0, 5) as u32;
        if self.ivars().is_enabled.get() && wanted != self.ivars().value.get() {
            self.show(wanted);
            (self.ivars().on_change)(wanted);
        }
    }
}
// end: control

// snippet: drawing
/// Draws five stars of 24 by 24, 28 from one to the next, in points: AppKit brings them to
/// the scale of the screen. The colours are those of the window, light or dark, and AppKit
/// draws again when they change.
fn draw(value: u32, is_enabled: bool) {
    match is_enabled {
        true => NSColor::controlAccentColor().set(),
        // Not that of a disabled text: one sees through it, and where a line lies over what
        // it goes around, it would be darker.
        false => NSColor::systemGrayColor().set(),
    }
    for star in 0..5 {
        let path = NSBezierPath::new();
        path.setLineWidth(1.5);
        path.setLineJoinStyle(NSLineJoinStyle::Round);
        for corner in 0..10 {
            // The first one is at the top, and each second one further inside.
            let angle = (f64::from(corner) * 36.0 - 90.0).to_radians();
            let radius = if corner % 2 == 0 { 10.5 } else { 4.8 };
            let x = 28.0 * f64::from(star) + 12.0 + radius * angle.cos();
            let place = NSPoint::new(x, 12.6 + radius * angle.sin());
            match corner {
                0 => path.moveToPoint(place),
                _ => path.lineToPoint(place),
            }
        }
        path.closePath();
        if star < value {
            path.fill();
        }
        path.stroke();
    }
}
// end: drawing
