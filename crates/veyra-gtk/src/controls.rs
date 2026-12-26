//! The GTK control of each kind: how it is made, how its properties are
//! written, what it reports and what it measures.

use std::rc::Weak;

use gtk4::prelude::*;
use gtk4::{accessible, glib, pango};
use veyra_core::{MeasureRequest, NodeId, PropertyId, Size, Value, WidgetKind};

use crate::backend::{Shared, Signal};
use crate::container::{Container, Role};

/// The control of a node, and the container for its children if it takes any.
pub(crate) fn create(
    shared: Weak<Shared>,
    node: NodeId,
    kind: WidgetKind,
) -> (gtk4::Widget, Option<Container>) {
    let container = |is_content| {
        Container::new(Role {
            shared: shared.clone(),
            node,
            is_content,
        })
    };
    let report = |signal: Signal| {
        let shared = shared.clone();
        move || {
            if let Some(shared) = shared.upgrade() {
                shared.signal(node, signal);
            }
        }
    };
    let (widget, children): (gtk4::Widget, _) = match kind {
        WidgetKind::Window => {
            let window = gtk4::Window::new();
            window.set_title(Some(""));
            let content = container(true);
            // The theme paints the background of a window behind it; with the
            // class, a picture of the content area has it too.
            content.add_css_class("background");
            content.add_css_class("veyra");
            window.set_child(Some(&content));
            let close = report(Signal::Close);
            window.connect_close_request(move |_| {
                close();
                glib::Propagation::Stop
            });
            let shared = shared.clone();
            window.connect_scale_factor_notify(move |_| {
                if let Some(shared) = shared.upgrade() {
                    shared.fonts_changed();
                }
            });
            (window.upcast(), Some(content))
        }
        WidgetKind::Column | WidgetKind::Row => {
            let widget = container(false);
            (widget.clone().upcast(), Some(widget))
        }
        WidgetKind::NativeHost => (container(false).upcast(), None),
        WidgetKind::Label => {
            let label = gtk4::Label::new(None);
            label.set_xalign(0.0);
            label.set_yalign(0.0);
            label.set_wrap(true);
            label.set_wrap_mode(pango::WrapMode::Word);
            // The natural width is that of the unwrapped text, `max-content`.
            label.set_natural_wrap_mode(gtk4::NaturalWrapMode::None);
            (label.upcast(), None)
        }
        WidgetKind::Button => {
            let button = gtk4::Button::with_label("");
            let click = report(Signal::Click);
            button.connect_clicked(move |_| click());
            (button.upcast(), None)
        }
        WidgetKind::TextInput => {
            let entry = gtk4::Entry::new();
            let change = report(Signal::Change);
            entry.connect_changed(move |_| change());
            let submit = report(Signal::Submit);
            entry.connect_activate(move |_| submit());
            (entry.upcast(), None)
        }
        WidgetKind::Checkbox => {
            let check = gtk4::CheckButton::new();
            let change = report(Signal::Change);
            check.connect_toggled(move |_| change());
            (check.upcast(), None)
        }
    };
    widget.add_css_class("veyra");
    (widget, children)
}

/// A text as GTK can hold it: without U+0000.
pub(crate) fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.replace('\0', "\u{fffd}"),
        _ => String::new(),
    }
}

/// The value the user can edit, as the control has it.
pub(crate) fn content(widget: &gtk4::Widget) -> Option<Value> {
    if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
        Some(Value::String(entry.text().into()))
    } else {
        let check = widget.downcast_ref::<gtk4::CheckButton>()?;
        Some(Value::Bool(check.is_active()))
    }
}

