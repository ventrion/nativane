//! The rows of a Table: section 4 of the architecture document, ADR 0022 and 0023.
//!
//! The records stay with the application. The core knows their number, and in a turn
//! it asks for the keys and texts of the rows in view and some around them. The
//! backend gets these with the batch and never asks for anything.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use crate::application::{Inner, OnDrop};
use crate::{
    Action, ActionError, Application, InputEvent, NodeId, PropertyId, Strings, UsageError, Value,
    WidgetKind,
};

/// The largest number of records that a Table takes, which is what the list view of
/// Windows does.
pub const MAX_RECORDS: usize = 100_000_000;

/// How many rows come with the records, before the backend has reported which are in
/// view, so that a window opens filled.
const FIRST_ROWS: usize = 40;

/// The least number of rows above and below those in view whose texts are fetched too.
const MIN_MARGIN: usize = 20;

/// How many times this margin the one is to which the user scrolls. A quick wheel is
/// there before the next turn.
const AHEAD: usize = 3;

/// How often the core answers in one turn when its own calls to the backend make that
/// report other rows, for each piece of work: a handler that changes the records may
/// well move the view. A backend settles after one or two; this is for one that never
/// does.
const MAX_ANSWERS: usize = 8;

/// Counts the reports of rows in view that calls of the core have caused.
#[derive(Default)]
pub(crate) struct Answers {
    /// The piece of work that they belong to, as [`Inner::work`] counts it.
    work: u64,
    count: usize,
}

impl Answers {
    /// Whether the core answers this report. `cause` is the piece of work that is under
    /// way if a call of the core has caused it.
    pub fn may_follow(&mut self, cause: Option<u64>) -> bool {
        let Some(work) = cause else {
            self.count = 0;
            return true;
        };
        if self.work != work {
            *self = Answers { work, count: 0 };
        }
        let is_left = self.count < MAX_ANSWERS;
        self.count += usize::from(is_left);
        is_left
    }

    /// This piece of work only goes on with what the one before has left.
    pub fn go_on(&mut self, work: u64) {
        self.work = work;
    }
}

/// Where the core gets the records of a Table from. The host language has them, and
/// only it knows what they are.
///
/// The methods run in a turn or for an action, never while the backend is busy. They
/// only compute, like the recomputation of a derived signal, and like in one
/// [`source_changed`](Application::source_changed) is refused in them.
pub trait RecordSource {
    /// The texts of the records at `rows`, row by row, `columns` for each. An empty
    /// text stands for one that is missing at the end.
    fn cells(&mut self, app: &Application, rows: Range<usize>, columns: usize) -> Vec<String>;

    /// The keys of the records at `rows`: all different, and none empty.
    fn keys(&mut self, app: &Application, rows: Range<usize>) -> Vec<String>;

    /// The place of each key, `None` for one that no record has. A source that
    /// cannot tell returns `None` for all; the core then asks for every key and
    /// searches itself.
    fn find(&mut self, app: &Application, keys: &[String]) -> Option<Vec<Option<usize>>>;
}

type Source = Rc<RefCell<dyn RecordSource>>;

/// What a Table knows of one record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// The key. It is not shown.
    pub key: String,
    /// The text for each TableColumn of the Table, in the order of the children, also
    /// for those that are invisible.
    pub cells: Vec<String>,
}

/// The rows of a Table, as a backend shows them. Rows are counted from 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableRows {
    /// How many there are, at most [`MAX_RECORDS`].
    pub count: usize,
    /// The place of the first one in `rows`.
    pub first: usize,
    /// Those whose texts are there, without a gap. One that is the same `Arc` as in
    /// the batch before has not changed. Any other row is shown empty.
    pub rows: Vec<Arc<Row>>,
    /// The selected ones, in ascending order, not touching each other and never empty
    /// ranges.
    pub selected: Arc<[Range<usize>]>,
}

impl TableRows {
    /// What is known of the row at this place.
    pub fn get(&self, place: usize) -> Option<&Arc<Row>> {
        self.rows.get(place.checked_sub(self.first)?)
    }

    /// Whether the row at this place is selected.
    pub fn is_selected(&self, place: usize) -> bool {
        let after = self.selected.partition_point(|range| range.end <= place);
        let range = self.selected.get(after);
        range.is_some_and(|range| range.contains(&place))
    }
}

/// What the control showed when the user selected something.
pub(crate) struct Seen {
    version: u64,
    rows: TableRows,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Up,
    Down,
}

