//! The records of a Table or a List, which stay with the program (ADR 0022). As in `by_hand`,
//! the exported functions have the same names.

use std::ops::Range;

use nativane_core::{
    Application, NodeId, RecordSource, RowSource, SignalId, UsageError, WidgetKind,
};

use crate::callback::{Callback, FindFn, KeysFn, RecordFns, RowFns};
use crate::error::{Failure, Outcome};
use crate::generated::status;
use crate::handle;
use crate::node::{with_kind, with_node};
use crate::text::{Pointers, Text};
use crate::value;

struct Records {
    /// The number of the application.
    application: u32,
    functions: Callback<RecordFns>,
}

impl RecordSource for Records {
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        let (first, count) = (rows.start, rows.len());
        let wanted = count.saturating_mul(columns);
        if wanted == 0 {
            return Vec::new();
        }
        value::texts(
            self.application,
            wanted,
            &self.functions,
            |all, data, out| {
                if let Some(cells) = all.cells {
                    // SAFETY: a function of this type takes these arguments.
                    unsafe { cells(data, first, count, columns, out) };
                }
            },
        )
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        keys(self.application, &self.functions, |all| all.keys, rows)
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        find(&self.functions, |all| all.find, keys)
    }
}

/// The records of a List.
struct Rows {
    application: u32,
    functions: Callback<RowFns>,
}

impl RowSource for Rows {
    fn build(&mut self, _: &Application, list: NodeId, place: usize, record: SignalId) -> bool {
        let list = handle::from_node(self.application, list);
        let built = handle::from_signal(self.application, record).and_then(|record| {
            let built = self.functions.ask(|all, data| {
                if let Some(row) = all.row {
                    // SAFETY: a function of this type takes these arguments.
                    unsafe { row(data, place, record, list) };
                }
            });
            built.unwrap_or(Ok(()))
        });
        let is_done = built.is_ok();
        if let Err(failure) = built {
            self.functions.tell(failure);
        }
        is_done
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        keys(self.application, &self.functions, |all| all.keys, rows)
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        find(&self.functions, |all| all.find, keys)
    }

    fn refused(&mut self, _: &Application, error: UsageError) {
        self.functions.tell(error.into());
    }
}

fn keys<F: Copy>(
    application: u32,
    functions: &Callback<F>,
    of: impl Fn(F) -> Option<KeysFn>,
    rows: Range<usize>,
) -> Vec<String> {
    let (first, count) = (rows.start, rows.len());
    value::texts(application, count, functions, |all, data, out| {
        if let Some(keys) = of(all) {
            // SAFETY: a function of this type takes these arguments.
            unsafe { keys(data, first, count, out) };
        }
    })
}

fn find<F: Copy>(
    functions: &Callback<F>,
    of: impl Fn(F) -> Option<FindFn>,
    keys: &[String],
) -> Option<Vec<Option<usize>>> {
    let mut places = vec![-1_i64; keys.len()];
    let texts = Pointers::new(keys);
    let found = functions.ask(|all, data| {
        let find = of(all)?;
        let (starts, lengths) = (texts.starts.as_ptr(), texts.lengths.as_ptr());
        // SAFETY: a function of this type takes these arguments. The lists
        // live until it has returned, and there is a place for each key.
        unsafe { find(data, starts, lengths, keys.len(), places.as_mut_ptr()) };
        Some(())
    });
    match found? {
        Ok(None) => None,
        Ok(Some(())) => {
            let places = places.into_iter();
            Some(places.map(|place| place.try_into().ok()).collect())
        }
        Err(failure) => {
            functions.tell(failure);
            Some(vec![None; keys.len()])
        }
    }
}

/// Refuses functions that are NULL, called so in the header.
fn check<const N: usize>(functions: [(&str, bool); N]) -> Outcome<()> {
    match functions.into_iter().find(|(_, is_there)| !is_there) {
        Some((name, _)) => Err(Failure::new(status::VALUE, format!("`{name}` is NULL"))),
        None => Ok(()),
    }
}

pub(crate) fn table_set_records(
    table: u64,
    count: usize,
    records: Callback<RecordFns>,
) -> Outcome<()> {
    with_kind(WidgetKind::Table, table, |app, table| {
        let given = records.function();
        let cells = given.and_then(|all| all.cells);
        let keys = given.and_then(|all| all.keys);
        check([("cells", cells.is_some()), ("keys", keys.is_some())])?;
        let source = Records {
            application: app.number,
            functions: records,
        };
        Ok(app.core.set_records(table, count, source)?)
    })
}

pub(crate) fn list_set_records(list: u64, count: usize, records: Callback<RowFns>) -> Outcome<()> {
    with_kind(WidgetKind::List, list, |app, list| {
        let given = records.function();
        let row = given.and_then(|all| all.row);
        let keys = given.and_then(|all| all.keys);
        check([("row", row.is_some()), ("keys", keys.is_some())])?;
        let source = Rows {
            application: app.number,
            functions: records,
        };
        Ok(app.core.set_list_records(list, count, source)?)
    })
}

pub(crate) fn node_reset_records(node: u64, count: usize) -> Outcome<()> {
    with_node(node, |app, node| Ok(app.core.reset_records(node, count)?))
}

pub(crate) fn node_update_record(node: u64, index: usize) -> Outcome<()> {
    with_node(node, |app, node| Ok(app.core.update_record(node, index)?))
}

pub(crate) fn node_scroll_to(node: u64, key: Text) -> Outcome<()> {
    with_node(node, |app, node| {
        Ok(app.core.scroll_to_record(node, key.read()?)?)
    })
}
