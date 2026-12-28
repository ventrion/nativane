//! The control of a TextArea: a `GtkTextView` in a `GtkScrolledWindow`, in a widget
//! that gives them the frame of the core, whatever GTK thinks they need.

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{TextIter, accessible, glib};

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
        /// Set while GTK changes the text in several steps, of which only the last
        /// one counts.
        pub steps: Cell<bool>,
        /// Where it was scrolled to before a new text was written.
        pub kept: Cell<Option<[f64; 2]>>,
    }

    impl Default for TextArea {
        fn default() -> TextArea {
            TextArea {
                scrolled: super::frame(),
                view: gtk4::TextView::new(),
                steps: Cell::new(false),
                kept: Cell::new(None),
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
    /// `changed` hears of each change of the text once, whoever makes it, and `scrolled`
    /// whenever another part of it is shown.
    pub(crate) fn new(
        changed: impl Fn() + Clone + 'static,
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
        area.listen(changed);
        area
    }

    /// GTK types over a selection, and undoes that, by taking a text out and then
    /// putting another in, and says after each that the text has changed.
    fn listen(&self, changed: impl Fn() + Clone + 'static) {
        let buffer = self.view().buffer();
        let begin = |area: &glib::WeakRef<TextArea>| {
            if let Some(area) = area.upgrade() {
                area.imp().steps.set(true);
            }
        };
        let end = {
            let changed = changed.clone();
            move |area: &glib::WeakRef<TextArea>| {
                if let Some(area) = area.upgrade() {
                    area.imp().steps.set(false);
                    changed();
                }
            }
        };
        let area = self.downgrade();
        buffer.connect_changed(move |_| {
            if area.upgrade().is_some_and(|area| !area.imp().steps.get()) {
                changed();
            }
        });
        for (before, after) in [
            ("begin-user-action", "end-user-action"),
            ("undo", "undo"),
            ("redo", "redo"),
        ] {
            let area = self.downgrade();
            buffer.connect_local(before, false, move |_| {
                begin(&area);
                None
            });
            let (area, end) = (self.downgrade(), end.clone());
            buffer.connect_local(after, true, move |_| {
                end(&area);
                None
            });
        }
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

    /// Writes another text, and touches only what differs in it, or GTK would lay out all
    /// of it again and forget where it was scrolled to. It cannot be undone, as in a
    /// `gtk::Entry`: the steps before it are about another text. [`put_caret`] belongs
    /// after it.
    ///
    /// [`put_caret`]: TextArea::put_caret
    pub(crate) fn write(&self, old: &str, new: &str) {
        let imp = self.imp();
        imp.kept.set(Some(self.position()));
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
        buffer.begin_irreversible_action();
        let mut from = buffer.iter_at_offset(place(start));
        let mut to = buffer.iter_at_offset(place(lengths[0] - end));
        buffer.delete(&mut from, &mut to);
        buffer.insert(&mut from, &between);
        buffer.end_irreversible_action();
    }

    /// Puts the caret behind so many characters, -1 for the end, without a selection, and
    /// scrolls back to where it was before [`write`](TextArea::write).
    pub(crate) fn put_caret(&self, characters: i32) {
        let buffer = self.view().buffer();
        let place: TextIter = if characters < 0 {
            buffer.end_iter()
        } else {
            buffer.iter_at_offset(characters)
        };
        buffer.place_cursor(&place);
        if let Some(kept) = self.imp().kept.take() {
            let scrolled = &self.imp().scrolled;
            scrolled.hadjustment().set_value(kept[0]);
            scrolled.vadjustment().set_value(kept[1]);
        }
    }

    fn position(&self) -> [f64; 2] {
        let scrolled = &self.imp().scrolled;
        [
            scrolled.hadjustment().value(),
            scrolled.vadjustment().value(),
        ]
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
