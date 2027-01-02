//! The classes of the backend, and what AppKit tells them.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Weak;

use objc2::Message as _;
use objc2::rc::{PartialInit, Retained};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegate, NSApplicationTerminateReply,
    NSApplicationWillTerminateNotification, NSButton, NSControl, NSControlTextEditingDelegate,
    NSEvent, NSEventModifierFlags, NSEventType, NSFontSetChangedNotification, NSMenu,
    NSMenuDelegate, NSMenuDidBeginTrackingNotification, NSMenuDidEndTrackingNotification,
    NSMenuItem, NSPreferredScrollerStyleDidChangeNotification, NSTextFieldDelegate,
    NSTextInputClient, NSTextView, NSTextViewDidChangeSelectionNotification, NSView, NSWindow,
    NSWindowDelegate, NSWindowDidBecomeMainNotification,
};
use objc2_foundation::{
    NSArray, NSNotification, NSNotificationCenter, NSRect, NSSize, NSString,
    NSUndoManagerDidRedoChangeNotification, NSUndoManagerDidUndoChangeNotification, NSValue,
};

use super::area::AreaView;
use super::text::TextField;
use super::view::Way;
use super::{Command, Key};
use crate::backend::{Shared, Signal, all_backends};
use crate::menu::Press;
use crate::{event_loop, menu_bar, presence};

thread_local! {
    /// A panic that is on its way around AppKit.
    static PANIC: RefCell<Option<Box<dyn Any + Send>>> = const { RefCell::new(None) };
}

#[cfg(feature = "host-input")]
use super::events::{Given, given};

/// Without the feature nobody gives a window a key.
#[cfg(not(feature = "host-input"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Given {
    No,
    #[allow(dead_code)]
    Plain,
    #[allow(dead_code)]
    Command,
}

#[cfg(not(feature = "host-input"))]
fn given(_: &NSEvent) -> Given {
    Given::No
}

/// The panic that has happened while AppKit called the backend. It must not go
/// through AppKit.
pub(crate) fn take_panic() -> Option<Box<dyn Any + Send>> {
    PANIC.try_with(RefCell::take).ok().flatten()
}

/// Does something for AppKit, and keeps a panic from going any further. After one,
/// nothing more is done until it has been taken.
pub(crate) fn guard<T: Default>(work: impl FnOnce() -> T) -> T {
    // Without the variable, the thread is ending.
    let is_panicking = PANIC.try_with(|panic| panic.borrow().is_some());
    if is_panicking == Ok(false) {
        let panic = match catch_unwind(AssertUnwindSafe(work)) {
            Ok(result) => return result,
            Err(panic) => panic,
        };
        if !event_loop::is_running() {
            return T::default();
        }
        PANIC.set(Some(panic));
    }
    // Again and again, as the first one may only have ended a modal window.
    event_loop::stop();
    T::default()
}

define_class!(
    /// Everything in a window. It counts from the top, as the core does.
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Weak<Shared>]
    struct ContentView;

    impl ContentView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// What a view of the application has no use for.
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            if !self.is_for_menu(event) {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), rightMouseDown: event] }
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if !self.is_for_menu(event) {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), mouseDown: event] }
            }
        }

        /// What a screen reader finds in the window: the groups too, which are no views.
        #[unsafe(method_id(accessibilityChildren))]
        fn accessibility_children(&self) -> Option<Retained<NSArray>> {
            let own = guard(|| {
                let shared = self.ivars().upgrade()?;
                let window = shared.root_of_content(self)?;
                shared.accessible_in_content(window)
            });
            if own.is_some() {
                own
            } else {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), accessibilityChildren] }
            }
        }
    }
);

impl ContentView {
    fn is_for_menu(&self, event: &NSEvent) -> bool {
        guard(|| {
            let found = self.ivars().upgrade().zip(self.window());
            found.is_some_and(|(shared, window)| {
                let root = shared.root_of_content(self);
                root.is_some_and(|root| shared.menu_asked(root, &window, event, true))
            })
        })
    }
}

pub(crate) fn new_content_view(main: MainThreadMarker, listener: &Listener) -> Retained<NSView> {
    let this = ContentView::alloc(main).set_ivars(listener.ivars().clone());
    // SAFETY: the initializer of `NSView`, which the class does not change.
    let view: Retained<ContentView> = unsafe { msg_send![super(this), init] };
    view.into_super()
}

