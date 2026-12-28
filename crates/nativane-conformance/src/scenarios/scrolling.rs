//! ScrollViews: how they are laid out, and how nodes come into view.

use nativane::untyped::PropertyId;
use nativane::{Align, AlignSelf, Column, ScrollAxis, ScrollView, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

/// A form with a list in it, a Row in a Column in a Window, all without a word
/// about their smallest sizes.
pub const SCROLLING: Scenario = Scenario {
    name: "scrolling",
    needs: &[],
    build,
    check,
};

/// Four views next to each other, which a click turns to the other axis.
pub const VIEWS: Scenario = Scenario {
    name: "scroll_views",
    needs: &[],
    build: build_views,
    check: check_views,
};

/// A Toggle and a Separator below more than their view shows.
pub const KINDS: Scenario = Scenario {
    name: "scroll_kinds",
    needs: &[],
    build: build_kinds,
    check: check_kinds,
};

/// A view far below what the one around it shows, with a view of its own.
pub const NESTED: Scenario = Scenario {
    name: "scroll_nested",
    needs: &[],
    build: build_nested,
    check: check_nested,
};

const HEIGHT: i32 = 300;
const LINE: i32 = 40;
const LINES: usize = 30;

fn build(ui: Ui) {
    let log = Log::new(ui);
    let lines = ui.column().id("lines");
    let line = move |index: usize| {
        let id = format!("line{index}");
        let button = ui.button().id(id.clone()).text(format!("Line {index}"));
        button
            .height(LINE)
            .on_click(move || log.event(&id, "click"))
    };
    let all: Vec<_> = (0..LINES).map(line).collect();
    let middle = all[10];
    lines.children(all);
    // Shown before anything is on the screen.
    let input = ui.text_input().id("input").accessible_label("Input");
    lines.child(input);
    input.scroll_into_view();

    let count = ui.state(LINES);
    let act = move |id: &'static str, act: Box<dyn Fn()>| {
        ui.button().id(id).text(id).on_click(move || {
            log.event(id, "click");
            act();
        })
    };
    let add = act(
        "add",
        Box::new(move || {
            let last = line(count.get());
            count.update(|count| *count += 1);
            lines.child(last);
            last.scroll_into_view();
        }),
    );
    let show = act(
        "show",
        Box::new(move || {
            // Of these, only the last call counts, and it comes after the focus.
            input.scroll_into_view();
            middle.scroll_into_view();
            input.focus();
        }),
    );
    let first = act(
        "first",
        Box::new(move || {
            lines.clear().child(line(0)).scroll_into_view();
        }),
    );
    let buttons = ui.column().children([add, show, first]).child(log.label());
    let view = ui.scroll_view().id("view").grow(1).child(lines);
    let side = ui
        .column()
        .id("side")
        .grow(1)
        .align(Align::Stretch)
        .child(view)
        .child(ui.label().id("below").text("Below"));
    ui.window().id("main").child(
        ui.column().align(Align::Stretch).child(
            ui.row()
                .id("row")
                .height(HEIGHT)
                .align(Align::Stretch)
                .child(buttons)
                .child(side),
        ),
    );
}

