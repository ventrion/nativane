//! The platform's dialogs for files. The inspection answers them beside the platform, whose
//! dialog opens and goes meanwhile. No file is read or written, so the paths need not exist.

use nativane::untyped::{Capability, PropertyId, Value};
use nativane::{OpenDialog, SaveDialog, Ui, Window};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const FILES: Scenario = Scenario {
    name: "files",
    needs: &[Capability::FileDialogs],
    build,
    check,
};

/// The same program runs where there are no dialogs for files.
pub const FILES_OR_NOT: Scenario = Scenario {
    name: "files_or_not",
    needs: &[],
    build: build_or_not,
    check: check_or_not,
};

fn open(ui: Ui, log: Log, id: &'static str) -> OpenDialog {
    ui.open_dialog()
        .id(id)
        .on_confirm(move |paths| log.event_with(id, "confirm", paths.join(" ")))
        .on_cancel(move || log.event(id, "cancel"))
}

fn save(ui: Ui, log: Log, id: &'static str) -> SaveDialog {
    ui.save_dialog()
        .id(id)
        .on_confirm(move |path| log.event_with(id, "confirm", path))
        .on_cancel(move || log.event(id, "cancel"))
}

fn build(ui: Ui) {
    let window = ui.window().id("main").title("Files");
    let log = Log::new(ui);
    let is_shown = ui.state(true);
    let count = ui.state(0_usize);
    let later = ui.sender(move |number| count.set(number));
    let button = |id: &str| ui.button().id(id).text(id);
    window
        .on_close_requested(move || {
            log.event("main", "close_requested");
            save_before_closing(ui, window, log);
        })
        .on_closed(move || log.event("main", "closed"))
        .child(
            ui.column()
                .child(button("one").on_click(move || {
                    log.event("one", "click");
                    let dialog = open(ui, log, "opened").title("Open a text");
                    dialog.accessible_label("Texts").extensions(["txt", "md"]);
                    dialog.accessible_description("Those that can be edited");
                    dialog.open(window);
                    later.send(1).expect("the application runs");
                }))
                .child(button("several").on_click(move || {
                    log.event("several", "click");
                    let dialog = open(ui, log, "folders").multiple(true).folder(true);
                    dialog.visible(is_shown).open(window);
                }))
                .child(button("hide").on_click(move || {
                    log.event("hide", "click");
                    is_shown.update(|shown| *shown = !*shown);
                }))
                .child(button("both").on_click(move || {
                    log.event("both", "click");
                    let dialog = save(ui, log, "behind").title("Save as");
                    dialog.accessible_label("Copy").visible(is_shown);
                    dialog.accessible_description("Of all that there is");
                    dialog.open(window);
                    let message = ui.message().id("front").title("Wait");
                    message
                        .on_confirm(move || log.event("front", "confirm"))
                        .open(window);
                }))
                .child(ui.label().id("count").text(count.map(ToString::to_string)))
                .child(log.label()),
        );
}

/// The example of the reference.
fn save_before_closing(ui: Ui, window: Window, log: Log) {
    ui.message()
        .id("ask")
        .title("Save the changes?")
        .confirm("Save…")
        .on_confirm(move || {
            log.event("ask", "confirm");
            ui.save_dialog()
                .id("save")
                .file_name("notes.txt")
                .extensions(["txt"])
                .on_confirm(move |path| {
                    log.event_with("save", "confirm", path);
                    // This one is never answered, and goes with the window.
                    let last = open(ui, log, "last");
                    last.open(window);
                    window.close();
                })
                .on_cancel(move || log.event("save", "cancel"))
                .open(window);
        })
        .cancel("Cancel")
        .open(window);
}

fn texts(texts: &[&str]) -> Value {
    let texts: Vec<_> = texts.iter().map(ToString::to_string).collect();
    Value::Strings(texts.into())
}

