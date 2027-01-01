//! Records: many items with keys, which change in place (ADR 0022).
//!
//! The functions of the application that read the items run in
//! [`Application::compute`] or a recomputation, in which nothing can be changed. So
//! the items are never borrowed twice.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::ops::Range;
use std::rc::{Rc, Weak};

use indexmap::IndexSet;
use nativane_core::{
    Application, MAX_RECORDS, NodeId, PropertyId, RecordSource, RowSource, SignalId, UsageError,
};

use crate::error::Call;
use crate::generated::{List, SortOrder, Table, TableColumn};
use crate::node::Child;
use crate::signal::{Signal, derive, derive_with, store, store_records};
use crate::sorted::{Order, Sorted};
use crate::ui::{Ui, column_clicks, computing, reads};

/// Many items of the application, each with a key, which a [`Table`] shows.
/// [`Ui::records`] makes them.
///
/// They read like a [`State`](crate::State) with a list, and are `Copy` like it. But
/// a change copies and compares nothing except the record that it is about, and
/// finds it by its key without a search. So 100,000 records are no more trouble than
/// ten.
///
/// ```
/// # use nativane::Ui;
/// #[derive(Clone)]
/// struct File {
///     path: String,
///     size: u64,
/// }
///
/// # fn read_folder() -> Vec<File> { Vec::new() }
/// # fn build(ui: Ui) {
/// let files = ui.records(read_folder(), |file: &File| file.path.clone());
/// ui.label().text(files.map(|files| format!("{} files", files.len())));
/// ui.table()
///     .child(ui.table_column().text("Name"))
///     .child(ui.table_column().text("Size"))
///     .records(files, |file| [file.path.clone(), format!("{} kB", file.size)]);
///
/// files.update("src/main.rs", |file| file.size = 12);
/// files.sort_by(|a, b| a.size.cmp(&b.size));
/// # }
/// ```
///
/// The key is a text that belongs to one record alone and stays the same, such as a
/// path or the number in a database. Two records with the same key are an error, and
/// so is an empty key.
///
/// The functions that make a key, the texts of a row or an order only compute: they
/// change nothing, like the closure of a [`map`](Self::map). A change from there is
/// an error.
///
/// # Many records at once
///
/// [`insert`](Self::insert) and [`remove`](Self::remove) move every record after the
/// one they are about. So take many records out with one [`set`](Self::set) of those
/// that stay, and put many in the same way: 2,000 removals at the front of 100,000
/// records take most of a second.
///
/// # Memory
///
/// Like a state, this is never freed itself, so do not make it again and again. What
/// is in it is: [`set`](Self::set) and [`remove`](Self::remove) drop the records that
/// go. The last ones stay when the application ends or no Table shows them any more,
/// unless `set` replaces them by none.
pub struct Records<T: 'static>(&'static Shared<T>);

impl<T> Clone for Records<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Records<T> {}

struct Shared<T> {
    ui: Ui,
    /// `None` if it could not be made. That was reported, so whatever is done
    /// with it is not.
    id: Option<SignalId>,
    key: Box<dyn Fn(&T) -> String>,
    items: Rc<RefCell<Items<T>>>,
    /// The Tables that show them. Each ends with what the core has of it.
    tables: RefCell<Vec<Weak<NodeId>>>,
    /// The keys whose records [`update`](Records::update) changes a copy of just
    /// now, the innermost last, and whether that record was replaced meanwhile.
    updating: RefCell<Updating>,
    /// The order in which they are kept, if [`keep_sorted`](Records::keep_sorted)
    /// has given them one.
    sorted: RefCell<Option<Sorted<T>>>,
}

type Updating = Vec<(String, bool)>;

/// One of them. It goes with its call, also if the change panics.
struct Watch<'a> {
    updating: &'a RefCell<Updating>,
    depth: usize,
}

impl<'a> Watch<'a> {
    fn new(updating: &'a RefCell<Updating>, key: &str) -> Watch<'a> {
        let depth = updating.borrow().len();
        updating.borrow_mut().push((key.to_owned(), false));
        Watch { updating, depth }
    }

    fn is_replaced(&self) -> bool {
        let updating = self.updating.borrow();
        updating
            .get(self.depth)
            .is_some_and(|(_, replaced)| *replaced)
    }
}

impl Drop for Watch<'_> {
    fn drop(&mut self) {
        self.updating.borrow_mut().truncate(self.depth);
    }
}

