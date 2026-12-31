//! The text of a Label, which may be a heading.

use nativane_core::TextStyle;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityRole, NSCell, NSFont, NSFontTextStyleHeadline,
    NSFontTextStyleTitle2, NSTextField, NSTextFieldCell,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString};

/// The role of a heading in a page of Safari, which screen readers know from there. AppKit
/// has a constant for it since macOS 26.
const HEADING: &str = "AXHeading";

define_class!(
    /// The field of a Label.
    // SAFETY: `NSTextField` has no requirements for this method, and there is no `Drop`.
    #[unsafe(super = NSTextField)]
    #[thread_kind = MainThreadOnly]
    struct LabelField;

    impl LabelField {
        #[unsafe(method(cellClass))]
        fn cell_class() -> &'static AnyClass {
            LabelCell::class()
        }
    }
);

define_class!(
    /// What a screen reader sees of a Label: a heading as a page has it, with its text as
    /// the name and its level as the value. The `tag` is that level, or 0.
    // SAFETY: `NSTextFieldCell` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSTextFieldCell)]
    #[thread_kind = MainThreadOnly]
    struct LabelCell;

    impl LabelCell {
        #[unsafe(method_id(accessibilityRole))]
        fn accessibility_role(&self) -> Option<Retained<NSAccessibilityRole>> {
            match self.tag() {
                // SAFETY: the method of the superclass, with its signature.
                0 => unsafe { msg_send![super(self), accessibilityRole] },
                _ => Some(NSString::from_str(HEADING)),
            }
        }

        #[unsafe(method_id(accessibilityValue))]
        fn accessibility_value(&self) -> Option<Retained<AnyObject>> {
            match self.tag() {
                // SAFETY: the method of the superclass, with its signature.
                0 => unsafe { msg_send![super(self), accessibilityValue] },
                level => Some(NSNumber::new_isize(level).into()),
            }
        }

        #[unsafe(method_id(accessibilityLabel))]
        fn accessibility_label(&self) -> Option<Retained<NSString>> {
            // SAFETY: the method of the superclass, with its signature.
            let own: Option<Retained<NSString>> =
                unsafe { msg_send![super(self), accessibilityLabel] };
            match self.tag() {
                0 => own,
                _ => own.or_else(|| Some(NSCell::stringValue(self))),
            }
        }
    }
);

/// A field that only shows a text.
pub(crate) fn new_label(main: MainThreadMarker) -> Retained<NSTextField> {
    let _ = main;
    let text = NSString::new();
    // SAFETY: the method takes a string and returns a field of the class that it is
    // called on.
    let label: Retained<LabelField> =
        unsafe { msg_send![LabelField::class(), labelWithString: &*text] };
    label.into_super()
}

/// Says which text is the title of a control, or that none is.
pub(crate) fn set_title(control: &(impl NSAccessibility + Message), title: Option<&NSCell>) {
    // SAFETY: a cell takes part in the accessibility.
    unsafe { control.setAccessibilityTitleUIElement(title.map(AsRef::as_ref)) };
}

/// Gives a Label the look and the role of a heading, or takes them away.
pub(crate) fn set_style(label: &NSTextField, style: TextStyle) {
    set_font(label, style);
    if let Some(cell) = label.cell() {
        cell.setTag(match style {
            TextStyle::Body => 0,
            TextStyle::Heading => 2,
            TextStyle::Title => 1,
        });
    }
}

/// Gives a Label its font, whose size may be a setting of the user.
pub(crate) fn set_font(label: &NSTextField, style: TextStyle) {
    // SAFETY: constants of the system.
    let (headline, title) = unsafe { (NSFontTextStyleHeadline, NSFontTextStyleTitle2) };
    let font = match style {
        TextStyle::Body => NSFont::systemFontOfSize(NSFont::systemFontSize()),
        // SAFETY: without options, there is none of a wrong type.
        TextStyle::Heading => unsafe {
            NSFont::preferredFontForTextStyle_options(headline, &NSDictionary::new())
        },
        // SAFETY: as above.
        TextStyle::Title => unsafe {
            NSFont::preferredFontForTextStyle_options(title, &NSDictionary::new())
        },
    };
    label.setFont(Some(&font));
}
