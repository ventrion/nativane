//! A Table shows records as rows: their keys and texts in view, whatever happens to
//! the records, what the user selects among them, and its columns.
//!
//! How high a row is, and so how many are in view, depends on the platform. A check
//! speaks of the first rows in view, and of any rows by their places.

use std::cell::Cell;
use std::rc::Rc;

use nativane::untyped::{PropertyId, Strings};
use nativane::{AlignSelf, Length, Records, SortOrder, TextAlign, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

use super::grid::{expect_spanned, two_columns};
use crate::{Driver, Log, Scenario};

pub const TABLE: Scenario = Scenario {
    name: "table",
    needs: &[],
    build,
    check,
};

pub const TABLE_SELECTION: Scenario = Scenario {
    name: "table_selection",
    needs: &[],
    build: build_selection,
    check: check_selection,
};

pub const TABLE_COLUMNS: Scenario = Scenario {
    name: "table_columns",
    needs: &[],
    build: build_columns,
    check: check_columns,
};

pub const TABLE_LARGE: Scenario = Scenario {
    name: "table_large",
    needs: &[],
    build: build_large,
    check: check_large,
};

pub const TABLE_FAILING: Scenario = Scenario {
    name: "table_failing",
    needs: &[],
    build: build_failing,
    check: check_failing,
};

pub const TABLE_REST: Scenario = Scenario {
    name: "table_rest",
    needs: &[],
    build: build_rest,
    check: check_rest,
};

#[derive(Clone)]
struct File {
    key: String,
    name: String,
    size: usize,
}

/// The record n has the key `kn`, the name `File n` and the size n.
fn file(n: usize) -> File {
    File {
        key: format!("k{n}"),
        name: format!("File {n}"),
        size: n,
    }
}

fn files(ui: Ui, count: usize) -> Records<File> {
    ui.records((0..count).map(file), |file| file.key.clone())
}

fn cells(file: &File) -> [String; 2] {
    [file.name.clone(), format!("{} kB", file.size)]
}

/// How the row of [`file`] n is told of, see [`Driver::view`].
fn row(n: usize) -> String {
    format!("k{n}|File {n}|{n} kB")
}

fn keys(keys: &[&str]) -> Strings {
    keys.iter().copied().collect()
}

// ------------------------------------------------------------ items -----

pub const TABLE_ITEMS: Scenario = Scenario {
    name: "table_items",
    needs: &[],
    build: build_items,
    check: check_items,
};

/// How a Table takes part in its container, like the scenarios of the other kinds.
/// It is one of its own, because a Table is higher by nature than their boxes.
fn build_items(ui: Ui) {
    let log = Log::new(ui);
    let changed = ui.state(false);
    let files = files(ui, 3);
    let length = move |from: Length, to: f64| {
        changed.map(move |&is_changed| match Length::px(to) {
            Ok(to) if is_changed => to,
            _ => from,
        })
    };
    let factor = move |from: f64, to: f64| {
        changed.map(move |&is_changed| if is_changed { to } else { from })
    };
    let auto = Length::AUTO;
    // A Table with one column of 100, as wide as that by nature.
    let table = move |id: &str| {
        ui.table()
            .id(id)
            .accessible_label("x")
            .child(ui.table_column().text("x").width(100))
            .records(files, |file| [file.name.clone()])
    };
    let boxed = move |id: &str| ui.column().id(format!("{id}_box")).width(300);
    let line = move |id: &str| {
        let row = ui.row().id(format!("{id}_box"));
        row.width(300).height(80)
    };

    let width = table("width").height(80).width(length(auto, 250.0));
    let min_width = table("min_width").height(80).min_width(length(auto, 250.0));
    let max_width = table("max_width").height(80).width(280);
    max_width.max_width(length(auto, 230.0));
    let height = table("height").height(length(auto, 80.0));
    let min_height = table("min_height").height(80);
    min_height.min_height(length(auto, 130.0));
    let max_height = table("max_height").height(130);
    max_height.max_height(length(auto, 80.0));
    let grown = table("grow").height(80).grow(factor(0.0, 1.0));
    let shrunk = table("shrink").height(80).width(300);
    shrunk.shrink(factor(1.0, 0.0));
    let aligned = table("align_self").height(80);
    aligned.align_self(changed.map(|&is_changed| match is_changed {
        true => AlignSelf::End,
        false => AlignSelf::Auto,
    }));
    let visible = table("visible").height(80);
    visible.visible(changed.map(|&is_changed| !is_changed));
    let spanning = table("column_span").height(80);
    spanning.column_span(factor(1.0, 2.0));
    // Read, but nothing shows them.
    let named = table("named").height(80).accessible_label("Name");
    named.accessible_description("Description");
    let enabled = table("enabled").height(80);
    enabled.enabled(changed.map(|&is_changed| !is_changed));

    ui.window().id("main").child(
        ui.row()
            .child(
                ui.column()
                    .child(boxed("width").child(width))
                    .child(boxed("min_width").child(min_width))
                    .child(boxed("max_width").child(max_width))
                    .child(line("grow").child(grown))
                    .child(
                        line("shrink")
                            .width(440)
                            .child(shrunk)
                            .child(ui.column().id("other").width(300)),
                    ),
            )
            .child(
                ui.column()
                    .child(boxed("min_height").child(min_height))
                    .child(boxed("max_height").child(max_height))
                    .child(boxed("align_self").child(aligned))
                    .child(boxed("visible").child(visible))
                    .child(boxed("named").child(named))
                    .child(boxed("enabled").child(enabled)),
            )
            .child(
                ui.column()
                    .child(boxed("height").child(height))
                    .child(boxed("column_span").child(two_columns(ui, |grid| grid.child(spanning))))
                    .child(ui.button().id("change").text("Change").on_click(move || {
                        log.event("change", "click");
                        changed.set(true);
                    }))
                    .child(log.label()),
            ),
    );
}

fn check_items(ui: &mut Driver) {
    ui.expect_layout(|at| {
        for id in ["width", "min_width", "grow"] {
            at.equal(&format!("natural width of {id}"), at.width(id), 100.0);
        }
        // Ten rows and the header.
        at.at_least("natural height", at.height("height"), 150.0);
        at.equal("width below the maximum", at.width("max_width"), 280.0);
        at.equal("height without a minimum", at.height("min_height"), 80.0);
        at.equal("height below the maximum", at.height("max_height"), 130.0);
        at.equal("what it keeps of its width", at.width("shrink"), 220.0);
        at.equal("what the other keeps", at.width("other"), 220.0);
        let [left, around] = [at.left("align_self"), at.left("align_self_box")];
        at.equal("left of align_self", left, around);
    });
    ui.expect_shown("visible", true);
    expect_spanned(ui, 1.0);
    ui.focus("enabled", &[]);

    ui.click("change", &["change.click"]);
    for (id, property, value) in [
        ("width", PropertyId::Width, 250.0),
        ("height", PropertyId::Height, 80.0),
        ("min_width", PropertyId::MinWidth, 250.0),
        ("min_height", PropertyId::MinHeight, 130.0),
        ("max_width", PropertyId::MaxWidth, 230.0),
        ("max_height", PropertyId::MaxHeight, 80.0),
    ] {
        ui.expect(id, property, value);
    }
    ui.expect("grow", PropertyId::Grow, 1.0);
    ui.expect("shrink", PropertyId::Shrink, 0.0);
    expect_spanned(ui, 2.0);
    ui.expect("align_self", PropertyId::AlignSelf, AlignSelf::End);
    ui.expect("visible", PropertyId::Visible, false);
    ui.expect("named", PropertyId::AccessibleLabel, "Name");
    ui.expect("named", PropertyId::AccessibleDescription, "Description");
    ui.expect_shown("visible", false);
    ui.expect_layout(|at| {
        at.equal("width", at.width("width"), 250.0);
        at.equal("height", at.height("height"), 80.0);
        at.equal("width with a minimum", at.width("min_width"), 250.0);
        at.equal("height with a minimum", at.height("min_height"), 130.0);
        at.equal("width with a maximum", at.width("max_width"), 230.0);
        at.equal("height with a maximum", at.height("max_height"), 80.0);
        at.equal("width when grown", at.width("grow"), 300.0);
        at.equal("width that does not shrink", at.width("shrink"), 300.0);
        at.equal("what is left", at.width("other"), 140.0);
        let [right, around] = [at.right("align_self"), at.right("align_self_box")];
        at.equal("right of align_self", right, around);
    });
    ui.expect("enabled", PropertyId::Enabled, false);
    ui.expect_enabled("enabled", false);
    ui.expect_focused("enabled", false);
    ui.expect_refused("enabled", ActionKind::SetValue, Refusal::Disabled);
}

// ---------------------------------------------------------- records -----

fn build(ui: Ui) {
    let log = Log::new(ui);
    let files = files(ui, 200);
    let count = files.map(<[File]>::len);
    let table = ui.table().id("files").accessible_label("Files");
    let table = table
        .height(200)
        .width(400)
        .child(ui.table_column().text("Name").grow(1))
        .child(ui.table_column().text("Size").width(90))
        .records(files, cells);
    let button = move |id: &'static str, run: Box<dyn Fn()>| {
        ui.button().id(id).text(id).on_click(move || {
            log.event(id, "click");
            run();
        })
    };
    let rename = |key: &'static str| {
        Box::new(move || {
            files.update(key, |file| file.name = "Renamed".into());
        })
    };
    ui.window().id("main").child(
        ui.column()
            .child(table)
            .child(
                ui.row()
                    .child(button("near", rename("k1")))
                    .child(button("far", rename("k150")))
                    .child(button(
                        "insert",
                        Box::new(move || files.insert(0, file(1000))),
                    ))
                    .child(button(
                        "remove",
                        Box::new(move || {
                            files.remove("k1000");
                        }),
                    ))
                    .child(button(
                        "sort",
                        Box::new(move || files.sort_by(|a, b| b.size.cmp(&a.size))),
                    )),
            )
            .child(
                ui.row()
                    .child(button(
                        "append",
                        Box::new(move || {
                            files.put(file(500));
                            // Before the Table has heard of the record.
                            table.scroll_to("k500");
                        }),
                    ))
                    .child(button("empty", Box::new(move || files.set([]))))
                    .child(button(
                        "fill",
                        Box::new(move || files.set((0..3).map(file))),
                    )),
            )
            .child(
                ui.label()
                    .id("count")
                    .text(count.map(|count| format!("{count} files"))),
            )
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    let (first, rows) = (row(0), row(1));
    ui.expect_view("files", 0, &[&first, &rows, &row(2)]);
    ui.expect_rows("files", 200, 197, &[&row(197), &row(198), &row(199)]);
    ui.expect("count", PropertyId::Text, "200 files");

    // No further than needed: a row that comes from below is the last one in view,
    // which a platform may show in part, and one from above the first.
    ui.scroll_to_key("files", "k100");
    expect_at_end(ui, &row(100));
    ui.scroll_to_key("files", "k50");
    let (place, view) = ui.view("files");
    assert_eq!((place, &view[0]), (50, &row(50)), "{view:?}");
    ui.scroll_to_key("files", "k0");
    ui.expect_view("files", 0, &[&row(0)]);
    ui.refuse_scroll_to_key("files", "gone");

    ui.click("near", &["near.click"]);
    ui.expect_view("files", 0, &[&row(0), "k1|Renamed|1 kB", &row(2)]);
    ui.click("far", &["far.click"]);
    ui.expect_rows("files", 200, 150, &["k150|Renamed|150 kB"]);
    ui.scroll_to_key("files", "k150");
    expect_at_end(ui, "k150|Renamed|150 kB");

    // A Table keeps its position by number, so a record that comes in above the view
    // pushes the one before it into its place.
    ui.scroll_to_key("files", "k100");
    let (place, _) = ui.view("files");
    ui.click("insert", &["insert.click"]);
    ui.expect_rows("files", 201, 0, &["k1000|File 1000|1000 kB", &row(0)]);
    ui.expect_view("files", place, &[&row(place - 1), &row(place)]);
    ui.click("remove", &["remove.click"]);
    ui.expect_view("files", place, &[&row(place), &row(place + 1)]);
    ui.expect("count", PropertyId::Text, "200 files");

    ui.click("sort", &["sort.click"]);
    ui.expect_view("files", place, &[&row(199 - place), &row(198 - place)]);
    ui.expect_rows("files", 200, 0, &[&row(199), &row(198)]);

    ui.click("append", &["append.click"]);
    let (_, view) = ui.view("files");
    assert!(view.contains(&row(500)), "{view:?}");

    ui.click("empty", &["empty.click"]);
    ui.expect_view("files", 0, &[]);
    ui.expect_rows("files", 0, 0, &[]);
    ui.expect("count", PropertyId::Text, "0 files");
    ui.click("fill", &["fill.click"]);
    ui.expect_view("files", 0, &[&row(0), &row(1), &row(2)]);
}

