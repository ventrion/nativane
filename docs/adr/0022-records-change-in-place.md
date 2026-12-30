# Records change in place, and the core knows only their number

A Table and later a List show many items that change. A state would copy and compare the whole list for each change. So records are a kind of signal of their own (`ui.records(items, key)`): they stay with the application, in its language, change in place without a comparison, and find a key without a search.

- **The core holds no records.** It has their number and a `RecordSource` with three functions: the texts of a range, the keys of a range, and the places of some keys. `reset_records` says that there are others or that their order has changed, `update_record` that one has other texts and the same key. An update of a record that the Table does not hold costs nothing, not even a turn.
- **The functions only compute.** While one runs, `source_changed`, `reset_records` and `update_record` are refused like in a recomputation. `Application::compute` gives a binding the same for the comparison of `sort_by` and for the function that makes a key, so that no application code can change records while they are read or sorted.
- **The selection is a list of keys, and a backend only knows places.** The core looks the keys up again after a reset or when the selection is set, in one call, and sends the places with the rows. A key that no record has stays in the value and is not shown.
- **What the user selects is read as the user saw it.** With the input event the core keeps the rows that the control showed, so a click that waits while the records change means the record that was there. Rows that it does not hold, as after Ctrl+A, count by their place. While such an event waits and the order is the same, a batch does not touch what is selected.
- **At most 100,000,000 records,** which is the limit of the list view of Windows.

- **In Rust, records are `Copy` and leaked like a state** (ADR 0010), but only their box. A record is dropped as soon as it is replaced or removed, so 100,000 records that `set` replaces do not stay. The last ones do, unless the application sets none. `update` changes a copy of the one record, so its function may use the records itself, and a changed key can be refused.
- **A key that no record has** is no error: `get` returns nothing, `update` and `remove` do nothing and return `false`, and `scroll_to` does nothing, as the user or another thread may have been faster. `update` and `remove` return `true` for a key that was there, so a program that cares can tell. The bindings for C++, Python and Go do the same.
- **Errors** are two equal keys, an empty one, which the core reads as a row without a key, a changed key, a place past the end, and an `update` whose record was replaced while its function ran: the copy that it has would take that change away without a word.

## Considered options

- **A state with a list:** one copy and one comparison of everything for each change.
- **Records in the core:** every record would be there twice, and every change would cross the C ABI with its texts.
- **Places in the API:** a selection by place would mean another record after each change of the order.