fn check(ui: &mut Driver) {
    let line = f64::from(LINE);
    let check_layout = |ui: &mut Driver, lines: usize| {
        ui.expect_layout(|at| {
            at.equal("height of the row", at.height("row"), f64::from(HEIGHT));
            at.equal("end of the side", at.bottom("side"), at.bottom("row"));
            at.equal("the end of the view", at.bottom("view"), at.top("below"));
            at.equal("the end of the text", at.bottom("below"), at.bottom("side"));
            let content = line * lines as f64;
            at.at_least("height of the content", at.height("lines"), content);
            // All but the bar, which nothing else is as wide as.
            at.at_least("width of the view", at.width("view"), at.width("lines"));
            at.at_least(
                "width of the content",
                at.width("lines"),
                at.width("view") - 30.0,
            );
            at.at_least(
                "the place of the last one",
                at.top("line29"),
                at.top("line0"),
            );
        });
    };
    check_layout(ui, LINES);
    ui.expect_in_view("input", true);
    ui.expect_in_view("line29", true);
    ui.expect_in_view("line0", false);
    ui.expect_layout(|at| at.equal("the end", at.bottom("input"), at.bottom("view")));

    // An action goes there first, as a user does.
    ui.click("line0", &["line0.click"]);
    ui.expect_in_view("line0", true);
    ui.expect_in_view("input", false);
    ui.expect_layout(|at| at.equal("the first one", at.top("line0"), at.top("view")));
    ui.focus("input", &[]);
    ui.expect_in_view("input", true);

    // No further than needed.
    ui.scroll_to("line10");
    ui.expect_layout(|at| at.equal("line10", at.top("line10"), at.top("view")));
    ui.scroll_to("line12");
    ui.expect_layout(|at| at.equal("line10", at.top("line10"), at.top("view")));
    ui.scroll_to("line20");
    ui.expect_layout(|at| at.equal("line20", at.bottom("line20"), at.bottom("view")));

    ui.click("add", &["add.click"]);
    ui.expect_in_view("line30", true);
    ui.expect_layout(|at| at.equal("the new one", at.bottom("line30"), at.bottom("view")));
    check_layout(ui, LINES + 1);

    // The focus goes down to the input, so that the call then comes to the line
    // from below: it is the first one in view. From above it would be the last.
    ui.scroll_to("line0");
    ui.expect_in_view("line10", false);
    ui.click("show", &["show.click"]);
    ui.expect_focused("input", true);
    ui.expect_in_view("input", false);
    ui.expect_layout(|at| at.equal("line10", at.top("line10"), at.top("view")));

    // The content is gone, and the position with it.
    ui.click("first", &["first.click"]);
    ui.expect_layout(|at| {
        at.equal("the only one", at.top("line0"), at.top("view"));
        at.at_least(
            "the content fills the view",
            at.height("lines"),
            at.height("view") - 1.0,
        );
    });
    ui.expect_refused("view", ActionKind::ScrollTo, Refusal::Unsupported);
}

/// The views have this width and height, their contents this.
const VIEW: [i32; 2] = [160, 120];
const CONTENT: [i32; 2] = [300, 200];

fn build_views(ui: Ui) {
    let log = Log::new(ui);
    let turned = ui.state(false);
    let content = |id: &str| ui.column().id(id).child(ui.label().text("Text"));
    let view = |id: &str, axis: ScrollAxis| -> ScrollView {
        let other = match axis {
            ScrollAxis::Vertical => ScrollAxis::Horizontal,
            ScrollAxis::Horizontal => ScrollAxis::Vertical,
        };
        let axis = turned.map(move |&turned| if turned { other } else { axis });
        ui.scroll_view()
            .id(id)
            .width(VIEW[0])
            .height(VIEW[1])
            .axis(axis)
    };
    // One whose content is as large as it is, one with a size of its own, one
    // that is limited and one in which something grows.
    let views = [ScrollAxis::Vertical, ScrollAxis::Horizontal].map(|axis| {
        let of = |name: &str| format!("{}_{name}", axis.name());
        let sized = content(&of("sized_content"))
            .width(CONTENT[0])
            .height(CONTENT[1]);
        let limited = content(&of("limited_content")).max_width(50).max_height(50);
        let inner = |id: String| -> Column { ui.column().id(id).align_self(AlignSelf::Stretch) };
        let grown = ui
            .column()
            .id(of("grown_content"))
            .child(inner(of("start")).height(20))
            .child(inner(of("middle")).grow(1))
            .child(inner(of("end")).height(20));
        ui.row().gap(8).children([
            view(&of("plain"), axis).child(content(&of("plain_content"))),
            view(&of("sized"), axis).child(sized),
            view(&of("limited"), axis).child(limited),
            view(&of("grown"), axis).child(grown),
        ])
    });
    let turn = ui.button().id("turn").text("Turn").on_click(move || {
        log.event("turn", "click");
        turned.set(true);
    });
    ui.window().id("main").child(
        ui.column()
            .gap(8)
            .children(views)
            .child(turn)
            .child(log.label()),
    );
}