/// Both have the same length and order.
struct Items<T> {
    all: Vec<T>,
    keys: IndexSet<String>,
}

impl<T> Default for Items<T> {
    fn default() -> Self {
        Items {
            all: Vec::new(),
            keys: IndexSet::new(),
        }
    }
}

impl<T> Items<T> {
    /// Fails if two have the same key.
    fn new(all: Vec<T>, key: &dyn Fn(&T) -> String) -> Result<Items<T>, UsageError> {
        check_number(all.len())?;
        let mut keys = IndexSet::with_capacity(all.len());
        for item in &all {
            let (place, is_new) = keys.insert_full(named(key(item))?);
            if !is_new {
                let key = keys.get_index(place).cloned().unwrap_or_default();
                return Err(UsageError::EqualKeys(key));
            }
        }
        Ok(Items { all, keys })
    }

    /// Puts at each place the item that `order` names for it by its present place.
    fn reorder(&mut self, mut order: Vec<usize>) {
        for start in 0..order.len() {
            // Follows the items that take each other's places in turn.
            let mut place = start;
            loop {
                let from = std::mem::replace(&mut order[place], place);
                if from == start {
                    break;
                }
                self.all.swap(place, from);
                self.keys.swap_indices(place, from);
                place = from;
            }
        }
    }
}

/// The key, if a record can have it: an empty one would name none.
fn named(key: String) -> Result<String, UsageError> {
    match key.is_empty() {
        true => Err(UsageError::EmptyKey),
        false => Ok(key),
    }
}

fn check_number(count: usize) -> Result<(), UsageError> {
    match count > MAX_RECORDS {
        true => Err(UsageError::TooManyRecords(count)),
        false => Ok(()),
    }
}

/// The value of the `sort` of a column, ascending, descending or with `None` none.
fn arrow(is_reversed: Option<bool>) -> Result<nativane_core::Value, UsageError> {
    let order = match is_reversed {
        None => SortOrder::None,
        Some(false) => SortOrder::Ascending,
        Some(true) => SortOrder::Descending,
    };
    Ok(crate::property::IntoValue::<SortOrder>::into_value(order)?)
}

/// What a Table has to know of a change.
enum Change {
    /// Other records, or another order.
    All,
    /// The content of the one at this place.
    One(usize),
}

