//! The rows of a List: section 4 of the architecture document, ADR 0025.
//!
//! Each row is a node of the application with all that is in it. In a turn the core has
//! those built that are in view, and some around them, and destroys those that are far
//! away. A row belongs to one record: it moves with it and is never used for another.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use crate::application::{Inner, OnDrop};
use crate::rows::Answers;
use crate::tree::{Node, Obstacle, Tree};
use crate::turn::Work;
use crate::{
    Application, Backend, LayoutMode, MAX_LENGTH, MAX_RECORDS, NodeId, PropertyId, SignalId,
    UsageError, Value, WidgetKind,
};

/// How many rows come with the records, before the backend has reported which are in
/// view, so that a window opens filled.
const FIRST_ROWS: usize = 40;

/// The least number of rows above and below those in view that are built too: those
/// that a step of the wheel brings.
const MIN_MARGIN: usize = 3;

/// How far from the view a row may be before it goes, as a multiple of the margin. More
/// than one, so that a view that moves back and forth does not build rows each time.
const KEPT: usize = 2;

/// How many nodes the rows of a turn may have, those of the last row not counted. With
/// GTK4 a control takes 0.13 ms, so this is about half a picture. The next turn, which
/// the platform has after it has drawn, goes on.
const NODES_OF_A_TURN: usize = 64;

/// How many controls of rows that have gone a turn destroys, those of the last row not
/// counted. No fewer than a turn builds, or they would become ever more while the user
/// drags the bar.
const DESTROYED_IN_A_TURN: usize = NODES_OF_A_TURN;

/// How many rows a List is high that nothing else gives a height. As many as a Table.
pub(crate) const NATURAL_ROWS: usize = 10;

/// Where the core gets the rows of a List from. The host language has the records.
///
/// The methods run in a turn or for an action, never while the backend is busy. They
/// only compute, like the recomputation of a derived signal.
pub trait RowSource {
    /// Builds the row of the record at `place` and makes it a child of `list`, with
    /// [`append`](Application::append): one node, which may have others in it. Without
    /// one the row stays empty.
    ///
    /// Returns whether that worked. If it did not, all that this has made is destroyed
    /// again, and the row stays empty. The same goes for a panic.
    ///
    /// `record` is a source that changes with the record. It belongs to the core, which
    /// ends it with the row: what has it among its dependencies keeps its last value and
    /// never runs again.
    ///
    /// All nodes that this makes go with the row, also one that is in no other, such as a
    /// Dialog, unless that is open by then. Making a source is an error in here,
    /// because it would stay behind for each row that has come and gone.
    fn build(&mut self, app: &Application, list: NodeId, place: usize, record: SignalId) -> bool;

    /// The keys of the records at `rows`: all different, and none empty.
    fn keys(&mut self, app: &Application, rows: Range<usize>) -> Vec<String>;

    /// The place of each key, `None` for one that no record has. A source that
    /// cannot tell returns `None` for all; the core then asks for every key and
    /// searches itself.
    fn find(&mut self, app: &Application, keys: &[String]) -> Option<Vec<Option<usize>>>;

    /// The List cannot show all records: they are too many for the height of its rows,
    /// which was not known when they were set. It shows as many as it can.
    fn refused(&mut self, app: &Application, error: UsageError);
}

type Source = Rc<RefCell<dyn RowSource>>;

/// The rows of a List as a backend shows them. Rows are counted from 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListRows {
    /// How many there are, with those that no node stands for.
    pub count: usize,
    /// How high each is, in logical pixels. `None` until that is known: a List with
    /// [`LayoutMode::Platform`] then gives its rows the height that they need, and the
    /// core [observes](crate::Backend::observe) the first one that is shown, after this
    /// batch and, if it has no height by then, after the next picture and each turn.
    pub height: Option<f64>,
    /// The place of each child of the List, in their order, which is ascending. There
    /// may be gaps, above all before or after a row that is kept as it has the focus.
    pub places: Vec<usize>,
}

/// The row of one record.
struct Row {
    place: usize,
    key: String,
    record: SignalId,
    /// `None` if the application has built none.
    node: Option<NodeId>,
    /// What was made with it and is in no other node, such as a Dialog.
    loose: Vec<NodeId>,
}

