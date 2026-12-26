//! Rows that are added, removed and reordered at runtime: those that stay keep
//! their control, with its state and the focus.

use nativane::{Column, Row, Ui};

use crate::{Driver, Log, Scenario};

pub const ROWS: Scenario = Scenario {
    name: "rows",
    needs: &[],
    build,
    check,
};

/// A row `row_<name>` with the input `<name>` and the mark `mark_<name>`.
fn row(ui: Ui, log: Log, name: &'static str) -> Row {
    let input = ui
        .text_input()
        .id(name)
        .accessible_label(name)
        .on_change(move |value| log.event_with(name, "change", value));
    let mark = format!("mark_{name}");
    let marked = ui.checkbox().id(mark.as_str()).text(name);
    marked.on_change(move |is_on| log.event_with(&mark, "change", is_on));
    ui.row()
        .id(format!("row_{name}"))
        .child(input)
        .child(marked)
}

fn build(ui: Ui) {
    let log = Log::new(ui);
    let list: Column = ui.column().id("list");
    let [a, b, c] = ["a", "b", "c"].map(|name| row(ui, log, name));
    list.children([a, b, c]);
    let button = |id: &'static str, action: Box<dyn Fn()>| {
        ui.button().id(id).text(id).on_click(move || {
            log.event(id, "click");
            action();
        })
    };
    let add = button(
        "add",
        Box::new(move || {
            list.insert(0, row(ui, log, "d"));
        }),
    );
    let remove = button("remove", Box::new(move || a.destroy()));
    // Moves the others around the second row, then that one itself.
    let around = button(
        "around",
        Box::new(move || {
            list.insert(0, c);
        }),
    );
    let itself = button(
        "itself",
        Box::new(move || {
            list.insert(0, b);
        }),
    );
    let out = button("out", Box::new(move || b.detach()));
    let back = button(
        "back",
        Box::new(move || {
            list.child(b);
        }),
    );
    ui.window().id("main").child(
        ui.column()
            .child(list)
            .children([add, remove, around, itself, out, back])
            .child(log.label()),
    );
}

/// The rows are below one another in this order.
#[track_caller]
fn expect_order(ui: &mut Driver, names: &[&str]) {
    ui.expect_layout(|at| {
        for pair in names.windows(2) {
            let [above, below] = [pair[0], pair[1]].map(|name| format!("row_{name}"));
            at.equal(
                &format!("top of {below}"),
                at.top(&below),
                at.bottom(&above),
            );
        }
        at.equal(
            "top of the first row",
            at.top(&format!("row_{}", names[0])),
            at.top("list"),
        );
    });
}

fn check(ui: &mut Driver) {
    expect_order(ui, &["a", "b", "c"]);
    ui.set_value("b", "kept", &["b.change: kept"]);
    ui.toggle("mark_b", &["mark_b.change: true"]);
    ui.focus("b", &[]);

    ui.click("add", &["add.click"]);
    expect_order(ui, &["d", "a", "b", "c"]);
    ui.expect_focused("b", true);
    ui.click("remove", &["remove.click"]);
    ui.expect_gone("a");
    expect_order(ui, &["d", "b", "c"]);
    ui.expect_focused("b", true);
    ui.click("around", &["around.click"]);
    expect_order(ui, &["c", "d", "b"]);
    ui.expect_focused("b", true);
    ui.click("itself", &["itself.click"]);
    expect_order(ui, &["b", "c", "d"]);
    ui.expect_focused("b", true);
    // To the end, where a platform that moves the focus on by itself, to the
    // first control, does not land on it by chance.
    ui.click("back", &["back.click"]);
    expect_order(ui, &["c", "d", "b"]);
    ui.expect_focused("b", true);
    // The control still has what was typed and marked. Only one that is not
    // empty reports that it was emptied.
    ui.set_value("b", "", &["b.change: "]);
    ui.set_value("b", "kept", &["b.change: kept"]);
    ui.toggle("mark_b", &["mark_b.change: false"]);
    ui.toggle("mark_b", &["mark_b.change: true"]);

    // Out of the window and back, it is still the same control.
    ui.click("out", &["out.click"]);
    ui.expect_gone("b");
    expect_order(ui, &["c", "d"]);
    ui.click("back", &["back.click"]);
    expect_order(ui, &["c", "d", "b"]);
    ui.set_value("b", "", &["b.change: "]);
    ui.toggle("mark_b", &["mark_b.change: false"]);
}
