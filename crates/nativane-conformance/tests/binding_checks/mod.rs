//! What the driver expects of the program of a binding in each scenario. The
//! interfaces that it goes with are those of
//! `src/bin/nativane-binding/`.

pub(crate) mod every;

use std::process::ExitStatus;

use nativane::Length;
use nativane::untyped::{Align, Capability, Insets, PropertyId, Strings, WidgetKind};
use nativane_conformance::Driver;

/// One interface and what is expected of it.
pub(crate) struct Scenario {
    /// By which the program is told what to build.
    pub name: &'static str,
    /// The capabilities without which it makes no sense.
    pub needs: &'static [Capability],
    /// Whether the program in Rust has it.
    pub in_rust: bool,
    pub check: Check,
}

#[derive(Clone, Copy)]
pub(crate) enum Check {
    /// The application runs, and is operated.
    Application(fn(&mut Driver)),
    /// The program ends with a failure before it shows anything: its status, and
    /// what it has printed.
    Failure(fn(ExitStatus, &str)),
}

const fn scenario(name: &'static str, check: fn(&mut Driver)) -> Scenario {
    Scenario {
        name,
        needs: &[],
        in_rust: true,
        check: Check::Application(check),
    }
}

const fn failure(name: &'static str, check: fn(ExitStatus, &str)) -> Scenario {
    Scenario {
        name,
        needs: &[],
        in_rust: true,
        check: Check::Failure(check),
    }
}

pub(crate) const SCENARIOS: &[Scenario] = &[
    Scenario {
        needs: &[Capability::MultipleWindows],
        ..scenario("every", every::check)
    },
    scenario("signals", signals),
    scenario("children", children),
    scenario("records", records),
    scenario("list", list),
    scenario("scrolling", scrolling),
    scenario("context_menu", context_menu),
    scenario("clipboard", clipboard),
    Scenario {
        needs: &[Capability::MultipleWindows],
        ..scenario("windows", windows)
    },
    Scenario {
        needs: &[Capability::MultipleWindows],
        ..scenario("quit", quit)
    },
    failure("errors", errors),
    failure("no_window", no_window),
    scenario("later_errors", later_errors),
    Scenario {
        in_rust: false,
        ..scenario("failing_handler", failing_handler)
    },
    Scenario {
        needs: &[Capability::NativeHost],
        ..scenario("content", content)
    },
    scenario("post", post),
    scenario("flood", flood),
];

fn clipboard(ui: &mut Driver) {
    ui.set_value("text", "a\nb\u{1F600}", &["text.change"]);
    ui.click("copy", &["copy.click"]);
    text(ui, "found", "");
    ui.click("paste", &["paste.click"]);
    ui.wait_for_text("found", "[a\nb\u{1F600}]");
    ui.toggle("both", &["both.change"]);
    ui.set_value("text", "", &["text.change"]);
    ui.click("copy", &["copy.click"]);
    ui.wait_for_text("found", "[a\nb\u{1F600}][]");
    ui.set_value("text", "last", &["text.change"]);
    ui.click("copy", &["copy.click"]);
    ui.wait_for_text("found", "[a\nb\u{1F600}][][last]");
}

fn text(ui: &mut Driver, target: &str, text: &str) {
    ui.expect(target, PropertyId::Text, text);
}

fn signals(ui: &mut Driver) {
    text(ui, "counted", "0 clicks");
    text(ui, "summary", "Ada: 0");
    ui.expect("name", PropertyId::Value, "Ada");
    ui.expect("code", PropertyId::Value, "AB");
    ui.expect_shown("hint", false);
    ui.expect_enabled("off", true);

    ui.click("more", &["more.click"]);
    text(ui, "counted", "1 clicks");
    text(ui, "summary", "Ada: 1");
    ui.expect("bound", PropertyId::Gap, 1.0);
    let one = Insets::uniform(1.0).expect("insets");
    ui.expect("bound", PropertyId::Padding, one);
    let width = Length::px(201.0).expect("a length");
    ui.expect("bound", PropertyId::Width, width);

    ui.set_value("name", "Grace", &["name.change: Grace"]);
    ui.expect("name", PropertyId::Value, "Grace");
    text(ui, "summary", "Grace: 1");
    ui.set_value("code", "xy", &["code.change: xy"]);
    ui.expect("code", PropertyId::Value, "XY");

    ui.toggle("on", &["on.change: true"]);
    ui.expect("on", PropertyId::Checked, true);
    ui.expect("bound", PropertyId::Align, Align::Center);
    ui.expect_shown("hint", true);
    ui.expect_enabled("off", false);

    ui.click("take", &["take.click"]);
    text(ui, "copy", "Grace");
    // It has read the state once, and does not follow it.
    ui.set_value("name", "Lin", &["name.change: Lin"]);
    text(ui, "copy", "Grace");
    ui.click("reset", &["reset.click"]);
    text(ui, "counted", "0 clicks");
    // What was given a value no longer follows the signal.
    ui.click("fix", &["fix.click"]);
    ui.click("more", &["more.click"]);
    text(ui, "counted", "fixed");
    text(ui, "summary", "Lin: 1");
}