/// The records of a List as the core knows them.
#[derive(Default)]
pub(crate) struct ListState {
    source: Option<Source>,
    count: usize,
    /// The rows in view as the backend has reported them. They may be past the end.
    view: Option<Range<usize>>,
    /// Ascending by place.
    rows: Vec<Row>,
    /// Whether it asks for rows at all, see [`Tree::wake_rows`](crate::tree::Tree::wake_rows).
    pub is_awake: bool,
    /// Whether the places have to be looked up again.
    is_outdated: bool,
    /// Whether rows are missing that have to be built.
    is_filling: bool,
    /// The height that the first row has turned out to need, for `row_height` auto.
    natural_height: Option<f64>,
    /// `row_height`, or else the natural height.
    height: Option<f64>,
    /// Whether the application was told that there are too many.
    has_refused: bool,
    /// What the backend shows, and the children for which it says the places.
    sent: ListRows,
    sent_children: Vec<NodeId>,
    pub answers: Answers,
    /// Whether the backend shows a window in front of the one that the List is in. A
    /// platform then no longer says what has the focus behind it, so this keeps the
    /// record of the row that had it.
    is_covered: bool,
    focused: Option<SignalId>,
}

/// The largest number of rows of this height that a List shows: layout knows no longer
/// one than [`MAX_LENGTH`].
fn most_rows(height: Option<f64>) -> usize {
    match height {
        Some(height) if height > 0.0 => ((MAX_LENGTH / height) as usize).min(MAX_RECORDS),
        _ => MAX_RECORDS,
    }
}

impl ListState {
    /// How many rows there are, no more than can be shown.
    fn count(&self) -> usize {
        self.count.min(most_rows(self.height))
    }

    /// The rows in view are these now.
    pub fn move_to(&mut self, view: Range<usize>) {
        self.view = Some(view);
    }

    fn check(&self, count: usize) -> Result<(), UsageError> {
        let most = most_rows(self.height);
        match count > most {
            true if most == MAX_RECORDS => Err(UsageError::TooManyRecords(count)),
            true => Err(UsageError::TooManyRows { count, most }),
            false => Ok(()),
        }
    }

    /// The rows in view that there are. A view past the end is where the platform goes
    /// when there are fewer rows: at the end.
    pub fn view(&self) -> Range<usize> {
        let view = self.view.clone().unwrap_or(0..0);
        let end = view.end.min(self.count());
        end.saturating_sub(view.len())..end
    }

    /// The nodes of the rows that are not in view.
    pub fn nodes_out_of_view(&self) -> impl Iterator<Item = NodeId> {
        let view = self.view.is_some().then(|| self.view());
        let is_out = move |row: &&Row| view.as_ref().is_some_and(|v| !v.contains(&row.place));
        self.rows.iter().filter(is_out).filter_map(|row| row.node)
    }

    /// The rows in view and `margin` times as many around them.
    fn around(&self, margin: impl Fn(usize) -> usize) -> Range<usize> {
        if self.view.is_none() {
            return 0..self.count().min(FIRST_ROWS);
        }
        let view = self.view();
        let margin = margin(view.len().max(MIN_MARGIN));
        view.start.saturating_sub(margin)..(view.end + margin).min(self.count())
    }

    fn has(&self, place: usize) -> bool {
        self.rows
            .binary_search_by_key(&place, |row| row.place)
            .is_ok()
    }

    /// Whether rows have to be built. Half the margin may be used up before that, so
    /// that not every step of scrolling does.
    pub fn lacks_rows(&self) -> bool {
        self.is_awake
            && self.source.is_some()
            && (self.is_outdated
                || self.is_filling
                || self
                    .around(|margin| margin / 2)
                    .any(|place| !self.has(place)))
    }

    /// The rows that are to be built, the most urgent first: those in view, from the
    /// top, and then those next to them.
    fn missing(&self) -> Vec<usize> {
        let view = self.view();
        let distance = |place: &usize| match *place {
            place if place < view.start => view.start - place,
            place => (place + 1).saturating_sub(view.end),
        };
        let mut missing: Vec<usize> = self.around(|margin| margin).collect();
        missing.retain(|place| !self.has(*place));
        missing.sort_by_key(distance);
        missing
    }

