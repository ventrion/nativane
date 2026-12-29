//! A List: rows of nodes, of which only those in view and some around them exist. What
//! happens to them as the user scrolls and the records change, and how high they are.
//!
//! How many rows are in view depends on the bars of the platform, and how many are around
//! them on the core. A check speaks of the first rows in view, and of what is far away.

use std::cell::Cell;
use std::rc::Rc;

use nativane::untyped::{Capability, PropertyId};
use nativane::{Align, AlignSelf, Length, Records, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

use super::grid::{expect_spanned, two_columns};
use crate::{Driver, Log, Scenario};

pub const LIST: Scenario = Scenario {
    name: "list",
    needs: &[],
    build,
    check,
};

pub const LIST_ITEMS: Scenario = Scenario {
    name: "list_items",
    needs: &[],
    build: build_items,
    check: check_items,
};

pub const LIST_HEIGHT: Scenario = Scenario {
    name: "list_height",
    needs: &[],
    build: build_height,
    check: check_height,
};

pub const LIST_LARGE: Scenario = Scenario {
    name: "list_large",
    needs: &[],
    build: build_large,
    check: check_large,
};

pub const LIST_DIALOG: Scenario = Scenario {
    name: "list_dialog",
    needs: &[],
    build: build_dialog,
    check: check_dialog,
};

pub const LIST_REST: Scenario = Scenario {
    name: "list_rest",
    needs: &[],
    build: build_rest,
    check: check_rest,
};

pub const LIST_MENUS: Scenario = Scenario {
    name: "list_menus",
    needs: &[Capability::Menus],
    build: build_menus,
    check: check_menus,
};

#[derive(Clone)]
struct Task {
    key: String,
    number: usize,
    is_done: bool,
}

/// The record n has the key `kn`.
fn task(number: usize) -> Task {
    Task {
        key: format!("k{number}"),
        number,
        is_done: false,
    }
}

fn tasks(ui: Ui, count: usize) -> Records<Task> {
    ui.records((0..count).map(task), |task| task.key.clone())
}

// ------------------------------------------------------------ items -----

/// How a List takes part in its container, like the scenarios of the other kinds.
fn build_items(ui: Ui) {
    let log = Log::new(ui);
    let changed = ui.state(false);
    let tasks = tasks(ui, 12);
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
    let list = move |id: &str| {
        let list = ui.list().id(id).accessible_label("x").row_height(20);
        list.records(tasks, move |_| ui.label().text("x"))
    };
    let boxed = move |id: &str| ui.column().id(format!("{id}_box")).width(300);
    let line = move |id: &str| {
        let row = ui.row().id(format!("{id}_box"));
        row.width(300).height(80)
    };

    let width = list("width").height(80).width(length(auto, 250.0));
    let min_width = list("min_width").height(80).min_width(length(auto, 250.0));
    let max_width = list("max_width").height(80).width(280);
    max_width.max_width(length(auto, 230.0));
    let height = list("height").height(length(auto, 80.0));
    let min_height = list("min_height").height(80);
    min_height.min_height(length(auto, 130.0));
    let max_height = list("max_height").height(130);
    max_height.max_height(length(auto, 80.0));
    let grown = list("grow").height(80).grow(factor(0.0, 1.0));
    let shrunk = list("shrink").height(80).width(300);
    shrunk.shrink(factor(1.0, 0.0));
    let aligned = list("align_self").height(80);
    aligned.align_self(changed.map(|&is_changed| match is_changed {
        true => AlignSelf::End,
        false => AlignSelf::Auto,
    }));
    let visible = list("visible").height(80);
    visible.visible(changed.map(|&is_changed| !is_changed));
    let spanning = list("column_span").height(80).width(200);
    spanning.column_span(factor(1.0, 2.0));
    // Read, but nothing shows them.
    let named = list("named").height(80).accessible_label("Name");
    named.accessible_description("Description");
    let enabled = list("enabled").height(80);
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
            at.equal(&format!("natural width of {id}"), at.width(id), 240.0);
        }
        // Ten rows, though there are more.
        at.equal("natural height", at.height("height"), 200.0);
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
    ui.expect_refused("enabled", ActionKind::Click, Refusal::Disabled);
}