impl<T: 'static> Records<T> {
    pub(crate) fn new(
        ui: Ui,
        call: Call,
        all: Vec<T>,
        key: impl Fn(&T) -> String + 'static,
    ) -> Records<T> {
        let app = ui.upgrade();
        let items = match &app {
            Ok(app) => app.compute(|| computing(ui, || Items::new(all, &key))),
            Err(_) => Items::new(all, &key),
        };
        let made = app.and_then(|app| app.create_source());
        let id = made.map_err(|error| ui.report(call.error(error))).ok();
        let items = items.unwrap_or_else(|error| {
            ui.report(call.error(error));
            Items::default()
        });
        // Leaked on purpose (ADR 0010).
        Records(Box::leak(Box::new(Shared {
            ui,
            id,
            key: Box::new(key),
            items: Rc::new(RefCell::new(items)),
            tables: RefCell::default(),
            updating: RefCell::default(),
            sorted: RefCell::default(),
        })))
    }

    /// A copy of the record with this key.
    ///
    /// An error in a closure that computes a signal, which would not follow the record:
    /// [`selected`](Self::selected) gives a signal of it. So is [`all`](Self::all), for
    /// which there is [`map`](Self::map).
    pub fn get(&self, key: &str) -> Option<T>
    where
        T: Clone,
    {
        self.is_read();
        self.copy(key)
    }

    /// Reports it if the function of a signal does not follow them.
    fn is_read(&self) {
        if let Some(id) = self.0.id {
            reads(self.0.ui, id, || UsageError::UnnamedRecords);
        }
    }

    fn copy(&self, key: &str) -> Option<T>
    where
        T: Clone,
    {
        self.compute(|| {
            let items = self.0.items.borrow();
            items.all.get(items.keys.get_index_of(key)?).cloned()
        })
    }

    /// A copy of all records, in their order.
    ///
    /// ```
    /// # #[derive(Clone)]
    /// # struct Task { title: String }
    /// # fn build(ui: nativane::Ui, tasks: nativane::Records<Task>) {
    /// ui.button().text("Print").on_click(move || {
    ///     for task in tasks.all() {
    ///         println!("{}", task.title);
    ///     }
    /// });
    /// # }
    /// ```
    pub fn all(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.is_read();
        self.compute(|| self.0.items.borrow().all.clone())
    }

    /// A signal whose value is `f` of all records, in their order. It is computed
    /// again after every change of one of them.
    ///
    /// ```
    /// # struct Task { title: String, is_done: bool }
    /// # fn build(ui: nativane::Ui, tasks: nativane::Records<Task>) {
    /// let open = tasks.map(|tasks| tasks.iter().filter(|task| !task.is_done).count());
    /// ui.label().text(open.map(|open| format!("{open} open")));
    /// # }
    /// ```
    #[must_use = "a signal that nothing follows has no effect"]
    #[track_caller]
    pub fn map<U: PartialEq + 'static>(&self, mut f: impl FnMut(&[T]) -> U + 'static) -> Signal<U> {
        let call = self.0.ui.call("Records", "map");
        let items = Rc::clone(&self.0.items);
        let compute = move || Some(f(&items.borrow().all));
        derive(self.0.ui, call, &[self.0.id], compute, store)
    }

    /// A signal of the records with these keys, such as those that are selected in a
    /// [`Table`]. They are in the order of the records, and a key that no record has, as
    /// that of one that was removed, is left out. The signal follows both, and copies only
    /// these records:
    ///
    /// ```
    /// # #[derive(Clone)]
    /// # struct Task { title: String }
    /// # fn build(ui: nativane::Ui, tasks: nativane::Records<Task>) {
    /// let chosen = ui.state(Vec::new());
    /// ui.table()
    ///     .child(ui.table_column().text("Task"))
    ///     .records(tasks, |task| [task.title.clone()])
    ///     .selection(chosen)
    ///     .on_change(move |keys| chosen.set(keys));
    /// let title = tasks.selected(&chosen).map(|found| match &found[..] {
    ///     [] => String::from("Nothing is selected"),
    ///     [task] => task.title.clone(),
    ///     several => format!("{} tasks", several.len()),
    /// });
    /// ui.label().text(title);
    /// # }
    /// ```
    ///
    /// Records are not compared, so it counts as changed with every change of a record,
    /// unless none is selected.
    #[must_use = "a signal that nothing follows has no effect"]
    #[track_caller]
    pub fn selected(&self, keys: &Signal<Vec<String>>) -> Signal<Vec<T>>
    where
        T: Clone,
    {
        let call = self.0.ui.call("Records", "selected");
        let items = Rc::clone(&self.0.items);
        let compute = keys.reader(move |keys| {
            let items = items.borrow();
            let places = keys.iter().filter_map(|key| items.keys.get_index_of(key));
            let mut places: Vec<usize> = places.collect();
            places.sort_unstable();
            places.dedup();
            let records = places.into_iter().map(|place| items.all[place].clone());
            records.collect()
        });
        derive_with(self.0.ui, call, self.0.id, keys, compute, store_records)
    }

    /// Puts a record in the place of the one with the same key, or after all others
    /// if there is none.
    #[track_caller]
    pub fn put(&self, record: T) {
        self.change("put", |app| {
            let key = named(self.compute_in(app, || (self.0.key)(&record)))?;
            let (place, count) = self.place(&key);
            if let Some(place) = place {
                let old = self.replace(app, place, record)?;
                self.replaced(Some(&key));
                drop(old);
                return Ok(());
            }
            self.check(app, count + 1)?;
            let sorted = self.0.sorted.borrow();
            let place = match &*sorted {
                Some(sorted) => self.compute_in(app, || {
                    sorted.place_of_new(&self.0.items.borrow().all, &record)
                }),
                None => count,
            };
            drop(sorted);
            self.commit(app, Change::All, |items| {
                items.all.insert(place, record);
                items.keys.shift_insert(place, key);
            })
        });
    }

    /// Puts `record` where the one at `from` is, or where it belongs, and returns the
    /// one that it replaces.
    fn replace(&self, app: &Application, from: usize, record: T) -> Result<T, UsageError> {
        let sorted = self.0.sorted.borrow();
        let to = match &*sorted {
            Some(sorted) => self.compute_in(app, || {
                sorted.place_of_changed(&self.0.items.borrow().all, from, &record)
            }),
            None => from,
        };
        drop(sorted);
        let what = match from == to {
            true => Change::One(from),
            false => Change::All,
        };
        self.commit(app, what, |items| {
            let old = std::mem::replace(&mut items.all[from], record);
            if to < from {
                items.all[to..=from].rotate_right(1);
            } else {
                items.all[from..=to].rotate_left(1);
            }
            items.keys.move_index(from, to);
            old
        })
    }

    /// Puts another record in, so that it is at `index` afterwards, counted from 0.
    ///
    /// An error, which changes nothing, if there is one with the same key, if
    /// `index` is past the end, or if the records are [kept sorted](Self::keep_sorted).
    #[track_caller]
    pub fn insert(&self, index: usize, record: T) {
        self.change("insert", |app| {
            self.check_unsorted()?;
            let key = named(self.compute_in(app, || (self.0.key)(&record)))?;
            let (place, count) = self.place(&key);
            if place.is_some() {
                return Err(UsageError::EqualKeys(key));
            }
            if index > count {
                return Err(UsageError::NoSuchRecord { index, count });
            }
            self.check(app, count + 1)?;
            self.commit(app, Change::All, |items| {
                items.all.insert(index, record);
                items.keys.shift_insert(index, key);
            })
        });
    }

    /// Changes the record with this key: `change` gets a copy, which then takes its
    /// place. Returns whether there was one; `change` is not called if not. Does
    /// nothing either if `change` itself removes it.
    ///
    /// The key has to stay the same. Another one is an error, which changes nothing.
    /// So is a record that was replaced meanwhile, as by an `update` of the same one
    /// within `change`: the copy would take that change away.
    #[track_caller]
    pub fn update(&self, key: &str, change: impl FnOnce(&mut T)) -> bool
    where
        T: Clone,
    {
        let was_there = self.place(key).0.is_some();
        self.change("update", |app| {
            let Some(mut record) = self.copy(key) else {
                return Ok(());
            };
            let watch = Watch::new(&self.0.updating, key);
            change(&mut record);
            let is_replaced = watch.is_replaced();
            drop(watch);
            let to = self.compute_in(app, || (self.0.key)(&record));
            if to != key {
                let from = key.to_owned();
                return Err(UsageError::ChangedKey { from, to });
            }
            let Some(place) = self.place(key).0 else {
                return Ok(());
            };
            if is_replaced {
                return Err(UsageError::ReplacedWhileUpdated(key.to_owned()));
            }
            let old = self.replace(app, place, record)?;
            self.replaced(Some(key));
            drop(old);
            Ok(())
        });
        was_there
    }

    /// Takes the record with this key out, and returns whether there was one.
    #[track_caller]
    pub fn remove(&self, key: &str) -> bool {
        let was_there = self.place(key).0.is_some();
        self.change("remove", |app| {
            let Some(place) = self.place(key).0 else {
                return Ok(());
            };
            let old = self.commit(app, Change::All, |items| {
                items.keys.shift_remove_index(place);
                items.all.remove(place)
            })?;
            self.replaced(Some(key));
            drop(old);
            Ok(())
        });
        was_there
    }

    /// Sorts the records. Those that `order` calls equal keep their order, as in
    /// [`slice::sort_by`], whose rules for `order` hold here too.
    ///
    /// Records that come later are not sorted in: [`keep_sorted`](Self::keep_sorted)
    /// does that. For records that it keeps sorted this is an error.
    #[track_caller]
    pub fn sort_by(&self, mut order: impl FnMut(&T, &T) -> std::cmp::Ordering) {
        self.change("sort_by", |app| {
            self.check_unsorted()?;
            let places = self.compute_in(app, || {
                let all = &self.0.items.borrow().all;
                let mut places: Vec<usize> = (0..all.len()).collect();
                places.sort_by(|&a, &b| order(&all[a], &all[b]));
                places
            });
            if places.is_sorted() {
                return Ok(());
            }
            self.commit(app, Change::All, |items| items.reorder(places))
        });
    }

    /// Has a click on the header of `column` sort the records by `order`, and keeps them
    /// sorted. Call it once for each column:
    ///
    /// ```
    /// # struct File { name: String, size: u64 }
    /// # fn build(ui: nativane::Ui, files: nativane::Records<File>) {
    /// let name = ui.table_column().text("Name").grow(1);
    /// let size = ui.table_column().text("Size").width(90);
    /// ui.table()
    ///     .child(name)
    ///     .child(size)
    ///     .records(files, |file| [file.name.clone(), format!("{} kB", file.size)]);
    /// files.keep_sorted(name, |a, b| a.name.cmp(&b.name));
    /// files.keep_sorted(size, |a, b| a.size.cmp(&b.size));
    /// # }
    /// ```
    ///
    /// The first column named sorts at the start. A click on another one sorts by that,
    /// a second click on the same one reverses the order, and the arrow of the column
    /// shows it. An [`on_click`](TableColumn::on_click) of the column runs after that.
    /// Records that are equal keep their order, also when it is reversed.
    ///
    /// A record that [`put`](Self::put) or [`update`](Self::update) gives, or
    /// [`set`](Self::set), goes to its place; the selection stays with it. So
    /// [`sort_by`](Self::sort_by) and [`insert`](Self::insert) are errors from now on. A
    /// record that may stay where it is stays, at the cost of two comparisons; one that
    /// has to move costs a search and moves those between. Nothing is sorted again as a
    /// whole. `order` only computes, as for `sort_by`, and may be called at any change.
    ///
    /// The column may be that of any Table, or of none yet; a click on it sorts these
    /// records, also what else shows them, such as a [`List`]. The records have one
    /// order, and only the column that gave it has an arrow. Named again, a column has
    /// the new order. A column sorts one set of records, that which named it last.
    /// Without its column an order stays.
    #[track_caller]
    pub fn keep_sorted(&self, column: TableColumn, order: impl Fn(&T, &T) -> Ordering + 'static) {
        self.change("keep_sorted", |app| {
            let node = column.0;
            let Some(column) = node.id() else {
                // It was reported.
                return Ok(());
            };
            if node.ui() != self.0.ui {
                return Err(UsageError::OtherApplication);
            }
            app.kind(column)?;
            let Some(records) = self.0.id else {
                return Ok(());
            };
            let order: Order<T> = Rc::new(order);
            let is_reversed = match &*self.0.sorted.borrow() {
                None => Some(false),
                Some(sorted) => (sorted.column == column).then_some(sorted.is_reversed),
            };
            match is_reversed {
                Some(is_reversed) => self.sort_from(app, column, &order, is_reversed)?,
                // Refused like a change: nothing changes what a click does while
                // something only computes.
                None => {
                    app.source_changed(records)?;
                    app.set(column, PropertyId::Sort, arrow(None)?)?;
                }
            }
            let this = *self;
            column_clicks(self.0.ui).sort(app, column, records, move || {
                this.clicked(column, &order);
            })
        });
    }

    /// A click on the column that gives this order.
    fn clicked(&self, column: NodeId, order: &Order<T>) {
        self.change("keep_sorted", |app| {
            let is_reversed = match &*self.0.sorted.borrow() {
                Some(sorted) => sorted.column == column && !sorted.is_reversed,
                None => false,
            };
            self.sort_from(app, column, order, is_reversed)
        });
    }

    /// Sorts by `order` from now on, and has the arrow on `column`.
    fn sort_from(
        &self,
        app: &Application,
        column: NodeId,
        order: &Order<T>,
        is_reversed: bool,
    ) -> Result<(), UsageError> {
        let places = self.compute_in(app, || {
            let all = &self.0.items.borrow().all;
            order.places(all, is_reversed)
        });
        self.commit(app, Change::All, |items| items.reorder(places))?;
        let sorted = Sorted {
            column,
            order: Rc::clone(order),
            is_reversed,
        };
        let old = self.0.sorted.replace(Some(sorted));
        if let (Some(old), Some(records)) = (&old, self.0.id)
            && old.column != column
            && column_clicks(self.0.ui).sorts(old.column, records)
        {
            // Fails if that column is gone, which is no matter.
            let _ = app.set(old.column, PropertyId::Sort, arrow(None)?);
        }
        drop(old);
        app.set(column, PropertyId::Sort, arrow(Some(is_reversed))?)
    }

    fn check_unsorted(&self) -> Result<(), UsageError> {
        match *self.0.sorted.borrow() {
            Some(_) => Err(UsageError::KeptSorted),
            None => Ok(()),
        }
    }

    /// Replaces all records. Two with the same key are an error, which changes
    /// nothing.
    ///
    /// A Table keeps its position by number, and shows those as selected whose key is
    /// selected.
    #[track_caller]
    pub fn set(&self, records: impl IntoIterator<Item = T>) {
        let all: Vec<T> = records.into_iter().collect();
        self.change("set", |app| {
            let mut new = self.compute_in(app, || Items::new(all, &self.0.key))?;
            self.check(app, new.all.len())?;
            if let Some(sorted) = &*self.0.sorted.borrow() {
                let places =
                    self.compute_in(app, || sorted.order.places(&new.all, sorted.is_reversed));
                new.reorder(places);
            }
            let old = self.commit(app, Change::All, |items| std::mem::replace(items, new))?;
            self.replaced(None);
            drop(old);
            Ok(())
        });
    }

    /// Whether all that show the records can take this many.
    fn check(&self, app: &Application, count: usize) -> Result<(), UsageError> {
        check_number(count)?;
        let tables = self.0.tables.borrow();
        let mut shown_in = tables.iter().filter_map(Weak::upgrade);
        shown_in.try_for_each(|node| app.check_record_count(*node, count))
    }

    /// Where the record with this key is, and how many there are.
    fn place(&self, key: &str) -> (Option<usize>, usize) {
        let items = self.0.items.borrow();
        (items.keys.get_index_of(key), items.all.len())
    }

    /// Tells the calls of [`update`](Self::update) that are under way that their
    /// record, or with `None` every record, is not the one they copied.
    fn replaced(&self, key: Option<&str>) {
        for (updated, is_replaced) in self.0.updating.borrow_mut().iter_mut() {
            *is_replaced |= key.is_none_or(|key| key == updated);
        }
    }

    fn compute<R>(&self, read: impl FnOnce() -> R) -> R {
        match self.0.ui.application() {
            Some(app) => self.compute_in(&app, read),
            // Then no change is possible anyway.
            None => read(),
        }
    }

    /// Runs a function of the application that only computes: nothing can be changed
    /// meanwhile, and the handler for errors waits.
    fn compute_in<R>(&self, app: &Application, read: impl FnOnce() -> R) -> R {
        app.compute(|| computing(self.0.ui, read))
    }

    #[track_caller]
    fn change(
        &self,
        method: &'static str,
        change: impl FnOnce(&Application) -> Result<(), UsageError>,
    ) {
        let call = self.0.ui.call("Records", method);
        if self.0.id.is_none() {
            return;
        }
        let result = self.0.ui.upgrade().and_then(|app| change(&app));
        if let Err(error) = result {
            self.0.ui.report(call.error(error));
        }
    }

    /// The one place where the items change. `change` runs no code of the
    /// application, so it returns what is to be dropped.
    fn commit<R>(
        &self,
        app: &Application,
        what: Change,
        change: impl FnOnce(&mut Items<T>) -> R,
    ) -> Result<R, UsageError> {
        let Some(id) = self.0.id else {
            return Err(UsageError::ApplicationGone);
        };
        // Refused while something only computes, which may be reading the items.
        app.source_changed(id)?;
        let mut items = self.0.items.try_borrow_mut();
        let items = items.as_mut().map_err(|_| UsageError::Recomputing)?;
        let result = change(items);
        let count = items.all.len();
        self.0.tables.borrow_mut().retain(|table| {
            let Some(table) = table.upgrade() else {
                return false;
            };
            // Cannot fail: a Table that is gone has dropped its source, and the
            // rest was checked.
            let _ = match what {
                Change::All => app.reset_records(*table, count),
                Change::One(place) => app.update_record(*table, place),
            };
            true
        });
        Ok(result)
    }
}

