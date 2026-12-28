//! A Toggle holds what the application says, like a Checkbox, and a user
//! operates it with a click as well.

use nativane::Ui;
use nativane::untyped::PropertyId;

use crate::{Driver, Log, Scenario};

pub const TOGGLE: Scenario = Scenario {
    name: "toggle",
    needs: &[],
    build,
    check,
};

const LONG: &str = "A setting with a name that has no room here";

fn build(ui: Ui) {
    let log = Log::new(ui);
    let is_dark = ui.state(false);
    ui.window().id("main").child(
        ui.column()
            .child(
                ui.toggle()
                    .id("dark")
                    .text("Dark mode")
                    .checked(is_dark)
                    .on_change(move |is_on| {
                        log.event_with("dark", "change", is_on);
                        is_dark.set(is_on);
                    }),
            )
            .child(
                ui.toggle()
                    .id("fixed")
                    .text("Fixed")
                    .checked(is_dark)
                    .on_change(move |is_on| log.event_with("fixed", "change", is_on)),
            )
            .child(log.label())
            .child(
                ui.column()
                    .width(150)
                    .align(nativane::Align::Stretch)
                    .child(ui.toggle().id("narrow").text(LONG)),
            ),
    );
}

fn check(ui: &mut Driver) {
    ui.expect("dark", PropertyId::Text, "Dark mode");
    ui.expect("dark", PropertyId::Checked, false);
    ui.toggle("dark", &["dark.change: true"]);
    // The other one follows without an event, as no user has changed it.
    ui.expect("fixed", PropertyId::Checked, true);
    // Nothing takes this edit over, so it is undone.
    ui.toggle("fixed", &["fixed.change: false"]);
    ui.expect("fixed", PropertyId::Checked, true);

    ui.click("dark", &["dark.change: false"]);
    ui.expect("dark", PropertyId::Checked, false);
    ui.expect("fixed", PropertyId::Checked, false);
    ui.click("fixed", &["fixed.change: true"]);
    ui.expect("fixed", PropertyId::Checked, false);
    ui.focus("dark", &[]);
    ui.expect_focused("dark", true);
    // One that is narrower than its text and switch keeps its frame, and the
    // inspection says that not all of it is shown.
    ui.expect_layout(|at| at.equal("a narrow one", at.width("narrow"), 150.0));
    ui.expect_issues(&["narrow: text_clipped"]);
}