    /// What the backend has to be told, if anything, which then counts as told.
    /// `children` are those of the List.
    pub fn take_change(&mut self, children: &[NodeId]) -> Option<ListRows> {
        // One that the application has taken out has no place any more.
        let there: HashSet<NodeId> = children.iter().copied().collect();
        let rows = self.rows.iter();
        let rows = rows.filter(|row| row.node.is_some_and(|node| there.contains(&node)));
        let places: Vec<usize> = rows.map(|row| row.place).collect();
        let now = ListRows {
            // The next batch takes away what is past the end, see `is_behind`.
            count: places.last().map_or(0, |last| last + 1).max(self.count()),
            height: self.height,
            places,
        };
        // Others may have the same places now, after sorting for example.
        (now != self.sent || children != self.sent_children).then(|| {
            self.sent = now.clone();
            self.sent_children = children.to_vec();
            now
        })
    }

    /// Whether the backend has rows that there are no more, as a function of the
    /// application has changed the List after its rows were built.
    pub fn is_behind(&self) -> bool {
        self.sent.count > self.count()
    }

    /// The property `row_height` has another value.
    pub fn set_height(&mut self, height: Option<f64>) {
        self.height = height.or(self.natural_height);
        self.has_refused = false;
    }
}

impl Tree {
    fn list(&mut self, list: NodeId) -> Option<&mut ListState> {
        self.nodes.get_mut(list)?.list.as_deref_mut()
    }

    /// Puts the children of a List in the order of their places.
    fn order_rows(&mut self, list: NodeId) {
        let Some(state) = self.list(list) else {
            return;
        };
        state.rows.sort_by_key(|row| row.place);
        let mut order: Vec<NodeId> = state.rows.iter().filter_map(|row| row.node).collect();
        // Not one that the application has taken out.
        order.retain(|node| self.parent(*node) == Ok(Some(list)));
        if self.node(list).is_ok_and(|node| node.children != order)
            && let Ok(children) = self.children_mut(list)
        {
            *children = order;
        }
        self.mark(list);
    }
}

impl Application {
    /// Gives a List its records: how many there are, and what builds a row for each. It
    /// replaces those it has, with all rows; the position stays.
    ///
    /// The rows in view and some around them are built in the current or next turn, and
    /// others as they come into view. `source` is dropped when it is replaced, or with
    /// the node.
    ///
    /// Fails with [`UsageError::Recomputing`] while something is only computed, unless
    /// the List has no rows yet.
    pub fn set_list_records(
        &self,
        list: NodeId,
        count: usize,
        source: impl RowSource + 'static,
    ) -> Result<(), UsageError> {
        // Lives until the tree has been released, also if it is refused.
        let source: Source = Rc::new(RefCell::new(source));
        let may_change = self.check_not_computing();
        let (_old, rows) = self.with_list(list, |state| {
            if !state.rows.is_empty() {
                may_change?;
            }
            state.check(count)?;
            state.count = count;
            state.is_outdated = false;
            state.has_refused = false;
            let rows = std::mem::take(&mut state.rows);
            Ok::<_, UsageError>((state.source.replace(Rc::clone(&source)), rows))
        })??;
        self.drop_rows(list, rows);
        self.change(|tree| {
            tree.mark(list);
            Ok(())
        })
    }

    /// Whether a Table or a List takes this many records. For a List that depends on the
    /// height of its rows, as far as that is known. One that has too many already, because
    /// the height turned out later, takes every number that is not larger.
    pub fn check_record_count(&self, node: NodeId, count: usize) -> Result<(), UsageError> {
        match self.kind(node)? {
            WidgetKind::List => self.with_list(node, |state| {
                let has_as_many = count <= state.count;
                state.check(count).or_else(|error| match has_as_many {
                    true => Ok(()),
                    false => Err(error),
                })
            })?,
            _ if count > MAX_RECORDS => Err(UsageError::TooManyRecords(count)),
            _ => Ok(()),
        }
    }

    /// How many rows a List has, and which are in view. For the inspection. An error for
    /// a node of another kind.
    pub fn list_rows(&self, list: NodeId) -> Result<(ListRows, Range<usize>), UsageError> {
        self.with_list(list, |state| (state.sent.clone(), state.view()))
    }

