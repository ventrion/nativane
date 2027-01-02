//! The calls of AppKit and Core Foundation that Rust cannot check, behind safe
//! functions that decide nothing. All `unsafe` code of the crate is in this module.
#![allow(unsafe_code)]

mod app_icon;
mod area;
mod classes;
mod clipboard;
mod embedded;
#[cfg(feature = "host-input")]
pub(crate) mod events;
mod files;
mod group;
mod host;
mod image;
mod label;
mod list;
mod menu;
mod radio;
mod run_loop;
mod screen;
mod select;
mod slider;
mod table;
mod tabs;
mod text;
mod toggle;
mod view;

use std::ptr::NonNull;

use nativane_core::WidgetKind;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityGroupRole, NSBackingStoreType, NSBitmapImageFileType,
    NSBitmapImageRep, NSBorderType, NSButton, NSControl, NSEvent, NSEventModifierFlags,
    NSEventType, NSLayoutPriorityRequired, NSMenuItem, NSProgressIndicator, NSScrollView, NSSwitch,
    NSTextField, NSTextView, NSView, NSWindow, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_core_foundation::{
    CFRange, CFString, CFStringTokenizer, CFStringTokenizerTokenType,
    kCFStringTokenizerUnitLineBreak,
};
use objc2_foundation::{NSCopying as _, NSDictionary, NSPoint, NSRect, NSSize, NSString};

pub(crate) use app_icon::show_application_icon;
pub(crate) use area::{AreaFrame, AreaView, area_height};
#[cfg(feature = "host-input")]
pub(crate) use classes::is_menu_of_input;
use classes::{Button, TabWindow};
pub(crate) use classes::{Listener, ProcessListener, new_content_view, open_menu, take_panic};
pub(crate) use clipboard::{Board, Clipboard};
pub(crate) use embedded::{Monitor, Shell, Way as KeyWay, is_hidden, view_under, way_from};
pub(crate) use files::{Panel, Wish};
pub(crate) use group::{Group, put_into_group, tell_gone, told, told_around};
pub(crate) use host::{HostView, class_name, next_in_chain};
pub(crate) use image::{ImageView, Picture, decode};
pub(crate) use label::{new_label, set_font, set_style, set_title};
pub(crate) use list::RowView;
pub(crate) use menu::{
    EditKeys, asks_for_menu, can_edit, choose_entry, edit, edit_of, is_composing, is_on_bar,
    key_at_hand, menu_of, new_entry, new_menu_entry, pop_up, silence_entry,
};
pub(crate) use radio::{RadioView, new_radio};
pub(crate) use run_loop::{
    Alarm, LAST, Observer, TURNS, is_outermost, later, pass_once, post_nothing, stop, wake,
};
pub(crate) use screen::{composed, draw_over, is_drawn_elsewhere};
pub(crate) use select::{choose, chosen, close_menu, fill as fill_menu, new_select};
pub(crate) use slider::SliderView;
pub(crate) use table::{Heading, TableFrame};
pub(crate) use tabs::{PageView, TabLook, TabsView, tabs_insets};
pub(crate) use text::{TextField, accept_marked, begin_anew, marked, selected, units};
pub(crate) use toggle::{ToggleView, flip};
pub(crate) use view::{ScrollingView, Way, bar_size};

/// A window with a title bar and a border to resize it with, or that of a Dialog or a
/// Message, which is to be a sheet. Nobody sees it yet.
pub(crate) fn new_window(
    main: MainThreadMarker,
    listener: &Listener,
    kind: WidgetKind,
) -> Retained<NSWindow> {
    let (border, buttons) = (
        NSWindowStyleMask::Resizable,
        NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable,
    );
    let styles = match kind {
        WidgetKind::Message => NSWindowStyleMask::empty(),
        WidgetKind::Dialog => border,
        _ => border | buttons,
    };
    let styles = NSWindowStyleMask::Titled | styles;
    let area = NSRect::new(NSPoint::ZERO, NSSize::new(200.0, 100.0));
    // SAFETY: it is not released when it closes, which the next call sees to, so
    // that only the owner of the returned pointer releases it.
    let window = unsafe {
        let window: Retained<TabWindow> = msg_send![
            super(TabWindow::prepare(main, listener)),
            initWithContentRect: area,
            styleMask: styles,
            backing: NSBackingStoreType::Buffered,
            defer: true,
        ];
        window.into_super()
    };
    // SAFETY: as above.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setDelegate(Some(listener.as_window_delegate()));
    window
}