/// What a List asks for its rows.
struct ListRows<T: 'static, F> {
    records: Records<T>,
    row: F,
    /// The call that gave the List its records, for errors that come later.
    call: Call,
    /// Says to the records that this List still shows them.
    _list: Rc<NodeId>,
}

impl<T, F, C> RowSource for ListRows<T, F>
where
    T: Clone,
    F: FnMut(Signal<T>) -> C,
    C: Child,
{
    fn build(&mut self, app: &Application, list: NodeId, place: usize, record: SignalId) -> bool {
        let ui = self.records.0.ui;
        computing(ui, || self.build_row(app, list, place, record))
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        self.records.keys(rows)
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        Some(self.records.find(keys))
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        let ui = self.records.0.ui;
        computing(ui, || ui.report(self.call.error(error)));
    }
}

impl<T, F, C> ListRows<T, F>
where
    T: Clone,
    F: FnMut(Signal<T>) -> C,
    C: Child,
{
    fn build_row(
        &mut self,
        app: &Application,
        list: NodeId,
        place: usize,
        record: SignalId,
    ) -> bool {
        let (first, key) = {
            let items = self.records.0.items.borrow();
            let (first, key) = (items.all.get(place), items.keys.get_index(place));
            (first.cloned(), key.cloned())
        };
        let (Some(first), Some(key)) = (first, key) else {
            return false;
        };
        let items = Rc::clone(&self.records.0.items);
        // The last one stays when the record is gone, as a handler may still have it.
        let read = move || {
            let items = items.try_borrow().ok()?;
            items.all.get(items.keys.get_index_of(&key)?).cloned()
        };
        let ui = self.records.0.ui;
        let row = (self.row)(Signal::of_record(ui, record, first, read));
        let row = row.node();
        let result = match row.id() {
            // It was reported.
            None => return false,
            Some(_) if row.ui() != ui => Err(UsageError::OtherApplication),
            Some(row) => app.append(list, row),
        };
        let is_done = result.is_ok();
        if let Err(error) = result {
            ui.report(self.call.error(error));
        }
        is_done
    }
}