/// The row is the last one in view of `files`, or the one before that.
#[track_caller]
fn expect_at_end(ui: &mut Driver, row: &str) {
    let (_, view) = ui.view("files");
    let at_end = view.iter().rev().take(2).any(|line| line == row);
    assert!(at_end, "{row} is not at the end of {view:?}");
}

// -------------------------------------------------------- selection -----

fn build_selection(ui: Ui) {
    let log = Log::new(ui);
    let files = files(ui, 100);
    let chosen = ui.state(Vec::new());
    let is_multiple = ui.state(false);
    let table = ui.table().id("files").accessible_label("Files");
    let table = table
        .height(150)
        .width(300)
        .child(ui.table_column().text("Name").grow(1))
        .child(ui.table_column().text("Size").width(90))
        .records(files, cells)
        .selection(chosen)
        .multiple(is_multiple)
        .on_change(move |keys| {
            log.event_with("files", "change", keys.join(" "));
            chosen.set(keys);
        })
        .on_submit(move || log.event("files", "submit"));
    // Nothing takes its choice over.
    let fixed = ui.table().id("fixed").accessible_label("Fixed");
    let fixed = fixed
        .height(150)
        .width(300)
        .child(ui.table_column().text("Name").grow(1))
        .records(files, cells)
        .selection(chosen.map(Clone::clone))
        .on_change(move |keys| log.event_with("fixed", "change", keys.join(" ")));
    let button = move |id: &'static str, run: Box<dyn Fn()>| {
        ui.button().id(id).text(id).on_click(move || {
            log.event(id, "click");
            run();
        })
    };
    let set = move |keys: &'static [&'static str]| {
        Box::new(move || chosen.set(keys.iter().map(|key| (*key).to_owned()).collect()))
    };
    ui.window().id("main").child(
        ui.column()
            .child(table)
            .child(fixed)
            .child(
                ui.row()
                    .child(button(
                        "multi",
                        Box::new(move || is_multiple.set(!is_multiple.get())),
                    ))
                    .child(button(
                        "remove",
                        Box::new(move || {
                            files.remove("k1");
                        }),
                    ))
                    .child(button("back", Box::new(move || files.insert(0, file(1)))))
                    .child(button(
                        "sort",
                        Box::new(move || files.sort_by(|a, b| b.size.cmp(&a.size))),
                    )),
            )
            .child(
                ui.row()
                    .child(button("choose", set(&["k95", "gone"])))
                    .child(button("gone", set(&["gone"]))),
            )
            .child(log.label()),
    );
}