fn children(ui: &mut Driver) {
    ui.expect_children("list", &["a", "b", "c"]);
    ui.expect_children("other", &["e"]);
    ui.click("insert", &["insert.click"]);
    ui.expect_children("list", &["a", "d", "b", "c"]);
    ui.click("move", &["move.click"]);
    ui.expect_children("list", &["d", "b", "c"]);
    ui.expect_children("other", &["e", "a"]);
    ui.click("last", &["last.click"]);
    ui.expect_children("list", &["b", "c", "d"]);
    ui.click("detach", &["detach.click"]);
    ui.expect_children("list", &["b", "d"]);
    ui.expect_gone("c");
    ui.click("attach", &["attach.click"]);
    ui.expect_children("other", &["c", "e", "a"]);
    text(ui, "c", "c");
    ui.click("destroy", &["destroy.click"]);
    ui.expect_children("list", &["d"]);
    ui.expect_gone("b");
    ui.click("clear", &["clear.click"]);
    ui.expect_children("list", &[]);
    ui.expect_gone("d");
    ui.click("own", &["own.click"]);
    ui.expect_gone("own");
}

fn records(ui: &mut Driver) {
    let [a, b, c] = ["a|a|3 kB", "b|b|2 kB", "c|c|1 kB"];
    ui.expect_rows("files", 3, 0, &[b, a, c]);
    text(ui, "count", "3 files");
    ui.click("name", &["name.click"]);
    ui.expect_rows("files", 3, 0, &[a, b, c]);
    ui.click("size", &["size.click"]);
    ui.expect_rows("files", 3, 0, &[c, b, a]);
    // In the order of the rows, however they are named.
    ui.select("files", &["a", "b"], &["files.change: b a"]);
    let chosen = Strings::from(vec!["b".to_owned(), "a".to_owned()]);
    ui.expect("files", PropertyId::Selection, chosen);
    ui.submit("files", &["files.submit"]);
    // One record changes, and the selection stays with it.
    ui.click("change", &["change.click"]);
    ui.expect_rows("files", 3, 0, &[c, "*b|b|5 kB", "*a|a|3 kB"]);
    ui.click("add", &["add.click"]);
    ui.expect_rows("files", 4, 0, &[c, "*b|b|5 kB", "*a|a|3 kB", "d|d|0 kB"]);
    text(ui, "count", "4 files");
    ui.click("remove", &["remove.click"]);
    ui.expect_rows("files", 3, 0, &[c, "*b|b|5 kB", "d|d|0 kB"]);
    text(ui, "count", "3 files");
}

fn list(ui: &mut Driver) {
    ui.expect_rows("files", 3, 0, &["b", "a", "c"]);
    text(ui, "name-b", "b");
    text(ui, "size-b", "2 kB");
    text(ui, "count", "3 files");
    // The row follows its record, and its handler knows which it is.
    ui.click("double-b", &["double-b.click"]);
    text(ui, "size-b", "4 kB");
    ui.click("sort", &["sort.click"]);
    ui.expect_rows("files", 3, 0, &["a", "b", "c"]);
    text(ui, "size-b", "4 kB");
    ui.click("add", &["add.click"]);
    ui.expect_rows("files", 4, 0, &["a", "b", "c", "d"]);
    text(ui, "size-d", "0 kB");
    text(ui, "count", "4 files");
    ui.click("remove", &["remove.click"]);
    ui.expect_rows("files", 3, 0, &["b", "c", "d"]);
    ui.expect_gone("name-a");
    text(ui, "count", "3 files");
    ui.click("double-c", &["double-c.click"]);
    text(ui, "size-c", "2 kB");
}

