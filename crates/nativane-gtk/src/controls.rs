//! The GTK control of each kind: how it is made, how its properties are
//! written, what it reports and what it measures.

use std::rc::Weak;

use gtk4::glib::subclass::SignalId;
use gtk4::glib::translate::IntoGlib;
use gtk4::prelude::*;
use gtk4::{accessible, glib, pango};
use nativane_core::{MeasureRequest, NodeId, PropertyId, Size, Value, WidgetKind};

use crate::backend::{MAX_SIZE, Shared, Signal};
use crate::container::{Container, Role};
use crate::host::Host;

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
            keep_left_to_right(content.upcast_ref());
            // The theme paints the background of a window behind it; with the
            // class, a picture of the content area has it too.
            content.add_css_class("background");
            content.add_css_class("nativane");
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
        WidgetKind::NativeHost => (Host::new(shared.clone(), node).upcast(), None),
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
    widget.add_css_class("nativane");
    // Not the window: its title bar is the platform's and follows the locale.
    if kind != WidgetKind::Window {
        keep_left_to_right(&widget);
    }
    (widget, children)
}

/// GTK mirrors a widget by its own direction, which is that of the locale
/// unless it is set, and which children do not inherit. This has to be called
/// again when a control has built new widgets inside itself.
fn keep_left_to_right(widget: &gtk4::Widget) {
    widget.set_direction(gtk4::TextDirection::Ltr);
    let children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    children.for_each(|child| keep_left_to_right(&child));
}

fn is_right_to_left(text: &str) -> bool {
    pango::find_base_dir(text) == pango::Direction::Rtl
}

/// A text whose base direction Pango, which takes it from the first letter,
/// finds to be left to right in every paragraph, as the direction of CSS is.
/// Right-to-left words are still shaped and ordered as such. A left-to-right
/// mark, which takes no space, does that.
fn left_to_right(text: String) -> String {
    let paragraphs = text.split_inclusive(['\n', '\r', '\u{2029}']);
    if !paragraphs.clone().any(is_right_to_left) {
        return text;
    }
    let marked = paragraphs.map(|paragraph| {
        let mark = if is_right_to_left(paragraph) {
            "\u{200e}"
        } else {
            ""
        };
        format!("{mark}{paragraph}")
    });
    marked.collect()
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

/// Where the caret of a text control belongs after `value` has replaced its
/// content, by rule 5 of the architecture document. `None` if the property is
/// no new content of a text control.
pub(crate) fn caret_after(
    widget: &gtk4::Widget,
    property: PropertyId,
    value: &Value,
) -> Option<i32> {
    let entry = widget.downcast_ref::<gtk4::Entry>()?;
    let old = entry.text();
    if property != PropertyId::Value || old == text(value).as_str() {
        return None;
    }
    // GTK counts in characters, and takes -1 as the end. A position past the
    // end it limits to the end.
    let caret = entry.position();
    let is_at_end = usize::try_from(caret).is_ok_and(|caret| caret == old.chars().count());
    // The core has removed the line breaks the user put in, so those before
    // the caret are not among the characters it stays behind.
    let before = old.chars().take(usize::try_from(caret).unwrap_or(0));
    let breaks = before.map(|c| i32::from(matches!(c, '\r' | '\n')));
    Some(if is_at_end {
        -1
    } else {
        caret - breaks.sum::<i32>()
    })
}

/// Puts the caret of a text control at a position, without a selection.
pub(crate) fn move_caret(widget: &gtk4::Widget, position: i32) {
    if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
        entry.set_position(position);
    }
}