fn check_selection(ui: &mut Driver) {
    let selection = PropertyId::Selection;
    ui.expect_refused("files", ActionKind::Submit, Refusal::Failed);
    ui.select("files", &["k1"], &["files.change: k1"]);
    ui.expect("files", selection, keys(&["k1"]));
    ui.expect_view("files", 0, &[&row(0), &format!("*{}", row(1)), &row(2)]);
    ui.select("files", &["k1"], &[]);
    // What is refused leaves everything as it was.
    ui.refuse_keys("files", &["k2", "k3"]);
    ui.refuse_keys("files", &["gone"]);
    ui.expect("files", selection, keys(&["k1"]));
    ui.expect_view("files", 0, &[&row(0), &format!("*{}", row(1)), &row(2)]);
    ui.submit("files", &["files.submit"]);

    // The other Table follows the selection, and takes what nobody takes over back.
    let fixed = ["k0|File 0", "*k1|File 1"];
    ui.expect_view("fixed", 0, &fixed);
    ui.select("fixed", &["k0"], &["fixed.change: k0"]);
    ui.expect("fixed", selection, keys(&["k1"]));
    ui.expect_view("fixed", 0, &fixed);
    ui.select("fixed", &["k1"], &[]);

    ui.click("multi", &["multi.click"]);
    ui.expect("files", PropertyId::Multiple, true);
    // In the order of the rows, however they are named.
    ui.select("files", &["k90", "k1"], &["files.change: k1 k90"]);
    ui.expect("files", selection, keys(&["k1", "k90"]));
    ui.expect_rows("files", 100, 90, &[&format!("*{}", row(90))]);
    ui.expect_view("files", 0, &[&row(0), &format!("*{}", row(1)), &row(2)]);

    // A record that goes stays in the value, and is shown again when it comes back.
    ui.click("remove", &["remove.click"]);
    ui.expect("files", selection, keys(&["k1", "k90"]));
    ui.expect_view("files", 0, &[&row(0), &row(2)]);
    ui.expect_rows("files", 99, 89, &[&format!("*{}", row(90))]);
    ui.click("back", &["back.click"]);
    ui.expect_view("files", 0, &[&format!("*{}", row(1)), &row(0), &row(2)]);
    ui.expect_rows("files", 100, 90, &[&format!("*{}", row(90))]);

    ui.click("sort", &["sort.click"]);
    ui.expect_rows("files", 100, 9, &[&format!("*{}", row(90))]);
    ui.expect_rows("files", 100, 98, &[&format!("*{}", row(1)), &row(0)]);
    ui.expect_view("files", 0, &[&row(99), &row(98)]);

    // What the application sets is no change, also with a key that no record has.
    ui.click("choose", &["choose.click"]);
    ui.expect("files", selection, keys(&["k95", "gone"]));
    let chosen = format!("*{}", row(95));
    ui.expect_view("files", 0, &[&row(99), &row(98), &row(97), &row(96)]);
    ui.expect_rows("files", 100, 4, &[&chosen]);
    ui.expect_rows("files", 100, 9, &[&row(90)]);
    ui.submit("files", &["files.submit"]);
    ui.click("gone", &["gone.click"]);
    ui.expect("files", selection, keys(&["gone"]));
    ui.expect_rows("files", 100, 4, &[&row(95)]);
    ui.expect_refused("files", ActionKind::Submit, Refusal::Failed);

    // The user's choice replaces the key that no record has.
    ui.select("files", &["k99", "k98"], &["files.change: k99 k98"]);
    ui.expect("files", selection, keys(&["k99", "k98"]));
    ui.select("files", &[], &["files.change: "]);
    ui.expect("files", selection, Strings::default());
    ui.expect_view("files", 0, &[&row(99), &row(98)]);

    // Without `multiple`, one row is shown as selected, and the value stays.
    ui.select("files", &["k98", "k99"], &["files.change: k99 k98"]);
    ui.click("multi", &["multi.click"]);
    ui.expect("files", selection, keys(&["k99", "k98"]));
    ui.expect_view("files", 0, &[&format!("*{}", row(99)), &row(98)]);

    ui.focus("files", &[]);
    ui.expect_refused("files", ActionKind::Click, Refusal::Unsupported);
}

