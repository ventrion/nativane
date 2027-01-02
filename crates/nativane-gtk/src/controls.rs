//! The GTK control of each kind: how it is made, how its properties are
//! written, what it reports and what it measures.

use std::rc::{Rc, Weak};

use gtk4::prelude::*;
use gtk4::{Adjustment, accessible, gdk, glib, pango};
use nativane_core::{
    EnumValue, Insets, MeasureRequest, NodeId, PropertyId, ScrollAxis, Size, TextStyle, Value,
    WidgetKind,
};

use crate::backend::{MAX_SIZE, Shared, Signal};
use crate::buffer::LongBuffer;
use crate::click;
use crate::container::{Container, Role};
use crate::dialog;
use crate::host::Host;
use crate::image::{self, ImageView};
use crate::list;
use crate::message::{self, Message};
use crate::ours::Ours;
use crate::progress::Progress;
use crate::radio::RadioGroup;
use crate::select::Select;
use crate::separator::Separator;
use crate::slider::Slider;
use crate::table::{Column, Heard, Table};
use crate::tabs::Tabs;
use crate::text_area::TextArea;
use crate::toggle::Toggle;

/// The natural width of a Slider and of a ProgressBar, in logical pixels, as
/// on every platform. GTK's own are narrow or follow the theme.
const BAR_WIDTH: i32 = 160;

/// Hears of the keys of the window of `node` before what they are on their way to, see
/// [`crate::dialog`]. For the window, and for what gets its keys from GTK without them
/// passing the window, as the popover of a menu does.
pub(crate) fn keys_first(
    shared: impl Fn() -> Option<Rc<Shared>> + Clone + 'static,
    node: NodeId,
) -> gtk4::EventControllerKey {
    let before = gtk4::EventControllerKey::new();
    before.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let pressed = shared.clone();
    before.connect_key_pressed(move |keys, key, code, modifiers| {
        // Shift and the like do not repeat, nor stop another key from it.
        let event = keys.current_event();
        let event = event.and_then(|event| event.downcast::<gdk::KeyEvent>().ok());
        if event.as_ref().is_some_and(|event| event.is_modifier()) {
            return glib::Propagation::Proceed;
        }
        let window = keys.widget().and_then(|widget| widget.root());
        match (pressed(), window.and_downcast::<gtk4::Window>(), event) {
            (Some(shared), Some(window), Some(event)) => {
                shared.key_pressed(node, &window, &event, key, code, modifiers)
            }
            _ => glib::Propagation::Proceed,
        }
    });
    before.connect_key_released(move |_, _, code, _| {
        if let Some(shared) = shared() {
            shared.key_released(code);
        }
    });
    before
}

/// Enter before the controls, and Escape after them, see [`crate::dialog`].
fn listen_to_keys(
    shared: &Weak<Shared>,
    node: NodeId,
    kind: WidgetKind,
    window: &impl IsA<gtk4::Widget>,
) {
    let weak = shared.clone();
    window.add_controller(keys_first(move || weak.upgrade(), node));
    // Escape never closes a Window.
    if kind.is_owned() {
        let after = gtk4::EventControllerKey::new();
        let shared = shared.clone();
        after.connect_key_pressed(move |_, key, _, modifiers| match shared.upgrade() {
            Some(shared) => shared.key_left_over(node, key, modifiers),
            None => glib::Propagation::Proceed,
        });
        window.add_controller(after);
    }
}

/// The content area of an embedded Window, with what the window of another one listens to.
/// The background is that of what is around it.
pub(crate) fn create_embedded(shared: &Weak<Shared>, node: NodeId) -> Container {
    let content = Container::new(Role {
        shared: shared.clone(),
        node,
        is_content: true,
        is_scrolled: false,
    });
    keep_left_to_right(content.upcast_ref());
    content.add_css_class("nativane");
    listen_to_keys(shared, node, WidgetKind::Window, &content);
    dialog::keep_enter(&content);
    click::watch(shared, node, &content);
    content
}

