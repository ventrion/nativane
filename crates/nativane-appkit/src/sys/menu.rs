//! The entries of menus, and what does an editing role.

use nativane_core::MenuRole;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSMenu, NSMenuItem, NSScroller,
    NSTextView, NSView, NSWindow,
};

use super::classes::guard;
use super::{Listener, new_item, repeats};
use crate::keys;

/// The entry of a MenuItem, which tells `listener` when it is chosen.
pub(crate) fn new_entry(main: MainThreadMarker, listener: &Listener) -> Retained<NSMenuItem> {
    let item = new_item(main, "", Some(sel!(chosen:)), "");
    // SAFETY: the method takes the sender. The item does not hold its target, and the
    // backend takes that away from it before it drops the listener.
    unsafe { item.setTarget(Some(listener)) };
    item
}

/// The entry of a Menu, and the menu that opens from it, which asks `listener` before that.
pub(crate) fn new_menu_entry(
    main: MainThreadMarker,
    listener: &Listener,
) -> (Retained<NSMenuItem>, Retained<NSMenu>) {
    let menu = NSMenu::new(main);
    // The backend says which entries can be chosen.
    menu.setAutoenablesItems(false);
    // It is not held by the menu either.
    menu.setDelegate(Some(listener.as_menu_delegate()));
    let item = new_item(main, "", None, "");
    item.setSubmenu(Some(&menu));
    (item, menu)
}

/// Whether an event of the mouse asks for a context menu: one of the right button, or of
/// the left one with Ctrl.
pub(crate) fn asks_for_menu(event: &NSEvent) -> bool {
    match event.r#type() {
        NSEventType::RightMouseDown => true,
        NSEventType::LeftMouseDown => {
            let held = event.modifierFlags();
            held.contains(NSEventModifierFlags::Control)
        }
        _ => false,
    }
}

/// Whether an event of the mouse is on a scroll bar.
pub(crate) fn is_on_bar(window: &NSWindow, event: &NSEvent) -> bool {
    let content = window.contentView();
    // SAFETY: the returned pointer holds the view.
    let around = content
        .as_ref()
        .and_then(|view| unsafe { view.superview() });
    let under = content.zip(around).and_then(|(content, around)| {
        // The place is one in the view around it.
        content.hitTest(around.convertPoint_fromView(event.locationInWindow(), None))
    });
    under.is_some_and(|under| under.downcast_ref::<NSScroller>().is_some())
}

/// Opens a menu where the event is, and returns once it is closed.
pub(crate) fn pop_up(menu: &NSMenu, event: &NSEvent, content: &NSView) {
    // The programs of the user have no entries in it.
    menu.setAllowsContextMenuPlugIns(false);
    NSMenu::popUpContextMenu_withEvent_forView(menu, event, content);
}

/// Has an entry, and the menu that opens from it, tell nobody any more.
pub(crate) fn silence_entry(item: &NSMenuItem) {
    // SAFETY: there is no target that could be gone.
    unsafe { item.setTarget(None) };
    if let Some(menu) = item.submenu() {
        menu.setDelegate(None);
    }
}

/// The menu that an entry is in.
pub(crate) fn menu_of(item: &NSMenuItem) -> Option<Retained<NSMenu>> {
    // SAFETY: the returned pointer holds the menu.
    unsafe { item.menu() }
}

/// Has an entry do what it does when it is chosen.
pub(crate) fn choose_entry(main: MainThreadMarker, item: &NSMenuItem) -> bool {
    let app = NSApplication::sharedApplication(main);
    item.action().is_some_and(|action| {
        // SAFETY: with its own action and target, see `new_entry`.
        unsafe { app.sendAction_to_from(action, item.target().as_deref(), Some(item)) }
    })
}

/// The number of the key that AppKit is at, and whether that is held down and repeats.
/// `None` if it is at no key that goes down.
pub(crate) fn key_at_hand(main: MainThreadMarker) -> Option<(u16, bool)> {
    let event = NSApplication::sharedApplication(main).currentEvent()?;
    let is_press = event.r#type() == NSEventType::KeyDown;
    is_press.then(|| (event.keyCode(), repeats(&event) == Some(true)))
}

/// The method that does an editing role, in a text or a table.
pub(crate) fn edit_of(role: MenuRole) -> Option<Sel> {
    match role {
        MenuRole::Undo => Some(sel!(undo:)),
        MenuRole::Redo => Some(sel!(redo:)),
        MenuRole::Cut => Some(sel!(cut:)),
        MenuRole::Copy => Some(sel!(copy:)),
        MenuRole::Paste => Some(sel!(paste:)),
        MenuRole::SelectAll => Some(sel!(selectAll:)),
        MenuRole::None | MenuRole::About | MenuRole::Settings | MenuRole::Quit => None,
    }
}