// ---------------------------------------------------------- columns -----

fn build_columns(ui: Ui) {
    let log = Log::new(ui);
    let files = files(ui, 3);
    let width = ui.state(90);
    let grow = ui.state(0.0);
    let is_shown = ui.state(true);
    let order = ui.state(SortOrder::None);
    let title = ui.state("Name".to_owned());
    let name = ui.table_column().id("name").text(title).grow(grow);
    name.sort(order).on_click(move || {
        log.event("name", "click");
        let is_ascending = order.get() != SortOrder::Ascending;
        order.set(if is_ascending {
            SortOrder::Ascending
        } else {
            SortOrder::Descending
        });
        title.set(format!("Name ({})", if is_ascending { "A" } else { "Z" }));
        files.sort_by(move |a, b| match is_ascending {
            true => a.name.cmp(&b.name),
            false => b.name.cmp(&a.name),
        });
    });
    let size = ui
        .table_column()
        .id("size")
        .text("Size")
        .accessible_label("Size in kB")
        .accessible_description("Rounded down")
        .width(width)
        .text_align(TextAlign::End)
        .visible(is_shown);
    let kind = ui.table_column().id("kind").text("Kind").grow(1);
    kind.text_align(TextAlign::Center);
    let table = ui.table().id("files").accessible_label("Files");
    let table = table
        .height(150)
        .width(500)
        .children([name, size, kind])
        // One more than there are columns at first.
        .records(files, |file| {
            let [name, size] = cells(file);
            [name, size, "text".into(), "more".into()]
        });
    let button = move |id: &'static str, run: Box<dyn Fn()>| {
        ui.button().id(id).text(id).on_click(move || {
            log.event(id, "click");
            run();
        })
    };
    ui.window().id("main").child(
        ui.column()
            .child(table)
            .child(
                ui.row()
                    .child(button("widen", Box::new(move || width.set(150))))
                    .child(button("grow", Box::new(move || grow.set(1.0))))
                    .child(button(
                        "hide",
                        Box::new(move || is_shown.set(!is_shown.get())),
                    ))
                    .child(button(
                        "add",
                        Box::new(move || {
                            table.child(ui.table_column().id("extra").text("Extra").width(50));
                        }),
                    ))
                    .child(button("destroy", Box::new(move || size.destroy()))),
            )
            .child(log.label()),
    );
}

