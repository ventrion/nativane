//! The control of a Label and of a Button: how it is made, how its properties are
//! written and what it measures.

use std::cell::{Cell, OnceCell};

use nativane_core::{BackendError, MeasureRequest, Rect, Size, WidgetKind};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSBezelStyle, NSButton, NSColor, NSControl, NSLineBreakMode, NSTextAlignment,
    NSTextField, NSUserInterfaceLayoutDirection, NSView, NSWritingDirection,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::scale::{MAX_SIZE, Scale};
use crate::sys::{self, Listener};

/// Higher than any text.
const ENDLESS: f64 = 1e6;

/// What a control is to show, apart from its place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub text: String,
    pub wraps: bool,
    pub is_enabled: bool,
    pub label: String,
    pub description: String,
}

/// The control itself.
#[derive(Clone, Debug)]
pub(crate) enum Native {
    Label(Retained<NSTextField>),
    Button(Retained<NSButton>),
}

impl Native {
    pub fn view(&self) -> &NSView {
        self.control()
    }

    fn control(&self) -> &NSControl {
        match self {
            Native::Label(label) => label,
            Native::Button(button) => button,
        }
    }
}

/// A control as it is.
pub(crate) struct Control {
    pub native: Native,
    /// The content view it is in.
    pub inside: Option<Retained<NSView>>,
    /// The frame of the node in that view.
    pub place: NSRect,
    /// The frame that AppKit was given for it.
    pub frame: NSRect,
    pub is_visible: bool,
    pub look: Look,
    needs: Needs,
}

/// What the content of a control needs. AppKit is asked once for each text.
#[derive(Default)]
struct Needs {
    /// The widths of the longest word and of the longest line, or both that of a
    /// Button.
    widths: OnceCell<(f64, f64)>,
    /// The height of a Label at the width of the last question.
    height: Cell<Option<(f64, f64)>>,
    /// The natural size of a Button.
    button: OnceCell<NSSize>,
}

/// Whether the backend has a control for this kind, or needs none.
pub(crate) fn check(kind: WidgetKind) -> Result<(), BackendError> {
    match kind {
        WidgetKind::Window
        | WidgetKind::Column
        | WidgetKind::Row
        | WidgetKind::Label
        | WidgetKind::Button => Ok(()),
        // The conformance suite looks for this text (`UNFINISHED`).
        WidgetKind::TextInput | WidgetKind::Checkbox | WidgetKind::NativeHost => {
            let name = kind.name();
            let message = format!("the AppKit backend has no {name} yet");
            Err(BackendError::new(message))
        }
    }
}

/// Controls that nobody sees, to measure with.
pub(crate) struct Rulers {
    /// The longest word of a text is a line of its own in it.
    label: Retained<NSTextField>,
    /// A Button whose look does not depend on the frame that it got.
    button: Retained<NSButton>,
}

impl Rulers {
    pub fn new(main: MainThreadMarker) -> Rulers {
        let button = sys::new_button(main, None);
        prepare(&button);
        let label = new_label(main);
        wrap(&label, true);
        Rulers { label, button }
    }
}

fn prepare(control: &NSControl) {
    // Neither the locale nor the text decides on the direction.
    control.setUserInterfaceLayoutDirection(NSUserInterfaceLayoutDirection::LeftToRight);
    control.setBaseWritingDirection(NSWritingDirection::LeftToRight);
}

fn new_label(main: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::new(), main);
    prepare(&label);
    label.setAlignment(NSTextAlignment::Left);
    label
}

fn wrap(label: &NSTextField, wraps: bool) {
    if let Some(cell) = label.cell() {
        cell.setUsesSingleLineMode(false);
        cell.setWraps(wraps);
        cell.setLineBreakMode(match wraps {
            true => NSLineBreakMode::ByWordWrapping,
            false => NSLineBreakMode::ByClipping,
        });
    }
}

