//! The text field of a TextInput, and the calls of the editor that it lends from its
//! window while it has the focus.

use std::cell::{Cell, OnceCell};
use std::ops::Range;
use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSTextDidChangeNotification, NSTextField, NSTextFieldCell, NSTextInputClient, NSTextView,
    NSWindow,
};
use objc2_foundation::{NSNotification, NSRange, NSString, NSUInteger, NSUndoManager};

use super::classes::Listener;

/// Whether the caret is at the beginning of the selection. AppKit does not say.
#[derive(Default)]
pub(crate) struct Caret {
    is_first: Cell<bool>,
}

impl Caret {
    /// For a selection that is put back.
    pub fn set_first(&self, is_first: bool) {
        self.is_first.set(is_first);
    }

    pub fn is_first(&self) -> bool {
        self.is_first.get()
    }

    /// The place of the caret in the text.
    pub fn place(&self, editor: &NSTextView) -> usize {
        let selected = selected(editor);
        match self.is_first() {
            true => selected.start,
            false => selected.end,
        }
    }

    /// The selection was another one before. The end that has moved is the caret.
    pub fn follow(&self, old: NSRange, new: NSRange) {
        let (old, new) = (range(old), range(new));
        self.is_first.set(if new.is_empty() {
            false
        } else if new.end == old.end {
            new.start != old.start || self.is_first()
        } else {
            // From behind the place where the selection began to before it.
            new.end == old.start && !old.is_empty()
        });
    }
}

/// What only the field of a TextInput has.
#[derive(Default)]
pub(crate) struct Own {
    /// What the user can take back.
    undo: OnceCell<Retained<NSUndoManager>>,
    caret: Caret,
    /// Whether an input method was composing when that was looked at last.
    was_marked: Cell<bool>,
}

define_class!(
    /// The field of a TextInput.
    // SAFETY: `NSTextField` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSTextField)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Own]
    pub(crate) struct TextField;

    impl TextField {
        #[unsafe(method(cellClass))]
        fn cell_class() -> &'static AnyClass {
            TextCell::class()
        }

        /// The editor asks its delegate, which is the field. Without an answer it is
        /// the one of the window, with what a view of the application can undo.
        #[unsafe(method_id(undoManagerForTextView:))]
        fn undo_manager_for_text_view(&self, _: &NSTextView) -> Option<Retained<NSUndoManager>> {
            Some(self.undo_manager().clone())
        }

        /// The user takes back what `note_undo` has noted, or does that again.
        #[unsafe(method(takeBack:))]
        fn take_back(&self, text: &NSString) {
            super::classes::guard(|| crate::text::replace(self, text));
        }
    }
);

define_class!(
    /// What assistive software sees of the field of a TextInput.
    // SAFETY: `NSTextFieldCell` has no requirements for this method, and there is no
    // `Drop`.
    #[unsafe(super = NSTextFieldCell)]
    #[thread_kind = MainThreadOnly]
    struct TextCell;

    impl TextCell {
        /// Somebody writes a text for the user, as with dictation. AppKit tells of it
        /// only if the field has the focus, and not always then.
        #[unsafe(method(setAccessibilityValue:))]
        fn set_accessibility_value(&self, value: Option<&AnyObject>) {
            // SAFETY: the field has the cell, and lives longer.
            let field = unsafe { self.controlView() };
            let field = field.and_then(|field| field.downcast::<TextField>().ok());
            let text = value.and_then(|value| value.downcast_ref::<NSString>());
            if let (Some(field), Some(text)) = (field, text)
                && field.isEnabled()
            {
                super::classes::guard(|| crate::text::type_in(&field, &text.to_string()));
            }
        }
    }
);

impl TextField {
    pub fn new(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<TextField> {
        let this = TextField::alloc(main).set_ivars(Own::default());
        // SAFETY: the initializer of `NSTextField`.
        let this: Retained<TextField> = unsafe { msg_send![super(this), init] };
        if let Some(listener) = listener {
            // SAFETY: the method takes the sender. The field holds neither of them, and
            // the backend takes them away before it drops the listener.
            unsafe {
                this.setDelegate(Some(ProtocolObject::from_ref(listener)));
                this.setTarget(Some(listener));
                this.setAction(Some(sel!(submitted:)));
            }
        }
        this
    }

    fn undo_manager(&self) -> &Retained<NSUndoManager> {
        let own = &self.ivars().undo;
        own.get_or_init(|| NSUndoManager::new(self.mtm()))
    }

    /// Notes the whole text, before the user replaces it, for Undo to bring it back.
    pub fn note_undo(&self) {
        let old = self.stringValue();
        // SAFETY: the method `takeBack:` of the field takes a string. The manager does
        // not hold its target, the field, which holds the manager.
        unsafe {
            self.undo_manager().registerUndoWithTarget_selector_object(
                self,
                sel!(takeBack:),
                Some(&old),
            );
        }
    }

    /// Has the user take back nothing that was done before.
    pub fn forget_undo(&self) {
        if let Some(undo) = self.ivars().undo.get() {
            undo.removeAllActions();
        }
    }

    pub fn caret(&self) -> &Caret {
        &self.ivars().caret
    }

    /// Whether an input method is composing now or was before.
    pub fn was_marked(&self, is_marked: bool) -> bool {
        self.ivars().was_marked.replace(is_marked) || is_marked
    }

    /// Has the field tell that its text has changed, as it does when its editor has
    /// told it so.
    pub fn tell_change(&self, window: &NSWindow) {
        // SAFETY: the field is one that the window has an editor for.
        let editor = unsafe { window.fieldEditor_forObject(true, Some(self)) };
        // SAFETY: the name and the object are those with which an editor tells of a
        // change.
        let change = unsafe {
            NSNotification::notificationWithName_object(
                NSTextDidChangeNotification,
                editor.as_deref().map(|editor| editor.as_ref()),
            )
        };
        self.textDidChange(&change);
    }
}

fn range(range: NSRange) -> Range<usize> {
    range.location..range.location.saturating_add(range.length)
}

/// The part of the text that an input method composes.
pub(crate) fn marked(editor: &NSTextView) -> Option<Range<usize>> {
    let is_marked = NSTextInputClient::hasMarkedText(editor);
    is_marked.then(|| range(NSTextInputClient::markedRange(editor)))
}

pub(crate) fn selected(editor: &NSTextView) -> Range<usize> {
    range(NSTextInputClient::selectedRange(editor))
}

/// Has an input method forget what it is composing, or what it has written last, which it
/// would replace with the next key.
pub(crate) fn begin_anew(editor: &NSTextView) {
    if let Some(context) = editor.inputContext() {
        context.discardMarkedText();
    }
}

/// Makes what is composed a part of the text, as it is.
pub(crate) fn accept_marked(editor: &NSTextView) {
    begin_anew(editor);
    NSTextInputClient::unmarkText(editor);
}

/// The UTF-16 units of a string. They need not be valid.
pub(crate) fn units(string: &NSString) -> Vec<u16> {
    let length: NSUInteger = string.length();
    let mut units = vec![0_u16; length];
    if let Some(start) = NonNull::new(units.as_mut_ptr()) {
        // SAFETY: there is room for all of them.
        unsafe { string.getCharacters_range(start, NSRange::new(0, length)) };
    }
    units
}
