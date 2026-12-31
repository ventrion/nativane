//! Records that a click on a header sorts, and that stay sorted.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use nativane_core::{Application, NodeId, SignalId, UsageError};

/// The order of records that are kept sorted: the function of the application.
pub(crate) type Order<T> = Rc<dyn Compare<T>>;

/// An order, with the sort by it compiled for the function, into which it is inlined.
pub(crate) trait Compare<T> {
    fn compare(&self, a: &T, b: &T) -> Ordering;

    /// The places of `all` in this order, equal ones as they are.
    fn places(&self, all: &[T], is_reversed: bool) -> Vec<usize>;
}

impl<T, F: Fn(&T, &T) -> Ordering> Compare<T> for F {
    fn compare(&self, a: &T, b: &T) -> Ordering {
        self(a, b)
    }

    fn places(&self, all: &[T], is_reversed: bool) -> Vec<usize> {
        match is_reversed {
            // Turned round, and not the result reversed, so that equal ones stay
            // equal.
            false => places_in_order(all, |a, b| self(a, b) == Ordering::Less),
            true => places_in_order(all, |a, b| self(b, a) == Ordering::Less),
        }
    }
}

/// Which order they have now.
pub(crate) struct Sorted<T> {
    /// The column that was named or clicked for it. The order stays without it.
    pub column: NodeId,
    pub order: Order<T>,
    pub is_reversed: bool,
}

impl<T> Sorted<T> {
    /// Whether `a` has to come before `b`.
    pub fn is_before(&self, a: &T, b: &T) -> bool {
        // Turned round, as in `places`.
        let (a, b) = if self.is_reversed { (b, a) } else { (a, b) };
        self.order.compare(a, b) == Ordering::Less
    }

    /// Where a new record belongs: after those that are equal to it.
    pub fn place_of_new(&self, all: &[T], record: &T) -> usize {
        all.partition_point(|one| !self.is_before(record, one))
    }

    /// Where the record that is at `from` belongs when it is replaced by `record`. It
    /// goes no further than it has to: after those equal to it when it comes from
    /// behind them, else before them.
    pub fn place_of_changed(&self, all: &[T], from: usize, record: &T) -> usize {
        let (before, after) = (&all[..from], &all[from + 1..]);
        if before
            .last()
            .is_some_and(|last| self.is_before(record, last))
        {
            before.partition_point(|one| !self.is_before(record, one))
        } else if after
            .first()
            .is_some_and(|next| self.is_before(next, record))
        {
            from + after.partition_point(|one| self.is_before(one, record))
        } else {
            from
        }
    }
}

/// The places of `all` in the order that `is_before` gives them, equal ones as they are.
///
/// A merge sort of our own: that of the standard library may panic if the order
/// contradicts itself, as with a NaN.
fn places_in_order<T>(all: &[T], is_before: impl Fn(&T, &T) -> bool) -> Vec<usize> {
    fn sort(
        places: &mut [usize],
        left: &mut Vec<usize>,
        is_before: &impl Fn(usize, usize) -> bool,
    ) {
        // Few are put in one by one, which is quicker.
        if places.len() <= 8 {
            for next in 1..places.len() {
                let place = places[next];
                let mut to = next;
                while to > 0 && is_before(place, places[to - 1]) {
                    places[to] = places[to - 1];
                    to -= 1;
                }
                places[to] = place;
            }
            return;
        }
        let middle = places.len() / 2;
        sort(&mut places[..middle], left, is_before);
        sort(&mut places[middle..], left, is_before);
        // Nothing to do for what is in order, so that this costs one look for each.
        if !is_before(places[middle], places[middle - 1]) {
            return;
        }
        // All of the second half comes first, as when an order is reversed.
        if is_before(places[places.len() - 1], places[0]) {
            places.rotate_left(middle);
            return;
        }
        left.clear();
        left.extend_from_slice(&places[..middle]);
        let (mut first, mut second, mut to) = (0, middle, 0);
        while first < left.len() && second < places.len() {
            let (one, other) = (left[first], places[second]);
            // Without a branch, which could not be foreseen.
            let is_second = is_before(other, one);
            places[to] = if is_second { other } else { one };
            second += usize::from(is_second);
            first += usize::from(!is_second);
            to += 1;
        }
        // What is left of the second half is in its place already.
        places[to..second].copy_from_slice(&left[first..]);
    }
    let mut places: Vec<usize> = (0..all.len()).collect();
    let mut left = Vec::with_capacity(all.len() / 2);
    sort(&mut places, &mut left, &|a, b| is_before(&all[a], &all[b]));
    places
}

/// What a click on a TableColumn does: first records are sorted, then the application
/// hears of it. The core has one handler for both, which owns this.
#[derive(Default)]
struct ColumnClick {
    /// Of the records that named the column last, which are told by their signal.
    sort: RefCell<Option<Sort>>,
    heard: RefCell<Option<Rc<RefCell<Heard>>>>,
}

type Sort = (SignalId, Rc<dyn Fn()>);
type Heard = Box<dyn FnMut()>;

impl ColumnClick {
    fn run(&self) {
        // Not borrowed while they run, as they may set others.
        let sort = self.sort.borrow().as_ref().map(|(_, sort)| Rc::clone(sort));
        if let Some(sort) = sort {
            sort();
        }
        let heard = self.heard.borrow().clone();
        // The core does not run a handler inside itself.
        if let Some(heard) = heard
            && let Ok(mut heard) = heard.try_borrow_mut()
        {
            heard();
        }
    }
}

/// The columns of an application whose clicks are heard or sort.
#[derive(Default)]
pub(crate) struct Columns(RefCell<HashMap<NodeId, Weak<ColumnClick>>>);

impl Columns {
    fn click(&self, app: &Application, column: NodeId) -> Result<Rc<ColumnClick>, UsageError> {
        let known = self.0.borrow().get(&column).and_then(Weak::upgrade);
        if let Some(click) = known {
            return Ok(click);
        }
        let click = Rc::new(ColumnClick::default());
        let handler = Rc::clone(&click);
        app.set_handler(column, nativane_core::EventKind::Click, move |_| {
            handler.run();
        })?;
        let mut columns = self.0.borrow_mut();
        // Those of columns that are gone, with their handlers.
        columns.retain(|_, click| click.strong_count() > 0);
        columns.insert(column, Rc::downgrade(&click));
        Ok(click)
    }

    /// Sets the handler of the application.
    pub fn hear(
        &self,
        app: &Application,
        column: NodeId,
        handler: impl FnMut() + 'static,
    ) -> Result<(), UsageError> {
        let click = self.click(app, column)?;
        let handler: Heard = Box::new(handler);
        let old = click.heard.replace(Some(Rc::new(RefCell::new(handler))));
        drop(old);
        Ok(())
    }

    /// Has a click on the column sort these records, and no others any more.
    pub fn sort(
        &self,
        app: &Application,
        column: NodeId,
        records: SignalId,
        sort: impl Fn() + 'static,
    ) -> Result<(), UsageError> {
        let click = self.click(app, column)?;
        let old = click.sort.replace(Some((records, Rc::new(sort))));
        drop(old);
        Ok(())
    }

    /// Whether a click on the column sorts these records.
    pub fn sorts(&self, column: NodeId, records: SignalId) -> bool {
        let click = self.0.borrow().get(&column).and_then(Weak::upgrade);
        click.is_some_and(|click| {
            let sort = click.sort.borrow();
            sort.as_ref().is_some_and(|(of, _)| *of == records)
        })
    }
}
