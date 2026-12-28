//! The model of a Table: how many rows there are and which are selected. GTK asks it
//! for an object only for a row that gets a widget.

use std::ops::Range;
use std::sync::Arc;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{gio, glib};

/// Ranges of rows in ascending order that neither touch nor overlap.
pub(crate) type Ranges = Arc<[Range<usize>]>;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;
    use gtk4::{gio, glib};

    use super::{Ranges, to_u32, with, without};

    /// A row, which GTK knows by its place alone.
    #[derive(Default)]
    pub struct Place;

    #[glib::object_subclass]
    impl ObjectSubclass for Place {
        const NAME: &'static str = "NativaneTablePlace";
        type Type = super::Place;
    }

    impl ObjectImpl for Place {}

    #[derive(Default)]
    pub struct Rows {
        pub count: Cell<u32>,
        pub selected: RefCell<Ranges>,
        pub is_multiple: Cell<bool>,
        /// Tells that the user has selected other rows.
        pub chosen: OnceCell<Box<dyn Fn()>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Rows {
        const NAME: &'static str = "NativaneTableRows";
        type Type = super::Rows;
        type Interfaces = (gio::ListModel, gtk4::SelectionModel);
    }

    impl ObjectImpl for Rows {}

    impl ListModelImpl for Rows {
        fn item_type(&self) -> glib::Type {
            super::Place::static_type()
        }

        fn n_items(&self) -> u32 {
            self.count.get()
        }

        fn item(&self, position: u32) -> Option<glib::Object> {
            let is_there = position < self.count.get();
            is_there.then(|| glib::Object::new::<super::Place>().upcast())
        }
    }

    /// GTK calls all that changes something for the user only. `false` says that the
    /// model does not do this, and GTK then selects the one row.
    impl SelectionModelImpl for Rows {
        fn is_selected(&self, position: u32) -> bool {
            super::is_in(&self.selected.borrow(), position as usize)
        }

        fn selection_in_range(&self, position: u32, n_items: u32) -> gtk4::Bitset {
            let set = gtk4::Bitset::new_empty();
            let end = position.saturating_add(n_items);
            for range in self.selected.borrow().iter() {
                let start = to_u32(range.start).max(position);
                let end = to_u32(range.end).min(end);
                if start < end {
                    set.add_range(start, end - start);
                }
            }
            set
        }

        fn select_item(&self, position: u32, unselect_rest: bool) -> bool {
            self.select(position, 1, unselect_rest || !self.is_multiple.get());
            true
        }

        fn unselect_item(&self, position: u32) -> bool {
            self.unselect_range(position, 1)
        }

        fn select_range(&self, position: u32, n_items: u32, unselect_rest: bool) -> bool {
            if self.is_multiple.get() {
                self.select(position, n_items, unselect_rest);
            }
            self.is_multiple.get()
        }

        fn unselect_range(&self, position: u32, n_items: u32) -> bool {
            let start = position as usize;
            let left = without(&self.selected.borrow(), start..start + n_items as usize);
            self.obj().choose(left);
            true
        }

        fn select_all(&self) -> bool {
            self.select_range(0, self.count.get(), true)
        }

        fn unselect_all(&self) -> bool {
            self.obj().choose(Ranges::default());
            true
        }

        /// Only for a rubber band, which a Table does not have.
        fn set_selection(&self, _: &gtk4::Bitset, _: &gtk4::Bitset) -> bool {
            false
        }
    }

    impl Rows {
        fn select(&self, position: u32, n_items: u32, unselect_rest: bool) {
            let end = position.saturating_add(n_items).min(self.count.get());
            let range = position as usize..end as usize;
            let before = match unselect_rest {
                true => Ranges::default(),
                false => self.selected.borrow().clone(),
            };
            self.obj().choose(with(&before, range));
        }
    }
}

glib::wrapper! {
    pub struct Place(ObjectSubclass<imp::Place>);
}

glib::wrapper! {
    pub struct Rows(ObjectSubclass<imp::Rows>)
        @implements gio::ListModel, gtk4::SelectionModel;
}

impl Rows {
    pub(crate) fn new() -> Rows {
        glib::Object::new()
    }

    /// Calls `chosen` when the user has selected other rows.
    pub(crate) fn connect_choice(&self, chosen: impl Fn() + 'static) {
        // Fails only for a second one, which there is not.
        let _ = self.imp().chosen.set(Box::new(chosen));
    }

    pub(crate) fn set_multiple(&self, is_multiple: bool) {
        self.imp().is_multiple.set(is_multiple);
    }

