//! What the keys do with a RadioGroup, and where the focus is among its buttons.

use nativane_core::NodeId;
use objc2::rc::Retained;
use objc2_app_kit::{NSButton, NSControlStateValueOn, NSWindow};

use crate::backend::{Shared, Signal};
use crate::controls::{Native, chosen_radio, focused_radio, radio_target};
use crate::sys::{self, RadioView};

/// Gives the focus of a window to a button of a group, or to nobody where it has
/// none.
pub(crate) fn focus_radio(group: &RadioView, button: Option<Retained<NSButton>>) {
    if let Some(window) = group.window() {
        let button = button
            .as_ref()
            .map(|button| -> &objc2_app_kit::NSResponder { button });
        window.makeFirstResponder(button);
    }
}

impl Shared {
    /// An arrow chooses the option before or behind the one with the focus, and goes
    /// around at the ends, as the radio buttons of GTK and of a browser do. AppKit
    /// does nothing with it. Returns whether the focus is in the group.
    pub fn step_radio(&self, window: &NSWindow, node: NodeId, forward: bool) -> bool {
        let Some(Native::RadioGroup(group)) = self.native(node) else {
            return false;
        };
        let buttons = group.buttons();
        let focus = focused_radio(&group);
        let place = focus.and_then(|focus| {
            let is_focus = |button: &Retained<NSButton>| std::ptr::eq(&**button, &*focus);
            buttons.iter().position(is_focus)
        });
        let Some(place) = place else {
            return false;
        };
        let step = if forward { 1 } else { buttons.len() - 1 };
        let next = buttons[(place + step) % buttons.len()].clone();
        window.makeFirstResponder(Some(&next));
        if chosen_radio(&group) != Some((place + step) % buttons.len()) {
            // As a click does, which AppKit has mark it before it tells.
            next.setState(NSControlStateValueOn);
            if !sys::send_action(&next) {
                self.signal(node, Signal::Change);
            }
        }
        self.show_focus(window);
        true
    }

    /// The groups that had the focus and have got other options: it goes to the
    /// chosen one, or the first.
    pub fn refocus_radios(&self) {
        for node in self.refocused.take() {
            if let Some(Native::RadioGroup(group)) = self.native(node) {
                focus_radio(&group, radio_target(&group));
            }
        }
    }
}
