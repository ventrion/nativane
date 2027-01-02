//! A Message: a window of our own that looks like that of GTK's message dialog,
//! with the title in bold, the text below, and the buttons side by side at the
//! bottom. Buttons that would make it too wide are one below the other, with
//! the one that confirms at the top, as GNOME has them.
//!
//! GTK's `AlertDialog` is not used: it makes its window from the texts that it
//! has when it is shown and follows no later change, and the window is private,
//! so that neither the inspection nor the rule for a key that is held down could
//! reach its buttons (ADR 0024).

use std::rc::Weak;

use gtk4::prelude::*;
use gtk4::{accessible, pango};
use nativane_core::{Answer, NodeId, PropertyId, Value};

use crate::backend::{Shared, Signal};
use crate::controls;

/// The height at which a title and a long text scroll, so that the buttons stay
/// on the screen.
const MAX_SAID: i32 = 400;

/// The width that buttons side by side may give the window, on a screen that
/// has it.
const MAX_ROW: i32 = 600;

/// What is in the window of a Message.
#[derive(Clone)]
pub(crate) struct Message {
    window: gtk4::Window,
    /// The title and the text, above the buttons.
    said: gtk4::Box,
    /// What has them instead of `content` while they are high.
    scrolled: gtk4::ScrolledWindow,
    content: gtk4::Box,
    title: gtk4::Label,
    text: gtk4::Label,
    /// What has the buttons.
    row: gtk4::Box,
    /// In the order in which they are side by side, as GTK has them: the one
    /// that confirms last.
    buttons: [(Answer, gtk4::Button); 3],
}

/// The window of a Message, which is not on the screen yet.
pub(crate) fn create(shared: &Weak<Shared>, node: NodeId) -> Message {
    let window = gtk4::Window::builder()
        .accessible_role(gtk4::AccessibleRole::AlertDialog)
        .resizable(false)
        .deletable(false)
        .build();
    // What the theme knows a message dialog of GTK by.
    window.add_css_class("dialog");
    window.add_css_class("message");
    window.set_title(Some(""));
    // As GTK's, without a title bar, but for a strip to drag it by.
    let strip = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    strip.set_size_request(-1, 16);
    let bar = gtk4::WindowHandle::new();
    bar.set_child(Some(&strip));
    window.set_titlebar(Some(&bar));

    let label = |class: Option<&str>| {
        let label = gtk4::Label::new(None);
        label.set_halign(gtk4::Align::Center);
        label.set_justify(gtk4::Justification::Center);
        label.set_wrap(true);
        label.set_wrap_mode(pango::WrapMode::WordChar);
        label.set_max_width_chars(60);
        class
            .into_iter()
            .for_each(|class| label.add_css_class(class));
        label
    };
    let (title, text) = (label(Some("title")), label(None));
    // The title has a larger font: with as many characters as the text it would
    // make the window half as wide again as a long text does.
    title.set_max_width_chars(36);
    title.set_visible(false);
    text.set_visible(false);
    let said = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
    said.set_margin_start(30);
    said.set_margin_end(30);
    said.append(&title);
    said.append(&text);
    let scrolled = gtk4::ScrolledWindow::new();
    scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scrolled.set_propagate_natural_height(true);
    // Or the window is as wide as the longest word, or as the buttons.
    scrolled.set_propagate_natural_width(true);
    scrolled.set_max_content_height(MAX_SAID);
    // Not only not focusable: a view in which nothing takes the focus would say
    // that it has taken it, and Tab would lead to nowhere.
    scrolled.set_focusable(false);
    scrolled.set_can_focus(false);
    // The title and the text are in it only while they are too high without, see
    // `Message::place_said`.
    scrolled.set_visible(false);

    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    row.add_css_class("dialog-action-area");
    row.set_homogeneous(true);
    row.set_hexpand(true);
    let buttons = [Answer::Cancel, Answer::Reject, Answer::Confirm].map(|answer| {
        let button = gtk4::Button::new();
        button.set_hexpand(true);
        // The core tells of no text that a Message has by nature.
        button.set_visible(answer == Answer::Confirm);
        if answer == Answer::Confirm {
            write(&button, "OK");
        }
        let shared = shared.clone();
        button.connect_clicked(move |_| {
            if let Some(shared) = shared.upgrade()
                && !shared.clicks.take_astray()
            {
                shared.signal(node, Signal::Answer(answer));
            }
        });
        row.append(&button);
        (answer, button)
    });
    // A long text is reached with the keyboard too, which scrolls it where it
    // has the focus. A short one is nothing to go to.
    let [_, _, (_, confirm)] = &buttons;
    let (view, confirm) = (scrolled.downgrade(), confirm.downgrade());
    scrolled.vadjustment().connect_changed(move |adjustment| {
        let (Some(view), Some(confirm)) = (view.upgrade(), confirm.upgrade()) else {
            return;
        };
        let is_long = adjustment.upper() > adjustment.page_size();
        if !is_long && view.is_focus() {
            confirm.grab_focus();
        }
        view.set_focusable(is_long);
        view.set_can_focus(is_long);
    });

    let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    actions.add_css_class("dialog-action-box");
    actions.append(&row);

    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
    content.add_css_class("dialog-vbox");
    // The theme paints the background of a window behind it; with the class, a
    // picture of the content has it too.
    content.add_css_class("background");
    content.add_css_class("nativane");
    content.append(&said);
    content.append(&scrolled);
    content.append(&actions);
    controls::keep_left_to_right(content.upcast_ref());
    window.set_child(Some(&content));

    let message = Message {
        window,
        content,
        said,
        scrolled,
        title,
        text,
        row,
        buttons,
    };
    message
        .window
        .set_default_widget(Some(message.button(Answer::Confirm)));
    message
}