/// The records of a Table as the core knows them.
#[derive(Default)]
pub(crate) struct RowState {
    /// Whether it asks for rows at all, see [`Tree::wake_rows`](crate::tree::Tree::wake_rows).
    pub is_awake: bool,
    source: Option<Source>,
    /// Raised when there are other records, or they have another order.
    version: u64,
    /// The rows in view as the backend has reported them. They may be past the end.
    view: Option<Range<usize>>,
    /// Where the view has moved to last: down, up, or to another place altogether.
    direction: Option<Direction>,
    /// The rows that the core knows, and how many there are now. `selected` in it
    /// counts only if the field of the same name is `Some`.
    known: TableRows,
    /// How many texts each of them has.
    columns: usize,
    /// Those among them that have to be fetched again.
    outdated: BTreeSet<usize>,
    /// Whether that holds for all.
    is_outdated: bool,
    /// The places of the selected records. `None` if they have to be looked up.
    pub selected: Option<Arc<[Range<usize>]>>,
    /// What the backend shows, and the version it is of.
    sent: TableRows,
    sent_version: u64,
    /// How many reports have been answered for which piece of work, see [`MAX_ANSWERS`].
    answers: Answers,
}

impl RowState {
    /// The rows in view that there are. A view past the end is where the platform goes
    /// when there are fewer rows: at the end.
    fn view(&self) -> Range<usize> {
        let count = self.known.count;
        let view = self.view.clone().unwrap_or(0..0);
        let end = view.end.min(count);
        end.saturating_sub(view.len())..end
    }

    /// The rows in view and `share` of the margin around them.
    fn around(&self, share: fn(usize) -> usize) -> Range<usize> {
        let count = self.known.count;
        if self.view.is_none() {
            return 0..count.min(FIRST_ROWS);
        }
        let view = self.view();
        let margin = |to| {
            let margin = view.len().max(MIN_MARGIN);
            let is_ahead = self.direction == Some(to);
            share(if is_ahead { AHEAD * margin } else { margin })
        };
        let start = view.start.saturating_sub(margin(Direction::Up));
        start..(view.end + margin(Direction::Down)).min(count)
    }

    /// The rows that may be held: those in view and, on both sides, as many as the
    /// margin has in the direction of a movement.
    fn reach(&self) -> Range<usize> {
        let view = self.view();
        let margin = AHEAD * view.len().max(MIN_MARGIN);
        view.start.saturating_sub(margin)..(view.end + margin).min(self.known.count)
    }

    /// `wanted`, and the rows next to it that are known and within [`reach`](Self::reach).
    /// So a view that turns back, by a row or by a page, asks once and then comes to
    /// rest, though the margin on the side that it turns to is the larger one from then
    /// on. None of these rows is asked for unless it has changed.
    fn with_kept(&self, wanted: Range<usize>) -> Range<usize> {
        if self.is_outdated {
            return wanted;
        }
        let reach = self.reach();
        let is_known = |place: &usize| self.known.get(*place).is_some();
        let below = (reach.start..wanted.start).rev().take_while(is_known);
        let above = (wanted.end..reach.end).take_while(is_known);
        wanted.start - below.count()..wanted.end + above.count()
    }

    /// The backend reports other rows in view.
    fn move_to(&mut self, view: Range<usize>) {
        let before = self.view.replace(view.clone()).unwrap_or(0..0);
        let is_near = view.start < before.end && before.start < view.end;
        self.direction = match view.start.cmp(&before.start) {
            _ if !is_near => None,
            Ordering::Less => Some(Direction::Up),
            Ordering::Greater => Some(Direction::Down),
            Ordering::Equal => self.direction,
        };
    }

    /// Whether texts have to be fetched. Half the margin may be used up before that, so
    /// that not every step does.
    pub fn lacks_rows(&self) -> bool {
        let known = self.known.first..self.known.first + self.known.rows.len();
        let needed = self.around(|margin| margin / 2);
        let is_known = needed.is_empty() || known.start <= needed.start && needed.end <= known.end;
        let may_ask = self.is_awake && self.source.is_some();
        may_ask && (self.is_outdated || !self.outdated.is_empty() || !is_known)
    }

    /// Whether the next round has to ask the application for anything.
    pub fn is_behind(&self) -> bool {
        self.lacks_rows() || self.is_awake && self.selected.is_none()
    }