// ------------------------------------------------------------- rows -----

fn build(ui: Ui) {
    let log = Log::new(ui);
    let tasks = tasks(ui, 200);
    let list = ui.list().id("tasks").accessible_label("Tasks");
    let list = list
        .row_height(30)
        .height(200)
        .width(400)
        .records(tasks, move |task| {
            let key = task.get().key;
            let id = format!("done-{key}");
            let name = id.clone();
            let done = ui
                .checkbox()
                .id(id)
                .text(task.map(|task| format!("Task {}", task.number)))
                .checked(task.map(|task| task.is_done))
                .grow(1)
                .on_change(move |is_done| {
                    log.event_with(&name, "change", is_done);
                    tasks.update(&key, |task| task.is_done = is_done);
                });
            let key = task.get().key;
            ui.row()
                .id(format!("row-{key}"))
                .align(Align::Center)
                .child(done)
                .child(ui.label().id(format!("state-{key}")).text(task.map(|task| {
                    let state = if task.is_done { "done" } else { "open" };
                    state.to_owned()
                })))
        });
    let button = move |id: &'static str, run: Box<dyn Fn()>| {
        ui.button().id(id).text(id).on_click(move || {
            log.event(id, "click");
            run();
        })
    };
    ui.window().id("main").child(
        ui.column()
            .child(list)
            .child(
                ui.row()
                    .child(button(
                        "insert",
                        Box::new(move || tasks.insert(0, task(1000))),
                    ))
                    .child(button(
                        "remove",
                        Box::new(move || {
                            tasks.remove("k1000");
                        }),
                    ))
                    .child(button(
                        "sort",
                        Box::new(move || tasks.sort_by(|a, b| b.number.cmp(&a.number))),
                    ))
                    .child(button(
                        "append",
                        Box::new(move || {
                            tasks.put(task(500));
                            // Before the List has heard of the record.
                            list.scroll_to("k500");
                        }),
                    )),
            )
            .child(
                ui.row()
                    .child(button("empty", Box::new(move || tasks.set([]))))
                    .child(button(
                        "fill",
                        Box::new(move || tasks.set((0..3).map(task))),
                    )),
            )
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    ui.expect_view("tasks", 0, &["k0", "k1", "k2"]);
    ui.expect_rows("tasks", 200, 197, &["k197", "k198", "k199"]);
    ui.expect_layout(|at| {
        at.equal("the first row", at.top("row-k0"), at.top("tasks"));
        let below = at.top("row-k2") - at.top("row-k1");
        at.equal("the next row", below, 30.0);
        at.size("row-k2", [at.width("row-k0"), 30.0]);
        at.at_least("the width of a row", at.width("row-k0"), 350.0);
        // Laid out in the whole row.
        let end = at.right("state-k1");
        at.equal("the end of a row", end, at.right("row-k1"));
    });
    ui.expect_gone("row-k150");

    // What is in a row works as elsewhere, and follows the record.
    ui.toggle("done-k1", &["done-k1.change: true"]);
    ui.expect("state-k1", PropertyId::Text, "done");
    // In the margin, so it comes into view first.
    ui.expect_in_view("done-k9", false);
    ui.toggle("done-k9", &["done-k9.change: true"]);
    ui.expect_in_view("done-k9", true);

    ui.scroll_to_key("tasks", "k100");
    ui.expect_in_view("row-k100", true);
    ui.expect_layout(|at| {
        at.inside("row-k100", "tasks");
        // It comes from below, no further than needed.
        at.at_least("its place", at.bottom("row-k100"), at.bottom("tasks") - 1.0);
    });
    ui.expect_gone("row-k1");
    ui.refuse_scroll_to_key("tasks", "gone");

    // The row with the focus stays, wherever it is, and nothing between.
    ui.focus("done-k100", &[]);
    ui.scroll_to_key("tasks", "k0");
    ui.expect_view("tasks", 0, &["k0", "k1", "k2"]);
    ui.expect("state-k1", PropertyId::Text, "done");
    ui.expect_in_view("done-k100", false);
    ui.expect_focused("done-k100", true);
    ui.expect_gone("row-k60");
    ui.expect_layout(|at| {
        let distance = at.top("row-k100") - at.top("row-k0");
        at.equal("the place of a row that is kept", distance, 3000.0);
    });
    ui.scroll_to("done-k100");
    ui.expect_focused("done-k100", true);

    // The position stays by number, and the rows move with their records.
    let (place, view) = ui.view("tasks");
    ui.click("insert", &["insert.click"]);
    ui.expect_rows("tasks", 201, 0, &["k1000", "k0"]);
    let before = format!("k{}", place - 1);
    ui.expect_view("tasks", place, &[&before, &view[0], &view[1]]);
    ui.expect_focused("done-k100", true);
    ui.click("remove", &["remove.click"]);
    ui.expect_view("tasks", place, &[&view[0], &view[1]]);
    ui.click("sort", &["sort.click"]);
    let [first, second] = [0, 1].map(|n| format!("k{}", 199 - place - n));
    ui.expect_view("tasks", place, &[&first, &second]);
    ui.expect_focused("done-k100", true);
    ui.expect_layout(|at| {
        let distance = at.top("row-k99") - at.top("row-k100");
        at.equal("the row after it now", distance, 30.0);
    });

    // Without the focus it goes, once it is far away.
    ui.focus("tasks", &[]);
    ui.scroll_to_key("tasks", "k199");
    ui.expect_gone("row-k100");
    ui.expect_focused("tasks", true);

    ui.click("append", &["append.click"]);
    ui.expect_in_view("row-k500", true);
    ui.click("empty", &["empty.click"]);
    ui.expect_view("tasks", 0, &[]);
    ui.expect_children("tasks", &[]);
    ui.click("fill", &["fill.click"]);
    ui.expect_view("tasks", 0, &["k0", "k1", "k2"]);
    ui.expect("state-k1", PropertyId::Text, "open");
    ui.expect_refused("tasks", ActionKind::Click, Refusal::Unsupported);
}

