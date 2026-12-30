//! What a user has chosen stays when the application changes something else.
//! The core does not tell a backend what the user did there, so a control that
//! is written anew must not fall back to what the application said last.

use nativane::untyped::{PropertyId, Strings};
use nativane::{SortOrder, Ui};

use crate::{Driver, Log, Scenario};

pub const CHOSEN: Scenario = Scenario {
    name: "chosen",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let maximum = ui.state(100.0);
    let step = ui.state(5.0);
    let minimum = ui.state(0.0);
    let words = ui.state("Short".to_owned());
    let is_on = ui.state(true);
    let is_shown = ui.state(true);
    let is_longer = ui.state(false);
    let options = is_longer.map(|is_longer| {
        let mut options = vec!["first".to_owned(), "second".to_owned()];
        if *is_longer {
            options.push("third".to_owned());
        }
        options
    });
    ui.window().id("main").child(
        ui.column()
            .width(400)
            .align(nativane::Align::Stretch)
            .child(
                ui.row()
                    .child(
                        ui.slider()
                            .id("slider")
                            .accessible_label(words)
                            .enabled(is_on)
                            .visible(is_shown)
                            .grow(1)
                            .value(30)
                            .minimum(minimum)
                            .maximum(maximum)
                            .step(step)
                            .on_change(move |value| log.event_with("slider", "change", value)),
                    )
                    .child(ui.label().id("beside").text(words)),
            )
            .child(
                ui.checkbox()
                    .id("checkbox")
                    .text(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .on_change(move |value| log.event_with("checkbox", "change", value)),
            )
            .child(
                ui.tabs()
                    .id("tabs")
                    .accessible_label(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .on_change(move |page| log.event_with("tabs", "change", &page))
                    .child(ui.tab().text("First").child(ui.column()))
                    .child(ui.tab().text("Second").child(ui.column())),
            )
            .child(
                ui.toggle()
                    .id("toggle")
                    .text(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .on_change(move |value| log.event_with("toggle", "change", value)),
            )
            .child(
                ui.select()
                    .id("select")
                    .accessible_label(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .options(options.clone())
                    .value("first")
                    .on_change(move |value| log.event_with("select", "change", value)),
            )
            .child(
                ui.radio_group()
                    .id("radio_group")
                    .accessible_label(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .options(options)
                    .value("first")
                    .on_change(move |value| log.event_with("radio_group", "change", value)),
            )
            .child(
                ui.text_input()
                    .id("input")
                    .accessible_label("Input")
                    .placeholder(words)
                    .enabled(is_on)
                    .visible(is_shown)
                    .value("before")
                    .on_change(move |value| {
                        log.event_with("input", "change", value);
                    }),
            )
            .child(ui.button().id("maximum").text("Maximum").on_click(move || {
                log.event("maximum", "click");
                maximum.set(200.0);
            }))
            .child(ui.button().id("minimum").text("Minimum").on_click(move || {
                log.event("minimum", "click");
                minimum.set(-100.0);
            }))
            .child(ui.button().id("step").text("Step").on_click(move || {
                log.event("step", "click");
                step.set(1.0);
            }))
            .child(ui.button().id("options").text("Options").on_click(move || {
                log.event("options", "click");
                is_longer.set(!is_longer.get());
            }))
            .child(ui.button().id("words").text("Words").on_click(move || {
                log.event("words", "click");
                words.set("Many more words".into());
            }))
            .child(ui.button().id("enable").text("Enable").on_click(move || {
                log.event("enable", "click");
                is_on.set(!is_on.get());
            }))
            .child(ui.button().id("show").text("Show").on_click(move || {
                log.event("show", "click");
                is_shown.set(!is_shown.get());
            }))
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    let changes: [&[&str]; 7] = [
        &["maximum"],
        &["minimum"],
        &["step"],
        &["words"],
        &["enable", "enable"],
        &["show", "show"],
        &["options"],
    ];
    for buttons in changes {
        ui.set_number("slider", 75.0, &["slider.change: 75"]);
        ui.toggle("checkbox", &["checkbox.change: true"]);
        ui.toggle("toggle", &["toggle.change: true"]);
        ui.set_value("select", "second", &["select.change: second"]);
        ui.set_value("radio_group", "second", &["radio_group.change: second"]);
        ui.set_value("tabs", "Second", &["tabs.change: Second"]);
        ui.set_value("input", "after", &["input.change: after"]);
        for button in buttons {
            ui.click(button, &[&format!("{button}.click")]);
        }
        ui.expect("slider", PropertyId::Number, 75.0);
        // A control that shows this again already would tell of no change.
        ui.set_number("slider", 30.0, &["slider.change: 30"]);
        ui.toggle("checkbox", &["checkbox.change: false"]);
        ui.toggle("toggle", &["toggle.change: false"]);
        ui.set_value("select", "first", &["select.change: first"]);
        ui.set_value("radio_group", "first", &["radio_group.change: first"]);
        ui.set_value("tabs", "First", &["tabs.change: First"]);
        ui.set_value("input", "before", &["input.change: before"]);
    }
    ui.expect("slider", PropertyId::Maximum, 200.0);
}

/// The same for a TextArea. It is a scenario of its own, so that the other ones run on a
/// platform that has none yet.
pub const CHOSEN_TEXT: Scenario = Scenario {
    name: "chosen_text",
    needs: &[],
    build: build_text,
    check: check_text,
};

fn build_text(ui: Ui) {
    let log = Log::new(ui);
    let words = ui.state("Short".to_owned());
    let is_on = ui.state(true);
    let is_shown = ui.state(true);
    let wraps = ui.state(true);
    let area = ui.text_area().id("area").accessible_label(words);
    let area = area
        .enabled(is_on)
        .visible(is_shown)
        .wrap(wraps)
        .value("before")
        .on_change(move |value| log.event_with("area", "change", value.replace('\n', "|")));
    let button = |id: &'static str, change: Box<dyn Fn()>| {
        ui.button().id(id).text(id).on_click(move || {
            log.event(id, "click");
            change();
        })
    };
    let column = ui
        .column()
        .child(area)
        .child(button(
            "words",
            Box::new(move || words.set("Many more words".into())),
        ))
        .child(button("wrap", Box::new(move || wraps.set(!wraps.get()))))
        .child(button("enable", Box::new(move || is_on.set(!is_on.get()))))
        .child(button(
            "show",
            Box::new(move || is_shown.set(!is_shown.get())),
        ))
        .child(log.label());
    ui.window().id("main").child(column);
}

fn check_text(ui: &mut Driver) {
    let changes: [&[&str]; 4] = [
        &["words"],
        &["wrap"],
        &["enable", "enable"],
        &["show", "show"],
    ];
    for buttons in changes {
        ui.set_value("area", "after\nit", &["area.change: after|it"]);
        for button in buttons {
            ui.click(button, &[&format!("{button}.click")]);
        }
        // A control that shows this again already would tell of no change.
        ui.set_value("area", "before", &["area.change: before"]);
    }
}

/// The same for the rows of a Table. It is a scenario of its own, so that the other
/// one runs on a platform that has no Table yet.
pub const CHOSEN_ROWS: Scenario = Scenario {
    name: "chosen_rows",
    needs: &[],
    build: build_rows,
    check: check_rows,
};

/// The key and a text of each record.
type Fruit = (usize, String);

fn build_rows(ui: Ui) {
    let log = Log::new(ui);
    let names = ["Apple", "Pear", "Plum"].map(String::from);
    let fruit = ui.records(names.into_iter().enumerate(), |(n, _): &Fruit| {
        format!("k{n}")
    });
    let words = ui.state("Short".to_owned());
    let is_on = ui.state(true);
    let is_shown = ui.state(true);
    let is_multiple = ui.state(true);
    let width = ui.state(90);
    let order = ui.state(SortOrder::None);
    let cells = |(_, name): &Fruit| [name.clone()];
    let table = ui.table().id("table").accessible_label(words);
    let table = table
        .height(150)
        .width(300)
        .enabled(is_on)
        .visible(is_shown)
        .multiple(is_multiple)
        .child(
            ui.table_column()
                .text(words)
                .width(width)
                .sort(order)
                .on_click(|| {}),
        )
        .records(fruit, cells)
        .on_change(move |keys| log.event_with("table", "change", keys.join(" ")));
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
                    .child(button(
                        "words",
                        Box::new(move || words.set("Many more words".into())),
                    ))
                    .child(button("enable", Box::new(move || is_on.set(!is_on.get()))))
                    .child(button(
                        "show",
                        Box::new(move || is_shown.set(!is_shown.get())),
                    ))
                    .child(button(
                        "multiple",
                        Box::new(move || is_multiple.set(!is_multiple.get())),
                    ))
                    .child(button("width", Box::new(move || width.set(120))))
                    .child(button(
                        "order",
                        Box::new(move || order.set(SortOrder::Ascending)),
                    )),
            )
            .child(
                ui.row()
                    .child(button(
                        "rename",
                        Box::new(move || fruit.put((1, "Quince".into()))),
                    ))
                    .child(button(
                        "add",
                        Box::new(move || fruit.insert(0, (9, "Fig".into()))),
                    ))
                    .child(button(
                        "remove",
                        Box::new(move || {
                            fruit.remove("k9");
                        }),
                    ))
                    .child(button(
                        "sort",
                        Box::new(move || fruit.sort_by(|a, b| a.1.cmp(&b.1))),
                    ))
                    .child(button(
                        "columns",
                        Box::new(move || {
                            table.child(ui.table_column().text("Other"));
                        }),
                    ))
                    .child(button(
                        "records",
                        Box::new(move || {
                            table.records(fruit, cells);
                        }),
                    )),
            )
            .child(log.label()),
    );
}

fn check_rows(ui: &mut Driver) {
    let changes: [&[&str]; 12] = [
        &["words"],
        &["enable", "enable"],
        &["show", "show"],
        &["multiple", "multiple"],
        &["width"],
        &["order"],
        &["rename"],
        &["add"],
        &["sort"],
        &["remove"],
        &["columns"],
        &["records"],
    ];
    for buttons in changes {
        ui.select("table", &["k1"], &["table.change: k1"]);
        for button in buttons {
            ui.click(button, &[&format!("{button}.click")]);
        }
        let keys: Strings = ["k1"].into_iter().collect();
        ui.expect("table", PropertyId::Selection, keys);
        let (_, view) = ui.view("table");
        let chosen: Vec<_> = view.iter().filter(|row| row.starts_with('*')).collect();
        assert!(
            chosen.len() == 1 && chosen[0].starts_with("*k1|"),
            "{view:?}"
        );
        // A control that has lost the selection would tell of no change.
        ui.select("table", &[], &["table.change: "]);
    }
}