/// What does this: in a window what has the focus, or something around that. Without a
/// window it is for AppKit to find.
fn editor(
    main: MainThreadMarker,
    window: Option<&NSWindow>,
    edit: Sel,
) -> Option<Retained<AnyObject>> {
    let Some(window) = window else {
        // SAFETY: the returned pointer holds the object.
        return unsafe { NSApplication::sharedApplication(main).targetForAction(edit) };
    };
    // SAFETY: the returned pointers hold the responders.
    let mut chain = std::iter::successors(window.firstResponder(), |next| unsafe {
        next.nextResponder()
    });
    let found = chain.find(|next| next.respondsToSelector(edit));
    found.map(Into::into)
}

/// Whether an editing role could do something now. See [`editor`].
pub(crate) fn can_edit(main: MainThreadMarker, window: Option<&NSWindow>, edit: Sel) -> bool {
    let Some(editor) = editor(main, window, edit) else {
        return false;
    };
    // With an entry that nobody sees, as AppKit gives that for Undo another text.
    let entry = new_item(main, "", Some(edit), "");
    let is_asked = |question: Sel| -> bool {
        // SAFETY: every object has the method.
        unsafe { msg_send![&*editor, respondsToSelector: question] }
    };
    // SAFETY: both methods take an entry, and the object has the one that is called.
    unsafe {
        if is_asked(sel!(validateMenuItem:)) {
            msg_send![&*editor, validateMenuItem: &*entry]
        } else if is_asked(sel!(validateUserInterfaceItem:)) {
            msg_send![&*editor, validateUserInterfaceItem: &*entry]
        } else {
            true
        }
    }
}

/// Does an editing role, for an entry that was chosen. See [`editor`].
pub(crate) fn edit(
    main: MainThreadMarker,
    window: Option<&NSWindow>,
    edit: Sel,
    item: &NSMenuItem,
) -> bool {
    editor(main, window, edit).is_some_and(|editor| {
        let app = NSApplication::sharedApplication(main);
        // SAFETY: the object has the method, which takes the sender.
        unsafe { app.sendAction_to_from(edit, Some(&editor), Some(item)) }
    })
}

/// The editing roles with keys, which work in any text of the process.
const EDITS: [MenuRole; 6] = [
    MenuRole::Undo,
    MenuRole::Redo,
    MenuRole::Cut,
    MenuRole::Copy,
    MenuRole::Paste,
    MenuRole::SelectAll,
];

define_class!(
    /// Does the editing roles in whatever has the focus, also in a panel of macOS.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    struct Editor;

    impl Editor {
        #[unsafe(method(chosen:))]
        fn chosen(&self, item: &NSMenuItem) {
            guard(|| {
                let (main, role) = (self.mtm(), role_with(item));
                if let Some(role) = role.filter(|role| can_edit(main, None, *role)) {
                    edit(main, None, role, item);
                }
            });
        }
    }
);

fn role_with(item: &NSMenuItem) -> Option<Sel> {
    let role = usize::try_from(item.tag()).ok()?;
    edit_of(*EDITS.get(role)?)
}

/// The keys of the editing roles, as a menu that nobody sees. Its entries call a method with
/// the name of that of all entries of the backend: where others with the same key call
/// something else, AppKit takes the key from one of them.
pub(crate) struct EditKeys {
    pub item: Retained<NSMenuItem>,
    /// The entries do not hold it.
    _editor: Retained<Editor>,
}

impl EditKeys {
    pub fn new(main: MainThreadMarker) -> EditKeys {
        // SAFETY: the initializer of `NSObject`.
        let editor: Retained<Editor> =
            unsafe { msg_send![super(Editor::alloc(main).set_ivars(())), init] };
        let menu = NSMenu::new(main);
        // Else AppKit asks for all of them at each key, and for "Paste" that is a question
        // to the clipboard, which is in another process.
        menu.setAutoenablesItems(false);
        for (tag, role) in (0..).zip(EDITS) {
            let entry = new_item(main, "", Some(sel!(chosen:)), "");
            entry.setTag(tag);
            // SAFETY: the object has the method, and lives as long as the entry is shown.
            unsafe { entry.setTarget(Some(&editor)) };
            let (key, held) = keys::equivalent(keys::of_role(role));
            keys::show(&entry, &key, held);
            menu.addItem(&entry);
        }
        let item = new_item(main, "", None, "");
        item.setSubmenu(Some(&menu));
        // AppKit does what is in it all the same.
        item.setHidden(true);
        EditKeys {
            item,
            _editor: editor,
        }
    }
}

/// Whether an input method is composing in what has the focus of a window.
pub(crate) fn is_composing(window: &NSWindow) -> bool {
    let focus = window.firstResponder();
    let text = focus.and_then(|focus| focus.downcast::<NSTextView>().ok());
    text.is_some_and(|text| super::marked(&text).is_some())
}
