//! A text that the application puts on the clipboard is what it reads there. On a machine
//! that somebody uses, macOS gives the tests a clipboard of their own (section 9).

use nativane::Ui;
use nativane::untyped::PropertyId;

use crate::{Driver, Log, Scenario};

pub const CLIPBOARD: Scenario = Scenario {
    name: "clipboard",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let found = ui.state(String::new());
    let is_inside = ui.state(false);
    let paste = move || {
        is_inside.set(true);
        ui.paste_text(move |text| {
            let mark = if is_inside.get() { "!" } else { "" };
            found.update(|found| *found += &format!("{mark}[{text}]"));
        });
        is_inside.set(false);
    };
    let button = |id: &'static str, action: Box<dyn Fn()>| {
        ui.button().id(id).text(id).on_click(move || {
            log.event(id, "click");
            action();
        })
    };
    // While the interface is built.
    ui.copy_text("the first");
    paste();
    ui.window().id("main").title("Clipboard").child(
        ui.column()
            .children([
                button(
                    "copy",
                    Box::new(move || {
                        ui.copy_text("https://example.org/\u{fc}?a=1");
                    }),
                ),
                button("paste", Box::new(paste)),
                button(
                    "both",
                    Box::new(move || {
                        ui.copy_text("not this one");
                        ui.copy_text("a\r\nb\rc\n\u{1F600} d");
                        paste();
                    }),
                ),
                button("nothing", Box::new(move || ui.copy_text(""))),
                button(
                    "large",
                    Box::new(move || {
                        let text = "0123456789\n".repeat(100_000);
                        ui.copy_text(text.clone());
                        ui.paste_text(move |pasted| {
                            let result = if pasted == text { "[all]" } else { "[not all]" };
                            found.update(|found| *found += result);
                        });
                    }),
                ),
            ])
            .child(ui.label().id("found").text(found))
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    ui.wait_for_text("found", "[the first]");
    ui.click("copy", &["copy.click"]);
    // Nobody has asked.
    ui.expect("found", PropertyId::Text, "[the first]");
    ui.click("paste", &["paste.click"]);
    let mut expected = String::from("[the first][https://example.org/\u{fc}?a=1]");
    ui.wait_for_text("found", &expected);
    // It stays, for other programs too.
    ui.click("paste", &["paste.click"]);
    expected += "[https://example.org/\u{fc}?a=1]";
    ui.wait_for_text("found", &expected);
    ui.click("both", &["both.click"]);
    expected += "[a\nb\nc\n\u{1F600} d]";
    ui.wait_for_text("found", &expected);
    ui.click("large", &["large.click"]);
    expected += "[all]";
    ui.wait_for_text("found", &expected);
    ui.click("nothing", &["nothing.click"]);
    ui.click("paste", &["paste.click"]);
    expected += "[]";
    ui.wait_for_text("found", &expected);
}