    /// Prepares for the rows that are to be known from now on, and returns those that
    /// have to be fetched, with what was known of them. Until that has happened they are
    /// empty, also for good if the application panics then: it is not asked again before
    /// something changes.
    fn plan(&mut self, columns: usize) -> Vec<(Range<usize>, Vec<Arc<Row>>)> {
        self.is_outdated |= columns != self.columns;
        if !self.lacks_rows() {
            return Vec::new();
        }
        self.columns = columns;
        let wanted = self.around(|margin| margin);
        let rows = self.with_kept(wanted);
        let is_known = |place: &usize| {
            !self.is_outdated && self.known.get(*place).is_some() && !self.outdated.contains(place)
        };
        let mut missing: Vec<Range<usize>> = Vec::new();
        for place in rows.clone().filter(|place| !is_known(place)) {
            match missing.last_mut() {
                Some(last) if last.end == place => last.end += 1,
                _ => missing.push(place..place + 1),
            }
        }
        let kept = rows.clone().map(|place| self.known.get(place).cloned());
        self.known.rows = kept.map(Option::unwrap_or_default).collect();
        self.known.first = rows.start;
        self.is_outdated = false;
        self.outdated.clear();
        let with_old = |range: Range<usize>| (range.clone(), self.clear(&range));
        missing.into_iter().map(with_old).collect()
    }

    fn clear(&mut self, rows: &Range<usize>) -> Vec<Arc<Row>> {
        let first = self.known.first;
        let range = rows.start - first..rows.end - first;
        let known = self.known.rows.get_mut(range).unwrap_or_default();
        known.iter_mut().map(std::mem::take).collect()
    }

    fn store(
        &mut self,
        rows: &Range<usize>,
        old: Vec<Arc<Row>>,
        cells: Vec<String>,
        keys: Vec<String>,
    ) {
        let (mut cells, mut keys) = (cells.into_iter(), keys.into_iter());
        for (place, old) in rows.clone().zip(old) {
            let row = Row {
                key: keys.next().unwrap_or_default(),
                cells: (0..self.columns)
                    .map(|_| cells.next().unwrap_or_default())
                    .collect(),
            };
            if let Some(known) = self.known.rows.get_mut(place - self.known.first) {
                *known = if *old == row { old } else { Arc::new(row) };
            }
        }
    }

    /// What the backend has to be told, if anything, which then counts as told.
    /// `is_selecting`: the user has selected something that is not handled yet, which
    /// is not to be undone.
    pub fn take_change(&mut self, is_selecting: bool) -> Option<TableRows> {
        // More only if there are other records since these were fetched.
        let held = self.known.count.saturating_sub(self.known.first);
        self.known.rows.truncate(held);
        if held == 0 {
            self.known.first = 0;
        }
        let is_same_order = self.sent_version == self.version;
        self.known.selected = match &self.selected {
            Some(selected) if !(is_selecting && is_same_order) => Arc::clone(selected),
            _ if is_same_order => Arc::clone(&self.sent.selected),
            // Not looked up since the records have changed, which the next round does.
            _ => Arc::default(),
        };
        self.sent_version = self.version;
        let (known, sent) = (&self.known, &self.sent);
        let is_same = (known.count, known.first) == (sent.count, sent.first)
            && known.selected == sent.selected
            && known.rows.len() == sent.rows.len()
            && known
                .rows
                .iter()
                .zip(&sent.rows)
                .all(|(a, b)| Arc::ptr_eq(a, b));
        if is_same {
            return None;
        }
        self.sent = self.known.clone();
        Some(self.sent.clone())
    }
}

/// Ascending ranges that neither touch nor overlap, within `count` rows.
fn in_order(mut ranges: Vec<Range<usize>>, count: usize) -> Vec<Range<usize>> {
    ranges.retain(|range| !range.is_empty() && range.start < count);
    ranges.sort_unstable_by_key(|range| range.start);
    let mut all: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        let end = range.end.min(count);
        match all.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(end),
            _ => all.push(range.start..end),
        }
    }
    all
}

fn first_only(ranges: &mut Vec<Range<usize>>) {
    ranges.truncate(1);
    if let Some(first) = ranges.first_mut() {
        first.end = first.start + 1;
    }
}

