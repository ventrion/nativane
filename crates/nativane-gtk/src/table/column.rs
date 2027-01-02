//! A column of a Table: a GtkColumnViewColumn, in a widget that is never shown. It
//! stands for the node of the TableColumn, whose place on the screen is the header.

use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, pango};
use nativane_core::{COLUMN_WIDTH, EnumValue, PropertyId, SortOrder, TextAlign, Value};

use super::Table;
use super::cell::{self, Lane, Texts, as_line};
use crate::backend::MAX_SIZE;
use crate::controls::{describe_one, keep_left_to_right, text};

/// The least width that the user can drag a column to: with its edge something of its
/// header is left.
const LEAST_WIDTH: i32 = 40;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::rc::Rc;

    use gtk4::glib;
    use gtk4::subclass::prelude::*;
    use nativane_core::{SortOrder, TextAlign};

    use super::Lane;

    pub struct Column {
        pub column: gtk4::ColumnViewColumn,
        pub lane: Rc<Lane>,
        /// The properties of the node.
        pub text: RefCell<String>,
        pub width: Cell<Option<f64>>,
        pub grow: Cell<f64>,
        pub sort: Cell<SortOrder>,
        pub is_clickable: Cell<bool>,
        pub label: RefCell<String>,
        pub description: RefCell<String>,
        /// The width that the user has given it.
        pub dragged: Cell<Option<i32>>,
        /// Tells that the user has clicked the header.
        pub clicked: OnceCell<Box<dyn Fn()>>,
        /// What the Table hears of the width.
        pub followed: RefCell<Option<glib::SignalHandlerId>>,
    }

    impl Default for Column {
        fn default() -> Column {
            Column {
                column: glib::Object::new(),
                lane: Rc::new(Lane {
                    place: Cell::new(0),
                    align: Cell::new(TextAlign::Start),
                }),
                text: RefCell::default(),
                width: Cell::new(None),
                grow: Cell::new(0.0),
                sort: Cell::new(SortOrder::None),
                is_clickable: Cell::new(false),
                label: RefCell::default(),
                description: RefCell::default(),
                dragged: Cell::new(None),
                clicked: OnceCell::new(),
                followed: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Column {
        const NAME: &'static str = "NativaneTableColumn";
        type Type = super::Column;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for Column {}
    impl WidgetImpl for Column {}
}

glib::wrapper! {
    pub struct Column(ObjectSubclass<imp::Column>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Column {
    /// Calls `clicked` when the user has clicked the header.
    pub(crate) fn new(clicked: impl Fn() + 'static) -> Column {
        let column: Column = glib::Object::new();
        // Cannot fail, the column is new.
        let _ = column.imp().clicked.set(Box::new(clicked));
        column.shown().set_resizable(true);
        column
    }

    pub(super) fn shown(&self) -> &gtk4::ColumnViewColumn {
        &self.imp().column
    }

    pub(super) fn lane(&self) -> &Rc<Lane> {
        &self.imp().lane
    }

    /// Has the cells show the texts of this Table.
    pub(super) fn set_texts(&self, texts: &Rc<Texts>) {
        let factory = cell::factory(texts, self.lane());
        self.shown().set_factory(Some(&factory));
    }

    /// Calls `dragged` when the width changes, and nothing else any more.
    pub(super) fn follow(&self, dragged: impl Fn(&gtk4::ColumnViewColumn) + 'static) {
        let handler = self.shown().connect_fixed_width_notify(dragged);
        if let Some(before) = self.imp().followed.replace(Some(handler)) {
            self.shown().disconnect(before);
        }
    }

    fn table(&self) -> Option<Table> {
        let view = self.shown().column_view()?;
        view.ancestor(Table::static_type()).and_downcast()
    }

    /// The header, while the column is in a Table.
    pub(crate) fn header(&self) -> Option<gtk4::Widget> {
        let headers = self.shown().column_view()?.first_child()?;
        let mut headers = std::iter::successors(headers.first_child(), WidgetExt::next_sibling);
        headers.nth(self.lane().place.get())
    }

    /// The label and the arrow in the header.
    fn inside_header(&self) -> Option<(gtk4::Widget, gtk4::Label, gtk4::Widget)> {
        let both = self.header()?.first_child()?;
        let label = both.first_child().and_downcast()?;
        let arrow = both.last_child()?;
        Some((both, label, arrow))
    }

    /// The width that it asks for, and its share of what is left.
    pub(super) fn wanted_width(&self) -> (Option<f64>, f64) {
        match self.imp().dragged.get() {
            Some(width) => (Some(width.into()), 0.0),
            None => {
                let width = self.imp().width.get().unwrap_or(COLUMN_WIDTH);
                (Some(width.min(MAX_SIZE.into())), self.imp().grow.get())
            }
        }
    }

    /// The user has given it a width, or taken it back.
    pub(super) fn drag_to(&self, width: Option<i32>) {
        self.imp()
            .dragged
            .set(width.map(|width| width.max(LEAST_WIDTH)));
    }

    pub(super) fn is_clickable(&self) -> bool {
        self.imp().is_clickable.get()
    }

    /// The user has clicked the header.
    pub(crate) fn click(&self) {
        if let Some(clicked) = self.imp().clicked.get().filter(|_| self.is_clickable()) {
            clicked();
        }
    }

    /// Whether the header reacts to a click. GTK sorts by a column that has a sorter,
    /// which this one only pretends: the application does it.
    pub(crate) fn set_clickable(&self, is_clickable: bool) {
        self.imp().is_clickable.set(is_clickable);
        let sorter = is_clickable.then(|| gtk4::CustomSorter::new(|_, _| gtk4::Ordering::Equal));
        let write = || self.shown().set_sorter(sorter.as_ref());
        match self.table() {
            Some(table) => table.write(write),
            None => write(),
        }
        self.show_arrow();
    }

    /// Takes a property of the node.
    pub(crate) fn set(&self, property: PropertyId, value: &Value) {
        let imp = self.imp();
        match (property, value) {
            (PropertyId::Visible, _) => {
                let is_visible = *value == Value::Bool(true);
                if let Some(table) = self.table() {
                    table.end_drags();
                }
                self.shown().set_visible(is_visible);
                if let Some(table) = self.table().filter(|_| is_visible) {
                    table.put_cells_in_order();
                }
            }
            (PropertyId::Text, _) => {
                imp.text.replace(text(value));
                self.show_text();
                self.describe();
            }
            (PropertyId::Width, Value::Length(width)) => {
                imp.width.set(width.as_px());
                imp.dragged.set(None);
            }
            (PropertyId::Grow, Value::F64(grow)) => {
                imp.grow.set(*grow);
                imp.dragged.set(None);
            }
            (PropertyId::TextAlign, Value::Enum(EnumValue::TextAlign(align))) => {
                self.lane().align.set(*align);
                self.show_text();
                if let Some(table) = self.table() {
                    table.refresh();
                }
            }
            (PropertyId::Sort, Value::Enum(EnumValue::SortOrder(sort))) => {
                imp.sort.set(*sort);
                self.show_arrow();
            }
            (PropertyId::AccessibleLabel, _) => {
                imp.label.replace(text(value));
                self.describe();
            }
            (PropertyId::AccessibleDescription, _) => {
                imp.description.replace(text(value));
                self.describe();
            }
            _ => {}
        }
        if let Some(table) = self.table() {
            table.describe_again();
            table.queue_allocate();
        }
    }

    /// What the Table says of this column, if it shows it: the name, and an arrow where
    /// the rows are sorted by it.
    pub(super) fn heading(&self) -> Option<String> {
        let imp = self.imp();
        if !self.shown().is_visible() {
            return None;
        }
        let label = imp.label.borrow();
        let name = match label.is_empty() {
            true => imp.text.borrow(),
            false => label,
        };
        let mut heading = as_line(&name, MAX_SIZE);
        if heading.is_empty() {
            return None;
        }
        heading.push_str(match imp.sort.get() {
            SortOrder::None => "",
            SortOrder::Ascending => " \u{2191}",
            SortOrder::Descending => " \u{2193}",
        });
        Some(heading)
    }

    /// Writes everything into the header, which GTK makes anew when the column gets
    /// into a Table.
    pub(super) fn show(&self) {
        if let Some(header) = self.header() {
            keep_left_to_right(&header);
        }
        self.show_text();
        self.show_arrow();
        self.describe();
    }

    fn show_text(&self) {
        self.shown()
            .set_title(Some(&as_line(&self.imp().text.borrow(), MAX_SIZE)));
        if let Some((both, label, _)) = self.inside_header() {
            label.set_ellipsize(pango::EllipsizeMode::End);
            both.set_halign(match self.lane().align.get() {
                TextAlign::Start => gtk4::Align::Start,
                TextAlign::Center => gtk4::Align::Center,
                TextAlign::End => gtk4::Align::End,
            });
        }
    }

    /// Shows how the application says that the rows are sorted. GTK would show by which
    /// one header the user has sorted, and only if a click on it does something.
    pub(super) fn show_arrow(&self) {
        let sort = self.imp().sort.get();
        if let Some((_, _, arrow)) = self.inside_header() {
            for (class, is_it) in [
                ("ascending", sort == SortOrder::Ascending),
                ("descending", sort == SortOrder::Descending),
                ("unsorted", sort == SortOrder::None),
            ] {
                match is_it {
                    true => arrow.add_css_class(class),
                    false => arrow.remove_css_class(class),
                }
            }
            arrow.set_visible(sort != SortOrder::None);
        }
        if let Some(header) = self.header() {
            header.update_property(&[accessible::Property::Sort(match sort {
                SortOrder::None => gtk4::AccessibleSort::None,
                SortOrder::Ascending => gtk4::AccessibleSort::Ascending,
                SortOrder::Descending => gtk4::AccessibleSort::Descending,
            })]);
        }
    }

    /// Names the header by the text of the application, without the mark that the label
    /// may have in it, or by the label that it has for this.
    fn describe(&self) {
        let imp = self.imp();
        if let Some((_, label, _)) = self.inside_header() {
            label.update_property(&[accessible::Property::Label(&imp.text.borrow())]);
        }
        if let Some(header) = self.header() {
            describe_one(&header, &imp.label.borrow(), &imp.description.borrow());
        }
    }
}