    /// The key of a row of a List and its node, if the application has built one. `None`
    /// for a place whose row does not exist. For the inspection.
    pub fn list_row(
        &self,
        list: NodeId,
        place: usize,
    ) -> Result<Option<(String, Option<NodeId>)>, UsageError> {
        self.with_list(list, |state| {
            let at = state.rows.binary_search_by_key(&place, |row| row.place);
            let row = at.ok().and_then(|at| state.rows.get(at));
            row.map(|row| (row.key.clone(), row.node))
        })
    }

    /// The keys of any rows of a List, as [`read_rows`](Self::read_rows).
    pub(crate) fn read_list_keys(
        &self,
        list: NodeId,
        rows: Range<usize>,
    ) -> Result<Option<Vec<String>>, UsageError> {
        let state = self.with_list(list, |state| (state.source.clone(), state.count()))?;
        let (source, count) = state;
        let rows = rows.start.min(count)..rows.end.min(count);
        if rows.is_empty() {
            return Ok(Some(Vec::new()));
        }
        Ok(self.ask_rows(source, |source, app| source.keys(app, rows)))
    }

    pub(crate) fn with_list<T>(
        &self,
        list: NodeId,
        with: impl FnOnce(&mut ListState) -> T,
    ) -> Result<T, UsageError> {
        let mut tree = self.inner.tree.borrow_mut();
        let kind = tree.node(list)?.kind();
        let state = tree.list(list).map(with);
        state.ok_or(UsageError::TakesNoRecords(kind))
    }

    pub(crate) fn reset_list(&self, list: NodeId, count: usize) -> Result<(), UsageError> {
        if count > MAX_RECORDS {
            return Err(UsageError::TooManyRecords(count));
        }
        let records = self.with_list(list, |state| {
            // The records have changed already, so the List follows them, also with more
            // than it can show; the application is told of any that come.
            state.has_refused &= count <= state.count && state.check(count).is_err();
            state.count = count;
            state.is_outdated = true;
            state.rows.iter().map(|row| row.record).collect::<Vec<_>>()
        })?;
        self.inner.has_outdated_list.set(true);
        self.records_changed(records);
        self.change(|tree| {
            tree.mark(list);
            Ok(())
        })
    }

    pub(crate) fn update_row(&self, list: NodeId, index: usize) -> Result<(), UsageError> {
        let records = self.with_list(list, |state| {
            let count = state.count;
            if index >= count {
                return Err(UsageError::NoSuchRecord { index, count });
            }
            let rows = state.rows.iter();
            // No place is right before they have been looked up again.
            let is_meant = |row: &&Row| state.is_outdated || row.place == index;
            Ok(rows
                .filter(is_meant)
                .map(|row| row.record)
                .collect::<Vec<_>>())
        })??;
        self.records_changed(records);
        Ok(())
    }

    fn records_changed(&self, records: Vec<SignalId>) {
        for record in records {
            // Cannot fail: only the core releases it, and nothing is computed now.
            let _ = self.change_source(record);
        }
    }

    /// Cleans up behind a List that was destroyed, and the rows in it with it.
    pub(crate) fn drop_list(&self, list: NodeId, state: ListState) {
        self.drop_rows(list, state.rows);
    }

    /// Destroys rows with everything that belongs to them. For the application they are
    /// gone at once; their controls follow in this turn and the next ones.
    fn drop_rows(&self, list: NodeId, rows: Vec<Row>) {
        for row in rows {
            for node in row.loose {
                // It may be somewhere by now, or open: then it goes with that.
                let is_placed = self.inner.tree.borrow().node(node).map(Node::is_placed);
                if is_placed == Ok(false) && !self.roots().contains(&node) {
                    let _ = self.destroy_of_row(list, node);
                }
            }
            // Not one that the application has destroyed or put elsewhere.
            if let Some(node) = row.node.filter(|node| self.parent(*node) == Ok(Some(list))) {
                let _ = self.destroy_of_row(list, node);
            }
            self.end_row(row.record);
        }
    }

