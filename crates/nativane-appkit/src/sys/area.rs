//! The views of a TextArea: a text view of its own, and the one around it that scrolls.

use std::cell::{Cell, OnceCell};
use std::rc::Weak;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBezierPath, NSBorderType, NSClipView, NSColor, NSControlSize,
    NSEvent, NSFocusRingType, NSFont, NSLayoutManager, NSMutableParagraphStyle, NSPasteboard,
    NSPasteboardType, NSPasteboardTypeString, NSResponder, NSScrollView, NSScroller,
    NSStandardKeyBindingResponding as _, NSTextAlignment, NSTextContainer, NSTextDelegate,
    NSTextInputTraitType, NSTextView, NSTextViewDelegate, NSWritingDirection,
};
use objc2_foundation::{
    NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSString, NSUndoManager,
};

use super::classes::{Listener, guard};
use super::text::{Caret, marked};
use super::view::Fingers;
use crate::backend::{Shared, Signal};

/// Between the border and the text above and below it. Beside it AppKit has 5.
const MARGIN: f64 = 3.0;

/// Longer than any line and any text.
const ENDLESS: f64 = 1e7;

/// The height by nature, in lines.
const LINES: f64 = 4.0;

/// What AppKit asks for as it pastes a text, up to macOS 26: the name that this kind had
/// before it got the one of `NSPasteboardTypeString`.
const OLD_TEXT: &str = "NSStringPboardType";

const BORDER: NSBorderType = NSBorderType::BezelBorder;

/// What only the text view of a TextArea has.
pub(crate) struct Own {
    shared: Weak<Shared>,
    /// What the user can take back. Without one of its own it is that of the window.
    undo: OnceCell<Retained<NSUndoManager>>,
    caret: Caret,
    /// Whether an input method shows what it composes just now.
    is_marking: Cell<bool>,
}