impl Application {
    /// Gives a Table its records: how many there are, and where their keys and texts
    /// come from. It replaces those it has; the selection and the position stay.
    ///
    /// The Table asks for the first rows in the current or next turn, and then for
    /// those that come into view. `source` is dropped when it is replaced, or with the
    /// node.
    pub fn set_records(
        &self,
        table: NodeId,
        count: usize,
        source: impl RecordSource + 'static,
    ) -> Result<(), UsageError> {
        // Lives until the tree has been released, also if it is refused.
        let source: Source = Rc::new(RefCell::new(source));
        let _old = self.change_rows(table, |rows| {
            rows.reset(count)?;
            Ok(rows.source.replace(Rc::clone(&source)))
        })?;
        Ok(())
    }

    /// Says that a Table has other records, or that they have another order: in the
    /// next turn the texts of the rows in view are fetched again, and the selected
    /// records looked up.
    ///
    /// Fails with [`UsageError::Recomputing`] while a Table asks for records or a
    /// derived signal is recomputed.
    pub fn reset_records(&self, table: NodeId, count: usize) -> Result<(), UsageError> {
        self.check_not_computing()?;
        if self.kind(table) == Ok(WidgetKind::List) {
            return self.reset_list(table, count);
        }
        self.change_rows(table, |rows| rows.reset(count))
    }

    /// Says that the record at this place has other texts, and the same key as before.
    /// Costs nothing if the Table does not hold it. Fails like
    /// [`reset_records`](Self::reset_records).
    pub fn update_record(&self, table: NodeId, index: usize) -> Result<(), UsageError> {
        self.check_not_computing()?;
        if self.kind(table) == Ok(WidgetKind::List) {
            return self.update_row(table, index);
        }
        let is_known = self.with_rows(table, |rows| {
            let count = rows.known.count;
            if index >= count {
                return Err(UsageError::NoSuchRecord { index, count });
            }
            let is_known = rows.known.get(index).is_some();
            if is_known {
                rows.outdated.insert(index);
            }
            Ok(is_known)
        })??;
        if is_known {
            self.change_rows(table, |_| Ok(()))?;
        }
        Ok(())
    }

    /// Scrolls a Table, no further than needed to show the record with this key, at the
    /// end of the current or next turn, after a [`focus`](Self::focus). The last call
    /// for a Table before that counts. Without effect if there is no such record, or
    /// the Table is not shown by then. A platform that has not laid the Table out
    /// scrolls with its next picture.
    pub fn scroll_to_record(&self, table: NodeId, key: &str) -> Result<(), UsageError> {
        if self.kind(table) != Ok(WidgetKind::List) {
            self.with_rows(table, |_| ())?;
        }
        let mut waiting = self.inner.scroll_rows.borrow_mut();
        waiting.retain(|(other, _)| *other != table);
        waiting.push((table, key.to_owned()));
        drop(waiting);
        self.inner.request_turn();
        Ok(())
    }

    /// What the backend shows of a Table, and which rows are in view. For the
    /// inspection. An error for a node of another kind.
    pub fn table_rows(&self, table: NodeId) -> Result<(TableRows, Range<usize>), UsageError> {
        self.with_rows(table, |rows| (rows.sent.clone(), rows.view()))
    }

    /// The keys and texts of any rows of a Table, as far as there are such, fetched from
    /// the application at once. For the inspection. `None` out of a call to the backend,
    /// and while the Table asks already. Of a List only the keys.
    pub fn read_rows(
        &self,
        table: NodeId,
        rows: Range<usize>,
    ) -> Result<Option<Vec<Row>>, UsageError> {
        if self.kind(table)? == WidgetKind::List {
            let row = |key| Row { key, cells: vec![] };
            let keys = self.read_list_keys(table, rows)?;
            return Ok(keys.map(|keys| keys.into_iter().map(row).collect()));
        }
        let columns = self.children(table)?.len();
        let (source, count) =
            self.with_rows(table, |rows| (rows.source.clone(), rows.known.count))?;
        let rows = rows.start.min(count)..rows.end.min(count);
        if rows.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let asked = self.ask(source, |source, app| {
            let cells = source.cells(app, rows.clone(), columns);
            (cells, source.keys(app, rows.clone()))
        });
        Ok(asked.map(|(cells, keys)| {
            let (mut cells, mut keys) = (cells.into_iter(), keys.into_iter());
            let row = |_| Row {
                key: keys.next().unwrap_or_default(),
                cells: (0..columns)
                    .map(|_| cells.next().unwrap_or_default())
                    .collect(),
            };
            rows.map(row).collect()
        }))
    }

