//! A Slider holds what the application says, also a number that it cannot
//! show, and a user chooses one of its steps.

use nativane::Ui;
use nativane::untyped::PropertyId;
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const SLIDER: Scenario = Scenario {
    name: "slider",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let volume = ui.state(30.0);
    let bounds = ui.state(30.0);
    let minimum = ui.state(20.0);
    let maximum = ui.state(40.0);
    let step = ui.state(10.0);
    let narrow = ui.column().width(60).align(nativane::Align::Stretch);
    narrow.child(ui.slider().id("narrow").accessible_label("Narrow"));
    ui.window().id("main").child(
        ui.column()
            .child(
                ui.slider()
                    .id("volume")
                    .accessible_label("Volume")
                    .step(5)
                    .value(volume)
                    .on_change(move |value| {
                        log.event_with("volume", "change", value);
                        volume.set(value);
                    }),
            )
            .child(
                ui.slider()
                    .id("fixed")
                    .accessible_label("Fixed")
                    .value(volume)
                    .on_change(move |value| log.event_with("fixed", "change", value)),
            )
            .child(
                ui.slider()
                    .id("over")
                    .accessible_label("Over")
                    .value(150)
                    .on_change(move |value| log.event_with("over", "change", value)),
            )
            .child(
                ui.slider()
                    .id("tenths")
                    .accessible_label("Tenths")
                    .maximum(1)
                    .step(0.1)
                    .on_change(move |value| log.event_with("tenths", "change", value)),
            )
            .child(
                ui.slider()
                    .id("smooth")
                    .accessible_label("Smooth")
                    .minimum(-10)
                    .maximum(10)
                    .step(0)
                    .on_change(move |value| log.event_with("smooth", "change", value)),
            )
            .child(
                ui.slider()
                    .id("bounds")
                    .accessible_label("Bounds")
                    .value(bounds)
                    .minimum(minimum)
                    .maximum(maximum)
                    .step(step)
                    .on_change(move |value| {
                        log.event_with("bounds", "change", value);
                        bounds.set(value);
                    }),
            )
            .child(ui.button().id("wider").text("Wider").on_click(move || {
                log.event("wider", "click");
                bounds.set(100.0);
                minimum.set(10.0);
                maximum.set(200.0);
                step.set(25.0);
            }))
            .child(ui.slider().id("unnamed"))
            .child(log.label())
            .child(narrow),
    );
}

fn check(ui: &mut Driver) {
    ui.expect("volume", PropertyId::Number, 30.0);
    ui.expect("volume", PropertyId::Step, 5.0);
    ui.expect("tenths", PropertyId::Maximum, 1.0);
    ui.expect("tenths", PropertyId::Step, 0.1);
    ui.expect("smooth", PropertyId::Minimum, -10.0);
    ui.expect_layout(|at| at.equal("natural width", at.width("volume"), 160.0));
    ui.expect_layout(|at| at.equal("a narrow one", at.width("narrow"), 60.0));

    // To the nearest step.
    ui.set_number("volume", 44.0, &["volume.change: 45"]);
    ui.expect("volume", PropertyId::Number, 45.0);
    ui.expect("fixed", PropertyId::Number, 45.0);
    // Where it stands is no change.
    ui.set_number("volume", 46.0, &[]);
    // Nothing takes this edit over, so it is undone.
    ui.set_number("fixed", 10.0, &["fixed.change: 10"]);
    ui.expect("fixed", PropertyId::Number, 45.0);
    ui.expect_refused("volume", ActionKind::SetValue, Refusal::Failed);
    ui.expect("volume", PropertyId::Number, 45.0);

    // A number beyond the limits stays, the control shows the limit.
    ui.expect("over", PropertyId::Number, 150.0);
    ui.set_number("over", 100.0, &[]);
    ui.expect("over", PropertyId::Number, 150.0);
    ui.set_number("over", 99.0, &["over.change: 99"]);
    ui.expect("over", PropertyId::Number, 99.0);

    // A step is exact, however the number was computed.
    ui.set_number("tenths", 0.1 + 0.2, &["tenths.change: 0.3"]);
    ui.expect("tenths", PropertyId::Number, 0.3);
    ui.set_number("smooth", -2.5625, &["smooth.change: -2.5625"]);

    // The limits and the step decide what a user can choose, at first and
    // after the application has changed them.
    ui.expect("bounds", PropertyId::Minimum, 20.0);
    ui.expect("bounds", PropertyId::Maximum, 40.0);
    ui.expect("bounds", PropertyId::Step, 10.0);
    ui.refuse_number("bounds", 10.0);
    ui.refuse_number("bounds", 50.0);
    ui.set_number("bounds", 30.0, &[]);
    ui.set_number("bounds", 33.0, &[]);
    ui.click("wider", &["wider.click"]);
    ui.expect("bounds", PropertyId::Number, 100.0);
    // The nearest step from 10 in steps of 25.
    ui.set_number("bounds", 110.0, &[]);
    ui.set_number("bounds", 12.0, &["bounds.change: 10"]);
    ui.set_number("bounds", 150.0, &["bounds.change: 160"]);

    ui.focus("volume", &[]);
    ui.expect_refused("volume", ActionKind::Click, Refusal::Unsupported);
    ui.expect_issues(&["unnamed: missing_accessible_name"]);
}