define_class!(
    /// The text of a TextArea.
    // SAFETY: `NSTextView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSTextView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Own]
    pub(crate) struct AreaView;

    impl AreaView {
        /// The user has changed the text.
        #[unsafe(method(didChangeText))]
        fn did_change_text(&self) {
            // SAFETY: with what this method was called with.
            let () = unsafe { msg_send![super(self), didChangeText] };
            self.tell_change();
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(&self, text: &AnyObject, selected: NSRange, replaced: NSRange) {
            let before = self.ivars().is_marking.replace(true);
            // SAFETY: with what this method was called with.
            let () = unsafe {
                msg_send![
                    super(self),
                    setMarkedText: text,
                    selectedRange: selected,
                    replacementRange: replaced,
                ]
            };
            self.ivars().is_marking.set(before);
            // It may have taken the place of what was selected.
            self.tell_change();
        }

        /// What was composed is a part of the text now.
        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            // SAFETY: with what this method was called with.
            let () = unsafe { msg_send![super(self), unmarkText] };
            self.tell_change();
        }

        /// What is composed belongs to the text once the user or the application goes
        /// elsewhere. AppKit does that for a field of one line alone.
        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            guard(|| {
                if marked(self).is_some() {
                    super::text::accept_marked(self);
                }
            });
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), resignFirstResponder] }
        }

        /// AppKit would insert another character with Control or Option.
        #[unsafe(method(insertLineBreak:))]
        fn insert_line_break(&self, _: Option<&AnyObject>) {
            self.begin_line();
        }

        #[unsafe(method(insertNewlineIgnoringFieldEditor:))]
        fn insert_newline_in_any(&self, _: Option<&AnyObject>) {
            self.begin_line();
        }

        #[unsafe(method(insertParagraphSeparator:))]
        fn insert_paragraph_separator(&self, _: Option<&AnyObject>) {
            self.begin_line();
        }

        #[unsafe(method(insertContainerBreak:))]
        fn insert_container_break(&self, _: Option<&AnyObject>) {
            self.begin_line();
        }

        /// Tab leaves the text, as everywhere.
        #[unsafe(method(insertTab:))]
        fn insert_tab(&self, _: Option<&AnyObject>) {
            if let Some(window) = self.window() {
                window.selectKeyViewFollowingView(self);
            }
        }

        #[unsafe(method(insertBacktab:))]
        fn insert_backtab(&self, _: Option<&AnyObject>) {
            if let Some(window) = self.window() {
                window.selectKeyViewPrecedingView(self);
            }
        }

        /// Option and Tab. Nobody can type a tab character.
        #[unsafe(method(insertTabIgnoringFieldEditor:))]
        fn insert_tab_in_any(&self, _: Option<&AnyObject>) {}

        /// Escape is for the Dialog. AppKit would show words that begin like this one.
        #[unsafe(method(cancelOperation:))]
        fn cancel_operation(&self, _: Option<&AnyObject>) {
            // SAFETY: the view around this one lives longer than the call.
            if let Some(next) = unsafe { self.nextResponder() } {
                // SAFETY: the action takes the sender.
                unsafe { next.doCommandBySelector(sel!(cancelOperation:)) };
            }
        }

        /// A paste, or a text that is dropped. The core would send one with other line
        /// breaks back, and with that the user could not take the paste back.
        #[unsafe(method(readSelectionFromPasteboard:type:))]
        fn read_selection(&self, board: &NSPasteboard, kind: &NSPasteboardType) -> bool {
            // SAFETY: a constant of the system.
            let is_text = kind.isEqualToString(unsafe { NSPasteboardTypeString })
                || kind.to_string() == OLD_TEXT;
            let text = is_text.then(|| board.stringForType(kind)).flatten();
            let text = text.map(|text| text.to_string());
            if let Some(text) = text.filter(|text| text.contains('\r')) {
                guard(|| crate::text::insert(self, &crate::text::with_line_feeds(&text)));
                true
            } else {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), readSelectionFromPasteboard: board, type: kind] }
            }
        }

        /// Somebody writes a text for the user, as with dictation.
        #[unsafe(method(setAccessibilityValue:))]
        fn set_accessibility_value(&self, value: Option<&AnyObject>) {
            let text = value.and_then(|value| value.downcast_ref::<NSString>());
            if let Some(text) = text.filter(|_| self.isEditable()) {
                guard(|| crate::text::type_in_area(self, &text.to_string()));
            }
        }

        /// The ring of the focus is drawn around this, and is to be in view.
        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            super::view::ring(self)
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            NSBezierPath::fillRect(super::view::ring(self));
        }
    }

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for AreaView {}

    // SAFETY: as above.
    unsafe impl NSTextDelegate for AreaView {}

    // SAFETY: the method has the signature of the protocol.
    unsafe impl NSTextViewDelegate for AreaView {
        /// AppKit asks nobody else for it as the user chooses Undo.
        #[unsafe(method_id(undoManagerForTextView:))]
        fn undo_manager_for_text_view(&self, _: &NSTextView) -> Option<Retained<NSUndoManager>> {
            let own = &self.ivars().undo;
            Some(own.get_or_init(|| NSUndoManager::new(self.mtm())).clone())
        }
    }
);

