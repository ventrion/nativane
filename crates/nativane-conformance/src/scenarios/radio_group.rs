//! A RadioGroup shows the option that its value names, and none if there is
//! none. The value stays whatever becomes of the options, only the user's choice
//! is a `change`, and the group takes the focus where it has options.

use nativane::Ui;
use nativane::untyped::{PropertyId, Strings};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const RADIO_GROUP: Scenario = Scenario {
    name: "radio_group",
    needs: &[],
    build,
    check,
};

const LONG: &str = "An option that is much longer than all of the others";

fn build(ui: Ui) {
    let log = Log::new(ui);
    let options = ui.state(vec!["One".to_owned(), "Both".to_owned()]);
    let sides = ui.state("One".to_owned());
    let is_on = ui.state(true);
    let set = move |id: &str, texts: &'static [&'static str], value: &'static str| {
        ui.button().id(id).text(id).on_click(move || {
            options.set(texts.iter().map(|text| (*text).to_owned()).collect());
            sides.set(value.to_owned());
        })
    };
    let window = ui.window().id("main");
    let ask = ui.button().id("ask").text("ask").on_click(move || {
        let empty = ui
            .radio_group()
            .id("nothing_to_go_to")
            .accessible_label("A");
        let choice = ui.radio_group().id("choice").accessible_label("B");
        let ok = ui.button().id("ok").text("OK").primary(true);
        let column = ui
            .column()
            .child(empty)
            .child(choice.options(["Yes", "No"]));
        ui.dialog()
            .title("Ask")
            .child(column.child(ok))
            .open(window);
    });
    window.child(
        ui.column()
            .child(
                ui.radio_group()
                    .id("sides")
                    .accessible_label("Sides")
                    .options(options)
                    .value(sides)
                    .enabled(is_on)
                    .on_change(move |name| {
                        log.event_with("sides", "change", &name);
                        sides.set(name);
                    }),
            )
            .child(
                ui.radio_group()
                    .id("fixed")
                    .accessible_label("Fixed")
                    .options(options)
                    .value(sides)
                    .on_change(move |name| log.event_with("fixed", "change", name)),
            )
            .child(
                ui.row()
                    .gap(8)
                    .child(set("turned", &["Both", "One"], "One"))
                    .child(set("without", &["None", "Both"], "One"))
                    .child(set("with", &["None", "One", LONG], "One"))
                    .child(set("nothing", &["One", "Both"], ""))
                    .child(set("empty", &[], "")),
            )
            .child(
                ui.row()
                    .gap(8)
                    .child(ui.button().id("enable").text("enable").on_click(move || {
                        is_on.set(!is_on.get());
                    }))
                    .child(ask)
                    .child(log.label()),
            )
            // Of one option, to measure the others against.
            .child(
                ui.radio_group()
                    .id("one")
                    .accessible_label("Single")
                    .options(["One"])
                    .value("One"),
            ),
    );
}

fn check(ui: &mut Driver) {
    let options = |texts: &[&'static str]| texts.iter().copied().collect::<Strings>();
    ui.expect("sides", PropertyId::Options, options(&["One", "Both"]));
    ui.expect("sides", PropertyId::Value, "One");
    ui.set_value("sides", "Both", &["sides.change: Both"]);
    // The other one follows without an event, as no user has changed it.
    ui.expect("fixed", PropertyId::Value, "Both");
    // Nothing takes this choice over, so it is undone: the control shows Both
    // again, and choosing that is no change.
    ui.set_value("fixed", "One", &["fixed.change: One"]);
    ui.expect("fixed", PropertyId::Value, "Both");
    ui.set_value("fixed", "Both", &[]);
    ui.set_value("sides", "Both", &[]);

    // Three options are higher than one, as they lie below each other.
    ui.expect_layout(|at| at.at_least("two options", at.height("sides"), 1.8 * at.height("one")));

    // The focus stays with other options.
    ui.focus("sides", &[]);
    ui.expect_focused("sides", true);
    ui.click("turned", &[]);
    ui.expect("sides", PropertyId::Value, "One");
    ui.set_value("sides", "One", &[]);

    // Without its option the value stays and none is chosen: every other one
    // can be.
    ui.click("without", &[]);
    ui.expect("sides", PropertyId::Value, "One");
    ui.expect_refused("sides", ActionKind::SetValue, Refusal::Failed);
    ui.set_value("fixed", "Both", &["fixed.change: Both"]);
    // It is shown again with the option, wherever that is now.
    ui.click("with", &[]);
    ui.set_value("sides", "One", &[]);
    ui.set_value("fixed", "None", &["fixed.change: None"]);
    // As wide as the longest option, chosen or not, and as high as all.
    ui.expect_layout(|at| {
        at.at_least("a long option", at.width("sides"), 200.0);
        at.at_least("three options", at.height("sides"), 2.5 * at.height("one"));
    });

    // Back to none, also from what was chosen.
    ui.click("nothing", &[]);
    ui.expect("sides", PropertyId::Value, "");
    ui.expect_refused("sides", ActionKind::SetValue, Refusal::Failed);
    ui.set_value("sides", "One", &["sides.change: One"]);
    ui.click("nothing", &[]);
    ui.set_value("sides", "One", &["sides.change: One"]);

    ui.click("enable", &[]);
    ui.expect_enabled("sides", false);
    ui.expect_refused("sides", ActionKind::SetValue, Refusal::Disabled);
    ui.expect_refused("sides", ActionKind::Focus, Refusal::Disabled);
    ui.click("enable", &[]);
    ui.expect_enabled("sides", true);
    ui.focus("sides", &[]);
    ui.expect_focused("sides", true);

    // Without options it has no size and takes no focus.
    ui.click("empty", &[]);
    ui.expect("sides", PropertyId::Options, options(&[]));
    ui.expect_focused("sides", false);
    ui.expect_refused("sides", ActionKind::SetValue, Refusal::Failed);
    ui.expect_refused("sides", ActionKind::Focus, Refusal::Failed);
    ui.expect_layout(|at| at.equal("an empty one", at.height("sides"), 0.0));
    ui.expect_refused("sides", ActionKind::Click, Refusal::Unsupported);

    // A Dialog passes over the empty group for its first focus. Whether it gives
    // it to the other one is the platform's: macOS does not without the setting
    // "Keyboard navigation", as with a Checkbox.
    ui.click("ask", &[]);
    ui.expect_focused("nothing_to_go_to", false);
    ui.focus("choice", &[]);
    ui.expect_issues(&[]);
}
