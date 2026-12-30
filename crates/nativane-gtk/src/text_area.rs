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
        /// Whether an input method composes in it.
        pub is_composing: Cell<bool>,
    }

    impl Default for TextArea {
        fn default() -> TextArea {
            TextArea {
                scrolled: super::frame(),
                view: gtk4::TextView::new(),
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
        crate::clipboard::copy_from_area(view);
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
    /// of it again. What the user did before cannot be undone any more, as it was done to
    /// another text. [`put_caret`] belongs after it.
    ///
    /// GTK keeps the first line in view in its place as long as the beginning of that line
    /// is there. So where it is among what differs, the text before it and the text from
    /// there on are replaced one after the other, and the line break between them stays.
    ///
    /// [`put_caret`]: TextArea::put_caret
    pub(crate) fn write(&self, old: &str, new: &str) {
        let view = self.view();
        let buffer = view.buffer();
        buffer.begin_irreversible_action();
        let (first, _) = view.line_at_y(view.visible_rect().y());
        let first = Some(first).filter(|first| {
            let change = Change::between(old, new);
            let first = usize::try_from(first.offset()).unwrap_or(0);
            change.start < first && first < change.end
        });
        let halves = first.and_then(|first| {
            let line = usize::try_from(first.line()).ok()?;
            let old = old.split_at(byte_of(old, usize::try_from(first.offset()).ok()?));
            // The same line of the new text, or its last one.
            let breaks = new.match_indices('\n').take(line).last();
            let new = new.split_at(breaks.map(|(at, _)| at + 1)?);
            Some((first.offset(), old, new))
        });
        if let Some((middle, old, new)) = halves {
            Change::between(old.1, new.1).make(&buffer, middle);
            Change::between(old.0, new.0).make(&buffer, 0);
        } else {
            Change::between(old, new).make(&buffer, 0);
        }
        buffer.end_irreversible_action();
    }

    /// Puts the caret behind so many characters, -1 for the end, without a selection.
    pub(crate) fn put_caret(&self, characters: i32) {
        let buffer = self.view().buffer();
        let place = if characters < 0 {
            buffer.end_iter()
        } else {
            buffer.iter_at_offset(characters)
        };
        buffer.place_cursor(&place);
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

/// The one place where two texts differ: the characters of the old one from `start` to
/// `end`, and what the new one has instead.
struct Change<'a> {
    start: usize,
    end: usize,
    new: &'a str,
}

impl Change<'_> {
    fn between<'a>(old: &str, new: &'a str) -> Change<'a> {
        let same = |(a, b): &(char, char)| a == b;
        let start = old.chars().zip(new.chars()).take_while(same).count();
        let [old_length, new_length] = [old, new].map(|text| text.chars().count());
        let rest = old_length.min(new_length) - start;
        let ends = old.chars().rev().zip(new.chars().rev()).take(rest);
        let after = ends.take_while(same).count();
        Change {
            start,
            end: old_length - after,
            new: &new[byte_of(new, start)..byte_of(new, new_length - after)],
        }
    }

    /// Makes it in the text that begins behind `offset` characters.
    fn make(&self, buffer: &gtk4::TextBuffer, offset: i32) {
        // GTK holds no more characters than this can count.
        let place = |characters| offset + i32::try_from(characters).unwrap_or(i32::MAX - offset);
        let mut start = buffer.iter_at_offset(place(self.start));
        let mut end = buffer.iter_at_offset(place(self.end));
        buffer.delete(&mut start, &mut end);
        buffer.insert(&mut start, self.new);
    }
}

/// Where in a text the character with this number begins.
fn byte_of(text: &str, character: usize) -> usize {
    let mut characters = text.char_indices();
    characters.nth(character).map_or(text.len(), |(at, _)| at)
}