/// A button that tells `listener` of each click.
pub(crate) fn new_button(
    main: MainThreadMarker,
    listener: Option<&Listener>,
) -> Retained<NSButton> {
    let target = listener.map(|listener| -> &AnyObject { listener });
    let action = listener.map(|_| sel!(clicked:));
    // SAFETY: the method takes the sender. The button does not hold its target, and
    // the backend takes that away from it before it drops the listener.
    let button: Retained<Button> = unsafe {
        let title = NSString::new();
        msg_send![Button::class(), buttonWithTitle: &*title, target: target, action: action]
    };
    let _ = main;
    button.into_super()
}

/// A button that looks like this one, which AppKit has made. AppKit measures each that it
/// makes, up to twice, and takes four times as long for it.
pub(crate) fn button_like(button: &NSButton) -> Retained<NSButton> {
    // SAFETY: the initializer of `NSButton`, for a class that is one.
    let new: Retained<NSButton> = unsafe {
        let new: Allocated<NSButton> = msg_send![button.class(), alloc];
        msg_send![new, initWithFrame: NSRect::ZERO]
    };
    if let Some(cell) = button.cell() {
        new.setCell(Some(&cell.copy()));
    }
    new
}

/// Has a button tell `listener` of what is done with it: that it is clicked, or that its
/// mark is another one.
pub(crate) fn tell_of(button: &NSButton, listener: &Listener, is_mark: bool) {
    let action = if is_mark {
        sel!(changed:)
    } else {
        sel!(clicked:)
    };
    // SAFETY: as for `new_button`.
    unsafe {
        button.setTarget(Some(listener));
        button.setAction(Some(action));
    }
}

/// Presses a button as Space does.
pub(crate) fn click(button: &NSButton) {
    // SAFETY: the sender may be nil.
    unsafe { button.performClick(None) };
}

/// Takes a sheet from the window that it is over, and off the screen.
pub(crate) fn end_sheet(sheet: &NSWindow, over: Option<&NSWindow>) {
    if let Some(over) = over {
        over.endSheet(sheet);
    }
    sheet.orderOut(None);
}

/// The window that a sheet is over, below all others. `None` for one that is no sheet.
pub(crate) fn under_sheets(sheet: &NSWindow) -> Option<Retained<NSWindow>> {
    std::iter::successors(sheet.sheetParent(), |over| over.sheetParent()).last()
}

/// The keys that a window or a button itself has a use for, without another one that is
/// held with them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Key {
    Return,
    Escape,
    Space,
    /// An arrow key up or down, and whether it leads forward: down.
    Upright(bool),
    /// An arrow key to the side, and whether it leads forward: to the right.
    Sideways(bool),
    /// Home or End, and whether it is End.
    Edge(bool),
}

impl Key {
    pub fn of(event: &NSEvent) -> Option<Key> {
        let held = NSEventModifierFlags::Shift
            | NSEventModifierFlags::Control
            | NSEventModifierFlags::Option
            | NSEventModifierFlags::Command;
        if event.r#type() != NSEventType::KeyDown || event.modifierFlags().intersects(held) {
            return None;
        }
        match event.charactersIgnoringModifiers()?.to_string().as_str() {
            // And that of the number pad.
            "\r" | "\u{3}" => Some(Key::Return),
            "\u{1b}" => Some(Key::Escape),
            " " => Some(Key::Space),
            "\u{f700}" => Some(Key::Upright(false)),
            "\u{f701}" => Some(Key::Upright(true)),
            "\u{f702}" => Some(Key::Sideways(false)),
            "\u{f703}" => Some(Key::Sideways(true)),
            "\u{f729}" => Some(Key::Edge(false)),
            "\u{f72b}" => Some(Key::Edge(true)),
            _ => None,
        }
    }
}

/// The character of a key without Command, Control and Option.
fn character(event: &NSEvent) -> Option<char> {
    // AppKit refuses the question for other events.
    if event.r#type() != NSEventType::KeyDown {
        return None;
    }
    event
        .charactersIgnoringModifiers()?
        .to_string()
        .chars()
        .next()
}

/// Whether an event is of Tab that goes down, with whatever is held.
pub(crate) fn is_tab(event: &NSEvent) -> bool {
    // The other is that with Shift.
    matches!(character(event), Some('\t' | '\u{19}'))
}

