//! A widget of the platform in the interface, and a host without one.

use nativane::untyped::{Capability, PropertyId};
use nativane::{Part, Rect, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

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

/// The focus goes into a widget, given by inspection and by the application.
pub const FOCUSED_HOST: Scenario = Scenario {
    name: "focused_host",
    needs: &[Capability::NativeHost],
    build: build_focused,
    check: check_focused,
};

/// What the application tells an agent of the widget, and what the agent does with it.
pub const TOLD_HOST: Scenario = Scenario {
    name: "told_host",
    needs: &[],
    build: build_told,
    check: check_told,
};

/// The pointer and keys for a widget: what every backend that has them refuses. That a widget
/// gets them is in the tests of each backend, as the widgets differ.
pub const INPUT_FOR_HOST: Scenario = Scenario {
    name: "input_for_host",
    needs: &[Capability::HostInput],
    build: build_told,
    check: check_input,
};

fn check_input(ui: &mut Driver) {
    for (action, value) in [
        (ActionKind::Hover, "1"),
        (ActionKind::Press, "5,5"),
        (ActionKind::Key, "Right"),
        (ActionKind::Type, "3"),
    ] {
        // Nothing is in this host, and the application is not asked instead.
        ui.refuse_input("rating", action, value, Refusal::Unsupported);
    }
    ui.expect("rating", PropertyId::HostedValue, "1");
}

/// A rating from 1 to 3 without its widget.
fn build_told(ui: Ui) {
    let log = Log::new(ui);
    let rating = ui.state(1);
    let host = ui.native_host().id("rating").width(60).height(20);
    host.accessible_label("Stars")
        .kind_name("Rating")
        .value(rating.map(|stars: &i32| stars.to_string()))
        .parts(move || {
            let star = |n: i32| Part {
                name: n.to_string(),
                text: format!("{n} of 3"),
                frame: Rect {
                    x: f64::from(n - 1) * 20.0,
                    y: 0.0,
                    width: 20.0,
                    height: 20.0,
                },
            };
            (1..=3).map(star).collect()
        });
    host.on_set_value(move |value| {
        log.event_with("rating", "set_value", &value);
        if let Ok(stars @ 1..=3) = value.parse() {
            rating.set(stars);
        }
    })
    .on_click_part(move |star| {
        log.event_with("rating", "click_part", &star);
        rating.set(star.parse().unwrap_or_default());
    });
    let silent = ui.native_host().id("silent").width(20).height(20);
    let row = ui.column().child(host).child(silent).child(log.label());
    ui.window().id("main").child(row);
}

fn check_told(ui: &mut Driver) {
    ui.expect("rating", PropertyId::KindName, "Rating");
    ui.expect("rating", PropertyId::HostedValue, "1");
    ui.expect_parts(
        "rating",
        &[
            ("1", "1 of 3", 0.0),
            ("2", "2 of 3", 20.0),
            ("3", "3 of 3", 40.0),
        ],
    );
    ui.expect_parts("silent", &[]);
    ui.set_value("rating", "3", &["rating.set_value: 3"]);
    ui.expect("rating", PropertyId::HostedValue, "3");
    ui.click_part("rating", "2", &["rating.click_part: 2"]);
    ui.expect("rating", PropertyId::HostedValue, "2");
    // What the application does not take, and what is not there.
    ui.leave_value("rating", "9", &["rating.set_value: 9"]);
    ui.expect("rating", PropertyId::HostedValue, "2");
    ui.refuse_part("rating", "4", Refusal::Failed);
    ui.refuse_part("silent", "1", Refusal::Unsupported);
}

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

    // There is nothing to give the focus to.
    ui.expect_refused("sized", ActionKind::Focus, Refusal::Failed);
    ui.expect_nobody_focused();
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

fn build_focused(ui: Ui) {
    let log = Log::new(ui);
    // Asked for while the interface is built.
    let first = ui.native_host().id("first");
    widget::put_field_into(first);
    first.focus();
    let late = ui.native_host().id("late");
    let plain = ui.native_host().id("plain");
    widget::put_into(plain, 120, 40);
    let off = ui.native_host().id("off").enabled(false);
    widget::put_field_into(off);
    let hidden = ui.native_host().id("hidden").visible(false);
    widget::put_field_into(hidden);
    // The widget and the focus in one turn.
    let open = move || {
        log.event("open", "click");
        widget::put_field_into(late);
        late.focus();
    };
    // The application may ask where there is nothing to focus.
    let ask = move || {
        log.event("ask", "click");
        plain.focus();
        off.focus();
    };
    ui.window().id("main").child(
        ui.column()
            .child(ui.button().id("open").text("Open").on_click(open))
            .child(ui.button().id("ask").text("Ask").on_click(ask))
            .child(first)
            .child(late)
            .child(plain)
            .child(off)
            .child(hidden)
            .child(log.label()),
    );
}

fn check_focused(ui: &mut Driver) {
    ui.expect_focused("first", true);

    ui.click("open", &["open.click"]);
    ui.expect_focused("late", true);
    ui.expect_focused("first", false);

    ui.focus("first", &[]);
    ui.expect_focused("late", false);
    // It is there already.
    ui.focus("first", &[]);

    ui.expect_refused("plain", ActionKind::Focus, Refusal::Failed);
    ui.expect_refused("off", ActionKind::Focus, Refusal::Disabled);
    ui.expect_refused("hidden", ActionKind::Focus, Refusal::Hidden);
    ui.click("ask", &["ask.click"]);
    ui.expect_focused("first", true);
}
