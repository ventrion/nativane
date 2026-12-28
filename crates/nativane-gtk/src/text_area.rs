//! The control of a TextArea: a `GtkTextView` in a `GtkScrolledWindow`, in a widget
//! that gives them the frame of the core, whatever GTK thinks they need.

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, glib};

/// The name of the widget in the style sheet.
pub(crate) const CSS_NAME: &str = "nativane-text-area";

/// How many lines it shows by nature.
const LINES: i32 = 4;

/// Between the border and the text, at the sides and above and below.
const MARGINS: [i32; 2] = [8, 6];

mod imp {
    use std::cell::Cell;

    use gtk4::glib;
    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;

    pub struct TextArea {
        pub scrolled: gtk4::ScrolledWindow,
        pub view: gtk4::TextView,
        /// The line and the character in it that the view began with before that was
        /// replaced by another text.
        pub lost: Cell<Option<(i32, i32)>>,
        /// Whether an input method composes in it.
        pub is_composing: Cell<bool>,
    }

    impl Default for TextArea {
        fn default() -> TextArea {
            TextArea {
                scrolled: super::frame(),
                view: gtk4::TextView::new(),
                lost: Cell::new(None),
                is_composing: Cell::new(false),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TextArea {
        const NAME: &'static str = "NativaneTextArea";
        type Type = super::TextArea;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name(super::CSS_NAME);
        }
    }

    impl ObjectImpl for TextArea {
        fn dispose(&self) {
            self.scrolled.unparent();
        }
    }

    impl WidgetImpl for TextArea {
        /// The core knows the natural size, see [`super::TextArea::natural_size`].
        fn measure(&self, _: gtk4::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            // Inside of the border there has to be room for the margins at least. What
            // is too much is cut off at the edge of this widget.
            let border = super::border();
            let [beside, above] = super::MARGINS;
            let width = width.max(border + 2 * beside + 1);
            let height = height.max(border + 2 * above + 1);
            // GTK wants to have asked before it allocates.
            let (least, ..) = self.scrolled.measure(gtk4::Orientation::Horizontal, -1);
            let vertical = gtk4::Orientation::Vertical;
            self.scrolled.measure(vertical, width.max(least));
            let whole = gtk4::Allocation::new(0, 0, width, height);
            self.scrolled.size_allocate(&whole, -1);
        }

        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            self.scrolled.child_focus(direction)
        }

        fn grab_focus(&self) -> bool {
            self.view.grab_focus()
        }
    }
}

glib::wrapper! {
    pub struct TextArea(ObjectSubclass<imp::TextArea>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

/// With the border that the theme gives it.
fn frame() -> gtk4::ScrolledWindow {
    let scrolled = gtk4::ScrolledWindow::new();
    scrolled.set_has_frame(true);
    scrolled
}

/// What the borders above and below take, and those at the sides.
fn border() -> i32 {
    let model = frame();
    model.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Never);
    model.set_child(Some(&gtk4::Box::new(gtk4::Orientation::Vertical, 0)));
    model.measure(gtk4::Orientation::Vertical, -1).1
}

impl TextArea {
    /// `changed` hears of each change of the text, whoever makes it, and `scrolled`
    /// whenever another part of it is shown.
    pub(crate) fn new(
        changed: impl Fn() + 'static,
        scrolled: impl Fn() + Clone + 'static,
    ) -> TextArea {
        let area: TextArea = glib::Object::new();
        let imp = area.imp();
        area.set_overflow(gtk4::Overflow::Hidden);
        let view = &imp.view;
        view.set_accepts_tab(false);
        view.set_left_margin(MARGINS[0]);
        view.set_right_margin(MARGINS[0]);
        view.set_top_margin(MARGINS[1]);
        view.set_bottom_margin(MARGINS[1]);
        view.update_property(&[accessible::Property::MultiLine(true)]);
        imp.scrolled.set_child(Some(view));
        imp.scrolled.set_parent(&area);
        area.set_wrap(true);
        for adjustment in [imp.scrolled.hadjustment(), imp.scrolled.vadjustment()] {
            let scrolled = scrolled.clone();
            adjustment.connect_value_changed(move |_| scrolled());
        }
        let weak = area.downgrade();
        view.connect_preedit_changed(move |_, composed| {
            if let Some(area) = weak.upgrade() {
                area.imp().is_composing.set(!composed.is_empty());
            }
        });
        view.buffer().connect_changed(move |_| changed());
        area
    }

    pub(crate) fn is_composing(&self) -> bool {
        self.imp().is_composing.get()
    }

    /// What has the focus and is named.
    pub(crate) fn view(&self) -> &gtk4::TextView {
        &self.imp().view
    }

    pub(crate) fn set_wrap(&self, wraps: bool) {
        // A word that is longer than the line is broken, as in a browser.
        self.view().set_wrap_mode(if wraps {
            gtk4::WrapMode::WordChar
        } else {
            gtk4::WrapMode::None
        });
    }

    pub(crate) fn text(&self) -> String {
        let buffer = self.view().buffer();
        let (start, end) = buffer.bounds();
        buffer.text(&start, &end, true).into()
    }

    /// The place of the caret, in characters.
    pub(crate) fn caret(&self) -> i32 {
        self.view().buffer().cursor_position()
    }

    /// Has an input method forget what it composes, which is for a text that goes.
    pub(crate) fn end_composition(&self) {
        self.view().reset_im_context();
    }

    /// Writes another text, and touches only what differs in it, or GTK would lay out all
    /// of it again. It keeps the lines in view by itself, unless the first of them goes. What the
    /// user did before cannot be undone any more, as it was done to another text.
    /// [`put_caret`] belongs after it.
    ///
    /// [`put_caret`]: TextArea::put_caret
    pub(crate) fn write(&self, old: &str, new: &str) {
        let same = |(a, b): &(char, char)| a == b;
        let start = old.chars().zip(new.chars()).take_while(same).count();
        let lengths = [old, new].map(|text| text.chars().count());
        let rest = lengths[0].min(lengths[1]) - start;
        let ends = old.chars().rev().zip(new.chars().rev()).take(rest);
        let end = ends.take_while(same).count();
        let between: String = {
            let count = lengths[1] - end - start;
            new.chars().skip(start).take(count).collect()
        };
        // GTK holds no more characters than this can count.
        let place = |characters: usize| i32::try_from(characters).unwrap_or(i32::MAX);
        let buffer = self.view().buffer();
        let view = self.view();
        let shown = view.visible_rect();
        let first = view.iter_at_location(shown.x(), shown.y());
        let first = first.filter(|_| shown.y() > 0 || shown.x() > 0);
        let lost = first.filter(|first| {
            let first = first.offset();
            place(start) < first && first < place(lengths[0] - end)
        });
        let lost = lost.map(|first| (first.line(), first.line_offset()));
        self.imp().lost.set(lost);
        buffer.begin_irreversible_action();
        let mut from = buffer.iter_at_offset(place(start));
        let mut to = buffer.iter_at_offset(place(lengths[0] - end));
        buffer.delete(&mut from, &mut to);
        buffer.insert(&mut from, &between);
        buffer.end_irreversible_action();
    }

    /// Puts the caret behind so many characters, -1 for the end, without a selection, and
    /// scrolls to the line that was the first in view before [`write`](TextArea::write).
    pub(crate) fn put_caret(&self, characters: i32) {
        let buffer = self.view().buffer();
        let place = if characters < 0 {
            buffer.end_iter()
        } else {
            buffer.iter_at_offset(characters)
        };
        buffer.place_cursor(&place);
        // Around such a place GTK lays the new text out before the next picture.
        if let Some((line, character)) = self.imp().lost.take() {
            let line = line.min(buffer.line_count() - 1);
            let mut first = buffer.iter_at_line(line).unwrap_or(place);
            first.set_line_offset(character.min(first.chars_in_line() - 1).max(0));
            let mark = buffer.create_mark(Some("nativane-first"), &first, true);
            self.view().scroll_to_mark(&mark, 0.0, true, 0.0, 0.0);
        }
    }

    /// As wide as a TextInput and four lines high, whatever is in it.
    pub(crate) fn natural_size(&self) -> (i32, i32) {
        // A new one has the font and the theme of now.
        let entry = gtk4::Entry::new();
        let (_, width, ..) = entry.measure(gtk4::Orientation::Horizontal, -1);
        let line = self.view().create_pango_layout(Some("")).pixel_size().1;
        (width, LINES * line + 2 * MARGINS[1] + border())
    }
}
