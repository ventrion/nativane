//! The slider of a Slider: that of macOS, which is told here what it may show
//! and where its keys move it.

use std::cell::Cell;

use nativane_core::{Scale, SliderMove};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSSlider, NSView};
use objc2_foundation::{NSPoint, NSRect};

use super::classes::{Listener, guard};
use super::send_action;

/// What a slider can show, and what it shows.
pub(crate) struct Shown {
    scale: Cell<Scale>,
    value: Cell<f64>,
    /// Whether the drag has ended, although the user still holds the mouse.
    has_ended: Cell<bool>,
    /// Whether the value that AppKit is told of was asked for, and not dragged.
    is_asked: Cell<bool>,
}

define_class!(
    /// Its value is in the parts of the numbers that AppKit can hold, see
    /// [`Scale::factor`].
    // SAFETY: `NSSlider` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSSlider)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Shown]
    pub(crate) struct SliderView;

    impl SliderView {
        /// What AppKit sends on each move of the knob, also of a screen reader:
        /// only for a value that is allowed and that it did not show.
        #[unsafe(method(sendAction:to:))]
        fn send(&self, action: Option<Sel>, target: Option<&AnyObject>) -> Bool {
            if !guard(|| self.take()) {
                return Bool::YES;
            }
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), sendAction: action, to: target] }
        }

        /// Asked for the view under the mouse, so before each drag. AppKit drags in
        /// another way where `mouseDown:` is not its own.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, place: NSPoint) -> Option<Retained<NSView>> {
            guard(|| {
                let event = NSApplication::sharedApplication(self.mtm()).currentEvent();
                if event.is_some_and(|event| event.r#type() == NSEventType::LeftMouseDown) {
                    self.ivars().has_ended.set(false);
                }
            });
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), hitTest: place] }
        }

        /// The keys are not those of AppKit, which differ from the other
        /// platforms.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let is_taken = guard(|| {
                let held = NSEventModifierFlags::Command
                    | NSEventModifierFlags::Control
                    | NSEventModifierFlags::Option;
                if event.modifierFlags().intersects(held) {
                    return false;
                }
                let keys = event.charactersIgnoringModifiers();
                let key = keys.and_then(|keys| keys.to_string().chars().next());
                // The characters that AppKit has for the keys without one.
                let way = match key {
                    Some('\u{f700}' | '\u{f703}') => SliderMove::Forward,
                    Some('\u{f701}' | '\u{f702}') => SliderMove::Back,
                    Some('\u{f729}') => SliderMove::Start,
                    Some('\u{f72b}') => SliderMove::End,
                    Some('\u{f72c}') => SliderMove::PageForward,
                    Some('\u{f72d}') => SliderMove::PageBack,
                    _ => return false,
                };
                if self.isEnabled() {
                    let shown = self.ivars();
                    self.choose(shown.scale.get().moved(shown.value.get(), way));
                }
                true
            });
            if !is_taken {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }
    }
);

impl SliderView {
    pub fn new(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<SliderView> {
        let this = SliderView::alloc(main).set_ivars(Shown {
            scale: Cell::new(Scale::new(0.0, 100.0, 1.0)),
            value: Cell::new(0.0),
            has_ended: Cell::new(false),
            is_asked: Cell::new(false),
        });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<SliderView> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        // Else a frame that is higher than wide would stand it up.
        this.setVertical(false);
        this.setContinuous(true);
        if let Some(listener) = listener {
            // SAFETY: the method takes the sender. The slider does not hold its
            // target, and the backend takes that away from it before it drops the
            // listener.
            unsafe {
                this.setTarget(Some(listener));
                this.setAction(Some(sel!(changed:)));
            }
        }
        this
    }

    /// What it shows.
    pub fn value(&self) -> f64 {
        self.ivars().value.get()
    }

    /// Has it show `number`, or the nearest that the scale allows, without telling
    /// anybody.
    pub fn show(&self, scale: Scale, number: f64) {
        let shown = self.ivars();
        shown.scale.set(scale);
        shown.value.set(scale.shown(number));
        let factor = scale.factor();
        let (minimum, maximum) = scale.limits();
        self.setMinValue(minimum * factor);
        self.setMaxValue(maximum * factor);
        // What an arrow of a screen reader moves it by.
        self.setAltIncrementValue(scale.arrow() * factor);
        self.setDoubleValue(shown.value.get() * factor);
    }

    /// Ends what the user is dragging, if they are.
    pub fn end_drag(&self) {
        // AppKit drags within its own `mouseDown:`, so only the event tells whether
        // the button is held. What has not begun cannot end.
        let event = NSApplication::sharedApplication(self.mtm()).currentEvent();
        let is_held = event.is_some_and(|event| {
            matches!(
                event.r#type(),
                NSEventType::LeftMouseDown | NSEventType::LeftMouseDragged | NSEventType::Periodic
            )
        });
        if is_held {
            self.ivars().has_ended.set(true);
        }
    }

    /// Has it show `value`, one that is allowed, and tell its target if it showed
    /// another. Whether nothing has failed.
    pub fn choose(&self, value: f64) -> bool {
        self.setDoubleValue(value * self.ivars().scale.get().factor());
        // The event of AppKit can be left from a drag that has ended.
        let before = self.ivars().is_asked.replace(true);
        let is_done = send_action(self);
        self.ivars().is_asked.set(before);
        is_done
    }

    /// Takes what AppKit has put into the slider to an allowed value. Whether
    /// that is another than it showed.
    fn take(&self) -> bool {
        let shown = self.ivars();
        let scale = shown.scale.get();
        // AppKit goes on with a drag whatever happens to the slider meanwhile.
        let event = NSApplication::sharedApplication(self.mtm()).currentEvent();
        let is_dragged = event.is_some_and(|event| {
            matches!(
                event.r#type(),
                NSEventType::LeftMouseDragged | NSEventType::LeftMouseUp
            )
        });
        let is_of_an_ended_drag = shown.has_ended.get() && is_dragged && !shown.is_asked.get();
        let is_operable = !is_of_an_ended_drag
            && self.isEnabled()
            && !self.isHiddenOrHasHiddenAncestor()
            && self.window().is_some();
        let value = if is_operable {
            scale.shown(self.doubleValue() / scale.factor())
        } else {
            shown.value.get()
        };
        self.setDoubleValue(value * scale.factor());
        #[allow(clippy::float_cmp)]
        let is_new = value != shown.value.replace(value);
        is_new
    }
}
