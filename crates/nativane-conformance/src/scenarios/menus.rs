//! The menu bar of a Window. The inspection chooses items while their Menus are closed;
//! the keys are for the tests of each platform, as nothing here presses any.

use nativane::untyped::{Capability, PropertyId};
use nativane::{MenuRole, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const MENUS: Scenario = Scenario {
    name: "menus",
    needs: &[Capability::Menus],
    build,
    check,
};

/// What a platform without menus has to take as well.
pub const MENUS_ANYWHERE: Scenario = Scenario {
    name: "menus_anywhere",
    needs: &[],
    build,
    check: check_the_rest,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let wraps = ui.state(true);
    let is_there = ui.state(false);
    let item = move |id: &'static str| {
        let item = ui.menu_item().id(id).text(id);
        item.on_click(move || log.event(id, "click"))
    };
    let input = ui.text_input().id("input").accessible_label("Name");
    let window = ui.window().id("main").width(400).height(200);
    window
        .on_close_requested(move || log.event("main", "close_requested"))
        .child(
            ui.menu()
                .id("file")
                .text("File_&")
                .child(ui.separator().id("first"))
                .child(item("save").shortcut("shift+ctrl+s"))
                .child(item("off").enabled(false))
                .child(item("hidden").visible(false))
                .child(ui.separator())
                .child(ui.menu().id("more").text("More").child(item("inner")))
                .child(item("quit").text("").role(MenuRole::Quit)),
        )
        .child(ui.column().id("content").child(log.label()).child(input))
        .child(
            ui.menu()
                .id("view")
                .text("View")
                .child(
                    item("wrap")
                        .checked(wraps)
                        .on_click(move || wraps.update(|on| *on = !*on)),
                )
                .child(item("about").text("").role(MenuRole::About))
                .child(item("late").visible(is_there))
                .child(item("show").on_click(move || is_there.set(true))),
        )
        .child(
            ui.menu()
                .id("roles")
                .text("Roles")
                .accessible_label("All roles")
                .accessible_description("What every platform has")
                .children(MenuRole::ALL.iter().map(|role| {
                    let item = ui.menu_item().id(format!("role_{}", role.name()));
                    item.accessible_label(role.name())
                        .accessible_description("An item")
                        .role(*role)
                })),
        )
        .child(
            ui.menu()
                .id("closed")
                .text("Closed")
                .enabled(false)
                .child(item("in_closed")),
        )
        .child(
            ui.menu()
                .id("unseen")
                .text("Unseen")
                .visible(false)
                .child(item("in_unseen")),
        );
}

fn check(ui: &mut Driver) {
    ui.expect("save", PropertyId::Shortcut, "Ctrl+Shift+S");
    ui.click("save", &["save.click"]);
    ui.click("inner", &["inner.click"]);
    ui.click("about", &["about.click"]);
    ui.expect("wrap", PropertyId::Checked, true);
    ui.click("wrap", &[]);
    ui.expect("wrap", PropertyId::Checked, false);
    for (target, reason) in [
        ("off", Refusal::Disabled),
        ("in_closed", Refusal::Disabled),
        ("hidden", Refusal::Hidden),
        ("in_unseen", Refusal::Hidden),
        ("late", Refusal::Hidden),
    ] {
        ui.expect_refused(target, ActionKind::Click, reason);
    }
    ui.click("show", &[]);
    ui.click("late", &["late.click"]);
    // It asks the window, and its own handler is not called.
    ui.click("quit", &["main.close_requested"]);
    check_the_rest(ui);
}

fn check_the_rest(ui: &mut Driver) {
    ui.expect("file", PropertyId::Text, "File_&");
    ui.expect("save", PropertyId::Text, "save");
    ui.expect("closed", PropertyId::Enabled, false);
    ui.expect("off", PropertyId::Enabled, false);
    ui.expect("unseen", PropertyId::Visible, false);
    ui.expect("hidden", PropertyId::Visible, false);
    ui.expect("roles", PropertyId::AccessibleLabel, "All roles");
    let description = "What every platform has";
    ui.expect("roles", PropertyId::AccessibleDescription, description);
    for role in MenuRole::ALL {
        let item = format!("role_{}", role.name());
        ui.expect(&item, PropertyId::Role, *role);
        ui.expect(&item, PropertyId::AccessibleLabel, role.name());
    }
    ui.expect("role_quit", PropertyId::AccessibleDescription, "An item");
    ui.expect_enabled("in_closed", false);
    ui.expect_shown("content", true);
    // The size is that of the content, and the Menus take nothing of it.
    ui.expect_layout(|at| {
        if at.width("main") <= 400.0 {
            at.equal("the height", at.height("main"), 200.0);
        }
        at.equal("the content", at.height("content"), at.height("main"));
    });
    ui.set_value("input", "text", &[]);
    ui.expect_issues(&[]);
}
