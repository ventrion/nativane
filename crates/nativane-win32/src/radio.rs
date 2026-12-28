//! What the user and the application do with a RadioGroup: the choice, and where
//! the focus is among its buttons.

use nativane_core::{NodeId, Value};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{BN_CLICKED, BN_KILLFOCUS, BN_SETFOCUS};

use crate::backend::{Shared, Signal};
use crate::sys;

impl Shared {
    /// What a button of a RadioGroup has told. Returns whether that means anything
    /// here.
    pub fn radio_notified(&self, node: NodeId, group: HWND, button: HWND, what: u32) -> bool {
        match what {
            BN_SETFOCUS => sys::set_radio_stop(group, None),
            BN_KILLFOCUS => sys::set_radio_stop(group, Some(button)),
            // Windows sends it too as the button gets the focus.
            BN_CLICKED if !sys::is_focusing_radio() => self.choose_radio(node, group, button),
            BN_CLICKED => {}
            _ => return false,
        }
        true
    }

    /// The user has chosen the option of a button. It is the value from now on, also
    /// for options that come before the core hears of it.
    fn choose_radio(&self, node: NodeId, group: HWND, button: HWND) {
        let place = sys::radios(group).iter().position(|one| *one == button);
        let is_new = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&node) else {
                return;
            };
            // Those that the control has.
            let options = entry.control.as_ref().map(|control| &control.look.options);
            let option = options.zip(place).and_then(|(all, place)| all.get(place));
            let value = option.map(|option| Value::String(option.clone()));
            let is_new = value.is_some() && value != entry.value;
            if is_new {
                entry.value = value;
                entry.is_untold = true;
            }
            is_new
        };
        sys::mark_radios(group, place);
        if is_new {
            self.signal(node, Signal::Change);
        }
    }

    /// Whether the focus of the window of a RadioGroup is in it, also one that it
    /// gets once it has the keyboard again.
    pub fn has_radio_focus(&self, node: NodeId, group: HWND) -> bool {
        let window = Self::top(&self.nodes.borrow(), node);
        let focus = window.and_then(|window| self.focus_in(window));
        focus.is_some_and(|focus| sys::parent(focus) == group)
    }

    /// Moves the focus of a RadioGroup that has it to one of its buttons, or out of
    /// a group that has none.
    pub fn focus_radio(&self, node: NodeId, group: HWND, button: Option<HWND>) {
        let window = Self::top(&self.nodes.borrow(), node);
        let found = window.and_then(|window| Some((window, self.handle(window)?)));
        let Some((window, handle)) = found else {
            return;
        };
        if sys::active_window() != handle {
            self.save_focus(window, button);
        } else if sys::focus() != button.unwrap_or(handle) {
            sys::set_focus(button.unwrap_or(handle));
        }
        sys::set_radio_stop(group, None);
    }
}
