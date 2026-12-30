//! The menu bar of a Window. The inspection chooses items while their Menus are closed;
//! the keys are for the tests of each platform, as nothing here presses any.

use nativane::untyped::{Capability, PropertyId};
use nativane::{MenuRole, State, Ui};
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

/// A bar that comes and goes, and changes, while the window is open.
pub const MENUS_CHANGING: Scenario = Scenario {
    name: "menus_changing",
    needs: &[Capability::Menus],
    build: build_changing,
    check: check_changing,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let wraps = ui.state(true);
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
                .child(item("about").text("").role(MenuRole::About)),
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
    ] {
        ui.expect_refused(target, ActionKind::Click, reason);
    }
    // It asks the window, and its own handler is not called.
    ui.click("quit", &["main.close_requested"]);
    check_the_rest(ui);
}

fn check_the_rest(ui: &mut Driver) {
    if !ui.has(Capability::Menus) {
        ui.expect_refused("save", ActionKind::Click, Refusal::Unsupported);
        ui.expect_refused("role_copy", ActionKind::Click, Refusal::Unsupported);
    }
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

fn build_changing(ui: Ui) {
    let log = Log::new(ui);
    let [has_bar, has_item, is_allowed] = [(); 3].map(|()| ui.state(false));
    let item = move |id: &'static str| {
        let item = ui.menu_item().id(id).text(id);
        item.on_click(move || log.event(id, "click"))
    };
    let switch = |id: &'static str, state: State<bool>| {
        let switch = ui.checkbox().id(id).text(id);
        switch.on_change(move |is_on| {
            log.event_with(id, "change", is_on);
            state.set(is_on);
        })
    };
    let menu = |id: &'static str| ui.menu().id(id).text(id).visible(has_bar);
    ui.window()
        .id("main")
        .width(400)
        .height(200)
        .child(
            menu("file")
                .child(item("save"))
                .child(ui.separator())
                .child(item("later").visible(has_item).shortcut("Ctrl+L"))
                .child(item("allowed").enabled(is_allowed).checked(has_item)),
        )
        .child(menu("help").enabled(is_allowed).child(item("topics")))
        .child(
            ui.column()
                .id("content")
                .child(switch("bar", has_bar))
                .child(switch("item", has_item))
                .child(switch("allow", is_allowed))
                .child(log.label()),
        );
}

fn check_changing(ui: &mut Driver) {
    // The content keeps its size and its place whatever the bar does. A platform may keep
    // the window as wide as its bar.
    let keeps_its_size = |ui: &mut Driver| {
        ui.expect_layout(|at| {
            at.at_least("the width", at.width("main"), 400.0);
            at.equal("the height", at.height("main"), 200.0);
            at.equal("the content", at.height("content"), 200.0);
            at.equal("its top", at.top("content"), at.top("main"));
        });
    };
    let refuses = |ui: &mut Driver, item: &str, reason: Refusal| {
        ui.expect_refused(item, ActionKind::Click, reason);
    };
    keeps_its_size(ui);
    // Twice, as a bar that comes back is not a new one.
    for _ in 0..2 {
        refuses(ui, "save", Refusal::Hidden);
        ui.toggle("bar", &["bar.change: true"]);
        ui.expect("file", PropertyId::Visible, true);
        keeps_its_size(ui);
        ui.click("save", &["save.click"]);

        refuses(ui, "later", Refusal::Hidden);
        ui.toggle("item", &["item.change: true"]);
        ui.expect("later", PropertyId::Visible, true);
        ui.click("later", &["later.click"]);

        refuses(ui, "allowed", Refusal::Disabled);
        refuses(ui, "topics", Refusal::Disabled);
        ui.toggle("allow", &["allow.change: true"]);
        ui.expect("allowed", PropertyId::Enabled, true);
        ui.expect("help", PropertyId::Enabled, true);
        ui.click("allowed", &["allowed.click"]);
        ui.click("topics", &["topics.click"]);

        ui.toggle("item", &["item.change: false"]);
        ui.expect("later", PropertyId::Visible, false);
        ui.toggle("allow", &["allow.change: false"]);
        ui.expect("allowed", PropertyId::Enabled, false);
        ui.expect("help", PropertyId::Enabled, false);
        ui.toggle("bar", &["bar.change: false"]);
        ui.expect("file", PropertyId::Visible, false);
        keeps_its_size(ui);
    }
}