/// Whether a key is Tab, which then moves the focus from this view, also where AppKit would
/// do something else with it.
pub(crate) fn go_with_tab(view: &NSView, event: &NSEvent) -> bool {
    let held = NSEventModifierFlags::Command
        | NSEventModifierFlags::Control
        | NSEventModifierFlags::Option;
    let Some(window) = view.window() else {
        return false;
    };
    match character(event) {
        _ if event.modifierFlags().intersects(held) => return false,
        Some('\t') => window.selectKeyViewFollowingView(view),
        // With Shift.
        Some('\u{19}') => window.selectKeyViewPrecedingView(view),
        _ => return false,
    }
    true
}

/// What a text field is asked to do for a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Command {
    Return,
    Escape,
}

/// Whether an event is of a key that goes down, and then whether that is one that is held
/// down and repeats.
pub(crate) fn repeats(event: &NSEvent) -> Option<bool> {
    // AppKit refuses the question for other events.
    (event.r#type() == NSEventType::KeyDown).then(|| event.isARepeat())
}

/// Which one in a row of clicks an event of the left button is, if it goes down.
pub(crate) fn clicks(event: &NSEvent) -> Option<isize> {
    // AppKit refuses the question for other events.
    (event.r#type() == NSEventType::LeftMouseDown).then(|| event.clickCount())
}

/// A text that the user can only read, and scrolls.
pub(crate) fn new_long_text(main: MainThreadMarker) -> Retained<NSScrollView> {
    let view = NSTextView::scrollableTextView(main);
    view.setBorderType(NSBorderType::LineBorder);
    if let Some(text) = text_in(&view) {
        text.setEditable(false);
        text.setRichText(false);
    }
    view
}

/// The view with the text in that.
pub(crate) fn text_in(view: &Retained<NSScrollView>) -> Option<Retained<NSTextView>> {
    view.documentView()?.downcast().ok()
}

/// Puts a view right in front of one that is there, and so after it for a screen reader.
pub(crate) fn add_after(content: &NSView, view: &NSView, there: &NSView) {
    content.addSubview_positioned_relativeTo(view, NSWindowOrderingMode::Above, Some(there));
}

/// A check box, which tells nobody yet.
pub(crate) fn new_checkbox(main: MainThreadMarker) -> Retained<NSButton> {
    // SAFETY: there is no target.
    unsafe { NSButton::checkboxWithTitle_target_action(&NSString::new(), None, None, main) }
}

/// A switch that tells `listener` of each change of its state.
pub(crate) fn new_switch(
    main: MainThreadMarker,
    listener: Option<&Listener>,
) -> Retained<NSSwitch> {
    let switch = NSSwitch::new(main);
    if let Some(listener) = listener {
        // SAFETY: the method takes the sender. The switch does not hold its target,
        // and the backend takes that away from it before it drops the listener.
        unsafe {
            switch.setTarget(Some(listener));
            switch.setAction(Some(sel!(changed:)));
        }
    }
    switch
}

/// Starts or stops what moves in an indeterminate bar.
pub(crate) fn animate(bar: &NSProgressIndicator, runs: bool) {
    // SAFETY: the sender may be nil.
    unsafe {
        match runs {
            true => bar.startAnimation(None),
            false => bar.stopAnimation(None),
        }
    }
}

/// Has a control tell nobody any more.
pub(crate) fn silence(control: &NSControl) {
    // SAFETY: there is no target that could be gone.
    unsafe { control.setTarget(None) };
    if let Some(field) = control.downcast_ref::<NSTextField>() {
        // SAFETY: as above.
        unsafe { field.setDelegate(None) };
    }
}

/// Whether a view takes the focus when it is offered it.
pub(crate) fn takes_focus(view: &NSView) -> bool {
    let is_label = view
        .downcast_ref::<NSTextField>()
        .is_some_and(|field| !field.isEditable() && !field.isSelectable());
    view.acceptsFirstResponder() && !view.isHiddenOrHasHiddenAncestor() && !is_label
}

/// Makes a view a group for a screen reader, or nothing that it tells of. What is in
/// the view it tells of in any case.
pub(crate) fn make_group(view: &NSView, is_group: bool) {
    view.setAccessibilityElement(is_group);
    // SAFETY: a constant of the system.
    let role = unsafe { NSAccessibilityGroupRole };
    view.setAccessibilityRole(is_group.then_some(role));
}

/// Has a view that is laid out with constraints fill the one around it. AppKit does
/// not leave it the frame that it is given.
pub(crate) fn pin(view: &NSView, around: &NSView) {
    let sides = [
        view.leftAnchor()
            .constraintEqualToAnchor(&around.leftAnchor()),
        view.topAnchor()
            .constraintEqualToAnchor(&around.topAnchor()),
        view.rightAnchor()
            .constraintEqualToAnchor(&around.rightAnchor()),
        view.bottomAnchor()
            .constraintEqualToAnchor(&around.bottomAnchor()),
    ];
    for (index, side) in sides.into_iter().enumerate() {
        // Its own limits go before the last two, so that it sticks out if they need
        // more, instead of a warning of AppKit.
        if index > 1 {
            side.setPriority(NSLayoutPriorityRequired - 1.0);
        }
        side.setActive(true);
    }
}

/// The height that a view needs at a width, by its constraints.
pub(crate) fn fitting_height(view: &NSView, width: f64) -> f64 {
    let limit = view.widthAnchor().constraintEqualToConstant(width);
    limit.setPriority(NSLayoutPriorityRequired - 1.0);
    limit.setActive(true);
    let height = view.fittingSize().height;
    limit.setActive(false);
    height
}

/// Has a control do what it does after a click.
pub(crate) fn send_action(control: &NSControl) -> bool {
    // SAFETY: with its own action and target, see `new_button`.
    unsafe { control.sendAction_to(control.action(), control.target().as_deref()) }
}

/// Says which view gets the focus after this one with Tab.
pub(crate) fn chain(view: &NSView, next: Option<&NSView>) {
    // SAFETY: AppKit does not hold `next`. Both are in the same window, or `next` is
    // `None`: the backend chains the controls of a window anew when one of them
    // leaves it, before it is released.
    unsafe { view.setNextKeyView(next) };
}

/// The part of the window around its content view, with the background.
pub(crate) fn around(content: &NSView) -> Option<Retained<NSView>> {
    // SAFETY: the returned pointer holds the view, and the window lives longer.
    unsafe { content.superview() }
}

/// An item of a menu that sends its action to whoever takes it.
pub(crate) fn new_item(
    main: MainThreadMarker,
    title: &str,
    action: Option<objc2::runtime::Sel>,
    key: &str,
) -> Retained<NSMenuItem> {
    let (title, key) = (NSString::from_str(title), NSString::from_str(key));
    // SAFETY: the actions given are methods that take the sender.
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(main),
            &title,
            action,
            &key,
        )
    }
}