pub(super) struct OfWindow {
    shared: Weak<Shared>,
    /// The key that a view of the application has got, while it may give it on.
    left: Cell<Option<Retained<NSEvent>>>,
    /// Whether a key that a Menu has too is on its way to what has the focus.
    is_kept: Cell<bool>,
}

define_class!(
    /// A Window. AppKit asks it for the next control whenever the user presses Tab.
    // SAFETY: `NSWindow` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSWindow)]
    #[thread_kind = MainThreadOnly]
    #[ivars = OfWindow]
    pub(super) struct TabWindow;

    impl TabWindow {
        #[unsafe(method(selectKeyViewFollowingView:))]
        fn select_key_view_following(&self, view: &NSView) {
            self.order_tab();
            self.move_focus(|| {
                // SAFETY: with what this method was called with.
                let () = unsafe { msg_send![super(self), selectKeyViewFollowingView: view] };
            });
            self.show_focus();
        }

        #[unsafe(method(selectKeyViewPrecedingView:))]
        fn select_key_view_preceding(&self, view: &NSView) {
            self.order_tab();
            self.move_focus(|| {
                // SAFETY: with what this method was called with.
                let () = unsafe { msg_send![super(self), selectKeyViewPrecedingView: view] };
            });
            self.show_focus();
        }

        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            self.asks(|shared| shared.note_click(self, event));
            // A text field keeps the key if nothing is behind it, and what is in view in a
            // List has changed since.
            if guard(|| super::is_tab(event)) {
                self.order_tab();
            }
            let root = self.asks(|shared| shared.node_of(self));
            let asks = |shared: &Shared| {
                root.is_some_and(|root| shared.menu_asked(root, self, event, false))
            };
            if self.asks(asks) {
                return;
            }
            let goes_on = |shared: &Shared| {
                root.is_some_and(|root| shared.tab_from_place(root, self, event))
            };
            if self.asks(goes_on) {
                return;
            }
            let takes = |shared: &Shared| {
                root.is_some_and(|root| shared.is_key_taken(root, self, event))
            };
            if given(event) != Given::No
                && event.r#type() == NSEventType::KeyDown
                && let Some(focus) = self.firstResponder()
            {
                // Past the Menus, and past the bar, which `NSWindow` itself would ask before.
                if !self.asks(takes) {
                    focus.keyDown(event);
                }
                return;
            }
            let press = self.press(event, false);
            if press == Press::Taken || self.asks(takes) {
                return;
            }
            if press == Press::Kept
                && let Some(focus) = self.firstResponder()
            {
                // A view of the application may have no use for it.
                let left = self.is_in_host().then(|| event.retain());
                self.ivars().left.set(left);
                let before = self.ivars().is_kept.replace(true);
                // `NSWindow` itself would ask the bar before.
                focus.keyDown(event);
                self.ivars().is_kept.set(before);
                self.ivars().left.set(None);
                return;
            }
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), sendEvent: event] }
        }

        /// A key with Command, and some others, before the bar gets them. AppKit asks the
        /// window first.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            given(event) == Given::No && self.takes_equivalent(event)
        }

        /// A key that no view has taken.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            // `NSWindow` would ask the bar again.
            if self.is_left_to_menus() || self.ivars().is_kept.get() {
                return;
            }
            // Without Tab, all that it has left is the bar.
            if given(event) == Given::Command || given(event) == Given::Plain && !super::is_tab(event) {
                let is_escape = Key::of(event) == Some(Key::Escape);
                if is_escape && given(event) == Given::Plain {
                    self.asks(|shared| shared.is_escape_taken(self));
                }
                return;
            }
            let is_escape = Key::of(event) == Some(Key::Escape);
            if !(is_escape && self.asks(|shared| shared.is_escape_taken(self))) {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }

        /// The same of a view that takes text, for which the key is a command.
        #[unsafe(method(doCommandBySelector:))]
        fn do_command(&self, command: Sel) {
            if self.is_left_to_menus() {
                return;
            }
            let is_escape = command == sel!(cancelOperation:);
            if !(is_escape && self.asks(|shared| shared.is_escape_taken(self))) {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), doCommandBySelector: command] }
            }
        }
    }
);

