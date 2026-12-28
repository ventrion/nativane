//! A Dialog over a window, which cannot be operated meanwhile, its primary button, and
//! what scrolls in both.

use nativane::untyped::{Capability, PropertyId};
use nativane::{Dialog, Length, ScrollView, Table, Ui, Window};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const DIALOGS: Scenario = Scenario {
    name: "dialogs",
    needs: &[],
    build,
    check,
};

/// A ScrollView in a Dialog, and one in the window behind it.
pub const DIALOG_SCROLLING: Scenario = Scenario {
    name: "dialog_scrolling",
    needs: &[],
    build: build_scrolling,
    check: check_scrolling,
};

/// Tables in a Dialog with a primary button, and one in the window behind it.
pub const DIALOG_TABLE: Scenario = Scenario {
    name: "dialog_table",
    needs: &[],
    build: build_table,
    check: check_table,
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

// -------------------------------------------------------- scrolling -----

/// Twenty Buttons, of which a view of this height shows the first few.
fn lines(ui: Ui, name: &str) -> ScrollView {
    let line = |index: usize| {
        let id = format!("{name}{index}");
        ui.button().id(id.clone()).text(id).height(40)
    };
    let view = ui.scroll_view().height(120).width(200);
    view.child(ui.column().children((0..20).map(line).collect::<Vec<_>>()))
}

fn build_scrolling(ui: Ui) {
    let log = Log::new(ui);
    let window = ui.window().id("main").child(
        ui.column()
            .child(ui.text_input().id("note").accessible_label("Note"))
            .child(lines(ui, "behind"))
            .child(log.label()),
    );
    let dialog = ui.dialog().id("dialog").title("Lines");
    let view = lines(ui, "line");
    let ok = ui.button().id("ok").text("OK").primary(true);
    let ok = ok.on_click(move || {
        log.event("ok", "click");
        dialog.close();
    });
    let name = ui.text_input().id("name").accessible_label("Name");
    // The button is below what this view shows.
    let last = ui.scroll_view().height(60).width(200);
    let space = ui.column().height(300);
    dialog
        .child(
            ui.column()
                .child(name)
                .child(view)
                .child(last.child(ui.column().child(space).child(ok))),
        )
        .open(window);
}

fn check_scrolling(ui: &mut Driver) {
    ui.expect_focused("name", true);
    ui.expect_in_view("line0", true);
    ui.expect_in_view("line19", false);
    ui.focus("line19", &[]);
    ui.expect_in_view("line19", true);
    ui.expect_in_view("line0", false);
    ui.scroll_to("line0");
    ui.expect_focused("line19", true);
    // The user can look at what is behind, and do nothing there.
    ui.expect_in_view("behind19", false);
    ui.scroll_to("behind19");
    ui.expect_refused("behind19", ActionKind::Click, Refusal::Covered);
    ui.expect_refused("behind0", ActionKind::Focus, Refusal::Covered);
    ui.expect_focused("line19", true);
    // Enter presses the primary button where it is, out of view.
    ui.expect_in_view("ok", false);
    ui.submit("name", &["ok.click"]);
    ui.expect_gone("dialog");
    ui.focus("behind0", &[]);
    ui.expect_in_view("behind0", true);
}

// ------------------------------------------------------------ table -----

fn table(ui: Ui, id: &str, count: usize) -> Table {
    let records = ui.records(0..count, |n: &usize| format!("k{n}"));
    let table = ui.table().id(id).accessible_label(id).multiple(true);
    let table = table.height(120).width(200);
    let column = ui.table_column().text("Name").grow(1);
    table
        .child(column)
        .records(records, |n| [format!("File {n}")])
}

fn build_table(ui: Ui) {
    let log = Log::new(ui);
    let window = ui.window().id("main").child(
        ui.column()
            .child(table(ui, "behind", 100))
            .child(log.label()),
    );
    let dialog = ui.dialog().id("dialog").title("Open");
    let ok = ui.button().id("ok").text("OK").primary(true);
    let close = ui.button().id("close").text("Close").on_click(move || {
        log.event("close", "click");
        dialog.close();
    });
    let choose = table(ui, "choose", 100);
    dialog
        .on_closed(move || log.event("dialog", "closed"))
        .child(
            ui.column()
                .child(choose)
                .child(table(ui, "submits", 3).on_submit(move || log.event("submits", "submit")))
                .child(ok.on_click(move || log.event("ok", "click")))
                .child(close),
        )
        .open(window);
    // Before the Dialog is on the screen.
    choose.scroll_to("k90");
}

fn check_table(ui: &mut Driver) {
    ui.expect_focused("choose", true);
    // It has come up with these rows.
    ui.expect_key_in_view("choose", "k90");
    ui.expect_rows("submits", 3, 0, &["k0|File 0", "k1|File 1", "k2|File 2"]);

    // Enter is for the Table while somebody listens, else for the primary button.
    ui.select("choose", &["k1"], &[]);
    ui.submit("choose", &["ok.click"]);
    ui.select("submits", &["k0", "k2"], &[]);
    ui.submit("submits", &["submits.submit"]);

    // The user can look at the rows behind, and select none.
    ui.scroll_to_key("behind", "k80");
    ui.expect_refused("behind", ActionKind::SetValue, Refusal::Covered);
    ui.expect_refused("behind", ActionKind::Focus, Refusal::Covered);
    ui.click("close", &["close.click", "dialog.closed"]);
    ui.expect_gone("choose");
    ui.select("behind", &["k80"], &[]);
}
