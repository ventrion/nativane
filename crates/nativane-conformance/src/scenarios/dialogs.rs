//! A Dialog over a window, which cannot be operated meanwhile, and its primary button.

use nativane::untyped::{Capability, PropertyId};
use nativane::{Dialog, Length, Ui, Window};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const DIALOGS: Scenario = Scenario {
    name: "dialogs",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let window = ui.window().id("main").title("Files");
    let open = ui.button().id("open").text("Rename").on_click(move || {
        log.event("open", "click");
        rename(ui, window, log);
    });
    let is_shown = ui.state(false);
    let show = ui.button().id("show").text("Show").on_click(move || {
        log.event("show", "click");
        is_shown.set(true);
    });
    window.on_closed(move || log.event("main", "closed")).child(
        ui.column()
            .child(ui.text_input().id("note").accessible_label("Note"))
            .child(open)
            .child(show)
            .child(log.label()),
    );
    let hide = ui.button().id("hide").text("Hide").on_click(move || {
        log.event("hide", "click");
        is_shown.set(false);
    });
    let hidden = ui.dialog().id("hidden").visible(is_shown);
    hidden.child(hide).open(window);
    // Before its window is shown.
    rename(ui, window, log);
}

/// Opens a Dialog, and another one over it.
fn rename(ui: Ui, window: Window, log: Log) {
    let dialog = ui.dialog().id("rename").title("New name");
    let save = ui.button().id("save").text("Save").primary(true);
    let is_large = ui.state(false);
    let grow = ui.button().id("grow").text("Grow").on_click(move || {
        log.event("grow", "click");
        is_large.set(true);
    });
    let more = ui.button().id("more").text("More");
    dialog
        .width(is_large.map(|is_large| length(if *is_large { 360 } else { 300 })))
        .height(is_large.map(|is_large| length(if *is_large { 260 } else { 200 })))
        .accessible_label("Rename")
        .accessible_description("Asks for a name")
        .on_close_requested(move || {
            log.event("rename", "close_requested");
            dialog.close();
        })
        .on_closed(move || log.event("rename", "closed"))
        .child(
            ui.column()
                .child(ui.text_input().id("name").accessible_label("Name"))
                .child(grow)
                .child(more.on_click(move || {
                    log.event("more", "click");
                    over(ui, dialog, log);
                }))
                .child(save.on_click(move || {
                    log.event("save", "click");
                    dialog.close();
                })),
        )
        .open(window);
}

fn length(pixels: i32) -> Length {
    Length::px(pixels.into()).expect("a size")
}

fn over(ui: Ui, below: Dialog, log: Log) {
    let dialog = ui.dialog().id("over").title("Over it");
    let show = ui.button().id("fine").text("Fine");
    dialog
        .on_closed(move || log.event("over", "closed"))
        .child(show.on_click(move || {
            log.event("fine", "click");
            below.close();
        }))
        .open(below);
}

fn check(ui: &mut Driver) {
    ui.expect("rename", PropertyId::Title, "New name");
    ui.expect("rename", PropertyId::AccessibleLabel, "Rename");
    ui.expect(
        "rename",
        PropertyId::AccessibleDescription,
        "Asks for a name",
    );
    ui.expect("rename", PropertyId::Width, length(300));
    ui.expect("rename", PropertyId::Height, length(200));
    ui.expect("hidden", PropertyId::Visible, false);
    ui.expect_shown("hidden", false);
    ui.expect("save", PropertyId::Primary, true);
    ui.expect_layout(|at| at.size("rename", [300.0, 200.0]));
    ui.expect_focused("name", true);
    ui.expect_refused("open", ActionKind::Click, Refusal::Covered);
    ui.expect_refused("note", ActionKind::Focus, Refusal::Covered);
    ui.expect_refused("main", ActionKind::Close, Refusal::Covered);

    ui.click("grow", &["grow.click"]);
    ui.expect("rename", PropertyId::Width, length(360));
    ui.expect("rename", PropertyId::Height, length(260));
    ui.expect_layout(|at| at.size("rename", [360.0, 260.0]));

    // Enter in a text input without a handler for `submit`.
    ui.submit("name", &["save.click", "rename.closed"]);
    ui.expect_gone("rename");

    // One that is hidden stays open, and is in the way only while it is shown.
    ui.click("show", &["show.click"]);
    ui.expect_shown("hide", true);
    ui.expect_refused("show", ActionKind::Click, Refusal::Covered);
    ui.click("hide", &["hide.click"]);
    ui.expect_shown("hidden", false);

    ui.focus("note", &[]);
    ui.click("open", &["open.click"]);
    ui.expect_focused("name", true);
    ui.expect_focused("note", false);
    if ui.has(Capability::MultipleWindows) {
        ui.resize("rename", "340x240");
        ui.expect_layout(|at| at.size("rename", [340.0, 240.0]));
    }
    ui.close("rename", &["rename.close_requested", "rename.closed"]);
    ui.expect_focused("note", true);

    // The upper one closes with the one that it is over.
    ui.click("open", &["open.click"]);
    ui.click("more", &["more.click"]);
    ui.expect_refused("save", ActionKind::Click, Refusal::Covered);
    ui.click("fine", &["fine.click", "over.closed", "rename.closed"]);
    ui.expect_gone("over");
    ui.expect_focused("note", true);
    ui.close_last("main");
}