impl AreaView {
    fn new(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<AreaView> {
        let shared = listener.map_or_else(Weak::new, |listener| listener.ivars().clone());
        let this = AreaView::alloc(main).set_ivars(Own {
            shared,
            undo: OnceCell::new(),
            caret: Caret::default(),
            is_marking: Cell::new(false),
        });
        // SAFETY: the initializer of `NSTextView`.
        let this: Retained<AreaView> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        // The first question for it has AppKit lay out the text with it. The other way of
        // newer versions guesses the height of what was not in view yet, and the text would
        // not stay where it is.
        let _ = this.manager();
        // It does not hold its delegate.
        this.setDelegate(Some(ProtocolObject::from_ref(&*this)));
        this.setRichText(false);
        this.setImportsGraphics(false);
        this.setUsesFontPanel(false);
        this.setUsesRuler(false);
        this.setAllowsUndo(true);
        this.change_nothing_by_itself();
        this.setTextContainerInset(NSSize::new(0.0, MARGIN));
        this.setFocusRingType(NSFocusRingType::Exterior);
        this.setBackgroundColor(&NSColor::textBackgroundColor());
        // Neither the locale nor the text decides on the direction.
        let style = NSMutableParagraphStyle::new();
        style.setAlignment(NSTextAlignment::Left);
        style.setBaseWritingDirection(NSWritingDirection::LeftToRight);
        this.setDefaultParagraphStyle(Some(&style));
        this.setBaseWritingDirection(NSWritingDirection::LeftToRight);
        this.setAlignment(NSTextAlignment::Left);
        this.setFont(Some(&font()));
        this.set_enabled(true);
        this.setVerticallyResizable(true);
        this.setMaxSize(NSSize::new(ENDLESS, ENDLESS));
        this
    }

    /// What AppKit would make of a text while it is typed is not what the user has typed.
    fn change_nothing_by_itself(&self) {
        self.setAutomaticQuoteSubstitutionEnabled(false);
        self.setAutomaticDashSubstitutionEnabled(false);
        self.setAutomaticTextReplacementEnabled(false);
        self.setAutomaticSpellingCorrectionEnabled(false);
        self.setAutomaticLinkDetectionEnabled(false);
        self.setAutomaticDataDetectionEnabled(false);
        self.setAutomaticTextCompletionEnabled(false);
        self.setSmartInsertDeleteEnabled(false);
        // From macOS 14 and 15 on.
        if self.respondsToSelector(sel!(setInlinePredictionType:)) {
            self.setInlinePredictionType(NSTextInputTraitType::No);
        }
        if self.respondsToSelector(sel!(setMathExpressionCompletionType:)) {
            self.setMathExpressionCompletionType(NSTextInputTraitType::No);
        }
    }

    fn begin_line(&self) {
        // SAFETY: the sender may be nil.
        unsafe { self.insertNewline(None) };
    }

    /// The text may be another one. What an input method composes is marked only after it
    /// was put in, so with that the backend looks later.
    fn tell_change(&self) {
        guard(|| {
            if let Some(shared) = self.ivars().shared.upgrade() {
                if self.ivars().is_marking.get() || marked(self).is_some() {
                    shared.look_later(self);
                } else {
                    shared.signal_of(self, Signal::Change);
                }
            }
        });
    }

    pub fn caret(&self) -> &Caret {
        &self.ivars().caret
    }

    pub fn set_enabled(&self, is_enabled: bool) {
        self.setEditable(is_enabled);
        self.setSelectable(is_enabled);
        self.setTextColor(Some(&*match is_enabled {
            true => NSColor::textColor(),
            false => NSColor::disabledControlTextColor(),
        }));
    }

    /// Has the user take back nothing that was done before.
    pub fn forget_undo(&self) {
        self.breakUndoCoalescing();
        if let Some(undo) = self.ivars().undo.get() {
            undo.removeAllActions();
        }
    }

    /// Replaces a part of the text, which the user has not done.
    pub fn put(&self, range: NSRange, text: &str) {
        // SAFETY: the storage is that of this view, and is used within this call alone.
        let storage = unsafe { self.textStorage() };
        if let Some(storage) = storage {
            storage.beginEditing();
            storage.replaceCharactersInRange_withString(range, &NSString::from_str(text));
            storage.endEditing();
        }
    }

    fn manager(&self) -> Option<Retained<NSLayoutManager>> {
        // SAFETY: the manager is that of this view, and is used on the main thread.
        unsafe { self.layoutManager() }
    }

    fn container(&self) -> Option<Retained<NSTextContainer>> {
        // SAFETY: as above.
        unsafe { self.textContainer() }
    }

    /// The first line in view: the place of its first character, and how far the view
    /// begins below the top of it.
    pub fn first_line(&self) -> (usize, f64) {
        let (Some(manager), Some(container), Some(frame)) =
            (self.manager(), self.container(), self.frame_around())
        else {
            return (0, 0.0);
        };
        // Where its own view has it. What the views around that one cut off is another thing.
        let top = frame.contentView().bounds().origin.y - self.textContainerOrigin().y;
        if manager.numberOfGlyphs() == 0 {
            return (0, top);
        }
        let place = NSPoint::new(0.0, top.max(0.0));
        // SAFETY: there is no place for what may be nil.
        let glyph = unsafe {
            manager.glyphIndexForPoint_inTextContainer_fractionOfDistanceThroughGlyph(
                place,
                &container,
                std::ptr::null_mut(),
            )
        };
        let mut line = NSRange::new(0, 0);
        // SAFETY: the glyph is one that there is, and the range is there to write into.
        let area =
            unsafe { manager.lineFragmentRectForGlyphAtIndex_effectiveRange(glyph, &mut line) };
        let first = manager.characterIndexForGlyphAtIndex(line.location);
        (first, top - area.origin.y)
    }

    /// Scrolls so that the line with this character is the first in view, and the view
    /// begins so far below the top of it, as far as the text goes.
    pub fn show_first(&self, character: usize, below: f64) {
        let (Some(manager), Some(container)) = (self.manager(), self.container()) else {
            return;
        };
        manager.ensureLayoutForTextContainer(&container);
        self.sizeToFit();
        let glyph = match character < self.string().length() {
            true => manager.glyphIndexForCharacterAtIndex(character),
            false => usize::MAX,
        };
        let line = if glyph < manager.numberOfGlyphs() {
            // SAFETY: the glyph is one that there is, and the range may be nil.
            unsafe {
                manager.lineFragmentRectForGlyphAtIndex_effectiveRange(glyph, std::ptr::null_mut())
            }
        } else {
            // The empty one behind the last line break.
            manager.extraLineFragmentRect()
        };
        let top = line.origin.y + below + self.textContainerOrigin().y;
        if let Some(frame) = self.frame_around() {
            let clip = frame.contentView();
            frame.scroll_to(NSPoint::new(clip.bounds().origin.x, top));
        }
    }

    fn frame_around(&self) -> Option<Retained<AreaFrame>> {
        self.enclosingScrollView()?.downcast().ok()
    }
}

/// What the view that scrolls the text has.
pub(crate) struct Around {
    area: Retained<AreaView>,
    fingers: Fingers,
}

define_class!(
    /// The view of a TextArea.
    // SAFETY: `NSScrollView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSScrollView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Around]
    pub(crate) struct AreaFrame;

    impl AreaFrame {
        /// AppKit scrolls beside the main thread's work also with the method below.
        #[unsafe(method(isCompatibleWithResponsiveScrolling))]
        fn is_compatible() -> bool {
            true
        }

        /// `NSScrollView` keeps every event, also with nothing to scroll.
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            if guard(|| self.ivars().fingers.pass_on(event, self.last())) {
                // SAFETY: the view around this one lives longer than the call.
                if let Some(next) = unsafe { self.nextResponder() } {
                    next.scrollWheel(event);
                }
                return;
            }
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), scrollWheel: event] }
        }

        /// Another part of the text is in view, or the view has another size, as when a bar
        /// comes or goes. The ring of the focus lies around what is in view.
        #[unsafe(method(reflectScrolledClipView:))]
        fn reflect_scrolled(&self, clip: &NSClipView) {
            // SAFETY: with what this method was called with.
            let () = unsafe { msg_send![super(self), reflectScrolledClipView: clip] };
            let area = &self.ivars().area;
            // The text is to be at least as large as this view. When that gets another size,
            // AppKit sets a minimum size of its own, which may be lower.
            let size = self.contentSize();
            if area.minSize() != size {
                area.setMinSize(size);
                area.sizeToFit();
            }
            let focus = area.window().and_then(|window| window.firstResponder());
            let own: &NSResponder = area;
            if focus.is_some_and(|focus| std::ptr::eq(&*focus, own)) {
                area.noteFocusRingMaskChanged();
            }
        }
    }
);