    /// Looks up where the records are now whose rows there are, and destroys the rows of
    /// those that are gone. It comes before the signals settle, so that nothing reads a
    /// record that is no more.
    pub(crate) fn find_rows(&self) {
        if !self.inner.has_outdated_list.take() {
            return;
        }
        let lists = self.unsent_lists();
        for list in lists {
            let state = self.with_list(list, |state| {
                // Not again if the application panics now.
                let is_outdated = std::mem::take(&mut state.is_outdated);
                let keys = state.rows.iter().map(|row| row.key.clone());
                is_outdated.then(|| (state.source.clone(), state.count, keys.collect::<Vec<_>>()))
            });
            let Ok(Some((source, count, keys))) = state else {
                continue;
            };
            let places = self.find_records(source, count, &keys);
            let gone = self.with_list(list, |state| {
                let mut gone = Vec::new();
                let rows = std::mem::take(&mut state.rows);
                for (n, mut row) in rows.into_iter().enumerate() {
                    match places.get(n).copied().flatten() {
                        Some(place) if place < state.count() => {
                            row.place = place;
                            state.rows.push(row);
                        }
                        _ => gone.push(row),
                    }
                }
                gone
            });
            self.drop_rows(list, gone.unwrap_or_default());
            self.inner.tree.borrow_mut().order_rows(list);
        }
    }

    /// The place of each key.
    fn find_records(
        &self,
        source: Option<Source>,
        count: usize,
        keys: &[String],
    ) -> Vec<Option<usize>> {
        if keys.is_empty() {
            return Vec::new();
        }
        let found = self.ask_rows(source, |source, app| {
            source.find(app, keys).unwrap_or_else(|| {
                let all = source.keys(app, 0..count);
                let places: HashMap<_, _> = all.iter().map(String::as_str).zip(0..).collect();
                let place = |key: &String| places.get(key.as_str()).copied();
                keys.iter().map(place).collect()
            })
        });
        found.unwrap_or_default()
    }

    /// The place of the record with this key, or why there is nothing to scroll to.
    pub(crate) fn find_row(&self, list: NodeId, key: &str) -> Result<usize, String> {
        let state = self.with_list(list, |state| {
            (state.source.clone(), state.count, state.count())
        });
        let (source, count, shown) = state.map_err(|error| error.to_string())?;
        let found = self.find_records(source, count, &[key.to_owned()]);
        match found.first().copied().flatten() {
            Some(place) if place < shown => Ok(place),
            Some(place) => Err(format!(
                "the record with the key {key:?} is row {place}, counted from 0, and the \
                 List shows only {shown}"
            )),
            None => Err(format!("no record has the key {key:?}")),
        }
    }

    fn ask_rows<T>(
        &self,
        source: Option<Source>,
        ask: impl FnOnce(&mut dyn RowSource, &Application) -> T,
    ) -> Option<T> {
        let source = source.filter(|_| !self.inner.is_backend_busy())?;
        // Goes at the end, as the application may have replaced it meanwhile.
        self.compute(|| {
            let mut source = source.try_borrow_mut().ok()?;
            Some(ask(&mut *source, self))
        })
    }

    fn unsent_lists(&self) -> Vec<NodeId> {
        self.inner.tree.borrow_mut().wake_rows();
        let tree = self.inner.tree.borrow();
        let is_list = |id: &NodeId| tree.node(*id).is_ok_and(|node| node.list.is_some());
        tree.unsent.iter().copied().filter(is_list).collect()
    }

    /// Whether rows are left to build or to destroy for which this turn had no time.
    pub(crate) fn has_rows_left(&self) -> bool {
        !self.inner.lists_behind.borrow().is_empty() || !self.inner.tree.borrow().leaving.is_empty()
    }

    /// Goes on with the rows for which the last turn had no time.
    pub(crate) fn resume_rows(&self) {
        self.inner.nodes_built.set(0);
        self.inner.tree.borrow_mut().leaving_budget = DESTROYED_IN_A_TURN;
        for list in self.inner.lists_behind.take() {
            // No new cause for the backend to report other rows again and again.
            let work = self.inner.work.get();
            let _ = self.with_list(list, |state| state.answers.go_on(work));
            self.inner.tree.borrow_mut().mark(list);
        }
    }