    pub(crate) fn selected(&self) -> Ranges {
        self.imp().selected.borrow().clone()
    }

    /// Shows this many rows, and these as selected. Rows come and go at the end, so
    /// that the others keep their widgets, the focus and their place.
    pub(crate) fn show(&self, count: u32, selected: &Ranges) {
        let before = self.imp().count.replace(count);
        let old = self.imp().selected.replace(selected.clone());
        let kept = before.min(count);
        if before != count {
            self.items_changed(kept, before - kept, count - kept);
        }
        self.tell_selection(&old, selected);
    }

    /// Selects these rows and no other, as the user does.
    pub(crate) fn choose(&self, rows: Ranges) {
        let old = self.imp().selected.replace(rows.clone());
        if old == rows {
            return;
        }
        self.tell_selection(&old, &rows);
        if let Some(chosen) = self.imp().chosen.get() {
            chosen();
        }
    }

    /// Tells GTK between which rows the selection has changed.
    fn tell_selection(&self, old: &[Range<usize>], new: &[Range<usize>]) {
        let mut pairs = old.iter().zip(new);
        let same = pairs.by_ref().take_while(|(a, b)| a == b).count();
        let (old, new) = (&old[same..], &new[same..]);
        let ends = old.iter().rev().zip(new.iter().rev());
        let same = ends.take_while(|(a, b)| a == b).count();
        let (old, new) = (&old[..old.len() - same], &new[..new.len() - same]);
        let first = old.first().into_iter().chain(new.first());
        let last = old.last().into_iter().chain(new.last());
        let start = first.map(|range| range.start).min();
        let end = last.map(|range| range.end).max();
        if let Some((start, end)) = start.zip(end) {
            let (start, end) = (to_u32(start), to_u32(end).min(self.n_items()));
            if start < end {
                self.selection_changed(start, end - start);
            }
        }
    }
}

pub(crate) fn to_u32(place: usize) -> u32 {
    u32::try_from(place).unwrap_or(u32::MAX)
}

fn is_in(ranges: &[Range<usize>], place: usize) -> bool {
    let after = ranges.partition_point(|range| range.end <= place);
    ranges
        .get(after)
        .is_some_and(|range| range.contains(&place))
}

/// The ranges and one more.
fn with(ranges: &[Range<usize>], more: Range<usize>) -> Ranges {
    if more.is_empty() {
        return ranges.into();
    }
    let before = ranges.partition_point(|range| range.end < more.start);
    let after = ranges.partition_point(|range| range.start <= more.end);
    let touched = &ranges[before..after];
    let start = touched.first().map_or(more.start, |range| range.start);
    let end = touched.last().map_or(more.end, |range| range.end);
    let joined = start.min(more.start)..end.max(more.end);
    let all = ranges[..before].iter().cloned();
    all.chain([joined])
        .chain(ranges[after..].iter().cloned())
        .collect()
}

/// The ranges without the rows of another one.
fn without(ranges: &[Range<usize>], less: Range<usize>) -> Ranges {
    let around = |range: &Range<usize>| {
        [
            range.start..range.end.min(less.start),
            range.start.max(less.end)..range.end,
        ]
    };
    let left = ranges.iter().flat_map(around);
    left.filter(|range| !range.is_empty()).collect()
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::{is_in, with, without};

    #[test]
    fn ranges_are_joined_and_cut() {
        let some = with(&with(&[], 5..8), 10..12);
        assert_eq!(some[..], [5..8, 10..12]);
        assert_eq!(with(&some, 8..10)[..], [5..12]);
        assert_eq!(with(&some, 8..9)[..], [5..9, 10..12]);
        assert_eq!(with(&some, 0..5)[..], [0..8, 10..12]);
        assert_eq!(with(&some, 6..7)[..], [5..8, 10..12]);
        assert_eq!(with(&some, 0..100)[..], [0..100]);
        assert_eq!(with(&some, 20..21)[..], [5..8, 10..12, 20..21]);
        assert_eq!(with(&some, 9..9)[..], [5..8, 10..12]);
        assert_eq!(without(&some, 6..7)[..], [5..6, 7..8, 10..12]);
        assert_eq!(without(&some, 7..11)[..], [5..7, 11..12]);
        assert_eq!(without(&some, 0..100)[..], []);
        assert_eq!(without(&some, 8..10)[..], [5..8, 10..12]);
        let inside: Vec<usize> = (0..20).filter(|place| is_in(&some, *place)).collect();
        assert_eq!(inside, [5, 6, 7, 10, 11]);
    }
}