/// Writes a property into its control. The layout properties are the core's
/// business and have no effect here.
pub(crate) fn set(widget: &gtk4::Widget, property: PropertyId, value: &Value) {
    let is_on = *value == Value::Bool(true);
    match property {
        PropertyId::Visible => widget.set_visible(is_on),
        PropertyId::Enabled => widget.set_sensitive(is_on),
        PropertyId::Title => {
            if let Some(window) = widget.downcast_ref::<gtk4::Window>() {
                window.set_title(Some(&text(value)));
            }
        }
        PropertyId::Text => {
            let text = text(value);
            if let Some(label) = widget.downcast_ref::<gtk4::Label>() {
                label.set_text(&text);
            } else if let Some(button) = widget.downcast_ref::<gtk4::Button>() {
                button.set_label(&text);
            } else if let Some(check) = widget.downcast_ref::<gtk4::CheckButton>() {
                // No label at all, so that no room is left beside the box.
                check.set_label((!text.is_empty()).then_some(text.as_str()));
            }
        }
        PropertyId::Wrap => {
            if let Some(label) = widget.downcast_ref::<gtk4::Label>() {
                label.set_wrap(is_on);
            }
        }
        PropertyId::Value => {
            // Only if it differs, so that caret and preedit survive.
            if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
                let text = text(value);
                if entry.text() != text.as_str() {
                    entry.set_text(&text);
                }
            }
        }
        PropertyId::Placeholder => {
            if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
                let text = text(value);
                entry.set_placeholder_text((!text.is_empty()).then_some(text.as_str()));
            }
        }
        PropertyId::Checked => {
            if let Some(check) = widget.downcast_ref::<gtk4::CheckButton>() {
                check.set_active(is_on);
            }
        }
        _ => {}
    }
}

/// Gives GTK's accessibility API the label and the description. An empty one
/// leaves what GTK derives from the control itself.
pub(crate) fn describe(widget: &gtk4::Widget, label: &str, description: &str) {
    describe_one(widget, label, description);
    // The keyboard focus of an Entry is on the GtkText inside it.
    if let Some(entry) = widget.downcast_ref::<gtk4::Entry>()
        && let Some(inner) = entry.delegate()
        && let Some(inner) = inner.downcast_ref::<gtk4::Text>()
    {
        describe_one(inner.upcast_ref(), label, description);
    }
    // A button and a check button say that their text names them, which wins
    // over a label. Take that back while there is a label of the application.
    let is_button = widget.is::<gtk4::Button>() || widget.is::<gtk4::CheckButton>();
    if is_button {
        let text = std::iter::successors(widget.first_child(), WidgetExt::next_sibling)
            .find(|child| child.is::<gtk4::Label>());
        if !label.is_empty() {
            widget.reset_relation(gtk4::AccessibleRelation::LabelledBy);
        } else if let Some(text) = text {
            widget.update_relation(&[accessible::Relation::LabelledBy(&[text.upcast_ref()])]);
        }
    }
}

fn describe_one(widget: &gtk4::Widget, label: &str, description: &str) {
    if label.is_empty() {
        widget.reset_property(gtk4::AccessibleProperty::Label);
    } else {
        widget.update_property(&[accessible::Property::Label(label)]);
    }
    if description.is_empty() {
        widget.reset_property(gtk4::AccessibleProperty::Description);
    } else {
        widget.update_property(&[accessible::Property::Description(description)]);
    }
}

/// The minimum and the natural width.
fn widths(widget: &gtk4::Widget) -> (i32, i32) {
    let (min, natural, ..) = widget.measure(gtk4::Orientation::Horizontal, -1);
    (min, natural)
}

/// The natural height at a width, or at the minimum width if that is larger,
/// which GTK demands.
fn height_at(widget: &gtk4::Widget, width: f64) -> i32 {
    let (min, _) = widths(widget);
    // Down, as the allocation may be a fraction narrower than the frame. The
    // slack is for a width that the core computed in f32.
    let width = ((width + 0.01).floor() as i32).max(min);
    widget.measure(gtk4::Orientation::Vertical, width).1
}

/// The answer to the core's question about a leaf.
pub(crate) fn measure(widget: &gtk4::Widget, request: MeasureRequest) -> Size {
    // The NativeHost is a placeholder.
    if widget.is::<Container>() {
        return Size::default();
    }
    let (width, height) = match request {
        MeasureRequest::MinContent => (widths(widget).0, 0),
        MeasureRequest::MaxContent => (widths(widget).1, 0),
        MeasureRequest::Width(width) => (0, height_at(widget, width)),
    };
    Size {
        width: width.into(),
        height: height.into(),
    }
}

/// The size a leaf needs to be shown completely at its current width.
pub(crate) fn content_size(widget: &gtk4::Widget, width: f64) -> Size {
    let (min, natural) = widths(widget);
    let wraps = widget
        .downcast_ref::<gtk4::Label>()
        .is_some_and(gtk4::Label::wraps);
    Size {
        width: if wraps { min } else { natural }.into(),
        height: height_at(widget, width).into(),
    }
}