// ----------------------------------------------------------- height -----

fn build_height(ui: Ui) {
    let log = Log::new(ui);
    let tasks = tasks(ui, 100);
    let height = ui.state(Length::AUTO);
    let width = ui.state(200);
    let list = ui.list().id("tasks").accessible_label("Tasks");
    // The first one is not shown, and none after the second has a say.
    let list = list
        .row_height(height)
        .height(200)
        .width(width)
        .records(tasks, move |task| {
            let number = task.get().number;
            let content = ui.column().height(if number == 1 { 41 } else { 70 });
            ui.column()
                .id(format!("row-k{number}"))
                .visible(number != 0)
                .child(content)
        });
    let set = Length::px(64.0).unwrap_or_default();
    ui.window().id("main").child(
        ui.column()
            .child(list)
            .child(ui.button().id("wider").text("Wider").on_click(move || {
                log.event("wider", "click");
                width.set(300);
                tasks.remove("k1");
            }))
            .child(ui.button().id("set").text("Set").on_click(move || {
                log.event("set", "click");
                height.set(set);
            }))
            .child(log.label()),
    );
}

fn check_height(ui: &mut Driver) {
    // Rows that need more are cut off.
    ui.ignore_issues();
    let expect_rows = |ui: &mut Driver, height: f64| {
        ui.expect_layout(|at| {
            let distance = at.top("row-k3") - at.top("row-k2");
            at.equal("from one row to the next", distance, height);
            at.equal("the height of a row", at.height("row-k3"), height);
        });
    };
    expect_rows(ui, 41.0);
    ui.expect_shown("row-k0", false);
    ui.scroll_to_key("tasks", "k99");
    ui.expect_layout(|at| {
        at.equal("the end", at.bottom("row-k99"), at.bottom("tasks"));
    });
    ui.scroll_to_key("tasks", "k0");
    // That row has gone, and the List is wider, but the height stays.
    ui.click("wider", &["wider.click"]);
    expect_rows(ui, 41.0);
    ui.click("set", &["set.click"]);
    ui.expect("tasks", PropertyId::RowHeight, 64.0);
    expect_rows(ui, 64.0);
}

