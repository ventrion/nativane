//! Every answer tells of what the platform shows after the last turn, however
//! soon the question comes. The driver looks once and does not wait, so each
//! step here is a try. There are few, as every other scenario asks right after
//! its actions too; `NATIVANE_TRIES` sets another number.

use nativane::untyped::Capability;
use nativane::{Align, Ui};

use crate::{Driver, Log, Scenario};

/// Right after something in a window has changed.
pub const ANSWERS: Scenario = Scenario {
    name: "answers",
    needs: &[],
    build,
    check,
};

/// Right after a window has got another size, or has come back with one.
pub const WINDOW_ANSWERS: Scenario = Scenario {
    name: "window_answers",
    needs: &[Capability::MultipleWindows],
    build: build_windows,
    check: check_windows,
};

fn tries() -> i32 {
    let tries = std::env::var("NATIVANE_TRIES").ok();
    tries.and_then(|tries| tries.parse().ok()).unwrap_or(12)
}

/// The width at a step. It differs from the one before by more than any
/// tolerance, and comes back after a few.
fn width(step: i32) -> i32 {
    300 + 40 * (step % 4)
}

fn build(ui: Ui) {
    let log = Log::new(ui);
    let step = ui.state(0);
    ui.window().id("main").width(640).height(200).child(
        ui.column()
            .child(ui.button().id("next").text("Next").on_click(move || {
                log.event("next", "click");
                step.update(|step| *step += 1);
            }))
            .child(
                ui.column()
                    .id("box")
                    .align(Align::Stretch)
                    .width(step.map(|step| f64::from(width(*step))))
                    .child(ui.label().id("inside").text("As wide as the box")),
            )
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    ui.expect_issues(&[]);
    for step in 1..=tries() {
        ui.click("next", &["next.click"]);
        ui.expect_layout(|at| {
            at.equal("width", at.width("box"), width(step).into());
            at.equal("width in it", at.width("inside"), width(step).into());
        });
        ui.expect_issues(&[]);
    }
}

fn build_windows(ui: Ui) {
    let log = Log::new(ui);
    let step = ui.state(0);
    let is_away = ui.state(false);
    let next = ui.button().id("next").text("Next").on_click(move || {
        log.event("next", "click");
        step.update(|step| *step += 1);
    });
    let away = ui
        .checkbox()
        .id("away")
        .text("Away")
        .on_change(move |is_on| {
            log.event_with("away", "change", is_on);
            is_away.set(is_on);
        });
    ui.window()
        .id("main")
        .width(step.map(|step| f64::from(width(*step))))
        .height(200)
        .child(
            ui.column()
                .id("all")
                .align(Align::Stretch)
                .child(next)
                .child(away)
                .child(log.label()),
        );
    ui.window()
        .id("other")
        .visible(is_away.map(|is_away| !is_away))
        .width(step.map(|step| f64::from(width(*step))))
        .height(120)
        .child(ui.column().id("others"));
}

fn check_windows(ui: &mut Driver) {
    let compare = |ui: &mut Driver, step: i32, windows: &[(&str, &str)]| {
        ui.expect_layout(|at| {
            for (window, content) in windows {
                at.equal("width", at.width(window), width(step).into());
                at.equal("width in it", at.width(content), width(step).into());
            }
        });
        ui.expect_issues(&[]);
    };
    let (main, other) = (("main", "all"), ("other", "others"));
    compare(ui, 0, &[main, other]);
    for step in 1..=tries() {
        if step % 2 == 0 {
            ui.click("next", &["next.click"]);
        } else {
            // It gets its new size while nobody sees it.
            ui.toggle("away", &["away.change: true"]);
            ui.click("next", &["next.click"]);
            compare(ui, step, &[main]);
            ui.toggle("away", &["away.change: false"]);
        }
        compare(ui, step, &[main, other]);
    }
}