/// The headers are side by side, in this order, with these widths.
#[track_caller]
fn expect_headers(ui: &mut Driver, headers: &[(&str, f64)]) {
    ui.expect_layout(|at| {
        let mut end = at.left("files");
        for &(id, width) in headers {
            at.equal(&format!("width of {id}"), at.width(id), width);
            at.at_least(&format!("left of {id}"), at.left(id), end);
            at.equal(&format!("top of {id}"), at.top(id), at.top("files"));
            end = at.right(id);
        }
    });
}

fn check_columns(ui: &mut Driver) {
    let (text, sort) = (PropertyId::Text, PropertyId::Sort);
    ui.expect_children("files", &["name", "size", "kind"]);
    ui.expect("name", text, "Name");
    ui.expect("size", PropertyId::Width, 90.0);
    ui.expect("size", PropertyId::TextAlign, TextAlign::End);
    ui.expect("kind", PropertyId::TextAlign, TextAlign::Center);
    ui.expect("kind", PropertyId::Grow, 1.0);
    ui.expect("size", PropertyId::AccessibleLabel, "Size in kB");
    ui.expect("size", PropertyId::AccessibleDescription, "Rounded down");
    expect_headers(ui, &[("name", 120.0), ("size", 90.0), ("kind", 290.0)]);
    let three = |n: usize| format!("{}|text", row(n));
    ui.expect_view("files", 0, &[&three(0), &three(1), &three(2)]);

    // The application sorts, and the header says by what.
    ui.click("name", &["name.click"]);
    ui.expect("name", sort, SortOrder::Ascending);
    ui.expect("name", text, "Name (A)");
    ui.click("name", &["name.click"]);
    ui.expect("name", sort, SortOrder::Descending);
    ui.expect_view("files", 0, &[&three(2), &three(1), &three(0)]);
    // A header without a handler does not react.
    ui.expect_refused("size", ActionKind::Click, Refusal::Failed);
    ui.expect_view("files", 0, &[&three(2), &three(1), &three(0)]);

    ui.click("widen", &["widen.click"]);
    expect_headers(ui, &[("name", 120.0), ("size", 150.0), ("kind", 230.0)]);
    // Both take half of what is left of the 500.
    ui.click("grow", &["grow.click"]);
    expect_headers(ui, &[("name", 175.0), ("size", 150.0), ("kind", 175.0)]);

    // A hidden column has its text all the same, so the others keep theirs.
    ui.click("hide", &["hide.click"]);
    ui.expect("size", PropertyId::Visible, false);
    ui.expect_shown("size", false);
    expect_headers(ui, &[("name", 250.0), ("kind", 250.0)]);
    ui.expect_view("files", 0, &[&three(2)]);
    ui.click("hide", &["hide.click"]);
    expect_headers(ui, &[("name", 175.0), ("size", 150.0), ("kind", 175.0)]);

    // Each column shows the text of its place.
    ui.click("add", &["add.click"]);
    ui.expect_children("files", &["name", "size", "kind", "extra"]);
    ui.expect_view("files", 0, &[&format!("{}|more", three(2))]);
    ui.click("destroy", &["destroy.click"]);
    ui.expect_gone("size");
    ui.expect_view("files", 0, &[&three(2), &three(1), &three(0)]);
    ui.expect_rows("files", 3, 0, &[&three(2)]);
}