fn check(ui: &mut Driver) {
    ui.click("one", &["one.click"]);
    ui.expect_shown("opened", true);
    ui.expect("opened", PropertyId::Title, "Open a text");
    ui.expect("opened", PropertyId::Extensions, texts(&["txt", "md"]));
    ui.expect("opened", PropertyId::Multiple, false);
    ui.expect("opened", PropertyId::AccessibleLabel, "Texts");
    let description = "Those that can be edited";
    ui.expect("opened", PropertyId::AccessibleDescription, description);
    // What another thread sends arrives while the dialog is open.
    ui.expect("count", PropertyId::Text, "1");
    ui.expect_refused("one", ActionKind::Click, Refusal::Covered);
    ui.expect_refused("main", ActionKind::Close, Refusal::Covered);
    ui.expect_refused("opened", ActionKind::Resize, Refusal::Unsupported);
    ui.expect_refused("opened", ActionKind::Click, Refusal::Unsupported);
    ui.refuse_keys("opened", &["/a.txt", "/b.txt"]);
    ui.set_value("opened", "/a b.txt", &["opened.confirm: /a b.txt"]);
    ui.expect_gone("opened");
    ui.click("one", &["one.click"]);
    ui.close("opened", &["opened.cancel"]);
    ui.expect_gone("opened");

    ui.click("several", &["several.click"]);
    ui.expect("folders", PropertyId::Multiple, true);
    ui.expect("folders", PropertyId::Folder, true);
    ui.select("folders", &["/a", "/b"], &["folders.confirm: /a /b"]);

    // One that is hidden is in nobody's way, and comes up later.
    ui.click("hide", &["hide.click"]);
    ui.click("several", &["several.click"]);
    ui.expect_shown("folders", false);
    ui.expect("folders", PropertyId::Visible, false);
    ui.expect_refused("folders", ActionKind::Close, Refusal::Hidden);
    ui.click("hide", &["hide.click"]);
    ui.expect_shown("folders", true);
    ui.close("folders", &["folders.cancel"]);

    // Also a SaveDialog.
    ui.click("hide", &["hide.click"]);
    ui.click("both", &["both.click"]);
    ui.answer("front", "confirm", &["front.confirm"]);
    ui.expect_shown("behind", false);
    ui.expect("behind", PropertyId::Visible, false);
    ui.click("hide", &["hide.click"]);
    ui.expect_shown("behind", true);
    ui.close("behind", &["behind.cancel"]);

    // What was opened last is in front.
    ui.click("both", &["both.click"]);
    ui.expect_refused("behind", ActionKind::Close, Refusal::Covered);
    ui.answer("front", "confirm", &["front.confirm"]);
    ui.expect("behind", PropertyId::Title, "Save as");
    ui.expect("behind", PropertyId::AccessibleLabel, "Copy");
    let description = "Of all that there is";
    ui.expect("behind", PropertyId::AccessibleDescription, description);
    ui.set_value("behind", "/copy", &["behind.confirm: /copy"]);

    ui.close("main", &["main.close_requested"]);
    ui.answer("ask", "confirm", &["ask.confirm"]);
    ui.expect("save", PropertyId::FileName, "notes.txt");
    ui.expect("save", PropertyId::Extensions, texts(&["txt"]));
    ui.close("save", &["save.cancel"]);
    ui.close("main", &["main.close_requested"]);
    ui.answer("ask", "confirm", &["ask.confirm"]);
    ui.set_value_to_end("save", "/notes.txt");
}

fn build_or_not(ui: Ui) {
    let window = ui.window().id("main").title("Files or not");
    let log = Log::new(ui);
    // Not in the log, which only takes events of nodes that the inspection has seen.
    let cancelled = ui.state(0_usize);
    let cancel = move || cancelled.update(|count| *count += 1);
    let start = move |id: &str| ui.button().id(id).text(id);
    window.child(
        ui.column()
            .child(start("open").on_click(move || {
                log.event("open", "click");
                let dialog = ui.open_dialog().id("opened");
                dialog.on_cancel(cancel).open(window);
            }))
            .child(start("save").on_click(move || {
                log.event("save", "click");
                let dialog = ui.save_dialog().id("saved");
                dialog.on_cancel(cancel).open(window);
            }))
            .child(
                ui.label()
                    .id("cancelled")
                    .text(cancelled.map(ToString::to_string)),
            )
            .child(log.label()),
    );
}

fn check_or_not(ui: &mut Driver) {
    for (button, dialog, count) in [("open", "opened", "1"), ("save", "saved", "2")] {
        ui.click(button, &[&format!("{button}.click")]);
        if ui.has(Capability::FileDialogs) {
            ui.close(dialog, &[]);
        }
        ui.expect_gone(dialog);
        ui.expect("cancelled", PropertyId::Text, count);
    }
}