define_class!(
    /// The control of a Button, and one in a Message. The key equivalent of a primary one gives it the colour
    /// of a default button, and is not to press it: the core decides on Return.
    // SAFETY: `NSButton` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSButton)]
    #[thread_kind = MainThreadOnly]
    pub(super) struct Button;

    impl Button {
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, _: &NSEvent) -> bool {
            false
        }

        /// It also follows the mouse until that is let go, so nothing is pressed.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let is_astray = guard(|| {
                // It may be in a window of a program.
                let window = self.window()?;
                let mut all = all_backends().into_iter();
                let own = all.find(|shared| shared.has_button(self, &window))?;
                Some(own.is_astray(&window, event))
            });
            let is_astray = is_astray == Some(true);
            if !is_astray {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), mouseDown: event] }
            }
        }
    }
);

impl TabWindow {
    /// A window that is allocated, for its initializer.
    pub fn prepare(main: MainThreadMarker, listener: &Listener) -> PartialInit<TabWindow> {
        TabWindow::alloc(main).set_ivars(OfWindow {
            shared: listener.ivars().clone(),
            left: Cell::new(None),
            is_kept: Cell::new(false),
        })
    }

    fn asks<T: Default>(&self, work: impl FnOnce(&Shared) -> T) -> T {
        guard(|| {
            let shared = self.ivars().shared.upgrade();
            shared.map_or_else(T::default, |shared| work(&shared))
        })
    }

    fn is_in_host(&self) -> bool {
        self.asks(|shared| shared.is_in_host(self))
    }

    fn press(&self, event: &NSEvent, is_left: bool) -> Press {
        self.asks(|shared| shared.press(self, event, is_left))
    }

    /// Whether a key is for a view, for the Menus or for the control with the focus, and so
    /// not for the bar.
    fn takes_equivalent(&self, event: &NSEvent) -> bool {
        // SAFETY: with what the method was called with.
        let own = || -> bool { unsafe { msg_send![super(self), performKeyEquivalent: event] } };
        let is_in_host = self.is_in_host();
        if is_in_host && own() {
            return true;
        }
        // A view gets a key with Command in no other way than this.
        let held = event.modifierFlags();
        let is_left = is_in_host && held.contains(NSEventModifierFlags::Command);
        match self.press(event, is_left) {
            Press::Taken => true,
            Press::Kept => {
                self.sendEvent(event);
                true
            }
            Press::Free => !is_in_host && own(),
        }
    }

    /// Whether the key that a view of the application has given on chooses an item.
    fn is_left_to_menus(&self) -> bool {
        let left = self.ivars().left.take();
        left.is_some_and(|event| self.press(&event, true) == Press::Taken)
    }

    /// Has AppKit do what Tab does. How far a List scrolls for it, the backend decides.
    fn move_focus(&self, work: impl FnOnce()) {
        let lists = self.asks(|shared| {
            let root = shared.node_of(self);
            root.map_or_else(Vec::new, |root| shared.list_positions(root))
        });
        work();
        guard(|| {
            for (view, position) in &lists {
                view.scroll_to(*position);
            }
        });
    }

    /// Tab has moved the focus.
    fn show_focus(&self) {
        guard(|| {
            if let Some(shared) = self.ivars().shared.upgrade() {
                shared.show_focus(self);
            }
        });
    }

    /// The views of the application in NativeHosts come and go without the backend.
    fn order_tab(&self) {
        guard(|| {
            if let Some(shared) = self.ivars().shared.upgrade()
                && let Some(node) = shared.node_of(self)
            {
                shared.order_tab(node);
            }
        });
    }
}

