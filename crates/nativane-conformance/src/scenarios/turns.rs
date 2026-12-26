//! The rules of a turn that show from outside, from section 3 of the
//! architecture document. Each is named above the lines that check it.

use nativane::untyped::PropertyId;
use nativane::{State, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

pub const ECHO: Scenario = Scenario {
    name: "echo",
    needs: &[],
    build: build_echo,
    check: check_echo,
};

pub const FOCUS: Scenario = Scenario {
    name: "focus",
    needs: &[],
    build: build_focus,
    check: check_focus,
};

pub const DESTRUCTION: Scenario = Scenario {
    name: "destruction",
    needs: &[],
    build: build_destruction,
    check: check_destruction,
};

/// A button that runs `action` and tells of it.
fn button(ui: Ui, log: Log, id: &'static str, action: impl Fn() + 'static) -> nativane::Button {
    ui.button().id(id).text(id).on_click(move || {
        log.event(id, "click");
        action();
    })
}

fn build_echo(ui: Ui) {
    let log = Log::new(ui);
    let text = ui.state(String::from("kept"));
    let is_on = ui.state(false);
    let changes = |id: &'static str| {
        ui.text_input()
            .id(id)
            .accessible_label(id)
            .on_change(move |value| log.event_with(id, "change", value))
    };
    let set = button(ui, log, "set", move || {
        text.set(String::from("from the application"));
        is_on.set(true);
    });
    ui.window().id("main").child(
        ui.column()
            .child(changes("bound").value(text))
            .child(changes("free"))
            .child(
                ui.text_input()
                    .id("silent")
                    .accessible_label("silent")
                    .value(text),
            )
            .child(
                ui.checkbox()
                    .id("mark")
                    .text("Mark")
                    .checked(is_on)
                    .on_change(move |value| log.event_with("mark", "change", value)),
            )
            .child(set)
            .child(log.label()),
    );
}

fn check_echo(ui: &mut Driver) {
    // An edit that the application does not take over is undone, so the
    // control has the old value again, and the same edit is one again.
    for _ in 0..2 {
        ui.set_value("bound", "typed", &["bound.change: typed"]);
        ui.expect("bound", PropertyId::Value, "kept");
    }
    // Also without a handler, where only the value of the core shows.
    ui.set_value("silent", "typed", &[]);
    ui.expect("silent", PropertyId::Value, "kept");
    // The core takes the line breaks out of an edit.
    ui.set_value("free", "a\r\nb\n", &["free.change: ab"]);
    ui.expect("free", PropertyId::Value, "ab");
    // A change by the application fires no event, and the control has it: one
    // that still had the old value would not report it as an edit.
    ui.click("set", &["set.click"]);
    ui.expect("bound", PropertyId::Value, "from the application");
    ui.expect("mark", PropertyId::Checked, true);
    ui.set_value("bound", "kept", &["bound.change: kept"]);
    ui.toggle("mark", &["mark.change: false"]);
}

fn build_focus(ui: Ui) {
    let log = Log::new(ui);
    let is_shown = ui.state(false);
    let is_enabled = ui.state(false);
    let input = |id: &'static str| ui.text_input().id(id).accessible_label(id);
    let hidden = input("hidden").visible(is_shown);
    let disabled = input("disabled").enabled(is_enabled);
    let first = input("first");
    let second = input("second");
    let show = button(ui, log, "show", move || {
        is_shown.set(true);
        hidden.focus();
    });
    let enable = button(ui, log, "enable", move || {
        is_enabled.set(true);
        disabled.focus();
    });
    let both = button(ui, log, "both", move || {
        first.focus();
        second.focus();
    });
    let vain = button(ui, log, "vain", move || {
        first.focus();
        is_enabled.set(false);
        disabled.focus();
    });
    ui.window().id("main").child(
        ui.column()
            .children([hidden, disabled, first, second])
            .children([show, enable, both, vain])
            .child(log.label()),
    );
}

fn check_focus(ui: &mut Driver) {
    // The focus is given when the control shows every change of the turn.
    ui.click("show", &["show.click"]);
    ui.expect_focused("hidden", true);
    ui.click("enable", &["enable.click"]);
    ui.expect_focused("disabled", true);
    ui.expect_focused("hidden", false);
    // The last call counts.
    ui.click("both", &["both.click"]);
    ui.expect_focused("second", true);
    ui.expect_focused("first", false);
    // A node that is not enabled by then does not get it, and that is no error.
    // The call before it does not count either.
    ui.click("vain", &["vain.click"]);
    ui.expect_focused("disabled", false);
    ui.expect_focused("first", false);
    ui.expect_refused("disabled", ActionKind::Focus, Refusal::Disabled);
}

fn build_destruction(ui: Ui) {
    let log = Log::new(ui);
    let own = ui.button().id("own").text("Destroy me");
    own.on_click(move || {
        log.event("own", "click");
        own.destroy();
    });
    let input = ui.text_input().id("input").accessible_label("input");
    input.on_submit(move || {
        log.event("input", "submit");
        input.destroy();
    });
    let around = ui.column().id("around");
    around.child(
        ui.checkbox()
            .id("inside")
            .text("Destroy around me")
            .on_change(move |is_on| {
                log.event_with("inside", "change", is_on);
                around.destroy();
            }),
    );
    let gone: State<bool> = ui.state(false);
    let stays = ui
        .text_input()
        .id("stays")
        .accessible_label("stays")
        .enabled(gone.map(|g| !g));
    let off = button(ui, log, "off", move || gone.set(true));
    ui.window().id("main").child(
        ui.column()
            .child(own)
            .child(input)
            .child(around)
            .child(stays)
            .child(off)
            .child(log.label()),
    );
}

fn check_destruction(ui: &mut Driver) {
    // Nobody inherits the focus of a node that goes, also when the platform has
    // moved the others up.
    let is_first = |ui: &mut Driver, target: &str| {
        ui.expect_layout(|at| at.equal(&format!("top of {target}"), at.top(target), 0.0));
        ui.expect_nobody_focused();
    };
    // A handler may destroy its own node.
    ui.focus("own", &[]);
    ui.click("own", &["own.click"]);
    ui.expect_gone("own");
    is_first(ui, "input");
    ui.focus("input", &[]);
    ui.submit("input", &["input.submit"]);
    ui.expect_gone("input");
    is_first(ui, "around");
    // And one that it is in.
    ui.focus("inside", &[]);
    ui.toggle("inside", &["inside.change: true"]);
    ui.expect_gone("around");
    ui.expect_gone("inside");
    is_first(ui, "stays");
    // A node that is disabled loses the focus in the same way.
    ui.focus("stays", &[]);
    ui.click("off", &["off.click"]);
    ui.expect_nobody_focused();
}
