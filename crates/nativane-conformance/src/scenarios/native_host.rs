//! A widget of the platform in the interface, and a host without one.

use nativane::Ui;
use nativane::untyped::{Capability, PropertyId};

use crate::{Driver, Log, Scenario, widget};

/// What a host is without a widget, which every backend can show.
pub const EMPTY_HOST: Scenario = Scenario {
    name: "empty_host",
    needs: &[],
    build: build_empty,
    check: check_empty,
};

/// What a host makes of its widget.
pub const HOSTED_WIDGET: Scenario = Scenario {
    name: "hosted_widget",
    needs: &[Capability::NativeHost],
    build: build_hosted,
    check: check_hosted,
};

fn build_empty(ui: Ui) {
    ui.window().id("main").child(
        ui.column()
            .child(ui.native_host().id("empty"))
            .child(ui.native_host().id("sized").width(120).height(40))
            .child(
                ui.row()
                    .width(300)
                    .child(ui.native_host().id("grown").height(20).grow(1)),
            )
            .child(ui.label().id("below").text("Below")),
    );
}

fn check_empty(ui: &mut Driver) {
    ui.expect_content("empty", false);
    ui.expect_content("sized", false);
    ui.expect("sized", PropertyId::Width, 120.0);
    ui.expect("sized", PropertyId::Height, 40.0);
    ui.expect("grown", PropertyId::Grow, 1.0);
    ui.expect_layout(|at| {
        at.size("empty", [0.0, 0.0]);
        at.size("sized", [120.0, 40.0]);
        at.size("grown", [300.0, 20.0]);
        at.equal("top of the label", at.top("below"), at.bottom("grown"));
    });
    ui.expect_issues(&["empty: zero_size"]);
}

fn build_hosted(ui: Ui) {
    let log = Log::new(ui);
    let natural = ui.native_host().id("natural");
    // Larger than the widget: GTK gives none less than it asks for.
    let sized = ui.native_host().id("sized").width(200).height(60);
    let grown = ui.native_host().id("grown").grow(1);
    for host in [natural, sized, grown] {
        widget::put_into(host, 120, 40);
    }
    let take_out = move |is_on| {
        log.event_with("empty", "change", is_on);
        if is_on {
            widget::take_out_of(natural);
        } else {
            widget::put_into(natural, 90, 50);
        }
    };
    ui.window().id("main").child(
        ui.column()
            .child(ui.checkbox().id("empty").text("Empty").on_change(take_out))
            .child(natural)
            .child(sized)
            .child(ui.row().id("row").width(300).child(grown))
            .child(log.label()),
    );
}

fn check_hosted(ui: &mut Driver) {
    for host in ["natural", "sized", "grown"] {
        ui.expect_content(host, true);
    }
    ui.expect_layout(|at| {
        at.size("natural", [120.0, 40.0]);
        at.size("sized", [200.0, 60.0]);
        at.size("grown", [300.0, 40.0]);
        at.equal("top of the row", at.top("row"), at.bottom("sized"));
    });
    ui.expect_issues(&[]);

    ui.toggle("empty", &["empty.change: true"]);
    ui.expect_content("natural", false);
    ui.expect_layout(|at| {
        at.size("natural", [0.0, 0.0]);
        at.equal("top of the next", at.top("sized"), at.bottom("empty"));
    });
    ui.expect_issues(&["natural: zero_size"]);

    ui.toggle("empty", &["empty.change: false"]);
    ui.expect_content("natural", true);
    ui.expect_layout(|at| at.size("natural", [90.0, 50.0]));
    ui.expect_issues(&[]);
}
