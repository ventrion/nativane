//! Tabs show the page that their value names, or the first one, and are as large as
//! the largest of all pages. What is on the others keeps its state, and nobody can
//! see or use it. Only a choice of the user is a `change`.

use nativane::Ui;
use nativane::untyped::PropertyId;
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const TABS: Scenario = Scenario {
    name: "tabs",
    needs: &[],
    build,
    check,
};

const LONG: &str = "General, with a text that is much longer than before";

fn build(ui: Ui) {
    let log = Log::new(ui);
    let page = ui.state("general".to_owned());
    let is_long = ui.state(false);
    let is_open = ui.state(true);
    let has_server = ui.state(true);
    let has_others = ui.state(true);
    let is_on = ui.state(true);
    let name = ui
        .text_input()
        .id("name")
        .accessible_label("Name")
        .width(40);
    let address = ui
        .text_input()
        .id("address")
        .accessible_label("Address")
        .width(40);
    let button = |id: &str| ui.button().id(id).text(id);
    let tabs = ui
        .tabs()
        .id("settings")
        .accessible_label("Settings")
        .value(page)
        .enabled(is_on)
        .on_change(move |key| {
            log.event_with("settings", "change", &key);
            page.set(key);
        })
        .child(
            ui.tab()
                .id("general")
                .key("general")
                .text(is_long.map(|is_long| if *is_long { LONG } else { "General" }))
                .enabled(is_open)
                .visible(has_others)
                .child(ui.column().height(60).child(name)),
        )
        .child(
            ui.tab()
                .id("server")
                .text("Server")
                .visible(has_server)
                .child(ui.column().height(120).child(address)),
        )
        .child(
            ui.tab()
                .id("locked")
                .text("Locked")
                .accessible_label("Locked, for now")
                .accessible_description("Ask for it")
                .enabled(false)
                .visible(has_others)
                .child(ui.label().id("why").text("Not now")),
        );
    ui.window().id("main").width(400).height(500).child(
        ui.column()
            .child(tabs)
            .child(
                ui.tabs()
                    .id("fixed")
                    .accessible_label("Fixed")
                    .value("One")
                    .on_change(move |key| log.event_with("fixed", "change", &key))
                    .child(ui.tab().text("One").child(ui.label().id("one").text("1")))
                    .child(ui.tab().text("Two").child(ui.label().id("two").text("2"))),
            )
            .child(
                ui.row()
                    .child(button("rename").on_click(move || is_long.set(true)))
                    .child(button("nowhere").on_click(move || page.set("nowhere".into())))
                    .child(button("to server").on_click(move || page.set("Server".into())))
                    .child(button("lock").on_click(move || is_open.update(|is| *is = !*is)))
                    .child(button("hide").on_click(move || has_server.update(|is| *is = !*is)))
                    .child(
                        button("hide others")
                            .on_click(move || has_others.update(|has| *has = !*has)),
                    )
                    .child(button("enable").on_click(move || is_on.update(|is| *is = !*is))),
            )
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    ui.expect("settings", PropertyId::Value, "general");
    ui.expect("general", PropertyId::Key, "general");
    ui.expect_shown("name", true);
    ui.expect_shown("general", true);
    ui.expect_shown("address", false);
    // Its tab can be seen, but the Tab is the page.
    ui.expect_without_frame("server");
    ui.expect_refused("address", ActionKind::Focus, Refusal::Hidden);
    ui.expect_refused("address", ActionKind::SetValue, Refusal::Hidden);
    ui.expect("general", PropertyId::Text, "General");
    ui.expect("locked", PropertyId::Enabled, false);
    ui.expect("locked", PropertyId::AccessibleLabel, "Locked, for now");
    ui.expect("locked", PropertyId::AccessibleDescription, "Ask for it");
    // The highest page is not the one that is shown.
    ui.expect_layout(|at| {
        at.equal(
            "the page is as high as the highest",
            at.height("general"),
            120.0,
        );
        at.at_least("the row of tabs", at.height("settings"), 130.0);
        // All pages are narrow, so the tabs decide the width.
        at.at_least("three tabs", at.width("settings"), at.width("fixed") + 30.0);
        at.at_least("room beside them", 300.0, at.width("settings"));
    });

    ui.set_value("name", "typed", &[]);
    ui.focus("name", &[]);
    // One node has it, not the page and the Tabs around it as well.
    ui.expect_focused("name", true);
    ui.expect_focused("general", false);
    ui.expect_focused("settings", false);
    ui.set_value("settings", "Server", &["settings.change: Server"]);
    ui.expect_shown("name", false);
    ui.expect_shown("address", true);
    // The focus does not stay on a page that nobody sees.
    ui.expect_focused("name", false);
    ui.expect_focused("settings", true);
    ui.expect_layout(|at| at.equal("the same size", at.height("server"), 120.0));
    ui.set_value("settings", "Server", &[]);

    ui.set_value("settings", "general", &["settings.change: general"]);
    ui.expect("name", PropertyId::Value, "typed");
    // The key stays the name whatever the text is.
    ui.click("rename", &[]);
    ui.expect_shown("name", true);
    ui.expect_layout(|at| at.at_least("a long tab", at.width("settings"), 320.0));
    // A page that is disabled while it is shown stays, and lets go of the focus.
    ui.focus("name", &[]);
    ui.click("lock", &[]);
    ui.expect_shown("name", true);
    ui.expect_enabled("name", false);
    ui.expect_focused("name", false);
    ui.click("lock", &[]);
    ui.expect_refused("settings", ActionKind::Click, Refusal::Unsupported);

    // What the application sets causes no event.
    ui.click("to server", &[]);
    ui.expect_shown("address", true);
    ui.click("hide", &[]);
    ui.expect("server", PropertyId::Visible, false);
    // It takes no room any more.
    ui.expect_layout(|at| at.equal("the highest page", at.height("general"), 60.0));
    ui.expect("settings", PropertyId::Value, "Server");
    ui.expect_shown("name", true);
    ui.click("hide", &[]);
    ui.expect_shown("address", true);
    ui.click("nowhere", &[]);
    ui.expect_shown("name", true);

    // A value that was set once is no signal, so the choice of the user stays.
    ui.set_value("fixed", "Two", &["fixed.change: Two"]);
    ui.expect("fixed", PropertyId::Value, "Two");
    ui.expect_shown("two", true);

    ui.expect_shown("why", false);
    ui.click("enable", &[]);
    ui.expect_enabled("name", false);
    ui.expect_refused("settings", ActionKind::SetValue, Refusal::Disabled);
    ui.expect_refused("settings", ActionKind::Focus, Refusal::Disabled);
    ui.click("enable", &[]);
    ui.focus("settings", &[]);
    ui.expect_focused("settings", true);
    // The tabs keep their focus while there is one of them, whichever page is shown.
    ui.click("to server", &[]);
    ui.expect_shown("address", true);
    ui.expect_focused("settings", true);
    ui.click("hide", &[]);
    ui.expect_shown("name", true);
    ui.expect_focused("settings", true);
    ui.click("hide others", &[]);
    ui.expect_shown("name", false);
    ui.expect_focused("settings", false);
    ui.click("hide others", &[]);
    ui.expect_shown("name", true);
    ui.expect_focused("settings", false);
    ui.expect_issues(&[]);
}
