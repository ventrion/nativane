//! The program of the guide "Many records": the stock of a warehouse.

use nativane::{Align, App, Records, RunError, SortOrder, TableColumn, TextAlign, Ui};

// snippet: record
#[derive(Clone)]
struct Item {
    key: String,
    name: String,
    count: u32,
}

/// 10,000 items with made-up names and counts.
fn stock() -> Vec<Item> {
    let kinds = ["Bolt", "Nut", "Washer", "Screw", "Hinge"];
    (0..10_000)
        .map(|n| Item {
            key: n.to_string(),
            name: format!("{} {n:05}", kinds[n % 5]),
            count: (n * 37 % 500) as u32,
        })
        .collect()
}
// end: record

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideRecords").run(build)
}

fn build(ui: Ui) {
    // snippet: table
    let items = ui.records(stock(), |item: &Item| item.key.clone());
    let by_name = ui.table_column().id("by-name").text("Name").grow(1);
    let by_count = ui
        .table_column()
        .id("by-count")
        .text("Count")
        .width(90)
        .text_align(TextAlign::End);
    let table = ui
        .table()
        .id("stock")
        .accessible_label("Stock")
        .multiple(true)
        .grow(1)
        .child(by_name)
        .child(by_count)
        .records(items, |item| [item.name.clone(), item.count.to_string()]);
    // end: table

    // snippet: sort
    sort_by(items, by_name, by_count, |a, b| a.name.cmp(&b.name));
    sort_by(items, by_count, by_name, |a, b| a.count.cmp(&b.count));
    // end: sort

    // snippet: selection
    let chosen = ui.state(Vec::new());
    table
        .selection(chosen)
        .on_change(move |keys| chosen.set(keys));
    let restock = ui
        .button()
        .id("restock")
        .text("Add 100")
        .enabled(chosen.map(|keys| !keys.is_empty()))
        .on_click(move || {
            for key in chosen.get() {
                items.update(&key, |item| item.count += 100);
            }
        });
    let marked = ui
        .label()
        .id("chosen")
        .grow(1)
        .text(chosen.map(|keys| format!("{} chosen", keys.len())));
    // end: selection

    // snippet: all
    let total = items.map(|all| {
        let pieces: u32 = all.iter().map(|item| item.count).sum();
        format!("{} items, {pieces} pieces", all.len())
    });
    let ends = ui.state(String::new());
    let report = ui.button().id("report").text("Report").on_click(move || {
        let all = items.all();
        if let (Some(first), Some(last)) = (all.first(), all.last()) {
            ends.set(format!("From {} to {}", first.name, last.name));
        }
    });
    // end: all

    // snippet: window
    let buttons = ui
        .row()
        .gap(8)
        .align(Align::Center)
        .child(restock)
        .child(marked)
        .child(report);
    ui.window()
        .id("main")
        .title("Stock")
        .width(420)
        .height(420)
        .child(
            ui.column()
                .padding(12)
                .gap(8)
                .align(Align::Stretch)
                .child(table)
                .child(buttons)
                .child(ui.label().id("total").text(total))
                .child(ui.label().id("ends").text(ends)),
        );
    // end: window
}

// snippet: sort-by
/// A click on the header of `column` sorts the records and moves the arrow.
fn sort_by(
    items: Records<Item>,
    column: TableColumn,
    other: TableColumn,
    order: fn(&Item, &Item) -> std::cmp::Ordering,
) {
    column.on_click(move || {
        items.sort_by(order);
        column.sort(SortOrder::Ascending);
        other.sort(SortOrder::None);
    });
}
// end: sort-by