    /// Runs something that only computes, such as the comparison for sorting records:
    /// while it does, [`source_changed`](Self::source_changed) is refused.
    pub fn compute<T>(&self, compute: impl FnOnce() -> T) -> T {
        let inner = &self.inner;
        inner.recomputing.set(inner.recomputing.get() + 1);
        // Also when a panic unwinds that a binding catches.
        let _end = OnDrop(|| {
            inner.recomputing.set(inner.recomputing.get() - 1);
            if inner.recomputing.get() == 0 && !inner.in_turn.get() {
                inner.repeat_refused_turn();
            }
        });
        compute()
    }

    pub(crate) fn check_not_computing(&self) -> Result<(), UsageError> {
        match self.inner.recomputing.get() {
            0 => Ok(()),
            _ => Err(UsageError::Recomputing),
        }
    }

    fn with_rows<T>(
        &self,
        table: NodeId,
        with: impl FnOnce(&mut RowState) -> T,
    ) -> Result<T, UsageError> {
        let mut tree = self.inner.tree.borrow_mut();
        let kind = tree.node(table)?.kind();
        let rows = tree
            .nodes
            .get_mut(table)
            .and_then(|node| node.rows.as_mut());
        rows.map(|rows| with(rows))
            .ok_or(UsageError::TakesNoRecords(kind))
    }

    fn change_rows<T>(
        &self,
        table: NodeId,
        change: impl FnOnce(&mut RowState) -> Result<T, UsageError>,
    ) -> Result<T, UsageError> {
        let result = self.with_rows(table, change)??;
        self.change(|tree| {
            tree.mark(table);
            Ok(())
        })?;
        Ok(result)
    }

    /// Asks the application, which may do anything but change a source. `None` if there
    /// are no records, or if the backend is busy or this very source is being asked.
    fn ask<T>(
        &self,
        source: Option<Source>,
        ask: impl FnOnce(&mut dyn RecordSource, &Application) -> T,
    ) -> Option<T> {
        let source = source.filter(|_| !self.inner.is_backend_busy())?;
        // Goes at the end, as the application may have replaced it meanwhile.
        self.compute(|| {
            let mut source = source.try_borrow_mut().ok()?;
            Some(ask(&mut *source, self))
        })
    }

    /// Brings the Tables up to date that the next batch is about: once in a batch, the
    /// application is asked for the rows that are missing.
    pub(crate) fn fetch_rows(&self) {
        self.inner.tree.borrow_mut().wake_rows();
        let tables = {
            let tree = self.inner.tree.borrow();
            let is_table = |id: &NodeId| tree.node(*id).is_ok_and(|node| node.rows.is_some());
            let tables = tree.unsent.iter().copied().filter(is_table);
            tables.collect::<Vec<_>>()
        };
        for table in tables {
            let Ok(columns) = self.children(table).map(|children| children.len()) else {
                continue;
            };
            let plan = self.with_rows(table, |rows| {
                (rows.source.clone(), rows.version, rows.plan(columns))
            });
            let Ok((source, version, missing)) = plan else {
                continue;
            };
            for (range, old) in missing {
                if self.with_rows(table, |rows| rows.version) != Ok(version) {
                    break;
                }
                let asked = self.ask(source.clone(), |source, app| {
                    let cells = source.cells(app, range.clone(), columns);
                    (cells, source.keys(app, range.clone()))
                });
                // Gone, or with other records, if the application has done that.
                let _ = self.with_rows(table, |rows| {
                    if let Some((cells, keys)) = asked.filter(|_| rows.version == version) {
                        rows.store(&range, old, cells, keys);
                    }
                });
            }
            if self.with_rows(table, |rows| rows.is_awake) == Ok(true) {
                self.find_selected(table);
            }
        }
    }

    /// Looks the selected records up, if that is necessary, and returns their places.
    fn find_selected(&self, table: NodeId) -> Arc<[Range<usize>]> {
        let state = self.with_rows(table, |rows| (rows.selected.clone(), rows.version));
        let Ok((selected, version)) = state else {
            return Arc::default();
        };
        if let Some(selected) = selected {
            return selected;
        }
        // Not again if the application panics now.
        let _ = self.with_rows(table, |rows| rows.selected = Some(Arc::default()));
        let Ok(Value::Strings(keys)) = self.property(table, PropertyId::Selection) else {
            return Arc::default();
        };
        let places = self.find(table, &keys).into_iter().flatten();
        let ranges = places.map(|place| place..place + 1).collect();
        let is_multiple = self.property(table, PropertyId::Multiple) == Ok(Value::Bool(true));
        let selected = self.with_rows(table, |rows| {
            let mut ranges = in_order(ranges, rows.known.count);
            if !is_multiple {
                first_only(&mut ranges);
            }
            let selected: Arc<[_]> = ranges.into();
            if rows.version == version {
                rows.selected = Some(Arc::clone(&selected));
            }
            selected
        });
        selected.unwrap_or_default()
    }

