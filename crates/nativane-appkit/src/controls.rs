//! The controls: how they are made, how their properties are written and what they
//! measure. What a TextInput does with its value is in [`crate::text`].

use std::cell::{Cell, OnceCell};

use nativane_core::{MeasureRequest, Rect, Size, Value, WidgetKind};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSBezelStyle, NSButton, NSColor, NSControl, NSControlStateValueOff,
    NSControlStateValueOn, NSLineBreakMode, NSTextAlignment, NSTextField,
    NSUserInterfaceLayoutDirection, NSView, NSWritingDirection,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::scale::{MAX_SIZE, Scale};
use crate::sys::{self, HostView, Listener, TextField};
use crate::text;

/// Higher than any text.
const ENDLESS: f64 = 1e6;

/// The natural width of a TextInput, whatever is in it.
const INPUT_WIDTH: f64 = 160.0;

/// What a control is to show, apart from its place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub text: String,
    pub wraps: bool,
    pub is_enabled: bool,
    pub placeholder: String,
    pub label: String,
    pub description: String,
}

/// The control itself.
#[derive(Clone)]
pub(crate) enum Native {
    Label(Retained<NSTextField>),
    Button(Retained<NSButton>),
    Checkbox(Retained<NSButton>),
    TextInput(Retained<TextField>),
    /// The view of a NativeHost.
    Host(Retained<HostView>),
}

impl Native {
    pub fn view(&self) -> &NSView {
        match self {
            Native::Host(host) => host,
            Native::Label(label) => label,
            Native::Button(button) | Native::Checkbox(button) => button,
            Native::TextInput(field) => field,
        }
    }

    pub fn control(&self) -> Option<&NSControl> {
        match self {
            Native::Host(_) => None,
            Native::Label(label) => Some(label),
            Native::Button(button) | Native::Checkbox(button) => Some(button),
            Native::TextInput(field) => Some(field),
        }
    }

    /// Whether `focus` is for it, but for a NativeHost, whose content gets it.
    pub fn takes_focus(&self) -> bool {
        matches!(
            self,
            Native::Button(_) | Native::Checkbox(_) | Native::TextInput(_)
        )
    }

    /// What the user has made of the value: the text of a TextInput, or the mark of a
    /// Checkbox.
    pub fn value(&self) -> Option<Value> {
        match self {
            Native::TextInput(field) => Some(Value::String(text::content(field))),
            Native::Checkbox(button) => Some(Value::Bool(is_checked(button))),
            _ => None,
        }
    }

    /// Writes a value, if the control has another one.
    pub fn write(&self, value: &Value) {
        match (self, value) {
            (Native::TextInput(field), Value::String(new)) => text::write(field, new),
            (Native::Checkbox(button), Value::Bool(is_on)) if is_checked(button) != *is_on => {
                button.setState(match is_on {
                    true => NSControlStateValueOn,
                    false => NSControlStateValueOff,
                });
            }
            _ => {}
        }
    }
}

fn is_checked(button: &NSButton) -> bool {
    button.state() == NSControlStateValueOn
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
    /// The widths of the longest word and of the longest line of a Label.
    widths: OnceCell<(f64, f64)>,
    /// The height of a Label at the width of the last question.
    height: Cell<Option<(f64, f64)>>,
    /// The natural size of any other control.
    natural: OnceCell<NSSize>,
}

/// Whether a kind has a control, and is not only a place for others.
pub(crate) fn has_control(kind: WidgetKind) -> bool {
    !matches!(
        kind,
        WidgetKind::Window | WidgetKind::Column | WidgetKind::Row
    )
}

/// A size of AppKit as the core has them.
pub(crate) fn logical(size: NSSize) -> Size {
    Size {
        width: size.width,
        height: size.height,
    }
}

/// Controls that nobody sees, to measure with.
pub(crate) struct Rulers {
    /// The longest word of a text is a line of its own in it.
    label: Retained<NSTextField>,
    /// A Button whose look does not depend on the frame that it got.
    button: Retained<NSButton>,
    checkbox: Retained<NSButton>,
    input: Retained<TextField>,
}

impl Rulers {
    pub fn new(main: MainThreadMarker) -> Rulers {
        let label = new_label(main);
        wrap(&label, true);
        Rulers {
            label,
            button: new_button(main, None),
            checkbox: new_checkbox(main, None),
            input: new_input(main, None),
        }
    }
}

fn prepare(control: &NSControl) {
    // Neither the locale nor the text decides on the direction.
    control.setUserInterfaceLayoutDirection(NSUserInterfaceLayoutDirection::LeftToRight);
    control.setBaseWritingDirection(NSWritingDirection::LeftToRight);
}

