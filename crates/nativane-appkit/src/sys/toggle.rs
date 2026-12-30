//! The view of a Toggle: its text and, at the right end, the switch of macOS.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSEvent, NSEventModifierFlags, NSSwitch,
    NSTextField, NSView,
};
use objc2_foundation::NSPoint;

use super::classes::guard;
use super::send_action;

/// Switches a switch and has it tell its target, as after a click. Whether it has
/// told anybody.
pub(crate) fn flip(switch: &NSSwitch) -> bool {
    switch.setState(match switch.state() == NSControlStateValueOn {
        true => NSControlStateValueOff,
        false => NSControlStateValueOn,
    });
    send_action(switch)
}

pub(crate) struct Parts {
    label: Retained<NSTextField>,
    switch: Retained<NSSwitch>,
}

define_class!(
    /// What is not the switch in it switches it, as the text of a check box does.
    /// It counts from the top, as the core does.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Parts]
    pub(crate) struct ToggleView;

    impl ToggleView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// The text is not a thing of its own to click on.
        #[unsafe(method_id(hitTest:))]
        fn hit(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: with what this method was called with.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|view| match view.isDescendantOf(&self.ivars().switch) {
                true => view,
                false => Retained::into_super(objc2::Message::retain(self)),
            })
        }

        /// As for a button.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        /// The switch of macOS passes the space bar on, which a check box takes.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let is_taken = guard(|| {
                let held = NSEventModifierFlags::Command
                    | NSEventModifierFlags::Control
                    | NSEventModifierFlags::Option;
                let is_space = !event.modifierFlags().intersects(held)
                    && event
                        .charactersIgnoringModifiers()
                        .is_some_and(|keys| keys.to_string() == " ");
                if is_space && !event.isARepeat() {
                    self.flip_if_enabled();
                }
                is_space
            });
            if !is_taken {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }

        /// Taken, so that the release comes here.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            guard(|| {
                let place = self.convertPoint_fromView(event.locationInWindow(), None);
                if self.mouse_inRect(place, self.bounds()) {
                    self.flip_if_enabled();
                }
            });
        }
    }
);

impl ToggleView {
    /// With a label and a switch that are in no view yet.
    pub fn new(
        main: MainThreadMarker,
        label: Retained<NSTextField>,
        switch: Retained<NSSwitch>,
    ) -> Retained<ToggleView> {
        let this = ToggleView::alloc(main).set_ivars(Parts { label, switch });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<ToggleView> = unsafe { msg_send![super(this), init] };
        this.addSubview(&this.ivars().label);
        this.addSubview(&this.ivars().switch);
        this
    }

    /// What a click on the text does, and the space bar.
    fn flip_if_enabled(&self) {
        if self.switch().isEnabled() {
            flip(self.switch());
        }
    }

    pub fn label(&self) -> &NSTextField {
        &self.ivars().label
    }

    pub fn switch(&self) -> &NSSwitch {
        &self.ivars().switch
    }
}
