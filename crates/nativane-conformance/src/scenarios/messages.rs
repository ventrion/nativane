//! Questions over a window, one after the other, each answered once.

use std::cell::Cell;

use nativane::untyped::PropertyId;
use nativane::{Ui, Window};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const MESSAGES: Scenario = Scenario {
    name: "messages",
    needs: &[],
    build,
    check,
};

/// What a platform may read as markup or as the letter of a shortcut.
const TITLE: &str = "Delete \u{201c}R&D_plan <b>2</b>.txt\u{201d}?";
const TEXT: &str = "It is gone for good.\n&lt;b&gt; __stays__ && so do two  lines <i>.";

fn build(ui: Ui) {
    let window = ui.window().id("main").title("Messages");
    let log = Log::new(ui);
    let left = ui.state(5_usize);
    let is_shown = ui.state(true);
    let button = |id: &str| ui.button().id(id).text(id);
    window
        .on_close_requested(move || {
            log.event("main", "close_requested");
            save(ui, window, log);
        })
        .on_closed(move || log.event("main", "closed"))
        .child(
            ui.column()
                .child(ui.text_input().id("note").accessible_label("Note"))
                .child(button("hide").on_click(move || {
                    log.event("hide", "click");
                    // As work that was posted would, while the user looks at it.
                    let message = delete(ui, window, log);
                    message.id("timed").title("Again?").visible(is_shown);
                    message.reject(is_shown.map(|shown| match shown {
                        true => "No".into(),
                        false => String::new(),
                    }));
                    is_shown.set(false);
                }))
                .child(button("show").on_click(move || {
                    log.event("show", "click");
                    is_shown.set(true);
                }))
                .child(log.label()),
        );
    let first = delete(ui, window, log);
    first
        .id("first")
        .title(TITLE)
        .text(TEXT)
        .accessible_label("Delete a file")
        .accessible_description("Cannot be undone");
    let counting = ui.message().id("counting");
    counting
        .title("Again?")
        .text(left.map(|left| "?\n".repeat(5 - left)))
        .confirm(left.map(|left| match left {
            0 => "Delete it now and for good, as I know best".into(),
            left => format!("Delete ({left})"),
        }))
        .cancel(left.map(|left| match left {
            0 => "Keep".into(),
            _ => String::new(),
        }))
        .on_cancel(move || log.event("counting", "cancel"));
    let later = ui.sender(move |seconds| left.set(seconds));
    first.on_confirm(move || {
        log.event("first", "confirm");
        counting.open(window);
        later.send(0).expect("the application runs");
    });
}

fn delete(ui: Ui, window: Window, log: Log) -> nativane::Message {
    let message = ui.message().confirm("Delete").cancel("Cancel");
    message.on_reject(move || log.event("timed", "reject"));
    message.open(window);
    message
}

/// The example of the reference.
fn save(ui: Ui, window: Window, log: Log) {
    ui.message()
        .id("save")
        .title("Save the changes?")
        .text("They are lost otherwise.")
        .confirm("Save")
        .on_confirm(move || log.event("save", "confirm"))
        .reject("Don't save")
        .on_reject(move || {
            log.event("save", "reject");
            // Another one that is never answered goes with the window.
            let last = ui.message().on_confirm(|| unreachable!("nobody answers"));
            last.open(window);
            window.close();
        })
        .cancel("Cancel")
        .on_cancel(move || log.event("save", "cancel"))
        .open(window);
}

fn check(ui: &mut Driver) {
    ui.expect("first", PropertyId::Title, TITLE);
    ui.expect("first", PropertyId::Text, TEXT);
    ui.expect("first", PropertyId::Confirm, "Delete");
    ui.expect("first", PropertyId::Reject, "");
    ui.expect("first", PropertyId::Cancel, "Cancel");
    ui.expect("first", PropertyId::AccessibleLabel, "Delete a file");
    ui.expect(
        "first",
        PropertyId::AccessibleDescription,
        "Cannot be undone",
    );
    ui.expect_shown("first", true);
    ui.expect_buttons("first", &["confirm", "cancel"]);
    ui.expect_refused("hide", ActionKind::Click, Refusal::Covered);
    ui.expect_refused("main", ActionKind::Close, Refusal::Covered);
    ui.expect_refused("first", ActionKind::Close, Refusal::Unsupported);
    ui.answer("first", "confirm", &["first.confirm"]);
    ui.expect_gone("first");

    // It changes while it is open, and gets another button.
    ui.expect_buttons("counting", &["confirm", "cancel"]);
    let size = Cell::new((0.0, 0.0));
    ui.expect_layout(|at| size.set((at.width("counting"), at.height("counting"))));
    ui.expect("counting", PropertyId::Text, "?\n".repeat(5));
    ui.expect(
        "counting",
        PropertyId::Confirm,
        "Delete it now and for good, as I know best",
    );
    ui.answer("counting", "cancel", &["counting.cancel"]);

    ui.click("hide", &["hide.click"]);
    ui.expect_shown("timed", false);
    ui.expect("timed", PropertyId::Visible, false);
    ui.set_value("note", "in nobody's way", &[]);
    ui.click("show", &["show.click"]);
    ui.expect_shown("timed", true);
    ui.expect("timed", PropertyId::Reject, "No");
    ui.expect_refused("note", ActionKind::Focus, Refusal::Covered);
    let (width, height) = size.get();
    ui.expect_layout(|at| {
        at.at_least("a longer button", width, at.width("timed") + 20.0);
        at.at_least("five more lines", height, at.height("timed") + 40.0);
    });
    ui.answer("timed", "reject", &["timed.reject"]);

    ui.close("main", &["main.close_requested"]);
    ui.answer("save", "confirm", &["save.confirm"]);
    ui.close("main", &["main.close_requested"]);
    ui.answer("save", "cancel", &["save.cancel"]);
    ui.close("main", &["main.close_requested"]);
    ui.expect_buttons("save", &["confirm", "reject", "cancel"]);
    ui.answer_to_end("save", "reject");
}