define_class!(
    /// The delegate of the windows of a backend, and the target of its controls.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Weak<Shared>]
    pub(crate) struct Listener;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for Listener {}

    impl Listener {
        #[unsafe(method(clicked:))]
        fn clicked(&self, sender: &NSControl) {
            self.tell(|shared| shared.pressed(sender));
        }

        /// An entry of a menu.
        #[unsafe(method(chosen:))]
        fn chosen(&self, sender: &NSMenuItem) {
            self.tell(|shared| shared.entry_chosen(sender));
        }

        /// Whether an entry can be chosen, in the menu of the application, which AppKit
        /// looks after. It also asks for the options of a Select, which always can.
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            self.tell(|shared| {
                let node = shared.node_of(item);
                node.is_none_or(|node| shared.is_entry_on(node))
            })
        }

        /// Any window of the process has come to the front.
        #[unsafe(method(windowInFront:))]
        fn window_in_front(&self, notification: &NSNotification) {
            let window = notification.object();
            if MainThreadMarker::new().is_some()
                && let Some(window) = window.and_then(|window| window.downcast::<NSWindow>().ok())
            {
                self.tell(|shared| shared.came_to_front(&window));
            }
        }

        /// The button of an option of a RadioGroup, which is in its view.
        #[unsafe(method(optionChosen:))]
        fn option_chosen(&self, sender: &NSButton) {
            // SAFETY: the returned pointer holds the view.
            let group = unsafe { sender.superview() };
            if let Some(group) = group {
                self.tell(|shared| shared.signal_of(&group, Signal::Change));
            }
        }

        /// A tab in the row of Tabs.
        #[unsafe(method(pageChosen:))]
        fn page_chosen(&self, sender: &NSControl) {
            self.tell(|shared| {
                if let Some(tabs) = shared.node_of(sender) {
                    shared.page_chosen(tabs);
                }
            });
        }

        /// The mark of a Checkbox, or the state of a Toggle.
        #[unsafe(method(changed:))]
        fn changed(&self, sender: &NSControl) {
            self.tell(|shared| shared.signal_of(sender, Signal::Change));
        }

        /// What a text field does on Return.
        #[unsafe(method(submitted:))]
        fn submitted(&self, sender: &NSControl) {
            self.tell(|shared| shared.signal_of(sender, Signal::Submit));
        }

        /// Of any text view of the process. A notification comes on the thread of
        /// whoever posts it, and those of the backend are all on the main thread.
        #[unsafe(method(selectionChanged:))]
        fn selection_changed(&self, notification: &NSNotification) {
            if MainThreadMarker::new().is_none() {
                return;
            }
            guard(|| {
                let editor = notification.object();
                let Some(editor) =
                    editor.and_then(|editor| editor.downcast::<NSTextView>().ok())
                else {
                    return;
                };
                let old = notification.userInfo().and_then(|info| {
                    let key = NSString::from_str("NSOldSelectedCharacterRange");
                    info.objectForKey(&key)?.downcast::<NSValue>().ok()
                });
                // SAFETY: AppKit has put a range there.
                let old = old.map(|old| unsafe { old.rangeValue() });
                let new = NSTextInputClient::selectedRange(&*editor);
                if let (Some(area), Some(old)) = (editor.downcast_ref::<AreaView>(), old) {
                    area.caret().follow(old, new);
                }
                if !editor.isFieldEditor() {
                    return;
                }
                // Of the editor of a field, that is the field.
                let field = editor.delegate().and_then(|field| {
                    let field: Retained<AnyObject> = field.into();
                    field.downcast::<TextField>().ok()
                });
                if let (Some(field), Some(old)) = (field, old) {
                    field.caret().follow(old, new);
                    // AppKit does not say that the text is another one when an input
                    // method begins to compose where something was selected.
                    if field.was_marked(super::text::marked(&editor).is_some()) {
                        self.tell(|shared| shared.look_later(&field));
                    }
                }
            });
        }

        /// Something was taken back or done again, of which a text field does not tell.
        /// Of any undo manager of the process, also of one of another thread.
        #[unsafe(method(undone:))]
        fn undone(&self, _: &NSNotification) {
            if MainThreadMarker::new().is_some() {
                self.tell(Shared::look_at_inputs);
            }
        }

        /// The user wants bars that take room, or none, as when a mouse is connected.
        #[unsafe(method(barsChanged:))]
        fn bars_changed(&self, _: &NSNotification) {
            if MainThreadMarker::new().is_some() {
                self.tell(Shared::follow_bars);
            }
        }

        /// Another part of a List is in view.
        #[unsafe(method(listScrolled:))]
        fn list_scrolled(&self, notification: &NSNotification) {
            let clip = notification.object();
            let clip = clip.and_then(|clip| clip.downcast::<NSView>().ok());
            // SAFETY: the returned pointer holds the view.
            let view = clip.and_then(|clip| unsafe { clip.superview() });
            if let Some(view) = view {
                self.tell(|shared| {
                    if let Some(list) = shared.node_of(&view) {
                        shared.list_scrolled(list);
                    }
                });
            }
        }

        /// A notification comes on the thread of whoever posts it.
        #[unsafe(method(fontsChanged:))]
        fn fonts_changed(&self, _: &NSNotification) {
            let argument: Option<&AnyObject> = None;
            // SAFETY: the method takes no argument, and nothing of this object is
            // used before it runs on the main thread.
            let () = unsafe {
                msg_send![
                    self,
                    performSelectorOnMainThread: sel!(measureAgain),
                    withObject: argument,
                    waitUntilDone: false,
                ]
            };
        }

        /// The program ends, and its loop does not go on.
        #[unsafe(method(terminating:))]
        fn terminating(&self, _: &NSNotification) {
            // The backend may end with it, and this with that.
            let _own = self.retain();
            self.tell(Shared::end_as_guest);
        }

        #[unsafe(method(measureAgain))]
        fn measure_again(&self) {
            self.tell(Shared::measure_again);
        }
    }

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSControlTextEditingDelegate for Listener {
        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, notification: &NSNotification) {
            self.tell_field(notification);
        }

        /// What was composed may have become a part of the text with it.
        #[unsafe(method(controlTextDidEndEditing:))]
        fn control_text_did_end_editing(&self, notification: &NSNotification) {
            self.tell_field(notification);
        }

        /// The keys that are no text.
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn control_text_view_do_command(
            &self,
            control: &NSControl,
            _: &NSTextView,
            command: Sel,
        ) -> bool {
            // One line has no pages, so that is for what it is in.
            let pages = [(sel!(scrollPageUp:), -1.0), (sel!(scrollPageDown:), 1.0)];
            let page = pages.iter().find(|(name, _)| *name == command);
            let command = match command {
                _ if command == sel!(insertNewline:) => Some(Command::Return),
                _ if command == sel!(cancelOperation:) => Some(Command::Escape),
                _ => None,
            };
            self.tell(|shared| {
                if let Some((_, count)) = page {
                    shared.scroll_around(control, Way::Page(*count));
                    return true;
                }
                let found = shared.node_of(control).zip(command);
                found.is_some_and(|(node, command)| shared.is_command_taken(node, command))
            })
        }
    }

    // SAFETY: the protocol has no requirements.
    unsafe impl NSTextFieldDelegate for Listener {}

    // SAFETY: the method has the signature of the protocol.
    unsafe impl NSMenuDelegate for Listener {
        /// The user is about to see it.
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.tell(|shared| {
                if let Some(node) = shared.node_of(menu) {
                    shared.enable_menu(node);
                }
            });
        }
    }

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSWindowDelegate for Listener {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, window: &NSWindow) -> bool {
            self.tell(|shared| shared.signal_of(window, Signal::Close));
            false
        }

        #[unsafe(method(windowWillResize:toSize:))]
        fn window_will_resize(&self, window: &NSWindow, size: NSSize) -> NSSize {
            self.tell(|shared| shared.limit(window, size)).unwrap_or(size)
        }

        /// Where the upper edge of a sheet goes: the rectangle is a line in the window.
        #[unsafe(method(window:willPositionSheet:usingRect:))]
        fn window_will_position_sheet(
            &self,
            window: &NSWindow,
            sheet: &NSWindow,
            line: NSRect,
        ) -> NSRect {
            let raised = self.tell(|shared| shared.raise_sheet(window, sheet, line));
            raised.unwrap_or(line)
        }

        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, notification: &NSNotification) {
            self.tell_window(notification, Shared::sized);
        }

        #[unsafe(method(windowDidMiniaturize:))]
        fn window_did_miniaturize(&self, _: &NSNotification) {
            self.tell(|_| menu_bar::update_now());
        }

        #[unsafe(method(windowDidDeminiaturize:))]
        fn window_did_deminiaturize(&self, _: &NSNotification) {
            self.tell(|_| menu_bar::update_now());
        }

        #[unsafe(method(windowDidExitFullScreen:))]
        fn window_did_exit_full_screen(&self, notification: &NSNotification) {
            self.tell_window(notification, Shared::left_full_screen);
        }

        #[unsafe(method(windowDidChangeBackingProperties:))]
        fn window_did_change_backing_properties(&self, notification: &NSNotification) {
            self.tell_window(notification, Shared::rescale);
        }
    }
);