/// The control of a node, and the container for its children if it takes any.
pub(crate) fn create(
    shared: Weak<Shared>,
    node: NodeId,
    kind: WidgetKind,
) -> (gtk4::Widget, Option<Container>, Option<Message>) {
    let mut message = None;
    let container = |is_content| {
        Container::new(Role {
            shared: shared.clone(),
            node,
            is_content,
            is_scrolled: kind == WidgetKind::ScrollView,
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
        WidgetKind::Message => {
            let made = message::create(&shared, node);
            let window = made.window().clone();
            listen_to_keys(&shared, node, kind, &window);
            click::watch(&shared, node, &window);
            let close = report(Signal::Close);
            window.connect_close_request(move |_| {
                close();
                glib::Propagation::Stop
            });
            message = Some(made);
            (window.upcast(), None)
        }
        WidgetKind::Window | WidgetKind::Dialog => {
            let window = if kind == WidgetKind::Dialog {
                let builder = gtk4::Window::builder();
                builder
                    .accessible_role(gtk4::AccessibleRole::Dialog)
                    .build()
            } else {
                gtk4::Window::new()
            };
            window.set_title(Some(""));
            if kind == WidgetKind::Window {
                // Of it and its Dialogs alone, so that other Windows go on.
                gtk4::WindowGroup::new().add_window(&window);
            }
            listen_to_keys(&shared, node, kind, &window);
            click::watch(&shared, node, &window);
            let content = container(true);
            keep_left_to_right(content.upcast_ref());
            // The theme paints the background of a window behind it; with the
            // class, a picture of the content area has it too.
            content.add_css_class("background");
            content.add_css_class("nativane");
            if kind == WidgetKind::Window {
                // Its menu bar comes above the content, see `crate::menu`.
                let place = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                content.set_vexpand(true);
                place.append(&content);
                window.set_child(Some(&place));
            } else {
                window.set_child(Some(&content));
            }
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
        WidgetKind::List => (list::create(shared.clone(), node).upcast(), None),
        WidgetKind::Tabs => (Tabs::new(report(Signal::Change)).upcast(), None),
        WidgetKind::Tab => {
            let widget = container(false);
            // What sticks out of a page is cut off.
            widget.set_overflow(gtk4::Overflow::Hidden);
            (widget.clone().upcast(), Some(widget))
        }
        WidgetKind::Column | WidgetKind::Row | WidgetKind::Grid => {
            let widget = container(false);
            (widget.clone().upcast(), Some(widget))
        }
        WidgetKind::Select => {
            let select = Select::new();
            select.connect_choice(report(Signal::Change));
            (select.upcast(), None)
        }
        WidgetKind::RadioGroup => (RadioGroup::new(report(Signal::Change)).upcast(), None),
        WidgetKind::ScrollView => {
            let content = container(false);
            let viewport = gtk4::Viewport::new(None::<&Adjustment>, None::<&Adjustment>);
            // GTK would go by where the widgets have been, and take its time. The
            // backend does it by the frames, see `Shared::show_focus`.
            viewport.set_scroll_to_focus(false);
            viewport.set_child(Some(&content));
            let view = gtk4::ScrolledWindow::new();
            view.set_child(Some(&viewport));
            set_axis(&view, ScrollAxis::Vertical);
            for adjustment in [view.hadjustment(), view.vadjustment()] {
                let shared = shared.clone();
                adjustment.connect_value_changed(move |_| {
                    if let Some(shared) = shared.upgrade() {
                        shared.outdate(node);
                    }
                });
            }
            (view.upcast(), Some(content))
        }
        WidgetKind::Table => {
            let shared = shared.clone();
            let table = Table::new(move |heard| {
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                match heard {
                    Heard::Choice => shared.signal(node, Signal::Change),
                    Heard::Submit => shared.signal(node, Signal::Submit),
                    Heard::Scroll => shared.outdate(node),
                    Heard::View(rows) => shared.sink.rows_in_view(node, rows),
                }
            });
            (table.upcast(), None)
        }
        WidgetKind::TableColumn => (Column::new(report(Signal::Click)).upcast(), None),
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
            let shared = shared.clone();
            button.connect_clicked(move |_| {
                if !shared.upgrade().is_some_and(|s| s.clicks.take_astray()) {
                    click();
                }
            });
            (button.upcast(), None)
        }
        WidgetKind::TextInput => {
            let entry = gtk4::Entry::with_buffer(&LongBuffer::new());
            crate::clipboard::copy_from_entry(&entry);
            let change = report(Signal::Change);
            entry.connect_changed(move |_| change());
            let submit = report(Signal::Submit);
            entry.connect_activate(move |_| submit());
            (entry.upcast(), None)
        }
        WidgetKind::TextArea => {
            let changing = shared.clone();
            let changed = move || {
                if let Some(shared) = changing.upgrade() {
                    shared.signal_step(node);
                }
            };
            let shared = shared.clone();
            let scrolled = move || {
                if let Some(shared) = shared.upgrade() {
                    shared.outdate(node);
                }
            };
            (TextArea::new(changed, scrolled).upcast(), None)
        }
        WidgetKind::Checkbox => {
            let check = gtk4::CheckButton::new();
            let change = report(Signal::Change);
            check.connect_toggled(move |_| change());
            (check.upcast(), None)
        }
        WidgetKind::Toggle => {
            let toggle = Toggle::new();
            let change = report(Signal::Change);
            toggle.switch().connect_active_notify(move |_| change());
            (toggle.upcast(), None)
        }
        WidgetKind::Slider => {
            let change = report(Signal::Change);
            (Slider::new(change).upcast(), None)
        }
        WidgetKind::ProgressBar => (Progress::new().upcast(), None),
        WidgetKind::Image => (ImageView::new().upcast(), None),
        // Its direction follows that of its container, see `lie_across`.
        WidgetKind::Separator => (Separator::new().upcast(), None),
        // In no window: GTK makes what is shown of them, see `crate::menu`.
        // Of an OpenDialog and a SaveDialog GTK has no widget: see `files`.
        WidgetKind::Menu
        | WidgetKind::MenuItem
        | WidgetKind::OpenDialog
        | WidgetKind::SaveDialog => (
            gtk4::Box::new(gtk4::Orientation::Vertical, 0).upcast(),
            None,
        ),
    };
    widget.add_css_class("nativane");
    // Not the window: its title bar is the platform's and follows the locale.
    // Of a Message, its content, which `message` has seen to.
    if !kind.has_own_window() {
        keep_left_to_right(&widget);
    }
    (widget, children, message)
}

/// Turns a Separator across the container of this kind that it is put into:
/// upright in a Row and flat elsewhere.
pub(crate) fn lie_across(widget: &gtk4::Widget, container: WidgetKind) {
    if let Some(separator) = widget.downcast_ref::<Separator>() {
        separator.lie_across(container == WidgetKind::Row);
    }
}

/// The direction in which a ScrollView scrolls. In the other one GTK gives the
/// content the size of the view.
fn set_axis(view: &gtk4::ScrolledWindow, axis: ScrollAxis) {
    let (never, bar) = (gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    let ((horizontal, vertical), other) = match axis {
        ScrollAxis::Vertical => ((never, bar), view.hadjustment()),
        ScrollAxis::Horizontal => ((bar, never), view.vadjustment()),
    };
    view.set_policy(horizontal, vertical);
    other.set_value(0.0);
}

/// How far a ScrollView is scrolled on its axis.
pub(crate) fn adjustment(view: &gtk4::ScrolledWindow, axis: ScrollAxis) -> Adjustment {
    match axis {
        ScrollAxis::Vertical => view.vadjustment(),
        ScrollAxis::Horizontal => view.hadjustment(),
    }
}

/// The room that the scroll bar takes: none if it lies over the content, as it
/// does unless the user wants it otherwise.
pub(crate) fn insets(view: &gtk4::ScrolledWindow, axis: ScrollAxis) -> Insets {
    thread_local! {
        /// Its bars take room whatever the setting is. Those of a view that has
        /// just followed the setting grow to that size with an animation.
        static MODEL: Ours<gtk4::ScrolledWindow> = {
            let view = gtk4::ScrolledWindow::new();
            view.set_overlay_scrolling(false);
            Ours::new(view)
        };
    }
    if view.settings().is_gtk_overlay_scrolling() {
        return Insets::default();
    }
    let insets = MODEL.with(|view| match axis {
        ScrollAxis::Vertical => {
            let bar = view.vscrollbar();
            let width = bar.measure(gtk4::Orientation::Horizontal, -1).1;
            Insets::new(0.0, width.into(), 0.0, 0.0)
        }
        ScrollAxis::Horizontal => {
            let bar = view.hscrollbar();
            let height = bar.measure(gtk4::Orientation::Vertical, -1).1;
            Insets::new(0.0, 0.0, height.into(), 0.0)
        }
    });
    insets.unwrap_or_default()
}

/// GTK mirrors a widget by its own direction, which is that of the locale
/// unless it is set, and which children do not inherit. This has to be called
/// again when a control has built new widgets inside itself.
pub(crate) fn keep_left_to_right(widget: &gtk4::Widget) {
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
pub(crate) fn left_to_right(text: String) -> String {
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
pub(crate) fn without_nul(text: &str) -> String {
    text.replace('\0', "\u{fffd}")
}

/// The text of a value as GTK can hold it.
pub(crate) fn text(value: &Value) -> String {
    match value {
        Value::String(text) => without_nul(text),
        _ => String::new(),
    }
}

/// The value the user can edit, as the control has it.
pub(crate) fn content(widget: &gtk4::Widget) -> Option<Value> {
    if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
        Some(Value::String(entry.text().into()))
    } else if let Some(area) = widget.downcast_ref::<TextArea>() {
        Some(Value::String(area.text()))
    } else if let Some(toggle) = widget.downcast_ref::<Toggle>() {
        Some(Value::Bool(toggle.switch().is_active()))
    } else if let Some(select) = widget.downcast_ref::<Select>() {
        Some(Value::String(select.value()))
    } else if let Some(group) = widget.downcast_ref::<RadioGroup>() {
        Some(Value::String(group.value()))
    } else if let Some(slider) = widget.downcast_ref::<Slider>() {
        Some(Value::F64(slider.value()))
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
    if property != PropertyId::Value {
        return None;
    }
    let area = widget.downcast_ref::<TextArea>();
    // GTK counts in characters, and takes -1 as the end. A position past the
    // end it limits to the end.
    let (old, caret) = match (widget.downcast_ref::<gtk4::Entry>(), area) {
        (Some(entry), _) => (entry.text().into(), entry.position()),
        (None, Some(area)) => (area.text(), area.caret()),
        (None, None) => return None,
    };
    if old == text(value) {
        return None;
    }
    let is_at_end = usize::try_from(caret).is_ok_and(|caret| caret == old.chars().count());
    if is_at_end {
        return Some(-1);
    }
    // The core has removed the line breaks the user put in, or made one character of
    // CR LF, so what is gone before the caret is not among the characters it stays
    // behind.
    let before = old.chars().take(usize::try_from(caret).unwrap_or(0));
    let mut last = '\0';
    let gone = before.filter(|&c| {
        let is_pair = (std::mem::replace(&mut last, c), c) == ('\r', '\n');
        if area.is_some() {
            is_pair
        } else {
            matches!(c, '\r' | '\n')
        }
    });
    Some(caret - i32::try_from(gone.count()).unwrap_or(0))
}

/// Before `value` replaces the content of a text control: what an input method composes
/// for the old content must not come into the new one.
pub(crate) fn end_composition(widget: &gtk4::Widget, property: PropertyId, value: &Value) {
    if property != PropertyId::Value {
        return;
    }
    if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
        if entry.text() != text(value).as_str() {
            // GtkText does nothing if no input method has taken a key since the last time.
            entry.reset_im_context();
        }
    } else if let Some(area) = widget.downcast_ref::<TextArea>()
        && area.is_composing()
        && area.text() != text(value)
    {
        area.end_composition();
    }
}

/// Puts the caret of a text control at a position, without a selection.
pub(crate) fn move_caret(widget: &gtk4::Widget, position: i32) {
    if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
        entry.set_position(position);
    } else if let Some(area) = widget.downcast_ref::<TextArea>() {
        area.put_caret(position);
    }
}

/// Writes a property into its control. The layout properties are the core's
/// business and have no effect here.
pub(crate) fn set(widget: &gtk4::Widget, property: PropertyId, value: &Value) {
    // It is not on the screen itself.
    if let Some(column) = widget.downcast_ref::<Column>() {
        column.set(property, value);
        return;
    }
    let is_on = *value == Value::Bool(true);
    match property {
        PropertyId::Visible => {
            // A window keeps the focus inside it for when it is shown again.
            if !is_on && !widget.is::<gtk4::Window>() {
                take_focus_from(widget);
            }
            widget.set_visible(is_on);
        }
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
            } else if let Some(toggle) = widget.downcast_ref::<Toggle>() {
                toggle.label().set_text(&text);
                toggle.label().set_visible(!text.is_empty());
            }
            keep_left_to_right(widget);
            name_by_text(widget, &plain);
        }
        PropertyId::Axis => {
            if let Some(view) = widget.downcast_ref::<gtk4::ScrolledWindow>()
                && let Value::Enum(EnumValue::ScrollAxis(axis)) = value
            {
                set_axis(view, *axis);
            }
        }
        PropertyId::Wrap => {
            if let Some(label) = widget.downcast_ref::<gtk4::Label>() {
                label.set_wrap(is_on);
            } else if let Some(area) = widget.downcast_ref::<TextArea>() {
                area.set_wrap(is_on);
            }
        }
        PropertyId::Style => {
            if let Some(label) = widget.downcast_ref::<gtk4::Label>()
                && let &Value::Enum(EnumValue::TextStyle(style)) = value
            {
                set_style(label, style);
            }
        }
        PropertyId::Value => {
            // Only if it differs, so that caret and preedit survive.
            if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
                let text = text(value);
                if entry.text() != text.as_str() {
                    entry.set_text(&text);
                }
            } else if let Some(area) = widget.downcast_ref::<TextArea>() {
                let (old, new) = (area.text(), text(value));
                if old != new {
                    area.write(&old, &new);
                }
            } else if let Some(select) = widget.downcast_ref::<Select>()
                && let Value::String(value) = value
            {
                select.set_value(value);
            } else if let Some(group) = widget.downcast_ref::<RadioGroup>()
                && let Value::String(value) = value
            {
                group.set_value(value);
            }
        }
        PropertyId::Options => {
            if let Some(select) = widget.downcast_ref::<Select>()
                && let Value::Strings(options) = value
            {
                select.set_options(options);
            } else if let Some(group) = widget.downcast_ref::<RadioGroup>()
                && let Value::Strings(options) = value
            {
                group.set_options(options);
            }
        }
        PropertyId::Primary if is_on => widget.add_css_class("suggested-action"),
        PropertyId::Primary => widget.remove_css_class("suggested-action"),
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
        PropertyId::Number
        | PropertyId::Minimum
        | PropertyId::Maximum
        | PropertyId::Step
        | PropertyId::Indeterminate => {
            if let (Some(slider), &Value::F64(number)) = (widget.downcast_ref::<Slider>(), value) {
                slider.set_number(property, number);
            } else if let Some(progress) = widget.downcast_ref::<Progress>() {
                progress.set_property_of_node(property, value);
            }
        }
        PropertyId::Fit => {
            if let (Some(view), &Value::Enum(EnumValue::ImageFit(fit))) =
                (widget.downcast_ref::<ImageView>(), value)
            {
                view.set_fit(fit);
            }
        }
        PropertyId::Multiple => {
            if let Some(table) = widget.downcast_ref::<Table>() {
                table.set_multiple(is_on);
            }
        }
        PropertyId::Checked => {
            if let Some(check) = widget.downcast_ref::<gtk4::CheckButton>() {
                check.set_active(is_on);
            } else if let Some(toggle) = widget.downcast_ref::<Toggle>() {
                toggle.switch().set_active(is_on);
            }
        }
        _ => {}
    }
}