impl Message {
    pub fn window(&self) -> &gtk4::Window {
        &self.window
    }

    pub fn button(&self, answer: Answer) -> &gtk4::Button {
        let [(_, cancel), (_, reject), (_, confirm)] = &self.buttons;
        match answer {
            Answer::Cancel => cancel,
            Answer::Reject => reject,
            Answer::Confirm => confirm,
        }
    }

    /// Writes a property that only a Message has, or its title.
    pub fn set(&self, property: PropertyId, value: &Value) {
        let shown = controls::text(value);
        match property {
            PropertyId::Title => {
                self.window.set_title(Some(&shown));
                self.title.set_text(&shown);
                self.title.set_visible(!shown.is_empty());
                self.place_said();
            }
            PropertyId::Text => {
                self.text.set_text(&shown);
                self.text.set_visible(!shown.is_empty());
                self.place_said();
            }
            _ => {
                let mut buttons = self.buttons.iter();
                let found = buttons.find(|(answer, _)| answer.property() == property);
                let Some((_, button)) = found else {
                    return;
                };
                // The focus does not go to another button when this one goes,
                // where the next key would press what nobody has chosen.
                let focus = gtk4::prelude::GtkWindowExt::focus(&self.window);
                let loses_focus = shown.is_empty() && focus.as_ref() == Some(button.upcast_ref());
                write(button, &shown);
                button.set_visible(!shown.is_empty());
                self.arrange();
                if loses_focus {
                    self.button(Answer::Confirm).grab_focus();
                }
            }
        }
    }

    /// Has the title and the text in the view that scrolls only while they are
    /// higher than it: Orca does not look into such a view for the text of an
    /// alert, and takes nothing else for it.
    fn place_said(&self) {
        let (_, width, ..) = self.said.measure(gtk4::Orientation::Horizontal, -1);
        let (_, height, ..) = self.said.measure(gtk4::Orientation::Vertical, width);
        let is_long = height > MAX_SAID;
        if is_long == self.scrolled.get_visible() {
            return;
        }
        if is_long {
            self.content.remove(&self.said);
            self.scrolled.set_child(Some(&self.said));
        } else {
            if self.scrolled.is_focus() {
                self.button(Answer::Confirm).grab_focus();
            }
            // Nothing to go to any more, and its adjustment will not say so.
            self.scrolled.set_focusable(false);
            self.scrolled.set_can_focus(false);
            self.scrolled.set_child(None::<&gtk4::Widget>);
            self.content.prepend(&self.said);
        }
        self.scrolled.set_visible(is_long);
    }

    /// Has the buttons side by side, or one below the other if they would be
    /// too wide so.
    pub fn arrange(&self) {
        let shown = self.buttons.iter().filter(|(_, b)| b.get_visible());
        let widths = shown.map(|(_, b)| b.measure(gtk4::Orientation::Horizontal, -1).1);
        // Side by side each is as wide as the widest.
        let (count, widest) = widths.fold((0, 0), |(n, max), width| (n + 1, width.max(max)));
        let screen = self.window.transient_for().and_then(|owner| {
            let monitor = WidgetExt::display(&owner).monitor_at_surface(&owner.surface()?)?;
            Some(monitor.geometry().width())
        });
        let most = screen.map_or(MAX_ROW, |screen| screen.min(MAX_ROW));
        let wanted = if count * widest > most {
            gtk4::Orientation::Vertical
        } else {
            gtk4::Orientation::Horizontal
        };
        if self.row.orientation() == wanted {
            return;
        }
        self.row.set_orientation(wanted);
        // Also in the order of Tab.
        let mut order: Vec<_> = self.buttons.iter().map(|(_, button)| button).collect();
        if wanted == gtk4::Orientation::Vertical {
            order.reverse();
        }
        let mut before = None;
        for button in order {
            self.row.reorder_child_after(button, before);
            before = Some(button);
        }
    }

    /// Tells assistive technology the name and the description: those of the
    /// application, and without them the title and the text.
    pub fn name(&self, label: &str, description: &str) {
        // The text itself: of a widget in `described-by`, GTK takes the
        // description, which a Label has none of.
        let text = self.text.text();
        let description = Some(description).filter(|it| !it.is_empty());
        let description = description.unwrap_or(&text);
        controls::describe_one(self.window.upcast_ref(), label, description);
        if label.is_empty() {
            let title: &gtk4::Accessible = self.title.upcast_ref();
            self.window
                .update_relation(&[accessible::Relation::LabelledBy(&[title])]);
        } else {
            self.window
                .reset_relation(gtk4::AccessibleRelation::LabelledBy);
        }
    }
}

/// Writes the text of a button, which wraps if it is longer than a line of the
/// text above it.
fn write(button: &gtk4::Button, shown: &str) {
    button.set_label(shown);
    if let Some(label) = button.child().and_downcast::<gtk4::Label>() {
        label.set_wrap(true);
        label.set_wrap_mode(pango::WrapMode::WordChar);
        label.set_max_width_chars(60);
        label.set_justify(gtk4::Justification::Center);
    }
}