impl Listener {
    pub fn new(main: MainThreadMarker, shared: Weak<Shared>) -> Retained<Listener> {
        let this = Listener::alloc(main).set_ivars(shared);
        // SAFETY: the initializer of `NSObject`.
        let this: Retained<Listener> = unsafe { msg_send![super(this), init] };
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: the method takes a notification. The center forgets an observer
        // that is gone.
        unsafe {
            let name = Some(NSFontSetChangedNotification);
            center.addObserver_selector_name_object(&this, sel!(fontsChanged:), name, None);
            let name = Some(NSTextViewDidChangeSelectionNotification);
            center.addObserver_selector_name_object(&this, sel!(selectionChanged:), name, None);
            let name = Some(NSWindowDidBecomeMainNotification);
            center.addObserver_selector_name_object(&this, sel!(windowInFront:), name, None);
            let name = Some(NSApplicationWillTerminateNotification);
            center.addObserver_selector_name_object(&this, sel!(terminating:), name, None);
            let name = Some(NSPreferredScrollerStyleDidChangeNotification);
            center.addObserver_selector_name_object(&this, sel!(barsChanged:), name, None);
            for name in [
                NSUndoManagerDidUndoChangeNotification,
                NSUndoManagerDidRedoChangeNotification,
            ] {
                center.addObserver_selector_name_object(&this, sel!(undone:), Some(name), None);
            }
        }
        this
    }