    /// Builds the rows that are missing in the Lists that the next batch is about, as far
    /// as this turn has time for them, and destroys those that are far away.
    pub(crate) fn build_rows(&self) {
        self.find_rows();
        let mut done = HashSet::new();
        // A row may bring a List, in a Dialog of its own.
        while let Some(list) = self.unsent_lists().into_iter().find(|l| done.insert(*l)) {
            self.refuse_rows(list);
            self.leave_rows(list);
            let missing = self.with_list(list, |state| {
                if state.source.is_none() || !state.lacks_rows() {
                    return (Vec::new(), true);
                }
                state.is_filling = true;
                (state.missing(), state.view.is_none())
            });
            let Ok((missing, is_first)) = missing else {
                continue;
            };
            let mut is_complete = true;
            for place in missing {
                if !is_first && self.inner.nodes_built.get() >= NODES_OF_A_TURN {
                    is_complete = false;
                    break;
                }
                if !self.build_row(list, place) {
                    break;
                }
            }
            if is_complete {
                let _ = self.with_list(list, |state| state.is_filling = false);
            } else {
                self.go_on_with(list);
            }
            self.inner.tree.borrow_mut().order_rows(list);
        }
    }

    /// Has the next turn look after the rows of a List again.
    fn go_on_with(&self, list: NodeId) {
        let mut behind = self.inner.lists_behind.borrow_mut();
        if !behind.contains(&list) {
            behind.push(list);
        }
    }

    /// Returns whether there may be more: `false` if the application has changed the
    /// records or the List is gone.
    fn build_row(&self, list: NodeId, place: usize) -> bool {
        let state = self.with_list(list, |state| {
            let is_wanted = place < state.count() && !state.has(place) && !state.is_outdated;
            state.source.clone().filter(|_| is_wanted)
        });
        let Ok(Some(source)) = state else {
            return false;
        };
        let Ok(record) = self.inner.signals.borrow_mut().add_row() else {
            return false;
        };
        let key = self.ask_rows(Some(Rc::clone(&source)), |source, app| {
            source.keys(app, place..place + 1).pop()
        });
        // Empty until the application has built it, and for good if that panics.
        let row = Row {
            place,
            key: key.flatten().unwrap_or_default(),
            record,
            node: None,
            loose: Vec::new(),
        };
        let _ = self.with_list(list, |state| {
            let at = state.rows.partition_point(|row| row.place < place);
            state.rows.insert(at, row);
        });
        let is_done = std::cell::Cell::new(false);
        {
            self.inner.tree.borrow_mut().building = Some(Building::of(list));
            // Also when a panic unwinds that a binding catches.
            let _end = OnDrop(|| {
                let built = self.inner.tree.borrow_mut().building.take();
                let Some(built) = built else {
                    return;
                };
                self.inner
                    .nodes_built
                    .set(self.inner.nodes_built.get() + built.made.len());
                if is_done.get() {
                    self.keep_row(record, built);
                } else {
                    for node in built.made.into_iter().rev() {
                        // Fails if it went with the one that it is in.
                        let _ = self.destroy(node);
                    }
                }
            });
            let built = self.ask_rows(Some(source), |source, app| {
                source.build(app, list, place, record)
            });
            is_done.set(built == Some(true));
        }
        self.with_list(list, |state| !state.is_outdated) == Ok(true)
    }

    /// Notes what the application has built for a row.
    fn keep_row(&self, record: SignalId, built: Building) {
        let loose: Vec<NodeId> = {
            let tree = self.inner.tree.borrow();
            let is_loose = |node: &NodeId| {
                Some(*node) != built.row
                    && !tree.roots().contains(node)
                    && tree.node(*node).is_ok_and(|node| !node.is_placed())
            };
            built.made.iter().copied().filter(is_loose).collect()
        };
        let is_there = self.with_list(built.list, |state| {
            for row in &mut state.rows {
                if row.record == record {
                    row.node = built.row;
                    row.loose.clone_from(&loose);
                } else if row.node.is_some() && row.node == built.row {
                    // The function has returned the node of another row.
                    row.node = None;
                }
            }
        });
        if is_there.is_err() {
            // The function has destroyed the List.
            for node in loose {
                let _ = self.destroy(node);
            }
        }
    }

