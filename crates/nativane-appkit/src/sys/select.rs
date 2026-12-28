//! The control of a Select: a button that opens a menu with the options.

use nativane_core::Strings;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::NSPopUpButton;
use objc2_foundation::NSRect;

use super::{Listener, new_item};

/// A button with a menu that tells `listener` of each choice, also of the option that
/// was chosen before.
pub(crate) fn new_select(
    main: MainThreadMarker,
    listener: Option<&Listener>,
) -> Retained<NSPopUpButton> {
    let area = NSRect::ZERO;
    let select = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(main), area, false);
    if let Some(listener) = listener {
        // SAFETY: the method takes the sender. The button does not hold its target,
        // and the backend takes that away from it before it drops the listener.
        unsafe {
            select.setTarget(Some(listener));
            select.setAction(Some(sel!(changed:)));
        }
    }
    select
}

/// Gives a Select its options. What it shows then is not said.
pub(crate) fn fill(select: &NSPopUpButton, options: &Strings) {
    let Some(menu) = select.menu() else {
        return;
    };
    menu.removeAllItems();
    // Not `addItemWithTitle` of the button, which looks through all the others for
    // one with the same title.
    for option in options.iter() {
        menu.addItem(&new_item(select.mtm(), option, None, ""));
    }
}

/// The place of the option that a Select shows, if it shows one.
pub(crate) fn chosen(select: &NSPopUpButton) -> Option<usize> {
    usize::try_from(select.indexOfSelectedItem()).ok()
}

/// Has a Select show an option, or nothing. It tells nobody.
pub(crate) fn choose(select: &NSPopUpButton, option: Option<usize>) {
    if chosen(select) != option {
        let option = option.and_then(|option| isize::try_from(option).ok());
        // AppKit takes -1 for none.
        select.selectItemAtIndex(option.unwrap_or(-1));
    }
}

/// Closes the menu without a choice, if it is open.
pub(crate) fn close_menu(select: &NSPopUpButton) {
    if let Some(menu) = select.menu() {
        menu.cancelTrackingWithoutAnimation();
    }
}