    pub fn as_window_delegate(&self) -> &ProtocolObject<dyn NSWindowDelegate> {
        ProtocolObject::from_ref(self)
    }

    pub fn as_menu_delegate(&self) -> &ProtocolObject<dyn NSMenuDelegate> {
        ProtocolObject::from_ref(self)
    }

    /// Tells the backend something, if it is still there.
    fn tell<T: Default>(&self, work: impl FnOnce(&Shared) -> T) -> T {
        guard(|| {
            self.ivars()
                .upgrade()
                .map_or_else(T::default, |shared| work(&shared))
        })
    }

    fn tell_field(&self, notification: &NSNotification) {
        self.tell(|shared| {
            if let Some(field) = notification.object() {
                shared.signal_of(&field, Signal::Change);
            }
        });
    }

    fn tell_window(
        &self,
        notification: &NSNotification,
        work: impl FnOnce(&Shared, nativane_core::NodeId),
    ) {
        self.tell(|shared| {
            let window = notification.object();
            if let Some(node) = window.and_then(|window| shared.node_of(&window)) {
                work(shared, node);
            }
        });
    }
}

thread_local! {
    /// The menu that the user has open, with those in it.
    static OPEN_MENU: RefCell<Option<Retained<NSMenu>>> = const { RefCell::new(None) };
}

#[cfg(feature = "host-input")]
thread_local! {
    /// Whether that one was opened while a widget had the input of [`crate::host_input`].
    static IS_MENU_OF_INPUT: Cell<bool> = const { Cell::new(false) };
}

/// Whether the open menu has come from what was made here, and not from the person.
#[cfg(feature = "host-input")]
pub(crate) fn is_menu_of_input() -> bool {
    IS_MENU_OF_INPUT.get()
}

/// The menu that the user has open.
pub(crate) fn open_menu() -> Option<Retained<NSMenu>> {
    OPEN_MENU.with(|menu| menu.borrow().clone())
}

define_class!(
    /// The delegate of `NSApplication` in a process that has none, and what learns of
    /// its menus in any.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    pub(crate) struct ProcessListener;

    impl ProcessListener {
        #[unsafe(method(menuOpened:))]
        fn menu_opened(&self, notification: &NSNotification) {
            let menu = notification.object().and_then(|menu| menu.downcast().ok());
            OPEN_MENU.set(menu);
            #[cfg(feature = "host-input")]
            IS_MENU_OF_INPUT.set(crate::host_input::is_in_hand());
        }

        #[unsafe(method(menuClosed:))]
        fn menu_closed(&self, _: &NSNotification) {
            OPEN_MENU.set(None);
        }
    }

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for ProcessListener {}

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSApplicationDelegate for ProcessListener {
        #[unsafe(method(applicationShouldTerminate:))]
        fn application_should_terminate(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            // It would end the process.
            if guard(presence::may_terminate) {
                NSApplicationTerminateReply::TerminateNow
            } else {
                NSApplicationTerminateReply::TerminateCancel
            }
        }

        /// Nothing is saved, and without an answer AppKit writes a warning.
        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn application_supports_secure_restorable_state(&self, _: &NSApplication) -> bool {
            true
        }
    }
);

impl ProcessListener {
    pub fn new(main: MainThreadMarker) -> Retained<ProcessListener> {
        let this = ProcessListener::alloc(main).set_ivars(());
        // SAFETY: the initializer of `NSObject`.
        let this: Retained<ProcessListener> = unsafe { msg_send![super(this), init] };
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: the methods take a notification. The center forgets an observer that
        // is gone.
        unsafe {
            let name = Some(NSMenuDidBeginTrackingNotification);
            center.addObserver_selector_name_object(&this, sel!(menuOpened:), name, None);
            let name = Some(NSMenuDidEndTrackingNotification);
            center.addObserver_selector_name_object(&this, sel!(menuClosed:), name, None);
        }
        this
    }
}
