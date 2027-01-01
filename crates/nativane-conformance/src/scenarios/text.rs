//! How the text of a Label takes space, also that of a heading.

use nativane::untyped::PropertyId;
use nativane::{TextStyle, Ui};

use crate::{Driver, Layout, Log, Scenario};

pub const LABEL_TEXT: Scenario = Scenario {
    name: "label_text",
    needs: &[],
    build,
    check,
};

pub const HEADINGS: Scenario = Scenario {
    name: "headings",
    needs: &[],
    build: build_headings,
    check: check_headings,
};

/// Wider than the column it is in.
const LONG: &str = "one two three four five six seven";

fn build(ui: Ui) {
    let log = Log::new(ui);
    let wraps = ui.state(true);
    let label = |id: &str, text: &str| ui.label().id(id).text(text);
    let unwrap = ui.button().id("unwrap").text("No wrap").on_click(move || {
        log.event("unwrap", "click");
        wraps.set(false);
    });
    ui.window().id("main").child(
        ui.column()
            .child(label("one", "a b"))
            .child(label("none", ""))
            .child(label("two", "a\nb"))
            .child(label("ended", "a\n"))
            .child(label("spaces", "a      b"))
            .child(
                ui.column()
                    .id("narrow")
                    .width(120)
                    .child(label("long", LONG).wrap(wraps)),
            )
            .child(label("below", "Below"))
            .child(unwrap)
            .child(log.label()),
    );
}

fn check(ui: &mut Driver) {
    ui.expect("long", PropertyId::Text, LONG);
    ui.expect_layout(|at| {
        let line = at.height("one");
        at.at_least("height of a line", line, 8.0);
        at.equal("height of an empty text", at.height("none"), line);
        at.equal("width of an empty text", at.width("none"), 0.0);
        // Two lines of a font need not be exactly twice as high as one.
        for two in ["two", "ended"] {
            at.at_least(&format!("height of {two}"), at.height(two), line * 1.75);
        }
        at.at_least(
            "width of the spaces",
            at.width("spaces"),
            at.width("one") + 10.0,
        );
        // It wraps at the width it has, and is as wide as that.
        at.equal("width when wrapped", at.width("long"), 120.0);
        at.at_least("height when wrapped", at.height("long"), line * 1.75);
        at.equal("top of the next", at.top("below"), at.bottom("narrow"));
    });

    ui.click("unwrap", &["unwrap.click"]);
    ui.expect("long", PropertyId::Wrap, false);
    ui.expect_layout(|at| {
        at.equal("height in one line", at.height("long"), at.height("one"));
        at.at_least("width in one line", at.width("long"), 150.0);
        at.equal("top of the next", at.top("below"), at.bottom("narrow"));
    });
    ui.expect_issues(&["long: overflow"]);
}

fn build_headings(ui: Ui) {
    let log = Log::new(ui);
    let styles = [TextStyle::Body, TextStyle::Heading, TextStyle::Title].map(|s| ui.state(s));
    let label = |id: &str, style: usize| {
        let label = ui.label().id(id).text("Sound and picture");
        label.style(styles[style])
    };
    let change = ui.button().id("change").text("Change").on_click(move || {
        log.event("change", "click");
        let [body, heading, title] = styles;
        body.set(TextStyle::Title);
        heading.set(TextStyle::Body);
        title.set(TextStyle::Heading);
    });
    let rooms = ui.records([1, 2], |room: &i32| room.to_string());
    ui.window().id("main").child(
        ui.column()
            .child(ui.label().id("plain").text("Sound and picture"))
            .child(label("first", 0))
            .child(label("second", 1))
            .child(label("third", 2))
            .child(ui.column().id("narrow").width(120).child(label("long", 2)))
            .child(ui.label().id("below").text("Below"))
            .child(
                ui.list()
                    .id("rooms")
                    .accessible_label("Rooms")
                    .width(300)
                    .height(100)
                    .records(rooms, move |room| {
                        let title = ui.label().text(format!("Room {}", room.get()));
                        title
                            .id(format!("room_{}", room.get()))
                            .style(TextStyle::Title)
                    }),
            )
            .child(change)
            .child(log.label()),
    );
}

fn check_headings(ui: &mut Driver) {
    for (id, style) in [
        ("first", TextStyle::Body),
        ("second", TextStyle::Heading),
        ("third", TextStyle::Title),
        ("room_1", TextStyle::Title),
    ] {
        ui.expect(id, PropertyId::Style, style);
    }
    ui.expect_layout(|at| {
        at.equal("width of a body", at.width("first"), at.width("plain"));
        at.equal("height of a body", at.height("first"), at.height("plain"));
        sizes(at, ["first", "second", "third"]);
        // Broken into lines with its own font.
        let line = at.height("third");
        at.at_least("height when wrapped", at.height("long"), line * 1.75);
        at.equal("top of the next", at.top("below"), at.bottom("narrow"));
        // The rows of a List are as high as a title is.
        at.equal("height in a row", at.height("room_1"), line);
        at.at_least(
            "top of the next row",
            at.top("room_2"),
            at.top("room_1") + line,
        );
    });

    ui.click("change", &["change.click"]);
    ui.expect("first", PropertyId::Style, TextStyle::Title);
    ui.expect("second", PropertyId::Style, TextStyle::Body);
    ui.expect("third", PropertyId::Style, TextStyle::Heading);
    ui.expect_layout(|at| {
        sizes(at, ["second", "third", "first"]);
        at.equal("height of a body", at.height("second"), at.height("plain"));
        at.equal("top of the next", at.top("below"), at.bottom("narrow"));
    });
}

/// How much more room a heading takes than the same text without, and a title.
fn sizes(at: &Layout, [body, heading, title]: [&str; 3]) {
    at.at_least(
        "width of a heading",
        at.width(heading),
        at.width(body) * 1.02,
    );
    at.at_least("height of a heading", at.height(heading), at.height(body));
    at.at_least("width of a title", at.width(title), at.width(heading) * 1.1);
    at.at_least(
        "height of a title",
        at.height(title),
        at.height(heading) * 1.15,
    );
}