fn check_views(ui: &mut Driver) {
    // Where the content of a view is larger than it, across its axis.
    let sticks_out = |of: &str| format!("{of}_sized_content: overflow");
    let check = |ui: &mut Driver, vertical: &str, horizontal: &str| {
        let issues = [sticks_out("vertical"), sticks_out("horizontal")];
        ui.expect_issues(&issues.each_ref().map(String::as_str));
        ui.expect_layout(|at| {
            for (axis, prefix) in [(1, vertical), (0, horizontal)] {
                let size = |name: &str| {
                    let id = format!("{prefix}_{name}");
                    [at.width(&id), at.height(&id)]
                };
                // What the bar leaves, if it takes any room; the least that is.
                let fills = |what: &str, size: [f64; 2]| {
                    for side in [0, 1] {
                        let view = f64::from(VIEW[side]);
                        let least = if side == axis { view } else { view - 30.0 };
                        at.at_least(&format!("{prefix} {what}"), size[side], least);
                        at.at_least(&format!("{prefix} view of {what}"), view, size[side]);
                    }
                };
                fills("plain content", size("plain_content"));
                fills("grown content", size("grown_content"));
                at.equal(
                    "their middle",
                    size("middle")[1],
                    size("grown_content")[1] - 40.0,
                );
                at.size(&format!("{prefix}_sized_content"), CONTENT.map(f64::from));
                at.size(&format!("{prefix}_limited_content"), [50.0; 2]);
                at.size(&format!("{prefix}_sized"), VIEW.map(f64::from));
            }
        });
    };
    check(ui, "vertical", "horizontal");
    ui.click("turn", &["turn.click"]);
    ui.expect("vertical_plain", PropertyId::Axis, ScrollAxis::Horizontal);
    ui.expect("horizontal_plain", PropertyId::Axis, ScrollAxis::Vertical);
    check(ui, "horizontal", "vertical");
}

fn build_kinds(ui: Ui) {
    let log = Log::new(ui);
    let content = ui.column().align(Align::Stretch).children([
        ui.column().child(ui.label().id("top").text("Top")),
        ui.column().height(500),
    ]);
    content.child(
        ui.toggle()
            .id("toggle")
            .text("Toggle")
            .on_change(move |is_on| log.event_with("toggle", "change", is_on)),
    );
    content.child(ui.separator().id("separator"));
    ui.window().id("main").child(
        ui.column()
            .align(Align::Stretch)
            .child(ui.scroll_view().height(100).child(content))
            .child(log.label()),
    );
}

fn check_kinds(ui: &mut Driver) {
    ui.expect_in_view("toggle", false);
    ui.expect_in_view("separator", false);
    // An action of a Toggle goes there first.
    ui.toggle("toggle", &["toggle.change: true"]);
    ui.expect_in_view("toggle", true);
    ui.scroll_to("top");
    ui.expect_in_view("toggle", false);
    ui.click("toggle", &["toggle.change: false"]);
    ui.expect_in_view("toggle", true);
    ui.scroll_to("separator");
    ui.expect_in_view("separator", true);
    ui.expect_in_view("top", false);
}

/// How far the inner view is below the top of the content of the outer one.
const BELOW: i32 = 1000;

fn build_nested(ui: Ui) {
    let log = Log::new(ui);
    let button = ui
        .button()
        .id("button")
        .text("Button")
        .on_click(move || log.event("button", "click"));
    let inner = ui
        .scroll_view()
        .id("inner")
        .axis(ScrollAxis::Horizontal)
        .child(ui.row().id("line").child(button));
    let content = ui
        .column()
        .align(Align::Stretch)
        .child(ui.column().id("top").height(40))
        .child(ui.column().height(BELOW - 40))
        .child(inner);
    let outer = ui.scroll_view().id("outer").height(200).child(content);
    ui.window().id("main").child(
        ui.column()
            .align(Align::Stretch)
            .child(outer)
            .child(log.label()),
    );
}

fn check_nested(ui: &mut Driver) {
    let check = |ui: &mut Driver, scrolled: f64| {
        ui.expect_issues(&[]);
        ui.expect_layout(|at| {
            let inner = at.top("outer") + f64::from(BELOW) - scrolled;
            at.equal("the inner view", at.top("inner"), inner);
            at.equal("what it scrolls", at.top("line"), at.top("inner"));
            at.equal("what is in that", at.top("button"), at.top("inner"));
        });
    };
    // Before anything has scrolled there.
    ui.expect_in_view("button", false);
    check(ui, 0.0);
    ui.click("button", &["button.click"]);
    ui.expect_in_view("button", true);
    // And after it is out of view again.
    ui.scroll_to("top");
    ui.expect_in_view("button", false);
    check(ui, 0.0);
}