fn quit(ui: &mut Driver) {
    ui.expect("main", PropertyId::Title, "Main");
    ui.expect_gone("second");
    ui.click("open", &["open.click"]);
    ui.expect_shown("main", true);
    ui.expect("second", PropertyId::Title, "Second");
    ui.expect_shown("second", true);
    // Nobody asks the second window, which would stay if the user asked. What the
    // handler has posted before does not run, as it would end the program with a
    // failure.
    ui.click_to_end("quit");
}

fn scrolling(ui: &mut Driver) {
    ui.expect_in_view("line0", true);
    ui.expect_in_view("line19", false);
    ui.click("end", &["end.click"]);
    ui.expect_in_view("line0", false);
    ui.expect_in_view("line19", true);
    ui.click("start", &["start.click"]);
    ui.expect_in_view("line0", true);
    ui.expect_in_view("line19", false);
}

fn context_menu(ui: &mut Driver) {
    ui.click("old", &["old.click"]);
    ui.click("replace", &["replace.click"]);
    ui.expect_gone("old");
    ui.click("new", &["new.click"]);
    ui.click("remove", &["remove.click"]);
    ui.expect_gone("new");
}

fn windows(ui: &mut Driver) {
    ui.expect("main", PropertyId::Title, "Main");
    ui.expect_gone("second");
    ui.click("open", &["open.click"]);
    ui.expect("second", PropertyId::Title, "Second");
    ui.expect_shown("inside", true);
    ui.close("second", &["second.close_requested"]);
    ui.expect_shown("inside", true);
    ui.click("shut", &["shut.click", "second.closed"]);
    ui.expect_gone("second");
    ui.expect_gone("inside");

    ui.click("open", &["open.click"]);
    ui.expect_shown("inside", true);
    ui.click("focus", &["focus.click"]);
    ui.expect_focused("input", true);
    ui.click("shut", &["shut.click", "second.closed"]);
    ui.close("main", &["main.close_requested"]);
    ui.expect_shown("main", true);
    ui.click_to_end("end");
}

fn later_errors(ui: &mut Driver) {
    text(ui, "status", "started");
    let mut expected = Vec::new();
    for (button, error) in [
        ("wrong", "Column.gap"),
        ("gone", "Button.text"),
        ("signal", "Row.gap"),
        ("inner", "Label.width"),
    ] {
        ui.click(button, &[&format!("{button}.click")]);
        expected.push(error);
        let received = ui.text("errors");
        expect_reported(&received, &expected);
    }
    // The handler's own mistake is printed, and not given to it.
    ui.expect_printed("the error of the error handler", |line| {
        names(&reported(line)) == [normal("Column.padding")]
    });
    ui.click("more", &["more.click"]);
    text(ui, "status", "still here");
}

fn failing_handler(ui: &mut Driver) {
    ui.click("fail", &["fail.click"]);
    text(ui, "did", "before");
    let received = ui.text("errors");
    assert!(
        received.matches("the handler fails").count() == 1,
        "the error handler has got: {received:?}"
    );
    ui.click("more", &["more.click"]);
    text(ui, "status", "still here");
}

fn content(ui: &mut Driver) {
    let [drawing, field] = if cfg!(windows) {
        ["Static", "Edit"]
    } else if cfg!(target_os = "macos") {
        ["NSView", "NSTextField"]
    } else {
        ["GtkDrawingArea", "GtkEntry"]
    };
    ui.expect_content_type("host", drawing);
    ui.click("replace", &["replace.click"]);
    ui.expect_content_type("host", field);
    ui.click("focus", &["focus.click"]);
    ui.expect_focused("host", true);
    ui.click("remove", &["remove.click"]);
    ui.expect_content("host", false);
}

fn post(ui: &mut Driver) {
    ui.click("start", &["start.click"]);
    ui.wait_for_text("done", "one two");
}

/// An action waits for what it causes, also if that takes many turns, and does not
/// report it as an application that never settles. When threads really post more than
/// the application gets done, `quit` does not wait for that.
fn flood(ui: &mut Driver) {
    ui.click("some", &["some.click"]);
    text(ui, "done", "500");
    ui.click_to_end("start");
}

/// The mistakes of the scenario `errors`, in their order.
const AT_START: [&str; 8] = [
    "Checkbox.width",
    "TextInput.height",
    "Label.min_width",
    "Row.gap",
    "Column.padding",
    "Button.text",
    "Window.child",
    "State.set",
];