    fn find(&self, table: NodeId, keys: &[String]) -> Vec<Option<usize>> {
        let state = self.with_rows(table, |rows| (rows.source.clone(), rows.known.count));
        let Some((source, count)) = state.ok().filter(|_| !keys.is_empty()) else {
            return Vec::new();
        };
        let found = self.ask(source, |source, app| {
            if let Some(found) = source.find(app, keys) {
                return found;
            }
            let all = source.keys(app, 0..count);
            let places: HashMap<_, _> = all.iter().map(String::as_str).zip(0..).collect();
            let place = |key: &String| places.get(key.as_str()).copied();
            keys.iter().map(place).collect()
        });
        found.unwrap_or_default()
    }

    /// The user has selected these rows of a Table, as it was `seen`. Returns the new
    /// value if it is a change.
    pub(crate) fn select_rows(
        &self,
        table: NodeId,
        rows: &[Range<usize>],
        seen: Option<Rc<Seen>>,
    ) -> Option<Value> {
        let is_multiple = self.property(table, PropertyId::Multiple) == Ok(Value::Bool(true));
        let state = self.with_rows(table, |rows| {
            (rows.source.clone(), rows.known.count, rows.version)
        });
        let (source, count, version) = state.ok()?;
        let is_as_seen = seen.as_ref().is_some_and(|seen| seen.version == version);
        let shown = seen.as_ref().map_or(count, |seen| seen.rows.count);
        let mut rows = in_order(rows.to_vec(), shown);
        if !is_multiple {
            first_only(&mut rows);
        }
        // The row that the user saw. Any other counts by its place.
        let key = |place: usize| {
            let row = seen.as_ref()?.rows.get(place)?;
            (!row.key.is_empty()).then(|| row.key.clone())
        };
        let mut keys = Vec::new();
        for range in rows.iter().cloned() {
            let mut next = range.start;
            while next < range.end {
                if let Some(key) = key(next) {
                    keys.push(key);
                    next += 1;
                    continue;
                }
                let known = seen.as_ref().map_or(0..0, |seen| {
                    seen.rows.first..seen.rows.first + seen.rows.rows.len()
                });
                let end = if next < known.start {
                    range.end.min(known.start)
                } else if next < known.end {
                    next + 1
                } else {
                    range.end
                };
                let asked = next..end.min(count);
                if !asked.is_empty() {
                    let asked = self.ask(source.clone(), |source, app| source.keys(app, asked));
                    keys.extend(asked.into_iter().flatten());
                }
                next = end;
            }
        }
        if !is_as_seen {
            let mut before = HashSet::new();
            keys.retain(|key| before.insert(key.clone()));
        }
        let keys = Value::Strings(keys.into_iter().collect::<Strings>());
        let mut tree = self.inner.tree.borrow_mut();
        let changed = tree.store_edit(table, PropertyId::Selection, keys);
        if let Some(state) = tree
            .nodes
            .get_mut(table)
            .and_then(|node| node.rows.as_mut())
        {
            // The control shows them, unless a batch has overwritten that since.
            state.selected = (is_as_seen && state.version == version).then(|| rows.into());
            tree.mark(table);
        }
        changed
    }

    /// Whether a Submit of a Table is about anything.
    pub(crate) fn has_selected(&self, table: NodeId) -> bool {
        !self.find_selected(table).is_empty()
    }