/// Gives a Label the look and the role of a heading, or takes them away. The classes are
/// those of the theme.
///
/// GTK fixes the role of a widget once a screen reader may have seen it, until the widget
/// leaves its window. So a Label in one leaves its place for that, and comes back to it at
/// once: it never has the focus, and all that others know of it stays.
fn set_style(label: &gtk4::Label, style: TextStyle) {
    for (class, of) in [
        ("heading", TextStyle::Heading),
        ("title-2", TextStyle::Title),
    ] {
        match style == of {
            true => label.add_css_class(class),
            false => label.remove_css_class(class),
        }
    }
    let (role, level) = match style {
        TextStyle::Body => (gtk4::AccessibleRole::Label, None),
        TextStyle::Heading => (gtk4::AccessibleRole::Heading, Some(2)),
        TextStyle::Title => (gtk4::AccessibleRole::Heading, Some(1)),
    };
    if label.accessible_role() != role {
        let place = label.parent().map(|parent| (parent, label.prev_sibling()));
        if place.is_some() {
            label.unparent();
        }
        label.set_accessible_role(role);
        if let Some((parent, previous)) = place {
            label.insert_after(&parent, previous.as_ref());
        }
    }
    match level {
        Some(level) => label.update_property(&[accessible::Property::Level(level)]),
        None => label.reset_property(gtk4::AccessibleProperty::Level),
    }
    // GTK gives the text the font of the new classes with its next picture, but the layout
    // measures the Label before. A new context has that font already.
    if let Some(font) = label.create_pango_context().font_description() {
        label.pango_context().set_font_description(&font);
        label.queue_resize();
    }
}