// ------------------------------------------------------------ large -----

/// Rows of 300 pixels, together 30,000,000 high, almost as high as layout goes.
fn build_large(ui: Ui) {
    let log = Log::new(ui);
    let tasks = tasks(ui, 100_000);
    let list = ui.list().id("tasks").accessible_label("Tasks");
    let list = list
        .row_height(300)
        .height(200)
        .width(300)
        .records(tasks, move |task| {
            let key = task.get().key;
            let name = format!("done-{key}");
            ui.column().id(format!("row-{key}")).child(
                ui.checkbox()
                    .id(&name)
                    .text(key)
                    .on_change(move |is_on| log.event_with(&name, "change", is_on)),
            )
        });
    ui.window()
        .id("main")
        .child(ui.column().child(list).child(log.label()));
}

fn check_large(ui: &mut Driver) {
    for key in ["k99999", "k50000", "k0", "k99998"] {
        ui.scroll_to_key("tasks", key);
        let done = format!("done-{key}");
        ui.toggle(&done, &[&format!("{done}.change: true")]);
        ui.expect_layout(|at| {
            let row = format!("row-{key}");
            at.equal("the height of the row", at.height(&row), 300.0);
            at.equal("the check box in it", at.top(&done), at.top(&row));
            at.inside(&done, "tasks");
        });
    }
    ui.scroll_to_key("tasks", "k99999");
    ui.expect_layout(|at| {
        let distance = at.top("row-k99999") - at.top("row-k99998");
        at.equal("the last two rows", distance, 300.0);
    });
}

// ----------------------------------------------------------- dialog -----

/// While a Dialog is in front, nothing in the window has the focus. The row that had it
/// must be there when it comes back.
fn build_dialog(ui: Ui) {
    let log = Log::new(ui);
    let tasks = tasks(ui, 200);
    let list = ui.list().id("tasks").accessible_label("Tasks");
    let window = ui.window().id("main");
    let button = move |id: &'static str| ui.button().id(id).text(id);
    let open = move || {
        let dialog = ui.dialog().id("dialog").title("Dialog");
        let go = button("go").on_click(move || {
            log.event("go", "click");
            tasks.insert(0, task(1000));
            list.scroll_to("k150");
        });
        let close = button("close").on_click(move || {
            log.event("close", "click");
            dialog.close();
        });
        dialog.child(ui.row().child(go).child(close)).open(window);
    };
    let list = list
        .row_height(30)
        .height(200)
        .width(300)
        .records(tasks, move |task| {
            let key = task.get().key;
            let name = format!("done-{key}");
            ui.checkbox().id(&name).text(key).on_change(move |is_on| {
                log.event_with(&name, "change", is_on);
                open();
            })
        });
    window.child(ui.column().child(list).child(log.label()));
}

fn check_dialog(ui: &mut Driver) {
    ui.focus("done-k2", &[]);
    ui.toggle("done-k2", &["done-k2.change: true"]);
    ui.expect_shown("dialog", true);
    ui.expect_focused("done-k2", false);
    ui.click("go", &["go.click"]);
    ui.expect_in_view("done-k150", true);
    ui.expect_gone("done-k9");
    ui.expect_in_view("done-k2", false);
    ui.click("close", &["close.click"]);
    ui.expect_gone("dialog");
    ui.expect_focused("done-k2", true);
    ui.expect("done-k2", PropertyId::Checked, true);
}

