//! The widget in each cell of a Table, which draws the text of its place.
//!
//! It is as high as a line of its font and asks for no width, whatever the text is. So a
//! row is as high as any other, and to show another text it only has to be drawn anew.
//! A GtkLabel would have the whole list laid out for each text.

use std::cell::{Cell as Shared, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, glib, graphene, pango};
use nativane_core::{TableRows, TextAlign};

use crate::controls::{left_to_right, without_nul};

/// What a Table shows, for its cells to read when GTK draws them.
#[derive(Default)]
pub struct Texts {
    pub rows: RefCell<TableRows>,
    /// The cells that GTK has made.
    cells: RefCell<Vec<glib::WeakRef<Cell>>>,
}

/// What the cells of one column share.
pub struct Lane {
    /// The place of the column in its Table, invisible ones counted.
    pub place: Shared<usize>,
    pub align: Shared<TextAlign>,
}

impl Texts {
    /// Shows other rows. A cell whose row is the same is left alone.
    pub fn replace(&self, rows: TableRows) {
        let old = self.rows.replace(rows);
        for cell in self.cells() {
            let is_same = cell.position().is_none_or(|place| {
                let rows = self.rows.borrow();
                match (old.get(place), rows.get(place)) {
                    (Some(old), Some(new)) => Arc::ptr_eq(old, new),
                    (old, new) => old.is_none() && new.is_none(),
                }
            });
            if !is_same {
                cell.refresh();
            }
        }
    }

    /// Has all cells drawn anew, as after a change of the columns.
    pub fn refresh(&self) {
        self.cells().iter().for_each(Cell::refresh);
    }

    fn cells(&self) -> Vec<Cell> {
        let cells = self.cells.borrow();
        cells.iter().filter_map(glib::WeakRef::upgrade).collect()
    }
}

mod imp {
    use std::cell::{Cell as Shared, OnceCell};
    use std::rc::Rc;

    use gtk4::glib;
    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;

    use super::{Lane, Texts};

    #[derive(Default)]
    pub struct Cell {
        pub texts: OnceCell<Rc<Texts>>,
        pub lane: OnceCell<Rc<Lane>>,
        pub position: Shared<Option<usize>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Cell {
        const NAME: &'static str = "NativaneTableCell";
        type Type = super::Cell;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk4::AccessibleRole::Label);
            class.set_css_name("label");
        }
    }

    impl ObjectImpl for Cell {}

    impl WidgetImpl for Cell {
        fn measure(&self, orientation: gtk4::Orientation, _: i32) -> (i32, i32, i32, i32) {
            match orientation {
                gtk4::Orientation::Vertical => {
                    let (height, _) = self.obj().line();
                    (height, height, -1, -1)
                }
                _ => (0, 0, -1, -1),
            }
        }

        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            self.obj().draw(snapshot);
        }

        /// The widgets that GTK keeps out of sight are not kept up to date.
        fn map(&self) {
            self.parent_map();
            self.obj().refresh();
        }

        fn root(&self) {
            self.parent_root();
            // The cell and the row that GTK has made around it.
            let around = std::iter::successors(self.obj().parent(), WidgetExt::parent);
            for widget in around.take(2) {
                widget.set_direction(gtk4::TextDirection::Ltr);
            }
        }
    }
}