/// GTK names a control by the text it shows, which may have the mark of
/// [`left_to_right`] in it. Names it by the text of the application: the
/// widget, if GTK has named it itself, and the label inside it. A label of the
/// application is written afterwards, by [`describe`].
pub(crate) fn name_by_text(widget: &gtk4::Widget, text: &str) {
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

/// Takes the focus from the window if it is on the widget or inside it. GTK
/// would hand it on to another control when this one is hidden or removed. And
/// a GtkText that is disabled with the focus gets no focus-out event: GTK warns,
/// and an input method does not learn that its composition has ended.
pub(crate) fn take_focus_from(widget: &gtk4::Widget) -> bool {
    let Some(window) = widget.root().and_downcast::<gtk4::Window>() else {
        return false;
    };
    let is_inside = gtk4::prelude::GtkWindowExt::focus(&window)
        .is_some_and(|focus| focus == *widget || focus.is_ancestor(widget));
    if is_inside {
        gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
    }
    is_inside
}

/// The widgets by which assistive technology knows a control: for most the widget itself.
/// None for a TableColumn, which names its header itself.
fn told(widget: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let one = |part: &gtk4::Widget| vec![part.clone()];
    if let Some(toggle) = widget.downcast_ref::<Toggle>() {
        return one(toggle.switch().upcast_ref());
    }
    if let Some(separator) = widget.downcast_ref::<Separator>() {
        return one(separator.line().upcast_ref());
    }
    // The keyboard focus of a Select is on the button inside it.
    if let Some(select) = widget.downcast_ref::<Select>() {
        let mut parts = one(select.drop_down().upcast_ref());
        parts.extend(select.button());
        return parts;
    }
    // The focus is in the ColumnView, and a screen reader says the name of the group
    // around it.
    if let Some(table) = widget.downcast_ref::<Table>() {
        return vec![table.view().clone().upcast(), widget.clone()];
    }
    if let Some(tabs) = widget.downcast_ref::<Tabs>() {
        return tabs.told();
    }
    if let Some(area) = widget.downcast_ref::<TextArea>() {
        return one(area.view().upcast_ref());
    }
    if let Some(rows) = list::rows_of(widget) {
        return one(rows.upcast_ref());
    }
    if widget.is::<Column>() {
        return Vec::new();
    }
    if let Some(progress) = widget.downcast_ref::<Progress>() {
        return one(progress.bar().upcast_ref());
    }
    let mut parts = one(widget);
    // The keyboard focus of an Entry is on the GtkText inside it.
    if let Some(entry) = widget.downcast_ref::<gtk4::Entry>() {
        let inner = entry.delegate().and_downcast::<gtk4::Text>();
        parts.extend(inner.map(Cast::upcast));
    }
    parts
}

/// Gives GTK's accessibility API the label and the description. An empty one
/// leaves what GTK derives from the control itself, but for the label of a
/// control that has a `text`, which is named by it.
pub(crate) fn describe(widget: &gtk4::Widget, label: &str, description: &str, text: Option<&str>) {
    if let Some(view) = widget.downcast_ref::<ImageView>() {
        view.set_named(!label.is_empty());
    }
    for part in told(widget) {
        describe_one(&part, label, description);
    }
    // Its headers follow the description.
    if let Some(table) = widget.downcast_ref::<Table>() {
        table.describe(description);
    }
    if let Some(toggle) = widget.downcast_ref::<Toggle>() {
        name_toggle(toggle, label, text);
        return;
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

/// The place of a row and the number of all, without words, counted from 1. Screen
/// readers get no position and set size of a row, so it is said as a text.
pub(crate) fn place_of(place: usize, count: usize) -> String {
    format!("{} / {count}", place + 1)
}

/// Says that this Label names a control, or that none does. So a screen reader knows that
/// the text belongs to the control, and does not read it out as one of its own.
pub(crate) fn relate(widget: &gtk4::Widget, label: Option<&gtk4::Widget>) {
    for part in told(widget) {
        match label {
            Some(label) => {
                let label: &gtk4::Accessible = label.upcast_ref();
                part.update_relation(&[accessible::Relation::LabelledBy(&[label])]);
            }
            None => part.reset_relation(gtk4::AccessibleRelation::LabelledBy),
        }
    }
}

/// The switch of a Toggle is named by the text before it unless the application has a label
/// of its own for it.
fn name_toggle(toggle: &Toggle, label: &str, text: Option<&str>) {
    let switch = toggle.switch();
    if label.is_empty() {
        let shown: &gtk4::Accessible = toggle.label().upcast_ref();
        switch.update_relation(&[accessible::Relation::LabelledBy(&[shown])]);
    } else {
        switch.reset_relation(gtk4::AccessibleRelation::LabelledBy);
    }
    if let Some(text) = text {
        name_by_text(toggle.upcast_ref(), text);
    }
}

pub(crate) fn describe_one(widget: &gtk4::Widget, label: &str, description: &str) {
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
    if let Some(table) = widget.downcast_ref::<Table>() {
        let (width, height) = table.natural_size();
        // It scrolls sideways, so the layout may make it narrower.
        let is_least = request == MeasureRequest::MinContent;
        return Size {
            width: if is_least { 0 } else { width }.into(),
            height: height.into(),
        };
    }
    if let Some(view) = widget.downcast_ref::<ImageView>() {
        return image::measure(view, request);
    }
    if let Some(tabs) = widget.downcast_ref::<Tabs>() {
        // Only the row of tabs, the core knows the pages.
        return Size {
            width: tabs.row_width().into(),
            height: 0.0,
        };
    }
    if let Some(area) = widget.downcast_ref::<TextArea>() {
        let (width, height) = area.natural_size();
        return Size {
            width: width.into(),
            height: height.into(),
        };
    }
    let is_bar = widget.is::<Slider>() || widget.is::<Progress>();
    let (width, height) = match request {
        MeasureRequest::MinContent | MeasureRequest::MaxContent if is_bar => (BAR_WIDTH, 0),
        // The text of a Toggle can be cut off, but the layout is not to make a
        // Toggle narrower than it is for that. So can the chosen option of a
        // Select, which is as wide as its longest one.
        MeasureRequest::MinContent if widget.is::<Toggle>() || widget.is::<Select>() => {
            (widths(widget).1, 0)
        }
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