/// Context menus: at nodes of several kinds, replaced, taken away and gone with the node.
pub const CONTEXT_MENUS: Scenario = Scenario {
    name: "context_menus",
    needs: &[Capability::Menus],
    build: build_context,
    check: check_context,
};

/// What a platform without menus has to take as well.
pub const CONTEXT_MENUS_ANYWHERE: Scenario = Scenario {
    name: "context_menus_anywhere",
    needs: &[],
    build: build_context,
    check: check_context_anywhere,
};

fn build_context(ui: Ui) {
    let log = Log::new(ui);
    let menu = move |id: &'static str, item: &'static str| {
        let entry = ui.menu_item().id(item).text(item).shortcut("Ctrl+D");
        let more = ui.menu().text("More");
        ui.menu()
            .id(id)
            .child(entry.on_click(move || log.event(item, "click")))
            .child(ui.separator())
            .child(more.child(ui.menu_item().role(MenuRole::Copy)))
    };
    let is_enabled = ui.state(true);
    let button = |id: &'static str, run: Box<dyn Fn()>| {
        let button = ui.button().id(id).text(id);
        button.on_click(move || {
            log.event(id, "click");
            run();
        })
    };
    let place = ui.label().id("place").text("place");
    place.context_menu(menu("at_place", "first"));
    let input = ui.text_input().id("input").accessible_label("Name");
    let row = ui.row().id("row").enabled(is_enabled).child(input);
    let around = ui.column().id("around").child(place).child(row);
    // Set before and after the node is in its container.
    row.context_menu(menu("at_row", "of_row"));
    input.context_menu(menu("at_input", "of_input"));
    let other = move || {
        place.context_menu(menu("at_place", "second"));
    };
    let none = move || {
        place.remove_context_menu();
    };
    let buttons = ui.row().children([
        button("other", Box::new(other)),
        button("none", Box::new(none)),
        button("disable", Box::new(move || is_enabled.set(false))),
        button("destroy", Box::new(move || around.destroy())),
    ]);
    let content = ui.column().id("content").child(around);
    ui.window()
        .id("main")
        .width(400)
        .height(300)
        .child(ui.menu().text("Bar").child(ui.menu_item().text("Bar")))
        .child(content.child(buttons).child(log.label()));
    // It belongs to a node that is there already.
    content.context_menu(menu("at_content", "of_content"));
}

fn check_context(ui: &mut Driver) {
    // It is no child, takes no place, and needs no text.
    ui.expect_children("around", &["place", "row"]);
    for item in ["first", "of_row", "of_input", "of_content"] {
        ui.click(item, &[&format!("{item}.click")]);
    }
    ui.click("other", &["other.click"]);
    ui.expect_gone("first");
    ui.click("second", &["second.click"]);
    ui.click("disable", &["disable.click"]);
    for item in ["of_row", "of_input"] {
        ui.expect_refused(item, ActionKind::Click, Refusal::Disabled);
    }
    ui.click("none", &["none.click"]);
    ui.expect_gone("second");
    ui.expect_gone("at_place");
    ui.expect_issues(&[]);
    ui.click("destroy", &["destroy.click"]);
    ui.expect_gone("of_input");
    ui.expect_gone("at_row");
    ui.click("of_content", &["of_content.click"]);
}

fn check_context_anywhere(ui: &mut Driver) {
    if !ui.has(Capability::Menus) {
        ui.expect_refused("first", ActionKind::Click, Refusal::Unsupported);
    }
    ui.expect("first", PropertyId::Text, "first");
    ui.expect("first", PropertyId::Shortcut, "Ctrl+D");
    ui.click("other", &["other.click"]);
    ui.expect_gone("first");
    ui.expect("second", PropertyId::Text, "second");
    ui.expect_issues(&[]);
    ui.click("destroy", &["destroy.click"]);
    ui.expect_gone("second");
}