/// Writes a property into its control. The layout properties are the core's
/// business and have no effect here.
pub(crate) fn set(widget: &gtk4::Widget, property: PropertyId, value: &Value) {
    let is_on = *value == Value::Bool(true);
    match property {
        PropertyId::Visible => widget.set_visible(is_on),
        PropertyId::Enabled => {
            if !is_on {
                take_focus_from(widget);
            }
            widget.set_sensitive(is_on);
        }
        PropertyId::Title => {
            if let Some(window) = widget.downcast_ref::<gtk4::Window>() {
                window.set_title(Some(&text(value)));
            }
        }
        PropertyId::Text => {
            let plain = self::text(value);
            let text = left_to_right(plain.clone());
            if let Some(label) = widget.downcast_ref::<gtk4::Label>() {
                label.set_text(&text);
            } else if let Some(button) = widget.downcast_ref::<gtk4::Button>() {
                button.set_label(&text);
            } else if let Some(check) = widget.downcast_ref::<gtk4::CheckButton>() {
                // No label at all, so that no room is left beside the box.
                check.set_label((!text.is_empty()).then_some(text.as_str()));
            }
            keep_left_to_right(widget);
            name_by_text(widget, &plain);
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
                let plain = self::text(value);
                let text = left_to_right(plain.clone());
                entry.set_placeholder_text((!text.is_empty()).then_some(text.as_str()));
                keep_left_to_right(widget);
                if !plain.is_empty() {
                    widget.update_property(&[accessible::Property::Placeholder(&plain)]);
                }
                if let Some(inner) = entry.delegate().and_downcast::<gtk4::Text>() {
                    name_by_text(inner.upcast_ref(), &plain);
                }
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

/// GTK names a control by the text it shows, which may have the mark of
/// [`left_to_right`] in it. Names it by the text of the application: the
/// widget, if GTK has named it itself, and the label inside it. A label of the
/// application is written afterwards, by [`describe`].
fn name_by_text(widget: &gtk4::Widget, text: &str) {
    let name = [accessible::Property::Label(text)];
    let is_check = widget.is::<gtk4::CheckButton>() && !text.is_empty();
    if widget.is::<gtk4::Label>() || is_check {
        widget.update_property(&name);
    }
    let children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    for label in children.filter(|child| child.is::<gtk4::Label>()) {
        label.update_property(&name);
    }
}

/// Takes the focus from the window if it is on the widget or inside it. A
/// GtkText that is disabled with the focus gets no focus-out event: GTK warns,
/// and an input method does not learn that its composition has ended.
pub(crate) fn take_focus_from(widget: &gtk4::Widget) {
    let Some(window) = widget.root().and_downcast::<gtk4::Window>() else {
        return;
    };
    let is_inside = gtk4::prelude::GtkWindowExt::focus(&window)
        .is_some_and(|focus| focus == *widget || focus.is_ancestor(widget));
    if is_inside {
        gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
    }
}

/// Whether GTK is in the middle of something during which it does not bear that
/// a widget is taken out of its parent. GTK does not say so itself.
pub(crate) fn is_held_by_gtk(widget: &gtk4::Widget) -> bool {
    is_focus_moving(widget) || is_coming_or_going(widget)
}

/// Whether the focus is on its way out of the widget or into it. GTK goes up the
/// parents then, and never ends if the widget is taken out. The window has no
/// focus meanwhile, but the state of the parent still or already says that it
/// is inside. That can also be left over from a focus that GTK has lost.
fn is_focus_moving(widget: &gtk4::Widget) -> bool {
    let window = widget.root().and_downcast::<gtk4::Window>();
    let has_focus =
        window.is_none_or(|window| gtk4::prelude::GtkWindowExt::focus(&window).is_some());
    let says_so = widget.parent().is_some_and(|parent| {
        let state = parent.state_flags();
        state.contains(gtk4::StateFlags::FOCUS_WITHIN)
    });
    !has_focus && says_so
}

/// Whether this is a signal of the widget with which GTK, or the application by
/// `unparent` or `set_visible`, is showing it or taking it away.
#[allow(unsafe_code)]
fn is_coming_or_going(widget: &gtk4::Widget) -> bool {
    let instance: *mut gtk4::ffi::GtkWidget = widget.as_ptr();
    // SAFETY: The instance is alive. The hint is null or belongs to the emission
    // that is running, which cannot end before the hint has been copied.
    let hint = unsafe {
        glib::gobject_ffi::g_signal_get_invocation_hint(instance.cast())
            .as_ref()
            .map(|hint| hint.signal_id)
    };
    hint.is_some_and(|signal| {
        ["realize", "map", "unmap", "unrealize"].iter().any(|name| {
            let id = SignalId::lookup(name, gtk4::Widget::static_type());
            id.is_some_and(|id| id.into_glib() == signal)
        })
    })
}

/// Gives GTK's accessibility API the label and the description. An empty one
/// leaves what GTK derives from the control itself, but for the label of a
/// control that has a `text`, which is named by it.
pub(crate) fn describe(widget: &gtk4::Widget, label: &str, description: &str, text: Option<&str>) {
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
    // To reset the label has also taken back what `name_by_text` has written.
    if label.is_empty()
        && let Some(text) = text
    {
        name_by_text(widget, text);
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

/// The natural height at a width. GTK answers from the minimum width on only:
/// below it, a text that wraps is broken here, and any other control has the
/// height it has at its minimum width.
fn height_at(widget: &gtk4::Widget, width: f64) -> i32 {
    let (min, _) = widths(widget);
    // Down, as the allocation may be a fraction narrower than the frame. The
    // slack is for a width that the core computed in f32. No control is wider
    // than `MAX_SIZE`, and Pango would overflow far beyond it.
    let width = ((width + 0.01).floor() as i32).min(MAX_SIZE);
    match widget.downcast_ref::<gtk4::Label>() {
        Some(label) if label.wraps() && width < min => overflowing_height(label, width, min),
        _ => {
            widget
                .measure(gtk4::Orientation::Vertical, width.max(min))
                .1
        }
    }
}

/// The height of a label that is narrower than its longest word, which GTK
/// draws with the other words broken at that width.
fn overflowing_height(label: &gtk4::Label, width: i32, min: i32) -> i32 {
    let layout = label.layout().copy();
    let size_at = |width: i32| {
        layout.set_width(width.max(0).saturating_mul(pango::SCALE));
        layout.pixel_size()
    };
    // Broken wherever it may be, the text is as wide as its longest word.
    // What the minimum size of the label has beyond that of the text, CSS
    // has added around it.
    let beside = (min - size_at(0).0).max(0);
    let min_height = label.measure(gtk4::Orientation::Vertical, min).1;
    let around = (min_height - size_at(min - beside).1).max(0);
    size_at(width - beside).1 + around
}

/// The answer to the core's question about a leaf.
pub(crate) fn measure(widget: &gtk4::Widget, request: MeasureRequest) -> Size {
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