impl<T> Records<T> {
    fn keys(&self, rows: Range<usize>) -> Vec<String> {
        let items = self.0.items.borrow();
        let keys = items.keys.get_range(rows);
        keys.map(|keys| keys.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn find(&self, keys: &[String]) -> Vec<Option<usize>> {
        let items = self.0.items.borrow();
        keys.iter()
            .map(|key| items.keys.get_index_of(key))
            .collect()
    }

    /// Remembers a Table or List that shows them, for as long as the other part lives.
    fn show_in(&self, node: Weak<NodeId>) {
        let mut tables = self.0.tables.borrow_mut();
        tables.retain(|table| table.strong_count() > 0);
        tables.push(node);
    }
}

/// What a Table asks for its rows.
struct Rows<T: 'static, F> {
    records: Records<T>,
    cells: F,
    /// Says to the records that this Table still shows them.
    _table: Rc<NodeId>,
}

impl<T, F, C> RecordSource for Rows<T, F>
where
    F: FnMut(&T) -> C,
    C: IntoIterator<Item: Into<String>>,
{
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        let items = self.records.0.items.borrow();
        let shown = items.all.get(rows).unwrap_or_default();
        let mut texts = Vec::with_capacity(shown.len() * columns);
        let ui = self.records.0.ui;
        for item in shown {
            let end = texts.len() + columns;
            computing(ui, || {
                texts.extend((self.cells)(item).into_iter().take(columns).map(Into::into));
            });
            texts.resize(end, String::new());
        }
        texts
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        self.records.keys(rows)
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        Some(self.records.find(keys))
    }
}

