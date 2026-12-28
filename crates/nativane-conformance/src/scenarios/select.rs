//! A Select shows the option that its value names, and nothing if there is none.
//! The value stays whatever becomes of the options, and only the user's choice
//! is a `change`.

use nativane::Ui;
use nativane::untyped::{PropertyId, Strings};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const SELECT: Scenario = Scenario {
    name: "select",
    needs: &[],
    build,
    check,
};

const LONG: &str = "An option that is much longer than all of the others";

fn build(ui: Ui) {
    let log = Log::new(ui);
    let options = ui.state(vec!["A4".to_owned(), "Letter".to_owned()]);
    let paper = ui.state("A4".to_owned());
    let set = move |id: &str, texts: &'static [&'static str], value: &'static str| {
        ui.button().id(id).text(id).on_click(move || {
            options.set(texts.iter().map(|text| (*text).to_owned()).collect());
            paper.set(value.to_owned());
        })
    };
    // The value first, and both on one that follows no signal.
    let plain = ui.select().id("plain").accessible_label("Plain");
    let plain = plain.value("Red").options(["Green", "Red"]);
    ui.window().id("main").child(
        ui.column()
            .child(
                ui.select()
                    .id("paper")
                    .accessible_label("Paper")
                    .options(options)
                    .value(paper)
                    .on_change(move |name| {
                        log.event_with("paper", "change", &name);
                        paper.set(name);
                    }),
            )
            .child(
                ui.select()
                    .id("fixed")
                    .accessible_label("Fixed")
                    .options(options)
                    .value(paper)
                    .on_change(move |name| log.event_with("fixed", "change", name)),
            )
            .child(plain.on_change(move |name| log.event_with("plain", "change", name)))
            .child(set("without", &["Legal", "Letter"], "A4"))
            .child(set("with", &["Legal", "A4", LONG], "A4"))
            .child(set("both", &["One", "Two"], "Two"))
            .child(set("nothing", &["One", "Two"], ""))
            .child(set("empty", &[], ""))
            .child(ui.button().id("repaint").text("repaint").on_click(move || {
                plain.options(["Blue", "Red"]).value("Blue");
            }))
            .child(log.label())
            .child(
                ui.column().width(60).align(nativane::Align::Stretch).child(
                    ui.select()
                        .id("narrow")
                        .accessible_label("Narrow")
                        .options([LONG])
                        .value(LONG),
                ),
            ),
    );
}

fn check(ui: &mut Driver) {
    let options = |texts: &[&'static str]| texts.iter().copied().collect::<Strings>();
    ui.expect("paper", PropertyId::Options, options(&["A4", "Letter"]));
    ui.expect("paper", PropertyId::Value, "A4");
    ui.set_value("paper", "Letter", &["paper.change: Letter"]);
    // The other one follows without an event, as no user has changed it.
    ui.expect("fixed", PropertyId::Value, "Letter");
    // Nothing takes this choice over, so it is undone: the control shows Letter
    // again, and choosing that is no change.
    ui.set_value("fixed", "A4", &["fixed.change: A4"]);
    ui.expect("fixed", PropertyId::Value, "Letter");
    ui.set_value("fixed", "Letter", &[]);
    ui.set_value("paper", "Letter", &[]);
    ui.set_value("paper", "A4", &["paper.change: A4"]);

    // Without its option the value stays, nothing is chosen, and nothing is sent.
    ui.click("without", &[]);
    ui.expect("paper", PropertyId::Options, options(&["Legal", "Letter"]));
    ui.expect("paper", PropertyId::Value, "A4");
    ui.expect_refused("paper", ActionKind::SetValue, Refusal::Failed);
    // It is shown again with the option, wherever that is now.
    ui.click("with", &[]);
    ui.set_value("paper", "A4", &[]);
    ui.set_value("fixed", "Legal", &["fixed.change: Legal"]);
    // As wide as the longest option, chosen or not.
    ui.expect_layout(|at| at.at_least("a long option", at.width("paper"), 2.0 * at.width("plain")));

    ui.click("both", &[]);
    ui.expect("paper", PropertyId::Value, "Two");
    ui.set_value("paper", "Two", &[]);
    ui.set_value("paper", "One", &["paper.change: One"]);
    // The user can choose what nobody has, but not nothing.
    ui.click("nothing", &[]);
    ui.expect("paper", PropertyId::Value, "");
    ui.expect_refused("paper", ActionKind::SetValue, Refusal::Failed);
    ui.set_value("paper", "One", &["paper.change: One"]);
    ui.click("empty", &[]);
    ui.expect("paper", PropertyId::Options, options(&[]));
    ui.expect_refused("paper", ActionKind::SetValue, Refusal::Failed);

    ui.expect("plain", PropertyId::Value, "Red");
    ui.set_value("plain", "Red", &[]);
    ui.click("repaint", &[]);
    ui.expect("plain", PropertyId::Value, "Blue");
    ui.set_value("plain", "Blue", &[]);
    ui.set_value("plain", "Red", &["plain.change: Red"]);

    ui.focus("paper", &[]);
    ui.expect_focused("paper", true);
    ui.expect_refused("paper", ActionKind::Click, Refusal::Unsupported);
    ui.expect_layout(|at| at.equal("a narrow one", at.width("narrow"), 60.0));
    ui.expect_issues(&["narrow: text_clipped"]);
}