/// A picture as a PNG file.
pub(crate) fn png(picture: &NSBitmapImageRep) -> Option<Vec<u8>> {
    let none = NSDictionary::new();
    // SAFETY: there are no properties of a wrong type.
    let data =
        unsafe { picture.representationUsingType_properties(NSBitmapImageFileType::PNG, &none) };
    Some(data?.to_vec())
}

/// The parts of a text between which a line may end by the rules of Unicode, without
/// the spaces at their ends.
pub(crate) fn unbreakable(text: &str) -> Vec<String> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let string = CFString::from_str(text);
    let all = CFRange {
        location: 0,
        length: string.length(),
    };
    // SAFETY: the range is that of the string.
    let tokens = unsafe {
        CFStringTokenizer::new(
            None,
            Some(&string),
            all,
            kCFStringTokenizerUnitLineBreak,
            None,
        )
    };
    let Some(tokens) = tokens else {
        return vec![text.to_owned()];
    };
    let mut parts = Vec::new();
    while tokens.advance_to_next_token() != CFStringTokenizerTokenType::None {
        let range = tokens.current_token_range();
        let start = usize::try_from(range.location).unwrap_or(0);
        let length = usize::try_from(range.length).unwrap_or(0);
        let part = units.get(start..start + length).unwrap_or_default();
        let part = String::from_utf16_lossy(part);
        let is_space =
            |c: char| c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}');
        parts.push(part.trim_end_matches(is_space).to_owned());
    }
    parts
}

pub(crate) fn retain_window(window: &NSWindow) -> Retained<NSWindow> {
    use objc2::Message as _;
    window.retain()
}

/// The object as a number, to find it again.
pub(crate) fn number(object: &AnyObject) -> usize {
    NonNull::from(object).addr().get()
}