// ------------------------------------------------------------- rest -----

/// A backend that reports other rows after each picture would have rows built without
/// end.
fn build_rest(ui: Ui) {
    let log = Log::new(ui);
    let built = Rc::new(Cell::new(0_usize));
    let shown = ui.state(String::new());
    let tasks = tasks(ui, 1000);
    let counted = Rc::clone(&built);
    let list = ui.list().id("tasks").accessible_label("Tasks");
    // Rows that need different heights, and none is given.
    let list = list.height(200).width(300).records(tasks, move |task| {
        counted.set(counted.get() + 1);
        let more = usize::from(task.get().number % 7 == 0);
        let labels = (0..=more).map(|_| ui.label().text("x"));
        labels.fold(ui.column(), |column, label| column.child(label))
    });
    ui.window().id("main").child(
        ui.column()
            .child(list)
            .child(ui.button().id("count").text("count").on_click(move || {
                log.event("count", "click");
                shown.set(format!("{} built", built.get()));
            }))
            .child(ui.label().id("built").text(shown))
            .child(log.label()),
    );
}

fn check_rest(ui: &mut Driver) {
    // Rows that need more are cut off.
    ui.ignore_issues();
    // To the middle, to the end, where a view is cut, and near the top again.
    for key in ["k500", "k999", "k3"] {
        ui.scroll_to_key("tasks", key);
        ui.click("count", &["count.click"]);
        let built = ui.text("built");
        // Each click is another picture of the window.
        for _ in 0..4 {
            ui.click("count", &["count.click"]);
            ui.expect("built", PropertyId::Text, built.as_str());
        }
    }
}

// ------------------------------------------------------------ menus -----

/// Items of the menu bar that take rows away, also the one with the focus.
fn build_menus(ui: Ui) {
    let log = Log::new(ui);
    let tasks = tasks(ui, 200);
    let list = ui.list().id("tasks").accessible_label("Tasks");
    let list = list
        .row_height(30)
        .height(200)
        .width(300)
        .records(tasks, move |task| {
            let key = task.get().key;
            ui.checkbox().id(format!("done-{key}")).text(key)
        });
    let item = move |id: &'static str, run: Box<dyn Fn()>| {
        ui.menu_item().id(id).text(id).on_click(move || {
            log.event(id, "click");
            run();
        })
    };
    let next = Cell::new(0);
    let remove = move || {
        tasks.remove(&format!("k{}", next.replace(next.get() + 1)));
    };
    let far = move || {
        list.scroll_to("k150");
    };
    let menu = ui
        .menu()
        .id("edit")
        .text("Tasks")
        .child(item("remove", Box::new(remove)).shortcut("Delete"))
        .child(item("far", Box::new(far)).shortcut("Ctrl+End"));
    ui.window()
        .id("main")
        .child(menu)
        .child(ui.column().child(list).child(log.label()));
}

fn check_menus(ui: &mut Driver) {
    ui.focus("done-k0", &[]);
    // An item that is chosen takes no focus.
    ui.click("far", &["far.click"]);
    ui.expect_in_view("done-k150", true);
    ui.expect_focused("done-k0", true);
    ui.expect_gone("done-k9");
    ui.click("remove", &["remove.click"]);
    ui.expect_gone("done-k0");
    ui.scroll_to_key("tasks", "k1");
    ui.expect_view("tasks", 0, &["k1", "k2", "k3"]);
    // Without a focus the item does the same.
    ui.click("remove", &["remove.click"]);
    ui.expect_view("tasks", 0, &["k2", "k3"]);
    ui.focus("done-k2", &[]);
    ui.expect_focused("done-k2", true);
}