// ------------------------------------------------------------ large -----

fn build_large(ui: Ui) {
    let log = Log::new(ui);
    let files = files(ui, 100_000);
    let table = ui.table().id("files").accessible_label("Files");
    let table = table
        .height(200)
        .width(400)
        .multiple(true)
        .child(ui.table_column().text("Name").grow(1))
        .child(ui.table_column().text("Size").width(90))
        .records(files, cells)
        .on_change(move |keys| log.event_with("files", "change", keys.join(" ")))
        .on_submit(move || log.event("files", "submit"));
    ui.window().id("main").child(
        ui.column()
            .child(table)
            .child(ui.button().id("sort").text("sort").on_click(move || {
                log.event("sort", "click");
                files.sort_by(|a, b| b.size.cmp(&a.size));
            }))
            .child(log.label()),
    );
}

fn check_large(ui: &mut Driver) {
    ui.expect_view("files", 0, &[&row(0), &row(1)]);
    ui.expect_rows("files", 100_000, 99_998, &[&row(99_998), &row(99_999)]);
    ui.scroll_to_key("files", "k99999");
    expect_at_end(ui, &row(99_999));
    ui.scroll_to_key("files", "k50000");
    let (place, view) = ui.view("files");
    assert_eq!((place, &view[0]), (50_000, &row(50_000)), "{view:?}");

    ui.select("files", &["k99999", "k0"], &["files.change: k0 k99999"]);
    ui.expect_rows("files", 100_000, 0, &[&format!("*{}", row(0))]);
    ui.expect_rows("files", 100_000, 99_999, &[&format!("*{}", row(99_999))]);
    ui.submit("files", &["files.submit"]);

    ui.click("sort", &["sort.click"]);
    let chosen = format!("*{}", row(99_999));
    ui.expect_rows("files", 100_000, 0, &[&chosen, &row(99_998)]);
    ui.expect_view("files", 50_000, &[&row(49_999), &row(49_998)]);
    ui.scroll_to_key("files", "k99999");
    ui.expect_view("files", 0, &[&chosen]);
}