impl Control {
    /// Makes a control. It is in no window yet, and has no size.
    pub fn new(
        main: MainThreadMarker,
        kind: WidgetKind,
        look: Look,
        listener: &Listener,
    ) -> Control {
        let native = if kind == WidgetKind::Button {
            let button = sys::new_button(main, Some(listener));
            prepare(&button);
            Native::Button(button)
        } else {
            Native::Label(new_label(main))
        };
        native.view().setHidden(true);
        let mut control = Control {
            native,
            inside: None,
            place: NSRect::ZERO,
            frame: NSRect::ZERO,
            is_visible: false,
            look: Look {
                text: String::new(),
                wraps: false,
                is_enabled: true,
                label: String::new(),
                description: String::new(),
            },
            needs: Needs::default(),
        };
        if let Native::Label(label) = &control.native {
            wrap(label, false);
        }
        control.update(look);
        control
    }

    /// Writes what has changed into the control.
    pub fn update(&mut self, new: Look) {
        let old = std::mem::replace(&mut self.look, new);
        let new = &self.look;
        if old == *new {
            return;
        }
        if old.text != new.text || old.wraps != new.wraps {
            self.needs = Needs::default();
        }
        if old.text != new.text {
            let text = NSString::from_str(&new.text);
            match &self.native {
                Native::Label(label) => label.setStringValue(&text),
                Native::Button(button) => button.setTitle(&text),
            }
        }
        if let Native::Label(label) = &self.native
            && old.wraps != new.wraps
        {
            wrap(label, new.wraps);
        }
        if old.is_enabled != new.is_enabled {
            self.native.control().setEnabled(new.is_enabled);
            // It would keep its colour otherwise.
            if let Native::Label(label) = &self.native {
                label.setTextColor(Some(&*match new.is_enabled {
                    true => NSColor::labelColor(),
                    false => NSColor::disabledControlTextColor(),
                }));
            }
        }
        // What a screen reader gets to see of such a control is its cell.
        if let Some(cell) = self.native.control().cell() {
            if old.label != new.label {
                cell.setAccessibilityLabel(name(&new.label).as_deref());
            }
            if old.description != new.description {
                cell.setAccessibilityHelp(name(&new.description).as_deref());
            }
        }
    }

    /// Forgets what AppKit has said of the size.
    pub fn measure_again(&mut self, rulers: &Rulers) {
        self.needs = Needs::default();
        self.place(self.place, rulers);
    }

    /// Puts the control at the frame of its node.
    pub fn place(&mut self, place: NSRect, rulers: &Rulers) {
        self.place = place;
        let mut shown = place;
        match &self.native {
            // What does not fit is shown beyond the frame of the node, for which
            // the control has to be larger. The text begins at the same place.
            Native::Label(_) => {
                let (least, natural) = self.widths(rulers);
                let needed = if self.look.wraps { least } else { natural };
                shown.size.width = shown.size.width.max(needed);
                shown.size.height = shown
                    .size
                    .height
                    .max(self.label_height(place.size.width, rulers));
            }
            Native::Button(button) => {
                let is_high = place.size.height > self.button_size(rulers).height + 0.5;
                button.setBezelStyle(bezel(&self.look, is_high));
            }
        }
        let view = self.native.view();
        let frame = view.frameForAlignmentRect(shown);
        if view.frame() != frame {
            view.setFrame(frame);
        }
        self.frame = frame;
    }

    /// Where the control is, as the frame of its node: with what AppKit has, not
    /// with what it was asked for.
    pub fn seen(&self) -> NSRect {
        let view = self.native.view();
        let frame = view.frame();
        if frame == self.frame {
            self.place
        } else {
            view.alignmentRectForFrame(frame)
        }
    }

    /// The answer to the core's question about a leaf.
    pub fn measure(&self, request: MeasureRequest, scale: Scale, rulers: &Rulers) -> Size {
        let (least, natural) = self.widths(rulers);
        let width = match request {
            MeasureRequest::MinContent => least,
            MeasureRequest::MaxContent => natural,
            MeasureRequest::Width(width) => {
                let height = match &self.native {
                    Native::Label(_) => self.label_height(scale.down(width), rulers),
                    Native::Button(_) => self.button_size(rulers).height,
                };
                return Size { width, height };
            }
        };
        Size { width, height: 0.0 }
    }