    /// Destroys the rows that are too far from the view, but neither the one that has the
    /// focus, or had it last, nor those that something in this turn is still about.
    fn leave_rows(&self, list: NodeId) {
        let far = self.with_list(list, |state| {
            let kept = state.around(|margin| KEPT * margin);
            let far = state.rows.iter().filter(|row| !kept.contains(&row.place));
            let is_past = |row: &Row| row.place >= state.count();
            // The first rows may be more than the view and its margins.
            far.map(|row| (row.record, row.node, is_past(row)))
                .collect::<Vec<_>>()
        });
        let mut far = far.unwrap_or_default();
        if far.is_empty() {
            return;
        }
        let waiting = self.awaited_rows(list);
        let mut has_waiting = false;
        far.retain(|&(record, node, is_past)| {
            // Those have no place.
            if is_past {
                return true;
            }
            let is_waiting = waiting.contains(&record);
            has_waiting |= is_waiting;
            !is_waiting
                && !self.has_focus(list, record, node)
                && !node.is_some_and(|node| self.has_tab_place(node))
        });
        if has_waiting {
            // Nothing else may look after them once that is done.
            self.go_on_with(list);
        }
        let gone = self.with_list(list, |state| {
            let is_far = |row: &Row| far.iter().any(|(record, ..)| *record == row.record);
            let rows = std::mem::take(&mut state.rows);
            let (gone, rows) = rows.into_iter().partition(is_far);
            state.rows = rows;
            gone
        });
        self.drop_rows(list, gone.unwrap_or_default());
    }

    /// The rows of a List, by their records, that have a node that input still waits
    /// for, or a call that takes effect at the end of the turn.
    fn awaited_rows(&self, list: NodeId) -> HashSet<SignalId> {
        let inner = &self.inner;
        let tree = inner.tree.borrow();
        let mut nodes: HashSet<NodeId> = HashSet::new();
        let (queue, scroll) = (inner.queue.borrow(), inner.scroll.borrow());
        let awaited = queue.iter().filter_map(|work| match work {
            Work::Input { event, .. } => Some(event.node()),
            Work::Closed(window) => Some(*window),
            Work::Failed(_) => None,
        });
        let called = inner.focus.get().into_iter().chain(scroll.iter().copied());
        for node in awaited.chain(called) {
            nodes.extend(tree.path_to_top(node).map(|(node, _)| node));
        }
        let state = tree.node(list).ok().and_then(|node| node.list.as_ref());
        let rows = state.into_iter().flat_map(|state| &state.rows);
        let awaited = rows.filter(|row| {
            let mut own = row.node.iter().chain(&row.loose);
            own.any(|node| nodes.contains(node))
        });
        awaited.map(|row| row.record).collect()
    }

    /// Whether the focus is in a row of a List, or was before another window came in front.
    fn has_focus(&self, list: NodeId, record: SignalId, node: Option<NodeId>) -> bool {
        let before = self.with_list(list, |state| state.is_covered.then_some(state.focused));
        match before {
            Ok(Some(focused)) => focused == Some(record),
            _ => node.is_some_and(|node| self.has_focus_within(node)),
        }
    }

    /// Before a batch that puts a window in front of one with a List, notes which row
    /// has the focus.
    pub(crate) fn note_focus(&self) {
        let lists = self.inner.tree.borrow().lists.clone();
        for list in lists {
            let is_covered = self.inner.tree.borrow().is_covered(list);
            let rows = self.with_list(list, |state| {
                let was_covered = std::mem::replace(&mut state.is_covered, is_covered);
                let rows = state.rows.iter().map(|row| (row.record, row.node));
                (is_covered && !was_covered).then(|| rows.collect::<Vec<_>>())
            });
            let Ok(Some(rows)) = rows else {
                continue;
            };
            let mut rows = rows.into_iter();
            let focused = rows.find(|(_, node)| node.is_some_and(|n| self.has_focus_within(n)));
            let _ = self.with_list(list, |state| {
                state.focused = focused.map(|(record, _)| record);
            });
        }
    }

    fn has_focus_within(&self, node: NodeId) -> bool {
        let has_focus = |node| {
            let may = self.inner.tree.borrow().node(node).is_ok_and(|node| {
                let kind = node.kind();
                // No other kind can have it, nor what no turn has sent yet. A ScrollView
                // has it itself where nothing in it takes it.
                let may_have_it = kind.is_focusable()
                    || matches!(kind, WidgetKind::NativeHost | WidgetKind::ScrollView);
                node.sent.created && may_have_it
            });
            let asked = |backend: &mut dyn Backend| backend.has_focus(node);
            may && self.inner.call_backend(asked) == Some(true)
        };
        let children = self.children(node).unwrap_or_default();
        has_focus(node)
            || children
                .into_iter()
                .any(|child| self.has_focus_within(child))
    }