glib::wrapper! {
    pub struct Cell(ObjectSubclass<imp::Cell>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Cell {
    fn new(texts: &Rc<Texts>, lane: &Rc<Lane>) -> Cell {
        let cell: Cell = glib::Object::new();
        cell.set_direction(gtk4::TextDirection::Ltr);
        // Cannot fail, the cell is new.
        let _ = cell.imp().texts.set(Rc::clone(texts));
        let _ = cell.imp().lane.set(Rc::clone(lane));
        texts.cells.borrow_mut().push(cell.downgrade());
        cell
    }

    /// The place of its row.
    pub(crate) fn position(&self) -> Option<usize> {
        self.imp().position.get()
    }

    /// The place of its column.
    pub(crate) fn column(&self) -> Option<usize> {
        self.imp().lane.get().map(|lane| lane.place.get())
    }

    fn set_position(&self, position: Option<usize>) {
        self.imp().position.set(position);
        self.refresh();
    }

    /// Does something with the text of its place, which is empty until the core has it.
    fn with_text<T>(&self, with: impl FnOnce(&str) -> T) -> T {
        let (texts, lane) = (self.imp().texts.get(), self.imp().lane.get());
        let rows = texts.map(|texts| texts.rows.borrow());
        let row = rows.as_ref().zip(self.position());
        let row = row.and_then(|(rows, position)| rows.get(position));
        let text = row.zip(lane).and_then(|(row, lane)| {
            let text = row.cells.get(lane.place.get())?;
            Some(text.as_str())
        });
        with(text.unwrap_or_default())
    }

    fn refresh(&self) {
        if self.is_mapped() {
            let name = self.with_text(without_nul);
            self.update_property(&[accessible::Property::Label(&name)]);
            self.queue_draw();
        }
    }

    /// The height of a line, and where its letters stand.
    fn line(&self) -> (i32, i32) {
        let layout = self.create_pango_layout(None);
        (layout.pixel_size().1, layout.baseline())
    }

    fn draw(&self, snapshot: &gtk4::Snapshot) {
        let width = self.width();
        let text = self.with_text(|text| as_line(text, width));
        if text.is_empty() {
            return;
        }
        let layout = self.create_pango_layout(Some(&text));
        layout.set_ellipsize(pango::EllipsizeMode::End);
        layout.set_width(width.saturating_mul(pango::SCALE));
        let align = self.imp().lane.get().map(|lane| lane.align.get());
        layout.set_alignment(match align {
            Some(TextAlign::Center) => pango::Alignment::Center,
            Some(TextAlign::End) => pango::Alignment::Right,
            _ => pango::Alignment::Left,
        });
        // A letter of another font may be higher than the line.
        let (_, baseline) = self.line();
        let above = f64::from(baseline - layout.baseline()) / f64::from(pango::SCALE);
        snapshot.translate(&graphene::Point::new(0.0, above.round() as f32));
        snapshot.append_layout(&layout, &self.color());
    }
}

/// A text as one line, with a space for each line break, as in a browser. What cannot
/// be seen in this width of a very long one is left out: laying it out takes long.
pub(crate) fn as_line(text: &str, width: i32) -> String {
    let most = usize::try_from(width).unwrap_or(0) + 1;
    let end = text.char_indices().nth(most).map(|(end, _)| end);
    let text = text[..end.unwrap_or(text.len())].replace("\r\n", " ");
    let is_break = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    left_to_right(without_nul(&text.replace(is_break, " ")))
}

/// What makes the cells of a column, and gives them their rows.
pub(crate) fn factory(texts: &Rc<Texts>, lane: &Rc<Lane>) -> gtk4::SignalListItemFactory {
    let factory = gtk4::SignalListItemFactory::new();
    let (texts, lane) = (Rc::clone(texts), Rc::clone(lane));
    let all = Rc::clone(&texts);
    factory.connect_setup(move |_, item| {
        if let Some(item) = item.downcast_ref::<gtk4::ColumnViewCell>() {
            item.set_child(Some(&Cell::new(&texts, &lane)));
        }
    });
    let cell = |item: &glib::Object| {
        let item = item.downcast_ref::<gtk4::ColumnViewCell>()?;
        Some((item.child().and_downcast::<Cell>()?, item.position()))
    };
    factory.connect_bind(move |_, item| {
        if let Some((cell, position)) = cell(item) {
            cell.set_position(Some(position as usize));
        }
    });
    factory.connect_teardown(move |_, item| {
        let gone = cell(item).map(|(cell, _)| cell);
        let mut cells = all.cells.borrow_mut();
        cells.retain(|cell| cell.upgrade().is_some_and(|cell| Some(cell) != gone));
    });
    factory
}