impl AreaFrame {
    pub fn new(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<AreaFrame> {
        let area = AreaView::new(main, listener);
        let this = AreaFrame::alloc(main).set_ivars(Around {
            area: area.clone(),
            fingers: Fingers::default(),
        });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<AreaFrame> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setBorderType(BORDER);
        this.setHasVerticalScroller(true);
        this.setAutohidesScrollers(true);
        this.setDocumentView(Some(&area));
        this.set_wrap(true);
        this.follow_style();
        this
    }

    pub fn area(&self) -> &AreaView {
        &self.ivars().area
    }

    /// Takes over whether the user wants bars that take room.
    pub fn follow_style(&self) {
        self.setScrollerStyle(NSScroller::preferredScrollerStyle(self.mtm()));
        self.fill();
    }

    /// Breaks the lines at the width, or has the text scroll sideways.
    pub fn set_wrap(&self, wraps: bool) {
        let area = self.area();
        let first = area.first_line();
        self.setHasHorizontalScroller(!wraps);
        area.setHorizontallyResizable(!wraps);
        area.setAutoresizingMask(match wraps {
            true => NSAutoresizingMaskOptions::ViewWidthSizable,
            false => NSAutoresizingMaskOptions::ViewNotSizable,
        });
        if let Some(container) = area.container() {
            container.setWidthTracksTextView(wraps);
            if !wraps {
                container.setSize(NSSize::new(ENDLESS, ENDLESS));
            }
        }
        self.fill();
        if wraps {
            area.setFrameSize(NSSize::new(
                self.contentSize().width,
                area.frame().size.height,
            ));
            self.scroll_to(NSPoint::new(0.0, self.contentView().bounds().origin.y));
        }
        area.show_first(first.0, first.1);
    }

    /// Has the view with the text fill this one, where the user clicks to write.
    pub fn fill(&self) {
        self.tile();
        self.area().setMinSize(self.contentSize());
        self.area().sizeToFit();
    }

    /// How far it can be scrolled.
    fn last(&self) -> NSPoint {
        let (all, page) = (self.area().frame().size, self.contentView().bounds().size);
        NSPoint::new(
            (all.width - page.width).max(0.0),
            (all.height - page.height).max(0.0),
        )
    }

    fn scroll_to(&self, place: NSPoint) {
        let last = self.last();
        let place = NSPoint::new(place.x.clamp(0.0, last.x), place.y.clamp(0.0, last.y));
        let clip = self.contentView();
        if clip.bounds().origin != place {
            clip.scrollToPoint(place);
            self.reflectScrolledClipView(&clip);
        }
    }
}

/// That of a text field.
fn font() -> Retained<NSFont> {
    NSFont::systemFontOfSize(NSFont::systemFontSize())
}

/// The height of a TextArea by nature, with its border.
pub(crate) fn area_height(main: MainThreadMarker) -> f64 {
    let line = NSLayoutManager::new().defaultLineHeightForFont(&font());
    let content = NSSize::new(0.0, LINES * line + 2.0 * MARGIN);
    let style = NSScroller::preferredScrollerStyle(main);
    // SAFETY: there are no classes that could be wrong.
    let size = unsafe {
        NSScrollView::frameSizeForContentSize_horizontalScrollerClass_verticalScrollerClass_borderType_controlSize_scrollerStyle(
            content,
            None,
            None,
            BORDER,
            NSControlSize::Regular,
            style,
            main,
        )
    };
    size.height
}