fn errors(status: ExitStatus, printed: &str) {
    assert!(!status.success(), "the program should end with a failure");
    // Where a function that computes cannot get at a state, its mistake does not compile.
    let is_possible = std::env::var_os("NATIVANE_BINDING_WITHOUT_STATES").is_none();
    let expected = AT_START
        .iter()
        .filter(|name| is_possible || **name != "State.set");
    let lines = expect_reported(printed, &expected.copied().collect::<Vec<_>>());
    // Each call has a line of its own, so the places tell that they are those
    // of the calls and not some in the binding.
    let places: Vec<_> = lines.iter().filter_map(|r| r.place.as_ref()).collect();
    for pair in places.windows(2) {
        let is_later = pair[0].0 == pair[1].0 && pair[0].1 < pair[1].1;
        assert!(is_later, "these are not the lines of the calls: {places:?}");
    }
    assert!(
        printed.contains("the application's own error"),
        "the error of the function that builds the interface is missing"
    );
}

fn no_window(status: ExitStatus, printed: &str) {
    assert!(!status.success(), "the program should end with a failure");
    let lower = printed.to_lowercase();
    assert!(lower.contains("window"), "it should say what is missing");
}

/// An error as a line tells of it.
#[derive(Debug)]
struct Reported {
    /// Type and method, as [`normal`] writes them.
    name: String,
    /// The file and the line of the call.
    place: Option<(String, u32)>,
}

/// Without regard to how a language spells it: `on_click` is `onClick`. The
/// method for signals of a language without overloading is that of its property:
/// `Row.BindGap` is `Row.gap`.
fn normal(name: &str) -> String {
    let name = name.replace('_', "").to_lowercase();
    name.replace(".bind", ".")
}

fn names(reported: &[Reported]) -> Vec<String> {
    reported.iter().map(|r| r.name.clone()).collect()
}

/// The errors in these lines: those with `<Type>.<method>: `.
fn reported(text: &str) -> Vec<Reported> {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let types = WidgetKind::ALL.iter().map(|kind| kind.name());
    let types: Vec<_> = types.chain(["Ui", "State", "Signal"]).map(normal).collect();
    let in_line = |line: &str| {
        line.match_indices('.').find_map(|(dot, _)| {
            let start = line[..dot].trim_end_matches(is_name).len();
            let receiver = &line[start..dot];
            let rest = &line[dot + 1..];
            let method = &rest[..rest.len() - rest.trim_start_matches(is_name).len()];
            let is_one = types.contains(&normal(receiver))
                && !method.is_empty()
                && rest[method.len()..].starts_with(": ");
            is_one.then(|| Reported {
                name: normal(&format!("{receiver}.{method}")),
                place: place(&line[..start]).or_else(|| place_after(line)),
            })
        })
    };
    text.lines().filter_map(in_line).collect()
}

/// `<file>:<line>` or `<file>:<line>:<column>` before an error.
fn place(before: &str) -> Option<(String, u32)> {
    let before = before.trim_end_matches([':', ' ']);
    let (rest, last) = before.rsplit_once(':')?;
    let last: u32 = last.parse().ok()?;
    let with_column = rest
        .rsplit_once(':')
        .and_then(|(file, line)| Some((file.trim().to_owned(), line.parse().ok()?)));
    Some(with_column.unwrap_or_else(|| (rest.trim().to_owned(), last)))
}

/// `(<file>:<line>)` after an error, where TypeScript has it.
fn place_after(line: &str) -> Option<(String, u32)> {
    // Node adds a brace if it prints properties of the error after it.
    let line = line.trim_end().trim_end_matches('{').trim_end();
    let (_, inside) = line.strip_suffix(')')?.rsplit_once('(')?;
    place(inside)
}

/// The text has these errors and no others, each with its place.
#[track_caller]
fn expect_reported(text: &str, expected: &[&str]) -> Vec<Reported> {
    let found = reported(text);
    let wanted: Vec<_> = expected.iter().map(|name| normal(name)).collect();
    assert_eq!(names(&found), wanted, "the errors in:\n{text}");
    let needs_places = std::env::var_os("NATIVANE_BINDING_WITHOUT_LINES").is_none();
    let is_placed = found.iter().all(|r| r.place.is_some());
    assert!(
        is_placed || !needs_places,
        "an error without `<file>:<line>` before or after it:\n{text}"
    );
    found
}
