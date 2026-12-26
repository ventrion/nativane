//! How the text of a Label takes space.

use nativane::Ui;
use nativane::untyped::PropertyId;

use crate::{Driver, Log, Scenario};

pub const LABEL_TEXT: Scenario = Scenario {
    name: "label_text",
    needs: &[],
    build,
    check,
};

/// Wider than the column it is in.
const LONG: &str = "one two three four five six seven";

fn build(ui: Ui) {
    let log = Log::new(ui);
    let wraps = ui.state(true);
    let label = |id: &str, text: &str| ui.label().id(id).text(text);
    let unwrap = ui.button().id("unwrap").text("No wrap").on_click(move || {
        log.event("unwrap", "click");
        wraps.set(false);
    });
    ui.window().id("main").child(
        ui.column()
            .child(label("one", "a b"))
            .child(label("none", ""))
            .child(label("two", "a\nb"))
            .child(label("ended", "a\n"))
            .child(label("spaces", "a      b"))
            .child(
                ui.column()
                    .id("narrow")
                    .width(120)
                    .child(label("long", LONG).wrap(wraps)),
            )
            .child(label("below", "Below"))
            .child(unwrap)
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    ui.expect("long", PropertyId::Text, LONG);
    ui.expect_layout(|at| {
        let line = at.height("one");
        at.at_least("height of a line", line, 8.0);
        at.equal("height of an empty text", at.height("none"), line);
        at.equal("width of an empty text", at.width("none"), 0.0);
        // Two lines of a font need not be exactly twice as high as one.
        for two in ["two", "ended"] {
            at.at_least(&format!("height of {two}"), at.height(two), line * 1.75);
        }
        at.at_least(
            "width of the spaces",
            at.width("spaces"),
            at.width("one") + 10.0,
        );
        // It wraps at the width it has, and is as wide as that.
        at.equal("width when wrapped", at.width("long"), 120.0);
        at.at_least("height when wrapped", at.height("long"), line * 1.75);
        at.equal("top of the next", at.top("below"), at.bottom("narrow"));
    });

    ui.click("unwrap", &["unwrap.click"]);
    ui.expect("long", PropertyId::Wrap, false);
    ui.expect_layout(|at| {
        at.equal("height in one line", at.height("long"), at.height("one"));
        at.at_least("width in one line", at.width("long"), 150.0);
        at.equal("top of the next", at.top("below"), at.bottom("narrow"));
    });
    ui.expect_issues(&["long: overflow"]);
}
