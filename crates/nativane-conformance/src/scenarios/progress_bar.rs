//! A ProgressBar shows what the application says. A user cannot operate it,
//! and one of unknown progress moves without keeping the application busy.

use nativane::Ui;
use nativane::untyped::PropertyId;
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const PROGRESS_BAR: Scenario = Scenario {
    name: "progress_bar",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let done = ui.state(60.0);
    let is_unknown = ui.state(false);
    let is_shown = ui.state(true);
    ui.window().id("main").child(
        ui.column()
            .child(
                ui.progress_bar()
                    .id("upload")
                    .accessible_label("Upload")
                    .value(done)
                    .indeterminate(is_unknown)
                    .visible(is_shown),
            )
            .child(
                ui.progress_bar()
                    .id("parts")
                    .accessible_label("Parts")
                    .maximum(8)
                    .value(3),
            )
            .child(ui.progress_bar().id("unnamed").indeterminate(true))
            .child(ui.button().id("unknown").text("Unknown").on_click(move || {
                log.event("unknown", "click");
                is_unknown.update(|unknown| *unknown = !*unknown);
            }))
            .child(ui.button().id("hide").text("Hide").on_click(move || {
                log.event("hide", "click");
                is_shown.update(|shown| *shown = !*shown);
            }))
            .child(ui.button().id("more").text("More").on_click(move || {
                log.event("more", "click");
                done.set(90.0);
            }))
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    ui.expect("upload", PropertyId::Number, 60.0);
    ui.expect("parts", PropertyId::Number, 3.0);
    ui.expect("parts", PropertyId::Maximum, 8.0);
    ui.expect("unnamed", PropertyId::Indeterminate, true);
    ui.expect_layout(|at| at.equal("natural width", at.width("upload"), 160.0));
    ui.expect_refused("upload", ActionKind::SetValue, Refusal::Unsupported);
    ui.expect_refused("upload", ActionKind::Focus, Refusal::Unsupported);

    // While bars move, the application is still settled between actions.
    ui.click("unknown", &["unknown.click"]);
    ui.expect("upload", PropertyId::Indeterminate, true);
    ui.click("hide", &["hide.click"]);
    ui.expect_shown("upload", false);
    ui.click("hide", &["hide.click"]);
    ui.expect_shown("upload", true);
    ui.click("unknown", &["unknown.click"]);
    ui.expect("upload", PropertyId::Indeterminate, false);
    ui.click("more", &["more.click"]);
    ui.expect("upload", PropertyId::Number, 90.0);
    ui.expect_issues(&["unnamed: missing_accessible_name"]);
}
