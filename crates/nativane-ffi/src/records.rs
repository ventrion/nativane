//! The records of a Table, which stay with the program (ADR 0022). As in `by_hand`,
//! the exported functions have the same names.

use std::ops::Range;

use nativane_core::{Application, RecordSource, WidgetKind};

use crate::callback::{Callback, RecordFns};
use crate::error::{Failure, Outcome};
use crate::generated::status;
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
        let (first, count) = (rows.start, rows.len());
        value::texts(
            self.application,
            count,
            &self.functions,
            |all, data, out| {
                if let Some(keys) = all.keys {
                    // SAFETY: a function of this type takes these arguments.
                    unsafe { keys(data, first, count, out) };
                }
            },
        )
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let mut places = vec![-1_i64; keys.len()];
        let texts = Pointers::new(keys);
        let found = self.functions.ask(|all, data| {
            let find = all.find?;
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
                self.functions.tell(failure);
                Some(vec![None; keys.len()])
            }
        }
    }
}

pub(crate) fn table_set_records(
    table: u64,
    count: usize,
    records: Callback<RecordFns>,
) -> Outcome<()> {
    with_kind(WidgetKind::Table, table, |app, table| {
        let given = records.function();
        let (cells, keys) = (
            given.and_then(|all| all.cells),
            given.and_then(|all| all.keys),
        );
        for (name, is_null) in [("cells", cells.is_none()), ("keys", keys.is_none())] {
            if is_null {
                return Err(Failure::new(status::VALUE, format!("`{name}` is NULL")));
            }
        }
        let source = Records {
            application: app.number,
            functions: records,
        };
        Ok(app.core.set_records(table, count, source)?)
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