impl Table {
    /// Shows these records, each as a row. `cells` returns the texts of one, in the
    /// order of the columns; one that is missing at the end is empty.
    ///
    /// It is called for the rows in view and some around them, and again when a record
    /// has changed. If it uses anything else, such as a unit that the user can choose,
    /// call `records` again when that changes: this replaces the records that the Table
    /// has, and keeps the selection and the position.
    ///
    /// ```
    /// # struct File { path: String, size: u64 }
    /// # fn build(ui: nativane::Ui, files: nativane::Records<File>) {
    /// let chosen = ui.state(Vec::new());
    /// ui.table()
    ///     .child(ui.table_column().text("Name").grow(1))
    ///     .child(ui.table_column().text("Size").width(90))
    ///     .records(files, |file| [file.path.clone(), format!("{} kB", file.size)])
    ///     // The keys of the selected records.
    ///     .selection(chosen)
    ///     .on_change(move |keys| chosen.set(keys));
    /// # }
    /// ```
    #[track_caller]
    pub fn records<T, C>(&self, records: Records<T>, cells: impl FnMut(&T) -> C + 'static) -> Table
    where
        C: IntoIterator<Item: Into<String>> + 'static,
    {
        self.node().change("records", |app, id, _| {
            if records.0.ui != self.node().ui() {
                return Err(UsageError::OtherApplication);
            }
            let table = Rc::new(id);
            let link = Rc::downgrade(&table);
            let count = records.place("").1;
            let source = Rows {
                records,
                cells,
                _table: table,
            };
            app.set_records(id, count, source)?;
            records.show_in(link);
            Ok(())
        });
        *self
    }

    /// Scrolls to the record with this key, no further than needed to show its row, at
    /// the end of the current or next turn. So it can be called right after the record
    /// was put in. The last call before that counts.
    ///
    /// Has no effect if there is no such record then, or the Table is not shown. A
    /// platform that has not laid the Table out scrolls with its next picture.
    #[track_caller]
    pub fn scroll_to(&self, key: &str) -> Table {
        self.node()
            .change("scroll_to", |app, id, _| app.scroll_to_record(id, key));
        *self
    }
}

impl List {
    /// Shows these records, each as a row that `row` builds: one node, with others in it
    /// if it has room for them.
    ///
    /// `row` gets a signal of its record, which the row follows. It runs for the rows in
    /// view and some around them; a row that is far from the view is destroyed with all
    /// that belongs to it, and built again when it comes back. So what has to last, such
    /// as a text that the user types, belongs into the record. Only the row that has the
    /// focus stays.
    ///
    /// `row` only builds: a change of a state or of records is an error in there, and so
    /// is [`Ui::state`], as a state is never freed. Calling `records` again replaces all
    /// rows and keeps the position.
    ///
    /// ```
    /// # #[derive(Clone)]
    /// # struct Task { key: String, title: String, is_done: bool }
    /// # fn build(ui: nativane::Ui, tasks: nativane::Records<Task>) {
    /// ui.list().grow(1).records(tasks, move |task| {
    ///     ui.checkbox()
    ///         .text(task.map(|task| task.title.clone()))
    ///         .checked(task.map(|task| task.is_done))
    ///         .on_change(move |on| {
    ///             tasks.update(&task.get().key, |task| task.is_done = on);
    ///         })
    /// });
    /// # }
    /// ```
    #[track_caller]
    pub fn records<T, C>(
        &self,
        records: Records<T>,
        row: impl FnMut(Signal<T>) -> C + 'static,
    ) -> List
    where
        T: Clone,
        C: Child + 'static,
    {
        self.node().change("records", |app, id, call| {
            if records.0.ui != self.node().ui() {
                return Err(UsageError::OtherApplication);
            }
            let list = Rc::new(id);
            let link = Rc::downgrade(&list);
            let count = records.place("").1;
            let source = ListRows {
                records,
                row,
                call,
                _list: list,
            };
            app.set_list_records(id, count, source)?;
            records.show_in(link);
            Ok(())
        });
        *self
    }

    /// Scrolls to the record with this key, no further than needed to show its row, at
    /// the end of the current or next turn, as [`Table::scroll_to`] does.
    #[track_caller]
    pub fn scroll_to(&self, key: &str) -> List {
        self.node()
            .change("scroll_to", |app, id, _| app.scroll_to_record(id, key));
        *self
    }
}
