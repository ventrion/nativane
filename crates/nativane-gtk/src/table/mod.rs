//! The control of a Table: a GtkColumnView in a GtkScrolledWindow, in a widget of the
//! node's frame.
//!
//! GTK makes widgets for the rows around the view, about two hundred, and gives them
//! other rows as the user scrolls. That may happen while it lays out, and while it is
//! told of a change, so also in `apply`. So nothing here asks for a text: the
//! cells draw what the core has sent, and the core hears which rows are in view.

mod cell;
mod column;
mod rows;

use std::cell::RefCell;
use std::ops::Range;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, gdk, glib};
use nativane_core::{ScrollAxis, TableRows, column_widths};

use crate::backend::{MAX_SIZE, round};
use crate::controls;
use cell::Cell;
pub(crate) use column::Column;
use rows::Rows;
pub(crate) use rows::{Ranges, to_u32};

/// How many rows a Table is high by nature.
const NATURAL_ROWS: i32 = 10;

/// What a Table tells the backend.
pub enum Heard {
    /// The user has selected other rows.
    Choice,
    /// The user wants to open what is selected.
    Submit,
    /// Something has been scrolled.
    Scroll,
    /// These rows are in view.
    View(Range<usize>),
}

thread_local! {
    /// A Table with one row, in a window that is never shown: GTK makes no cells without
    /// one, and a Table that is empty or not shown yet has none.
    static MODEL: RefCell<Option<(gtk4::Window, Table)>> = const { RefCell::new(None) };
}