fn new_button(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<NSButton> {
    let button = sys::new_button(main, listener);
    prepare(&button);
    button
}

fn new_checkbox(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<NSButton> {
    let checkbox = sys::new_checkbox(main, listener);
    prepare(&checkbox);
    checkbox.setAllowsMixedState(false);
    // Only at a line break in the text, like a Button.
    checkbox.setLineBreakMode(NSLineBreakMode::ByClipping);
    checkbox
}

fn new_input(main: MainThreadMarker, listener: Option<&Listener>) -> Retained<TextField> {
    let input = TextField::new(main, listener);
    prepare(&input);
    input.setAlignment(NSTextAlignment::Left);
    input.setUsesSingleLineMode(true);
    if let Some(cell) = input.cell() {
        // It goes along with the caret instead of beginning a new line.
        cell.setScrollable(true);
        // Its action is for Return alone, not for leaving it.
        cell.setSendsActionOnEndEditing(false);
    }
    input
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
        let native = match kind {
            WidgetKind::Button => Native::Button(new_button(main, Some(listener))),
            WidgetKind::Checkbox => Native::Checkbox(new_checkbox(main, Some(listener))),
            WidgetKind::TextInput => Native::TextInput(new_input(main, Some(listener))),
            WidgetKind::NativeHost => Native::Host(HostView::new(main)),
            _ => Native::Label(new_label(main)),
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
                placeholder: String::new(),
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
                Native::Button(button) | Native::Checkbox(button) => button.setTitle(&text),
                Native::TextInput(_) | Native::Host(_) => {}
            }
        }
        if let Native::TextInput(input) = &self.native
            && old.placeholder != new.placeholder
        {
            input.setPlaceholderString(Some(&NSString::from_str(&new.placeholder)));
        }
        if let Native::Label(label) = &self.native
            && old.wraps != new.wraps
        {
            wrap(label, new.wraps);
        }
        if old.is_enabled != new.is_enabled {
            if let Some(control) = self.native.control() {
                control.setEnabled(new.is_enabled);
            }
            match &self.native {
                // It would keep its colour otherwise.
                Native::Label(label) => label.setTextColor(Some(&*match new.is_enabled {
                    true => NSColor::labelColor(),
                    false => NSColor::disabledControlTextColor(),
                })),
                Native::Host(host) => host.set_enabled(new.is_enabled),
                _ => {}
            }
        }
        if let Native::Host(host) = &self.native
            && (&old.label, &old.description) != (&new.label, &new.description)
        {
            // A group around what the view of the application tells, if it has a name.
            let is_named = !(new.label.is_empty() && new.description.is_empty());
            sys::make_group(host, is_named);
            host.setAccessibilityLabel(name(&new.label).as_deref());
            host.setAccessibilityHelp(name(&new.description).as_deref());
        }
        // What a screen reader gets to see of such a control is its cell.
        if let Some(cell) = self.native.control().and_then(NSControl::cell) {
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
                let is_high = place.size.height > self.natural_size(rulers).height + 0.5;
                button.setBezelStyle(bezel(&self.look, is_high));
            }
            _ => {}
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
        let width = match (&self.native, request) {
            (Native::Label(_), MeasureRequest::MinContent) => self.widths(rulers).0,
            (Native::Label(_), MeasureRequest::MaxContent) => self.widths(rulers).1,
            (Native::Label(_), MeasureRequest::Width(width)) => {
                let height = self.label_height(scale.down(width), rulers);
                return Size { width, height };
            }
            _ => return logical(self.natural_size(rulers)),
        };
        Size { width, height: 0.0 }
    }

    /// The size that the control needs to be shown completely at its current width.
    pub fn content_size(&self, rulers: &Rulers) -> Size {
        match &self.native {
            Native::Label(_) => {
                let (least, natural) = self.widths(rulers);
                Size {
                    width: if self.look.wraps { least } else { natural },
                    height: self.label_height(self.place.size.width, rulers),
                }
            }
            // It scrolls a text that is longer.
            Native::TextInput(_) => Size {
                width: self.place.size.width,
                height: self.natural_size(rulers).height,
            },
            Native::Host(_) => logical(self.place.size),
            Native::Button(_) | Native::Checkbox(_) => logical(self.natural_size(rulers)),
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
            _ => (0.0, 0.0),
        })
    }

    /// That of a control but a Label, whatever frame it has.
    fn natural_size(&self, rulers: &Rulers) -> NSSize {
        *self.needs.natural.get_or_init(|| {
            let title = || NSString::from_str(&self.look.text);
            let size = match &self.native {
                Native::Button(_) => {
                    let ruler = &rulers.button;
                    ruler.setBezelStyle(bezel(&self.look, false));
                    ruler.setTitle(&title());
                    ruler.intrinsicContentSize()
                }
                Native::Checkbox(_) => {
                    rulers.checkbox.setTitle(&title());
                    rulers.checkbox.intrinsicContentSize()
                }
                Native::TextInput(_) => {
                    NSSize::new(INPUT_WIDTH, rulers.input.intrinsicContentSize().height)
                }
                Native::Label(_) | Native::Host(_) => NSSize::ZERO,
            };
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
