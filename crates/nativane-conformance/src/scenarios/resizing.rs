//! The user drags the border of a window. It needs several windows, as a
//! platform that shows one window inside something else decides the size there.

use std::cell::Cell;

use nativane::untyped::{Capability, PropertyId};
use nativane::{Align, Length, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const RESIZING: Scenario = Scenario {
    name: "resizing",
    needs: &[Capability::MultipleWindows],
    build,
    check,
};

fn length(pixels: i32) -> Length {
    Length::px(pixels.into()).expect("a size")
}

fn build(ui: Ui) {
    let log = Log::new(ui);
    let width = ui.state(length(320));
    let own = ui
        .button()
        .id("own")
        .text("Its own width")
        .on_click(move || {
            log.event("own", "click");
            width.set(length(360));
        });
    ui.window()
        .id("main")
        .title("Resizing")
        .width(width)
        .height(240)
        .child(
            ui.column()
                .id("all")
                .align(Align::Stretch)
                .child(
                    ui.label()
                        .id("words")
                        .wrap(true)
                        .text("words that fit in one line only if the window is wide"),
                )
                .child(ui.column().id("rest").grow(1.0))
                .child(own)
                .child(log.label()),
        );
}

/// The window has this size, what is in it follows, and nothing is wrong. All
/// of it right after the action.
#[track_caller]
fn expect_size(ui: &mut Driver, [width, height]: [f64; 2]) {
    ui.expect_layout(|at| {
        at.size("main", [width, height]);
        at.size("all", [width, height]);
        at.equal("width of rest", at.width("rest"), width);
        at.equal("bottom of own", at.bottom("own"), height);
        at.equal("top of rest", at.top("rest"), at.bottom("words"));
        at.equal("bottom of rest", at.bottom("rest"), at.top("own"));
    });
    ui.expect_issues(&[]);
}

fn check(ui: &mut Driver) {
    expect_size(ui, [320.0, 240.0]);

    // Wider and taller: the text takes one line.
    let line = Cell::new(0.0);
    ui.resize("main", "600x400");
    expect_size(ui, [600.0, 400.0]);
    ui.expect_layout(|at| line.set(at.height("words")));

    // Narrower, as high as before: the text wraps.
    ui.resize("main", "200x");
    expect_size(ui, [200.0, 400.0]);
    ui.expect_layout(|at| at.at_least("height of words", at.height("words"), line.get() + 8.0));
    ui.resize("main", "x300");
    expect_size(ui, [200.0, 300.0]);

    // Too small, also for what it shows: it gets what that needs.
    ui.resize("main", "10x10");
    let needed = Cell::new([0.0, 0.0]);
    ui.expect_layout(|at| {
        needed.set([at.width("main"), at.height("main")]);
        at.at_least("width", at.width("main"), at.width("own"));
        at.at_least(
            "height",
            at.height("main"),
            at.height("words") + at.height("own"),
        );
        at.equal("height of rest", at.height("rest"), 0.0);
        for node in ["words", "own"] {
            at.inside(node, "main");
        }
    });
    ui.expect_issues(&[]);
    let [width, height] = needed.get();
    assert!(width > 20.0 && width < 200.0, "{width}");
    // Widened and flattened at once, it takes the height that its content
    // needs at the new width.
    ui.resize("main", "600x10");
    ui.expect_layout(|at| {
        at.size("main", [600.0, at.height("words") + at.height("own")]);
        at.equal("height of words", at.height("words"), line.get());
    });
    ui.expect_issues(&[]);
    assert!(height > line.get() + 20.0, "{height}");
    // The size that it has already.
    ui.resize("main", "600x");
    ui.resize("main", "600x400");
    ui.resize("main", "600x400");
    expect_size(ui, [600.0, 400.0]);

    // Nothing of the application has changed, and it asks for a size as before.
    ui.expect("main", PropertyId::Width, length(320));
    ui.expect("main", PropertyId::Height, length(240));
    ui.click("own", &["own.click"]);
    ui.expect("main", PropertyId::Width, length(360));
    expect_size(ui, [360.0, 400.0]);

    ui.expect_refused("all", ActionKind::Resize, Refusal::Unsupported);
}