/// The font or the theme is another one. GTK does not tell a window that is not shown.
pub(crate) fn forget_sizes() {
    if let Some((window, _)) = MODEL.take() {
        window.destroy();
    }
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::ops::Range;
    use std::rc::Rc;

    use gtk4::glib;
    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;

    use super::cell::Texts;
    use super::{Column, Heard, Rows};

    /// A row to scroll to, and the size at which that has been done already.
    type Wanted = Option<(usize, Option<(i32, i32)>)>;

    pub struct Table {
        pub scrolled: gtk4::ScrolledWindow,
        pub view: gtk4::ColumnView,
        pub rows: Rows,
        pub texts: Rc<Texts>,
        /// In their order, invisible ones too.
        pub columns: RefCell<Vec<Column>>,
        /// The row to scroll to once GTK knows where it is.
        pub wanted: Cell<Wanted>,
        /// The rows in view that were told last.
        pub told: RefCell<Option<Range<usize>>>,
        /// Set while the control is written, so that nothing is heard of it.
        pub is_writing: Cell<bool>,
        pub is_allocating: Cell<bool>,
        /// Whether the user holds Enter.
        pub is_enter_held: Cell<bool>,
        pub hears: OnceCell<Box<dyn Fn(Heard)>>,
    }

    impl Default for Table {
        fn default() -> Table {
            Table {
                scrolled: gtk4::ScrolledWindow::new(),
                view: glib::Object::new(),
                rows: Rows::new(),
                texts: Rc::default(),
                columns: RefCell::default(),
                wanted: Cell::new(None),
                told: RefCell::default(),
                is_writing: Cell::new(false),
                is_allocating: Cell::new(false),
                is_enter_held: Cell::new(false),
                hears: OnceCell::new(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Table {
        const NAME: &'static str = "NativaneTable";
        type Type = super::Table;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for Table {
        fn dispose(&self) {
            self.scrolled.unparent();
        }
    }

    impl WidgetImpl for Table {
        /// The core knows the natural size, see [`super::Table::natural_size`].
        fn measure(&self, _: gtk4::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            self.obj().lay_out(width, height);
        }

        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            self.scrolled.child_focus(direction)
        }

        fn grab_focus(&self) -> bool {
            self.obj().take_focus()
        }
    }
}

glib::wrapper! {
    pub struct Table(ObjectSubclass<imp::Table>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Table {
    pub(crate) fn new(hears: impl Fn(Heard) + 'static) -> Table {
        let table: Table = glib::Object::new();
        let imp = table.imp();
        // Cannot fail, the table is new.
        let _ = imp.hears.set(Box::new(hears));
        table.set_overflow(gtk4::Overflow::Hidden);

        let view = &imp.view;
        view.set_model(Some(&imp.rows));
        view.set_reorderable(false);
        // Tab leaves the Table instead of going through its rows.
        view.set_tab_behavior(gtk4::ListTabBehavior::Item);
        imp.scrolled.set_child(Some(view));
        imp.scrolled.set_parent(&table);

        let weak = table.downgrade();
        imp.rows.connect_choice(move || {
            if let Some(table) = weak.upgrade() {
                table.hear(Heard::Choice);
            }
        });
        // A double click. `listen_to_enter` keeps the key from GTK.
        let weak = table.downgrade();
        view.connect_activate(move |_, row| {
            if let Some(table) = weak.upgrade() {
                let rows = &table.imp().rows;
                if !SelectionModelExt::is_selected(rows, row) {
                    rows.select_item(row, true);
                }
                table.hear(Heard::Submit);
            }
        });
        let weak = table.downgrade();
        if let Some(sorter) = view.sorter() {
            sorter.connect_changed(move |sorter, _| {
                let sorter = sorter.downcast_ref::<gtk4::ColumnViewSorter>();
                let column = sorter.and_then(gtk4::ColumnViewSorter::primary_sort_column);
                if let Some((table, column)) = weak.upgrade().zip(column) {
                    table.clicked(&column);
                }
            });
        }
        for adjustment in [imp.scrolled.vadjustment(), imp.scrolled.hadjustment()] {
            let weak = table.downgrade();
            adjustment.connect_value_changed(move |_| {
                if let Some(table) = weak.upgrade() {
                    table.hear(Heard::Scroll);
                    // Not in between, while GTK lays out.
                    if !table.imp().is_allocating.get() {
                        table.tell_view();
                    }
                }
            });
        }
        table.listen_to_enter();
        table
    }

    pub(crate) fn view(&self) -> &gtk4::ColumnView {
        &self.imp().view
    }

    fn hear(&self, heard: Heard) {
        if let Some(hears) = self.imp().hears.get() {
            hears(heard);
        }
    }

    /// Writes something into the control that GTK would tell as if the user did it.
    fn write<T>(&self, write: impl FnOnce() -> T) -> T {
        let was_writing = self.imp().is_writing.replace(true);
        let result = write();
        self.imp().is_writing.set(was_writing);
        result
    }

    // --------------------------------------------------------------- rows -----

    /// Shows what the core has sent. A row that stays keeps its widget.
    pub(crate) fn show(&self, rows: TableRows) {
        let imp = self.imp();
        let selected = rows.selected.clone();
        // First, as GTK binds the new rows at once.
        imp.texts.replace(rows);
        self.show_rows(&selected);
    }

    /// The rows may be higher or lower than before.
    pub(crate) fn sizes_changed(&self) {
        // Not what the core has sent last, as it does not send back what the user does.
        self.show_rows(&self.selected());
    }

    fn show_rows(&self, selected: &Ranges) {
        let imp = self.imp();
        let count = imp.texts.rows.borrow().count;
        // GTK counts the pixels of all rows in 32 bits.
        let most = i32::MAX / self.sizes().1.max(1) - 1;
        let count = to_u32(count).min(most.unsigned_abs());
        if count != imp.rows.n_items() {
            // Whether there is a bar.
            self.queue_allocate();
        }
        imp.rows.show(count, selected);
    }

    pub(crate) fn set_multiple(&self, is_multiple: bool) {
        self.imp().rows.set_multiple(is_multiple);
        let property = accessible::Property::MultiSelectable(is_multiple);
        self.view().update_property(&[property]);
    }

    /// The rows that the control shows as selected.
    pub(crate) fn selected(&self) -> Ranges {
        self.imp().rows.selected()
    }

    /// Selects these rows as the user does.
    pub(crate) fn choose(&self, rows: Ranges) {
        self.imp().rows.choose(rows);
    }

    fn refresh(&self) {
        self.imp().texts.refresh();
    }

    /// Tells which rows are in view, if that has changed.
    fn tell_view(&self) {
        let imp = self.imp();
        let Some(place) = imp.view.vadjustment() else {
            return;
        };
        let count = f64::from(imp.rows.n_items());
        let rows = if place.page_size() <= 0.0 {
            0.0..0.0
        } else if place.upper() <= place.page_size() {
            0.0..count
        } else {
            // They are all equally high.
            let height = (place.upper() / count).max(1.0);
            let end = (place.value() + place.page_size()) / height;
            (place.value() / height).floor()..end.ceil().min(count)
        };
        let rows = rows.start as usize..rows.end as usize;
        if imp.told.borrow().as_ref() != Some(&rows) {
            imp.told.replace(Some(rows.clone()));
            self.hear(Heard::View(rows));
        }
    }

    /// Brings a row into view, no further than needed: at once if GTK has given the
    /// Table its size, else with the next picture.
    pub(crate) fn scroll_to(&self, row: usize) {
        // One that is hidden keeps its place.
        if !self.is_visible() {
            return;
        }
        let imp = self.imp();
        imp.wanted.set(Some((row, None)));
        self.queue_allocate();
        let (width, height) = (self.width(), self.height());
        if width > 0 && height > 0 {
            self.lay_out(width, height);
            // GTK lays out again with its next picture. Should the Table have another
            // size by then, as after a change of the same turn, it scrolls again.
            imp.wanted.set(Some((row, Some((width, height)))));
        }
    }

    /// Lays out what is inside, and tells which rows are in view.
    fn lay_out(&self, width: i32, height: i32) {
        let imp = self.imp();
        imp.is_allocating.set(true);
        self.set_widths(width, height);
        self.allocate_inside(width, height);
        // Now GTK knows where the row is.
        let can_scroll = imp.view.vadjustment().is_some_and(|a| a.page_size() > 0.0);
        let wanted = imp.wanted.take().filter(|_| can_scroll);
        if let Some((row, done_at)) = wanted
            && done_at != Some((width, height))
        {
            self.scroll(row);
            self.allocate_inside(width, height);
        }
        imp.is_allocating.set(false);
        self.tell_view();
    }

    fn scroll(&self, row: usize) {
        let rows = &self.imp().rows;
        if let Some(last) = rows.n_items().checked_sub(1) {
            let row = to_u32(row).min(last);
            let flags = gtk4::ListScrollFlags::NONE;
            self.view().scroll_to(row, None, flags, None);
        }
    }

    // -------------------------------------------------------------- focus -----

    /// Gives the focus to the row that had it last, or to the first one.
    pub(crate) fn take_focus(&self) -> bool {
        let view = self.view();
        let focus = self.root().and_then(|root| root.focus());
        let is_inside = focus.is_some_and(|focus| focus.is_ancestor(view));
        let into_rows = || view.child_focus(gtk4::DirectionType::TabForward);
        // One without rows takes it itself.
        let list = || view.last_child().is_some_and(|list| list.grab_focus());
        is_inside || into_rows() || list()
    }

    /// Where the row with the focus will be in the Table, as GTK scrolls to it: from the
    /// top, and how high.
    pub(crate) fn focused_part(&self, focus: &gtk4::Widget) -> Option<(f64, f64)> {
        let cell = focus.first_child()?.first_child().and_downcast::<Cell>()?;
        let place = self.view().vadjustment()?;
        let (header, row) = (self.header_height(), self.sizes().1);
        let top = cell.position()? as f64 * f64::from(row);
        let most = top.min(place.upper() - place.page_size());
        let least = top + f64::from(row) - place.page_size();
        let position = place.value().max(least).min(most);
        Some((f64::from(header) + top - position, f64::from(row)))
    }

    /// Enter is a Submit of what is selected, wherever the focus is among the rows,
    /// and only once while it is held.
    fn listen_to_enter(&self) {
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let is_enter = |key| {
            let all = [gdk::Key::Return, gdk::Key::KP_Enter, gdk::Key::ISO_Enter];
            all.contains(&key)
        };
        let weak = self.downgrade();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let others = gdk::ModifierType::SHIFT_MASK
                | gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK;
            let table = weak.upgrade().filter(|_| is_enter(key));
            let Some(table) = table.filter(|_| !modifiers.intersects(others)) else {
                return glib::Propagation::Proceed;
            };
            if !table.imp().is_enter_held.replace(true) {
                table.hear(Heard::Submit);
            }
            glib::Propagation::Stop
        });
        let weak = self.downgrade();
        keys.connect_key_released(move |_, key, _, _| {
            if let Some(table) = weak.upgrade().filter(|_| is_enter(key)) {
                table.imp().is_enter_held.set(false);
            }
        });
        self.view().add_controller(keys);
        // It may be let go elsewhere.
        let focus = gtk4::EventControllerFocus::new();
        let weak = self.downgrade();
        focus.connect_leave(move |_| {
            if let Some(table) = weak.upgrade() {
                table.imp().is_enter_held.set(false);
            }
        });
        self.view().add_controller(focus);
    }

    // ------------------------------------------------------------ columns -----

    /// Ends a drag of a column's edge. GTK knows the column by its place, so after a
    /// change of the columns it would go on with another one.
    pub(super) fn end_drags(&self) {
        // The gestures are those of the row of headers.
        let Some(headers) = self.view().first_child() else {
            return;
        };
        let controllers = headers.observe_controllers();
        let all = (0..controllers.n_items()).filter_map(|n| controllers.item(n));
        for gesture in all.filter_map(|one| one.downcast::<gtk4::Gesture>().ok()) {
            gesture.reset();
        }
    }

    pub(crate) fn insert(&self, index: usize, column: &Column) {
        self.end_drags();
        let columns = &self.imp().columns;
        let index = index.min(columns.borrow().len());
        columns.borrow_mut().insert(index, column.clone());
        let weak = self.downgrade();
        let of = column.downgrade();
        let dragged = move |shown: &gtk4::ColumnViewColumn| {
            if let Some((table, column)) = weak.upgrade().zip(of.upgrade()) {
                table.dragged(&column, shown.fixed_width());
            }
        };
        column.follow(dragged);
        column.set_texts(&self.imp().texts);
        let view = self.view();
        self.write(|| view.insert_column(to_u32(index), column.shown()));
        self.count_columns();
        // GTK puts the header behind all others.
        if let Some(headers) = view.first_child()
            && let Some(header) = headers.last_child()
            && let Some(next) = children(&headers).nth(index)
            && next != header
        {
            header.insert_before(&headers, Some(&next));
        }
        self.put_cells_in_order();
        column.show();
        self.refresh();
        self.queue_allocate();
    }

    pub(crate) fn remove(&self, column: &Column) {
        self.end_drags();
        self.imp().columns.borrow_mut().retain(|c| c != column);
        column.follow(|_| {});
        self.write(|| self.view().remove_column(column.shown()));
        self.count_columns();
        self.refresh();
        self.queue_allocate();
    }

    fn count_columns(&self) {
        for (place, column) in self.imp().columns.borrow().iter().enumerate() {
            column.lane().place.set(place);
        }
    }

    /// GTK puts the cells of a column that is new or gets visible behind the others of
    /// their row. That shows nowhere, but it is the order in which a screen reader finds
    /// them.
    fn put_cells_in_order(&self) {
        let place = |cell: &gtk4::Widget| {
            let inside = cell.first_child().and_downcast::<Cell>();
            inside.map(|cell| cell.column())
        };
        let rows = self.view().last_child();
        for row in rows.iter().flat_map(children) {
            let mut cells: Vec<_> = children(&row).collect();
            if !cells.is_sorted_by_key(place) {
                cells.sort_by_key(place);
                for cell in &cells {
                    cell.insert_before(&row, None::<&gtk4::Widget>);
                }
            }
        }
    }

    /// GTK has another column to sort by.
    fn clicked(&self, shown: &gtk4::ColumnViewColumn) {
        if self.imp().is_writing.get() {
            return;
        }
        let columns = self.imp().columns.borrow().clone();
        if let Some(column) = columns.iter().find(|column| column.shown() == shown) {
            column.click();
            // GTK draws its own arrow after this signal.
            let column = column.downgrade();
            glib::idle_add_local_full(glib::Priority::HIGH, move || {
                if let Some(column) = column.upgrade() {
                    column.show_arrow();
                }
                glib::ControlFlow::Break
            });
        }
    }

    /// Clicks a header.
    pub(crate) fn click(&self, column: &Column) {
        let ascending = gtk4::SortType::Ascending;
        self.view().sort_by_column(Some(column.shown()), ascending);
    }

    /// The user drags the right edge of a column, or gives it its width back with a
    /// double click there. Those before it keep the width they have, or the edge would
    /// not be where the pointer is. Those after it share what is left.
    fn dragged(&self, dragged: &Column, width: i32) {
        if self.imp().is_writing.get() {
            return;
        }
        dragged.drag_to(u32::try_from(width).is_ok().then_some(width));
        if width >= 0 {
            let columns = self.imp().columns.borrow();
            for column in columns.iter().take_while(|column| *column != dragged) {
                if column.shown().is_visible() {
                    column.drag_to(Some(column.shown().fixed_width()));
                }
            }
        }
        self.queue_allocate();
    }

    // ------------------------------------------------------------- layout -----

    /// Gives each column its width in a Table of this size.
    fn set_widths(&self, width: i32, height: i32) {
        let imp = self.imp();
        let columns = imp.columns.borrow();
        let shown = columns.iter().filter(|column| column.shown().is_visible());
        let shown: Vec<&Column> = shown.collect();
        let wanted: Vec<_> = shown.iter().map(|column| column.wanted_width()).collect();
        let rows = i64::from(self.sizes().1) * i64::from(imp.rows.n_items());
        let has_bar = rows > i64::from(height) - i64::from(self.header_height());
        let bar = if has_bar { self.bar() } else { 0.0 };
        let mut end = 0.0;
        for (column, width) in shown
            .iter()
            .zip(column_widths(&wanted, f64::from(width) - bar))
        {
            let start = end;
            end += width;
            let width = (round(end) - round(start)).min(MAX_SIZE);
            self.write(|| column.shown().set_fixed_width(width));
        }
    }

    /// The room that the vertical bar takes, if there is one.
    fn bar(&self) -> f64 {
        controls::insets(&self.imp().scrolled, ScrollAxis::Vertical).right()
    }

    /// Gives the GtkScrolledWindow the whole Table, also where GTK wants more for it, but
    /// for the header, below which the rows would have less than no height.
    fn allocate_inside(&self, width: i32, height: i32) {
        let scrolled = &self.imp().scrolled;
        let bar = controls::insets(scrolled, ScrollAxis::Horizontal).bottom();
        let height = height.max(self.header_height() + round(bar));
        // GTK wants to have asked before it allocates.
        let (least, ..) = scrolled.measure(gtk4::Orientation::Horizontal, -1);
        scrolled.measure(gtk4::Orientation::Vertical, width.max(least));
        scrolled.size_allocate(&gtk4::Allocation::new(0, 0, width, height), -1);
    }

    fn header_height(&self) -> i32 {
        let header = self.view().first_child();
        header.map_or(0, |header| {
            header.measure(gtk4::Orientation::Vertical, -1).1
        })
    }

    /// The height of the header and of a row by nature.
    fn sizes(&self) -> (i32, i32) {
        MODEL.with_borrow_mut(|model| {
            let (_, model) = model.get_or_insert_with(|| {
                let table = Table::new(|_| {});
                table.insert(0, &Column::new(|| {}));
                table.imp().rows.show(1, &Ranges::default());
                let window = gtk4::Window::new();
                window.set_child(Some(&table));
                (window, table)
            });
            let rows = model.view().last_child();
            let row = rows.map_or(0, |rows| rows.measure(gtk4::Orientation::Vertical, -1).1);
            (model.header_height(), row)
        })
    }

    /// As wide as the visible columns, with the bar if it takes room, and ten rows
    /// high.
    pub(crate) fn natural_size(&self) -> (i32, i32) {
        let columns = self.imp().columns.borrow();
        let shown = columns.iter().filter(|column| column.shown().is_visible());
        let wanted: Vec<_> = shown.map(Column::wanted_width).collect();
        let width: f64 = column_widths(&wanted, 0.0).iter().sum();
        let (header, row) = self.sizes();
        let width = round((width + self.bar()).ceil()).min(MAX_SIZE);
        (width, header + NATURAL_ROWS * row)
    }
}

fn children(widget: &gtk4::Widget) -> impl Iterator<Item = gtk4::Widget> + use<> {
    std::iter::successors(widget.first_child(), WidgetExt::next_sibling)
}