// ---------------------------------------------------------- failing -----

/// The function that makes the texts may only compute: a change from there is an
/// error, which changes nothing, and the row is shown all the same.
fn build_failing(ui: Ui) {
    let files = files(ui, 3);
    ui.window().id("main").child(
        ui.table()
            .id("files")
            .accessible_label("Files")
            .child(ui.table_column().text("Name").grow(1))
            .child(ui.table_column().text("Size").width(90))
            .records(files, move |file| {
                if file.key == "k1" {
                    files.remove("k0");
                }
                cells(file)
            }),
    );
}

fn check_failing(ui: &mut Driver) {
    ui.expect_view("files", 0, &[&row(0), &row(1), &row(2)]);
    ui.expect_printed("a change from the function of the rows", |line| {
        line.starts_with("nativane") && line.contains("Records.remove")
    });
}

// ------------------------------------------------------------- rest -----

/// Once the view rests, no texts are asked for. A backend that reports other rows
/// after each picture would have them asked for without end (ADR 0023).
fn build_rest(ui: Ui) {
    let log = Log::new(ui);
    let asked = Rc::new(Cell::new(0_usize));
    let shown = ui.state(String::new());
    // Texts of very different lengths, which must not change the rows.
    let files = ui.records((0..1000).map(file), |file| file.key.clone());
    let counted = Rc::clone(&asked);
    let table = ui.table().id("files").accessible_label("Files");
    let table = table
        .height(200)
        .width(300)
        .child(ui.table_column().text("Name").grow(1))
        .records(files, move |file| {
            counted.set(counted.get() + 1);
            let more = " long".repeat(if file.size % 7 == 0 { 40 } else { 0 });
            [format!("{}{more}", file.name)]
        });
    ui.window().id("main").child(
        ui.column()
            .child(table)
            .child(ui.button().id("count").text("count").on_click(move || {
                log.event("count", "click");
                shown.set(format!("{} asked", asked.get()));
            }))
            .child(ui.label().id("asked").text(shown))
            .child(log.label()),
    );
}

fn check_rest(ui: &mut Driver) {
    // To the middle, to the end, where a view is cut, and near the top again.
    for key in ["k500", "k999", "k3"] {
        ui.scroll_to_key("files", key);
        ui.click("count", &["count.click"]);
        let asked = ui.text("asked");
        // Each click is another picture of the window.
        for _ in 0..8 {
            ui.click("count", &["count.click"]);
            ui.expect("asked", PropertyId::Text, asked.as_str());
        }
    }
}