    /// The action that the backend gets for one that names records by their keys.
    pub(crate) fn with_places(
        &self,
        table: NodeId,
        action: &Action,
    ) -> Result<Option<Action>, ActionError> {
        let failed = |reason: String| Err(ActionError::Failed(reason));
        let one;
        let keys = match action {
            Action::SetValue(Value::Strings(keys)) => &keys[..],
            Action::SetValue(Value::String(key)) | Action::ScrollToKey(key) => {
                one = [key.clone()];
                &one[..]
            }
            Action::Submit if self.has_selected(table) => return Ok(None),
            Action::Submit => return failed("no row is selected".into()),
            _ => return Ok(None),
        };
        let is_multiple = self.property(table, PropertyId::Multiple) == Ok(Value::Bool(true));
        if keys.len() > 1 && !is_multiple {
            return failed("the Table takes one key, as `multiple` is false".into());
        }
        let mut found = self.find(table, keys);
        found.resize(keys.len(), None);
        let mut places = Vec::new();
        for (key, place) in keys.iter().zip(found) {
            let Some(place) = place else {
                return failed(format!("no record has the key {key:?}"));
            };
            places.push(place..place + 1);
        }
        Ok(Some(match (action, &places[..]) {
            (Action::ScrollToKey(_), [place]) => Action::ScrollToRow(place.start),
            _ => Action::SelectRows(in_order(places, MAX_RECORDS).into()),
        }))
    }

    /// Whether texts of rows in view are missing in a root, or are to be fetched again.
    pub(crate) fn lacks_rows(&self, root: NodeId) -> bool {
        let tree = self.inner.tree.borrow();
        tree.unsent.iter().any(|&id| {
            let rows = tree.node(id).ok().and_then(|node| node.rows.as_ref());
            rows.is_some_and(|rows| rows.lacks_rows()) && tree.top(id) == Some(root)
        })
    }
}

impl RowState {
    fn reset(&mut self, count: usize) -> Result<(), UsageError> {
        if count > MAX_RECORDS {
            return Err(UsageError::TooManyRecords(count));
        }
        self.known.count = count;
        self.version += 1;
        self.is_outdated = true;
        self.selected = None;
        Ok(())
    }
}

impl Inner {
    /// The backend reports the rows in view of a Table or a List.
    pub(crate) fn set_rows_in_view(&self, table: NodeId, view: Range<usize>) {
        // The backend caused this itself, by what the core has asked of it.
        let is_answer = self.in_turn.get() && self.is_backend_busy();
        let cause = is_answer.then(|| self.work.get());
        let mut tree = self.tree.borrow_mut();
        let Some(node) = tree.nodes.get_mut(table) else {
            return;
        };
        let lacks_rows = if let Some(rows) = &mut node.rows {
            rows.move_to(view);
            rows.answers.may_follow(cause) && rows.lacks_rows()
        } else if let Some(list) = &mut node.list {
            list.move_to(view);
            list.answers.may_follow(cause) && list.lacks_rows()
        } else {
            false
        };
        if lacks_rows {
            tree.mark(table);
            drop(tree);
            self.request_turn();
        }
    }

    /// The user has selected rows, which the control shows already.
    pub(crate) fn seen_rows(&self, event: &InputEvent) -> Option<Rc<Seen>> {
        let InputEvent::SelectRows { node, rows } = event else {
            return None;
        };
        let mut tree = self.tree.borrow_mut();
        let state = tree.nodes.get_mut(*node)?.rows.as_mut()?;
        state.sent.selected = in_order(rows.to_vec(), state.sent.count).into();
        Some(Rc::new(Seen {
            version: state.sent_version,
            rows: state.sent.clone(),
        }))
    }
}

/// The width of each column of a Table that has `width` for them, in their order: its
/// `width`, or [`COLUMN_WIDTH`], and a share of what is left by its `grow`. They do not
/// give way: a Table that is too narrow scrolls. For a backend whose platform does not
/// have this rule.
pub fn column_widths(columns: &[(Option<f64>, f64)], width: f64) -> Vec<f64> {
    let own = |column: &(Option<f64>, f64)| column.0.unwrap_or(COLUMN_WIDTH);
    let left = (width - columns.iter().map(own).sum::<f64>()).max(0.0);
    let most = columns
        .iter()
        .fold(0.0, |most: f64, column| most.max(column.1));
    // Relative to the largest, as the sum of very large ones is infinite.
    let share = |grow: f64| if most > 0.0 { grow / most } else { 0.0 };
    let all: f64 = columns.iter().map(|column| share(column.1)).sum();
    let grown = |column: &(Option<f64>, f64)| {
        let (_, grow) = *column;
        own(column)
            + if all > 0.0 {
                left * share(grow) / all
            } else {
                0.0
            }
    };
    columns.iter().map(grown).collect()
}

/// The width of a TableColumn that says nothing about it.
pub const COLUMN_WIDTH: f64 = 120.0;