    /// The size that the control needs to be shown completely at its current width.
    pub fn content_size(&self, rulers: &Rulers) -> Size {
        let (least, natural) = self.widths(rulers);
        match &self.native {
            Native::Label(_) => Size {
                width: if self.look.wraps { least } else { natural },
                height: self.label_height(self.place.size.width, rulers),
            },
            Native::Button(_) => {
                let size = self.button_size(rulers);
                Size {
                    width: size.width,
                    height: size.height,
                }
            }
        }
    }

    fn widths(&self, rulers: &Rulers) -> (f64, f64) {
        *self.needs.widths.get_or_init(|| match &self.native {
            Native::Label(label) => {
                let natural = text_size(label, MAX_SIZE).width;
                if !self.look.wraps {
                    return (natural, natural);
                }
                let words = sys::unbreakable(&self.look.text).join("\n");
                rulers.label.setStringValue(&NSString::from_str(&words));
                (
                    text_size(&rulers.label, MAX_SIZE).width.min(natural),
                    natural,
                )
            }
            Native::Button(_) => {
                let width = self.button_size(rulers).width;
                (width, width)
            }
        })
    }

    fn button_size(&self, rulers: &Rulers) -> NSSize {
        *self.needs.button.get_or_init(|| {
            let ruler = &rulers.button;
            ruler.setBezelStyle(bezel(&self.look, false));
            ruler.setTitle(&NSString::from_str(&self.look.text));
            let size = ruler.intrinsicContentSize();
            NSSize::new(size.width.ceil(), size.height.ceil())
        })
    }

    /// The height of a Label whose node has this width.
    fn label_height(&self, width: f64, rulers: &Rulers) -> f64 {
        let Native::Label(label) = &self.native else {
            return 0.0;
        };
        // AppKit would break a word that has no room on a line.
        let width = width.max(self.widths(rulers).0);
        if let Some((known, height)) = self.needs.height.get()
            && known == width
        {
            return height;
        }
        let height = text_size(label, width).height;
        self.needs.height.set(Some((width, height)));
        height
    }
}

fn name(text: &str) -> Option<Retained<NSString>> {
    (!text.is_empty()).then(|| NSString::from_str(text))
}

/// The size of the text of a Label at a width of its node, in whole points.
fn text_size(label: &NSTextField, width: f64) -> NSSize {
    let Some(cell) = label.cell() else {
        return NSSize::ZERO;
    };
    // The control has a little space beside the text, which is not a part of the
    // frame of the node.
    let bounds = NSSize::new(width, ENDLESS);
    let bounds = label.frameForAlignmentRect(NSRect::new(NSPoint::ZERO, bounds));
    let bounds = NSRect::new(NSPoint::ZERO, bounds.size);
    let size = NSRect::new(NSPoint::ZERO, cell.cellSizeForBounds(bounds));
    let size = label.alignmentRectForFrame(size).size;
    NSSize::new(size.width.ceil().max(0.0), size.height.ceil().max(0.0))
}

/// The look for a text and for a frame that is higher than a button is by itself.
/// The usual button of macOS has one height and one line: it would lie in the middle
/// of a higher frame, smaller than its node.
fn bezel(look: &Look, is_high: bool) -> NSBezelStyle {
    if is_high || look.text.contains(['\n', '\r']) {
        NSBezelStyle::FlexiblePush
    } else {
        NSBezelStyle::Push
    }
}

/// A frame of the core as AppKit has them, on the pixels of the screen.
pub(crate) fn area(scale: Scale, (left, top): (f64, f64), frame: Rect) -> NSRect {
    let (x, y) = (scale.edge(left), scale.edge(top));
    let width = scale.edge(left + frame.width) - x;
    let height = scale.edge(top + frame.height) - y;
    let size = NSSize::new(width.clamp(0.0, MAX_SIZE), height.clamp(0.0, MAX_SIZE));
    NSRect::new(NSPoint::new(x, y), size)
}