    /// With the layout of the platform, looks how high the rows are of the Lists for which
    /// that is not known yet. It is the height of the first row that is shown and has one.
    /// The core's own layout tells it by itself, see [`Inner::set_row_heights`].
    ///
    /// Returns the Lists that are shown and for which the platform does not know it yet.
    pub(crate) fn find_heights(&self) -> Vec<NodeId> {
        if self.inner.info.layout != LayoutMode::Platform {
            return Vec::new();
        }
        let mut unknown = Vec::new();
        let lists = self.inner.tree.borrow().lists.clone();
        for list in lists {
            let shown: Vec<NodeId> = {
                let tree = self.inner.tree.borrow();
                let state = tree.node(list).ok().and_then(|node| node.list.as_ref());
                let state = state.filter(|state| state.height.is_none());
                let rows = state.into_iter().flat_map(|state| &state.rows);
                let is_shown =
                    |row: &NodeId| !matches!(tree.obstacle(*row), Some(Obstacle::Hidden));
                rows.filter_map(|row| row.node).filter(is_shown).collect()
            };
            let mut heights = shown.iter().filter_map(|row| {
                let observed = self.observe(*row).ok().flatten()?;
                (observed.frame.height > 0.0).then_some(observed.frame.height)
            });
            match heights.next() {
                Some(height) => {
                    self.inner.set_row_heights(vec![(list, height)]);
                    self.inner.request_turn();
                }
                None if !shown.is_empty() => unknown.push(list),
                None => {}
            }
        }
        unknown
    }

    /// After a batch: looks for the heights, and has the platform draw where it lays out
    /// only then.
    pub(crate) fn settle_heights(&self) {
        for list in self.find_heights() {
            let root = self.inner.tree.borrow().top(list);
            if let Some(root) = root {
                let _ = self.request_drawing(root);
            }
        }
    }

    /// Tells the application of records that the List cannot show.
    fn refuse_rows(&self, list: NodeId) {
        let refused = self.with_list(list, |state| {
            let error = state.check(state.count).err()?;
            let is_new = !std::mem::replace(&mut state.has_refused, true);
            is_new.then(|| (state.source.clone(), error))
        });
        if let Ok(Some((source, error))) = refused {
            self.ask_rows(source, |source, app| source.refused(app, error));
        }
    }

    /// Whether rows of a List in this root still have to be built.
    pub(crate) fn lacks_list_rows(&self, root: NodeId) -> bool {
        let tree = self.inner.tree.borrow();
        let behind = self.inner.lists_behind.borrow();
        let mut lists = tree.unsent.iter().chain(behind.iter());
        lists.any(|&id| {
            let list = tree.node(id).ok().and_then(|node| node.list.as_ref());
            list.is_some_and(|list| list.lacks_rows()) && tree.top(id) == Some(root)
        })
    }
}

/// What the application makes while it builds a row.
pub(crate) struct Building {
    pub list: NodeId,
    /// The row, once it is in the List.
    pub row: Option<NodeId>,
    /// All nodes, in the order in which they were made.
    pub made: Vec<NodeId>,
}

impl Building {
    fn of(list: NodeId) -> Building {
        Building {
            list,
            row: None,
            made: Vec::new(),
        }
    }
}

impl Inner {
    /// The first row of these Lists is this high, which holds for all rows from now on,
    /// unless `row_height` says something else.
    pub(crate) fn set_row_heights(&self, heights: Vec<(NodeId, f64)>) {
        for (list, natural) in heights {
            let mut tree = self.tree.borrow_mut();
            let given = tree
                .node(list)
                .map(|node| node.value(PropertyId::RowHeight));
            let given = match given {
                Ok(Value::Length(given)) => given.as_px(),
                _ => None,
            };
            if let Some(state) = tree.list(list) {
                state.natural_height.get_or_insert(natural);
                state.set_height(given);
            }
            tree.mark(list);
        }
    }
}
