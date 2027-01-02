//! The examples as their user meets them: in a process of their own, operated
//! through the inspection. With the backend that `App::run` chooses, so the
//! same test runs with and without a screen. With the variable
//! `NATIVANE_EXAMPLES` they are the programs in that directory, which were
//! written with another binding. With `NATIVANE_PYTHON` or `NATIVANE_NODE` as
//! well they are the scripts there, ending in `.py` or `.ts`, which that
//! interpreter runs.
#![cfg(any(unix, windows))]
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use nativane_inspect::client::{self, Client};
use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Argument, Call, Defect, FoundIssue, Issues, Node,
    NodeParams, PropertyValue, Screenshot, ScreenshotParams,
};

mod user;

/// The variable that says where the directory of the sockets is.
const PLACE: &str = if cfg!(windows) {
    "LOCALAPPDATA"
} else {
    "XDG_RUNTIME_DIR"
};

struct Example {
    process: Child,
    client: Client,
}

impl Drop for Example {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Example {
    /// Starts an example, which `cargo test` has built if it is one in Rust.
    fn start(name: &str, directory: &Path) -> Example {
        let examples = std::env::var_os("NATIVANE_EXAMPLES").map(PathBuf::from);
        let examples = examples.unwrap_or_else(|| {
            let tests = std::env::current_exe().unwrap();
            tests.ancestors().nth(2).unwrap().join("examples")
        });
        // Scripts are started with their interpreter, which then runs the application.
        let interpreted = [("NATIVANE_PYTHON", "py"), ("NATIVANE_NODE", "ts")];
        let interpreter = interpreted.into_iter().find_map(|(variable, ending)| {
            std::env::var_os(variable).map(|interpreter| (interpreter, ending))
        });
        let mut command = match interpreter {
            Some((interpreter, ending)) => {
                let mut command = Command::new(interpreter);
                command.arg(examples.join(name).with_extension(ending));
                command
            }
            None => Command::new(examples.join(name)),
        };
        let mut process = command
            .env("NATIVANE_INSPECT", "1")
            .env(PLACE, directory)
            // Whoever runs the tests goes on with their work meanwhile.
            .env("NATIVANE_BACKGROUND", "1")
            // Where the tests know what screen readers get, they ask for it.
            .envs(user::LISTENS)
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let sockets = directory.join("nativane");
        loop {
            if let Ok(client) = client::connect(&sockets, Some(process.id())) {
                return Example { process, client };
            }
            assert!(process.try_wait().unwrap().is_none(), "it has ended");
            assert!(Instant::now() < deadline, "it opens no socket");
            std::thread::yield_now();
        }
    }

    #[track_caller]
    fn act(&mut self, target: &str, action: ActionKind, value: Option<Argument>) -> Option<Node> {
        let action = Call::Action(ActionParams::new(target, action, value));
        let answer = self.client.call(action).and_then(|answer| answer.read());
        let result: ActionResult = self.answered(answer);
        assert_eq!(result.turn_error, None);
        result.node
    }

    #[track_caller]
    fn node(&mut self, target: &str) -> Node {
        let target = NodeParams {
            target: target.into(),
            rows: None,
        };
        let call = Call::Node(target);
        let answer = self.client.call(call).and_then(|answer| answer.read());
        self.answered(answer)
    }

    /// What the program has answered. Where it has not, the failure says why, at which
    /// request, and whether the program has ended, and how: one may die without a word, of a
    /// signal.
    #[track_caller]
    fn answered<T, E: std::error::Error>(&mut self, answer: Result<T, E>) -> T {
        let error = match answer {
            Ok(answer) => return answer,
            Err(error) => error,
        };
        let mut why = error.to_string();
        let mut cause = error.source();
        while let Some(next) = cause {
            why += &format!(": {next}");
            cause = next.source();
        }
        // The connection breaks a moment before the program is gone.
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut end = self.process.try_wait().unwrap();
        while end.is_none() && Instant::now() < deadline {
            std::thread::yield_now();
            end = self.process.try_wait().unwrap();
        }
        match end {
            Some(status) => panic!("{why}: the program has ended with {status}"),
            None => panic!("{why}: the program still runs"),
        }
    }

    fn issues(&mut self) -> Vec<FoundIssue> {
        let ask = || self.client.call(Call::Issues).unwrap().read().unwrap();
        first_drawn(ask, |found: &Issues| found.outdated.is_empty()).issues
    }

    /// Asks until the text of a node is as expected, which work in a thread
    /// brings about.
    #[track_caller]
    fn wait_for_text(&mut self, target: &str, is_expected: impl Fn(&str) -> bool) {
        first_drawn(|| self.text(target), |text| is_expected(text));
    }

    #[track_caller]
    fn text(&mut self, target: &str) -> String {
        match self.node(target).properties.get("text") {
            Some(PropertyValue::String(text)) => text.clone(),
            _ => String::new(),
        }
    }

    /// The value of a ProgressBar.
    #[track_caller]
    fn number(&mut self, target: &str) -> f64 {
        match self.node(target).properties.get("value") {
            Some(PropertyValue::Number(value)) => *value,
            _ => 0.0,
        }
    }

    /// What the user has entered or chosen in a control.
    fn value(&mut self, target: &str) -> String {
        match self.node(target).properties.get("value") {
            Some(PropertyValue::String(value)) => value.clone(),
            _ => String::new(),
        }
    }

    fn title(&mut self) -> String {
        match self.node("main").properties.get("title") {
            Some(PropertyValue::String(title)) => title.clone(),
            _ => String::new(),
        }
    }

    /// The keys of the rows that a Table or a List shows.
    fn keys(&mut self, target: &str) -> Vec<String> {
        let rows = first_drawn(|| self.node(target), |node| !node.outdated).rows;
        rows.unwrap().shown.into_iter().map(|row| row.key).collect()
    }

    /// The texts of one column of the rows that a Table shows.
    fn column(&mut self, target: &str, column: usize) -> Vec<String> {
        let rows = first_drawn(|| self.node(target), |node| !node.outdated).rows;
        let shown = rows.unwrap().shown.into_iter();
        shown.map(|row| row.cells[column].clone()).collect()
    }

    /// The width and height of a node.
    fn size(&mut self, target: &str) -> [f64; 2] {
        let node = first_drawn(|| self.node(target), |node| !node.outdated);
        node.frame.map(|f| [f.width, f.height]).unwrap()
    }

    /// What a node looks like, as a file in PNG.
    #[track_caller]
    fn picture(&mut self, target: &str) -> Vec<u8> {
        let ask = || {
            let target = Some(target.into());
            let call = Call::Screenshot(ScreenshotParams { target });
            self.client.call(call).unwrap().read().unwrap()
        };
        first_drawn(ask, |picture: &Screenshot| !picture.outdated).png
    }

    /// Has the user do something at a node, if there is one here, until the Label
    /// `rating` has this text.
    fn user_acts(&mut self, target: &str, does: user::Does, expected: &str) {
        self.user_acts_until(target, does, |it| it.text("rating") == expected);
    }

    /// The same until something else is as expected.
    fn user_acts_until(
        &mut self,
        target: &str,
        does: user::Does,
        mut is_done: impl FnMut(&mut Example) -> bool,
    ) {
        let window = first_drawn(|| self.node("main"), |node| !node.outdated);
        let node = self.node(target).window_frame.unwrap();
        let place = user::Place {
            process: self.process.id(),
            node: [node.x, node.y, node.width, node.height],
            height: window.frame.unwrap().height,
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        while user::acts(place, does) {
            // It takes the program a moment.
            for _ in 0..20 {
                if is_done(self) {
                    return;
                }
            }
            assert!(Instant::now() < deadline, "{does:?} has no effect");
        }
    }

    /// Asks until the program has used no more processor time than the system can tell for
    /// a fifth of a second.
    #[track_caller]
    fn wait_until_idle(&mut self) {
        let process = self.process.id();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let (start, before) = (Instant::now(), user::processor_time(process));
            while start.elapsed() < Duration::from_millis(200) {
                std::thread::park_timeout(Duration::from_millis(50));
            }
            let used = user::processor_time(process) - before;
            // One step of the clock, which has 64 in a second on Windows.
            if used <= Duration::from_millis(16) {
                return;
            }
            assert!(Instant::now() < deadline, "it still uses {used:?}");
        }
    }

    /// Asks until a node looks like this, which an animation brings about.
    #[track_caller]
    fn wait_for_picture(&mut self, target: &str, expected: &[u8]) {
        first_drawn(|| self.picture(target), |picture| picture == expected);
    }

    /// Asks until a node looks other than this. The first picture after a change can
    /// still be the one before it, where an animation has yet to take its first step.
    #[track_caller]
    fn wait_for_another_picture(&mut self, target: &str, before: &[u8]) {
        first_drawn(|| self.picture(target), |picture| picture != before);
    }

    /// Asks until a node looks the same so often in a row that it is what it shows now. On
    /// Windows what a graphics card has drawn may come late: each picture that the
    /// inspection takes can be the next of those from before, and three of them have been
    /// alike (ADR 0017).
    #[track_caller]
    fn lasting_picture(&mut self, target: &str) -> Vec<u8> {
        let (mut last, mut alike) = (Vec::new(), 0);
        let looks = || {
            let next = self.picture(target);
            alike = if next == last { alike + 1 } else { 1 };
            last = next;
            (alike == 6).then(|| last.clone())
        };
        first_drawn(looks, Option::is_some).unwrap()
    }

    /// Asks until a screen reader gets this of the control that is called "Rating", if one
    /// can be asked here.
    #[track_caller]
    fn wait_until_heard(&mut self, value: f64, is_enabled: bool) {
        let expected = user::Heard {
            is_slider: true,
            value,
            is_enabled,
        };
        let process = self.process.id();
        let deadline = Instant::now() + Duration::from_secs(30);
        while let Some(heard) = user::hears(process, "Rating") {
            if heard == expected {
                return;
            }
            assert!(Instant::now() < deadline, "it is heard as {heard:?}");
        }
    }

    #[track_caller]
    fn close(mut self) {
        assert!(self.act("main", ActionKind::Close, None).is_none());
        assert!(self.process.wait().unwrap().success());
    }
}

/// The first answer that is not `outdated`: on a busy machine a picture may take
/// longer than an answer waits for it.
#[track_caller]
fn first_drawn<T>(mut ask: impl FnMut() -> T, is_drawn: impl Fn(&T) -> bool) -> T {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let answer = ask();
        if is_drawn(&answer) {
            return answer;
        }
        assert!(Instant::now() < deadline, "it was not drawn in time");
    }
}

#[test]
fn the_counter_counts() {
    let place = tempfile::tempdir().unwrap();
    let mut counter = Example::start("counter", place.path());
    assert_eq!(counter.text("count"), "Count: 0");
    counter.act("increment", ActionKind::Click, None);
    counter.act("increment", ActionKind::Click, None);
    assert_eq!(counter.text("count"), "Count: 2");
    counter.act("reset", ActionKind::Click, None);
    assert_eq!(counter.text("count"), "Count: 0");
    counter.close();
}

/// With GTK4, on Windows and on macOS the window and the list around it are those of another application.
/// Elsewhere the same page is a program of its own.
#[test]
fn the_embedded_page_works_in_the_window_of_another_application() {
    let place = tempfile::tempdir().unwrap();
    let mut page = Example::start("embedded", place.path());
    // The program around it shows its window after the page is built.
    first_drawn(|| page.node("name"), |name| name.frame.is_some());
    let name = Argument::String("Work".into());
    page.act("name", ActionKind::SetValue, Some(name));
    page.act("save", ActionKind::Click, None);
    assert_eq!(page.text("saved"), "Saved as Work");
    assert!(page.issues().is_empty());
    let [width, height] = page.size("main");
    if cfg!(all(target_os = "linux", feature = "gtk")) {
        // Of 560 by 320 the list and the bar take their part.
        assert!(width > 300.0 && width < 500.0, "{width}");
        assert!(height > 200.0 && height < 320.0, "{height}");
    }
    if cfg!(all(windows, feature = "win32")) {
        // Of 560 by 320 physical pixels the frame and the list take their part.
        assert!(width > 150.0 && width < 400.0, "{width}");
        assert!(height > 100.0 && height < 320.0, "{height}");
    }
    if cfg!(all(target_os = "macos", feature = "appkit")) {
        assert_eq!([width, height], [400.0, 320.0]);
    }
    // Between the paddings, whatever the window around it gives.
    assert_eq!(page.size("name")[0], width - 32.0);
}

#[test]
fn the_form_greets_whoever_accepts_the_terms() {
    let place = tempfile::tempdir().unwrap();
    let mut form = Example::start("form", place.path());
    assert!(form.node("name").focused);
    let name = Argument::String(" Ada ".into());
    form.act("name", ActionKind::SetValue, Some(name));
    // Enter does nothing yet, and the button cannot be clicked.
    form.act("name", ActionKind::Submit, None);
    assert_eq!(form.text("result"), "");
    assert!(!form.node("submit").enabled);

    form.act("terms", ActionKind::Toggle, None);
    form.act("submit", ActionKind::Click, None);
    assert_eq!(form.text("result"), "Welcome, Ada!");
    let name = Argument::String("Grace".into());
    form.act("name", ActionKind::SetValue, Some(name));
    form.act("name", ActionKind::Submit, None);
    assert_eq!(form.text("result"), "Welcome, Grace!");
    form.close();
}

/// The same in every language, like `counter` and `form`.
#[test]
fn the_tasks_are_added_ticked_off_and_removed() {
    let place = tempfile::tempdir().unwrap();
    let mut tasks = Example::start("tasks", place.path());
    assert!(tasks.node("new").focused);
    assert!(!tasks.node("add").enabled);
    // Enter adds nothing while there is no text.
    tasks.act("new", ActionKind::Submit, None);
    assert_eq!(tasks.text("count"), "0 open");

    let title = |text: &str| Some(Argument::String(text.into()));
    tasks.act("new", ActionKind::SetValue, title(" Buy milk "));
    tasks.act("new", ActionKind::Submit, None);
    assert_eq!(tasks.text("done-1"), "Buy milk");
    let value = tasks.node("new").properties.get("value").cloned();
    assert_eq!(value, Some(PropertyValue::String(String::new())));
    tasks.act("new", ActionKind::SetValue, title("Call Ada"));
    tasks.act("add", ActionKind::Click, None);
    assert_eq!(tasks.text("done-2"), "Call Ada");
    assert_eq!(tasks.text("count"), "2 open");

    tasks.act("done-1", ActionKind::Toggle, None);
    assert_eq!(tasks.text("count"), "1 open");
    tasks.act("open-only", ActionKind::Toggle, None);
    assert!(!tasks.node("task-1").visible && tasks.node("task-2").visible);
    tasks.act("done-2", ActionKind::Toggle, None);
    assert!(!tasks.node("task-2").visible);
    assert_eq!(tasks.text("count"), "0 open");
    tasks.act("open-only", ActionKind::Toggle, None);
    assert!(tasks.node("task-1").visible && tasks.node("task-2").visible);
    tasks.act("done-2", ActionKind::Toggle, None);

    tasks.act("remove-2", ActionKind::Click, None);
    assert_eq!(tasks.text("count"), "0 open");
    assert_eq!(tasks.node("list").children.len(), 1);
    assert_eq!(tasks.issues(), vec![]);
    tasks.close();
}

/// The example `signup` is `form` with two defects on purpose, a Label that is
/// too low for its text and an id that two Checkboxes share. The acceptance of
/// the first milestone lets an agent find and repair them
/// (docs/acceptance-m1.md), so neither may disappear unnoticed, and the source
/// of the example does not mention them.
#[test]
fn the_sign_up_has_its_two_defects() {
    let place = tempfile::tempdir().unwrap();
    let mut signup = Example::start("signup", place.path());
    let issues = signup.issues().into_iter();
    let mut found: Vec<_> = issues
        .map(|found| {
            let kind = match found.issue.defect {
                Defect::TextClipped { .. } => "text_clipped",
                Defect::DuplicateId { .. } => "duplicate_id",
                Defect::DuplicateShortcut { .. } => "duplicate_shortcut",
                _ => "another",
            };
            (found.id, kind)
        })
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            ("intro".to_owned(), "text_clipped"),
            ("terms".to_owned(), "duplicate_id"),
        ]
    );
    signup.close();
}

#[test]
fn the_progress_of_work_in_a_thread_shows_and_can_be_cancelled() {
    let place = tempfile::tempdir().unwrap();
    let mut progress = Example::start("progress", place.path());
    assert_eq!(progress.text("status"), "Ready");
    assert!(!progress.node("cancel").enabled);

    progress.act("start", ActionKind::Click, None);
    assert!(!progress.node("start").enabled);
    progress.act("cancel", ActionKind::Click, None);
    progress.wait_for_text("status", |text| text == "Cancelled");
    assert!(progress.node("start").enabled && !progress.node("cancel").enabled);

    progress.act("start", ActionKind::Click, None);
    progress.wait_for_text("status", |text| text.ends_with(" %") && text != "0 %");
    progress.wait_for_text("status", |text| text == "Done");
    assert!(progress.node("start").enabled);
    progress.close();
}

/// With a platform there is a widget in the host that draws; without a screen,
/// nothing.
#[test]
fn the_dots_are_drawn_in_a_host_that_follows_the_layout() {
    let place = tempfile::tempdir().unwrap();
    let mut dots = Example::start("dots", place.path());
    let expected = if cfg!(all(target_os = "linux", feature = "gtk")) {
        Some("GtkDrawingArea")
    } else if cfg!(all(windows, feature = "win32")) {
        Some("Static")
    } else if cfg!(all(target_os = "macos", feature = "appkit")) {
        Some("NativaneDots")
    } else {
        None
    };
    assert_eq!(dots.node("field").content.as_deref(), expected);
    let [wide, high] = dots.size("field");
    assert!(wide >= 200.0 && high >= 120.0, "{wide} x {high}");

    // The help takes its space from the field.
    dots.act("show-help", ActionKind::Toggle, None);
    let [_, help] = dots.size("help");
    let [left, rest] = dots.size("field");
    assert!(help > 10.0 && left == wide && rest <= high - help);
    dots.act("show-help", ActionKind::Toggle, None);
    assert_eq!(dots.size("field"), [wide, high]);

    assert_eq!(dots.text("count"), "Dots: 3");
    dots.act("clear", ActionKind::Click, None);
    assert_eq!(dots.text("count"), "Dots: 0");
    dots.close();
}

/// The example of the controls of the fourth milestone, only in Rust.
#[test]
fn the_contacts_are_edited_saved_and_opened_again() {
    let place = tempfile::tempdir().unwrap();
    let mut book = Example::start("contacts", place.path());
    let text = |value: &str| Some(Argument::String(value.into()));
    let select = |key: &str| Some(Argument::Strings(vec![key.into()]));
    assert_eq!(book.text("count"), "3 people");
    assert_eq!(book.issues(), []);
    // Without a chosen person there is nothing to edit.
    assert!(!book.node("name").enabled && !book.node("delete").enabled);

    book.act("by-city", ActionKind::Click, None);
    assert_eq!(book.column("people", 1), ["Berlin", "London", "New York"]);
    let ada = book.keys("people")[1].clone();
    book.act("people", ActionKind::SetValue, select(&ada));
    assert_eq!(book.value("name"), "Ada Lovelace");
    assert_eq!(book.value("country"), "United Kingdom");
    let label = book
        .node("picture")
        .properties
        .get("accessible_label")
        .cloned();
    assert_eq!(
        label,
        Some(PropertyValue::String("Picture of Ada Lovelace".into()))
    );
    // Not where the clipboard may be somebody's own. What is in it shows the
    // test of the browser.
    if cfg!(target_os = "linux") || std::env::var_os("CI").is_some() {
        book.act("copy", ActionKind::Click, None);
    }

    book.act("city", ActionKind::SetValue, text("Paris"));
    book.act("country", ActionKind::SetValue, text("Germany"));
    book.act("reach-by", ActionKind::SetValue, text("Post"));
    book.act("favorite", ActionKind::Toggle, None);
    // Sorted by city, Paris comes after New York.
    assert_eq!(book.column("people", 0)[2], "★ Ada Lovelace");
    assert_eq!(book.column("people", 1)[2], "Paris");
    assert_eq!(book.title(), "Address book (changed)");

    // A row for each number, with its own input and button.
    book.act("pages", ActionKind::SetValue, text("Phones"));
    book.act("add-number", ActionKind::Click, None);
    book.act("add-number", ActionKind::Click, None);
    let numbers = book.keys("phones");
    let [first, second] = &numbers[..] else {
        panic!("{numbers:?}");
    };
    let number = format!("number-{first}");
    book.act(&number, ActionKind::SetValue, text("+44 20 7946 0321"));
    book.act(&format!("remove-{second}"), ActionKind::Click, None);
    assert_eq!(book.keys("phones"), std::slice::from_ref(first));
    assert_eq!(book.value(&number), "+44 20 7946 0321");

    let notes = "Met in London.\nWrote the first program.";
    book.act("pages", ActionKind::SetValue, text("Notes"));
    book.act("notes", ActionKind::SetValue, text(notes));

    let file = place.path().join("friends.book");
    book.act("save", ActionKind::Click, None);
    book.act(
        "save-dialog",
        ActionKind::SetValue,
        text(file.to_str().unwrap()),
    );
    assert_eq!(book.title(), "friends.book");

    // New in the menu, and Delete there and in the context menu of the table.
    for delete in ["menu-delete", "context-delete"] {
        book.act("menu-new", ActionKind::Click, None);
        assert!(book.node("name").focused);
        book.act("name", ActionKind::SetValue, text("Alan Turing"));
        assert_eq!(book.text("count"), "4 people");
        book.act(delete, ActionKind::Click, None);
        assert_eq!(book.text("count"), "3 people");
    }

    // It asks before it loses the changes, and stays if that is cancelled.
    book.act("main", ActionKind::Close, None);
    book.act("unsaved", ActionKind::Click, text("cancel"));
    book.act("open", ActionKind::Click, None);
    book.act("unsaved", ActionKind::Click, text("reject"));
    book.act(
        "open-dialog",
        ActionKind::SetValue,
        text(file.to_str().unwrap()),
    );
    assert_eq!(book.title(), "friends.book");
    assert_eq!(book.column("people", 0).len(), 3);
    assert!(!book.node("name").enabled);
    let ada = book.keys("people")[2].clone();
    book.act("people", ActionKind::SetValue, select(&ada));
    assert_eq!(book.value("name"), "Ada Lovelace");
    assert_eq!(book.value("city"), "Paris");
    assert_eq!(book.value("reach-by"), "Post");
    assert_eq!(book.value("notes"), notes);
    let numbers = book.keys("phones");
    let [number] = &numbers[..] else {
        panic!("{numbers:?}");
    };
    assert_eq!(book.value(&format!("number-{number}")), "+44 20 7946 0321");

    // With a file, "Save" on closing writes it and the application ends.
    book.act("city", ActionKind::SetValue, text("Turin"));
    book.act("main", ActionKind::Close, None);
    book.act("unsaved", ActionKind::Click, text("confirm"));
    assert!(book.process.wait().unwrap().success());
    assert!(std::fs::read_to_string(file).unwrap().contains("Turin"));
}

/// The accessible description of a node, "" if it has none.
fn description(example: &mut Example, target: &str) -> String {
    match example
        .node(target)
        .properties
        .get("accessible_description")
    {
        Some(PropertyValue::String(text)) => text.clone(),
        None => String::new(),
        Some(other) => panic!("{other:?}"),
    }
}

/// The programs of the guides in `docs/guides`, which have the same ids and
/// texts in every language.
#[test]
fn the_guide_form_refuses_what_is_missing_and_says_where() {
    let place = tempfile::tempdir().unwrap();
    let mut form = Example::start("guide_form", place.path());
    let text = |value: &str| Some(Argument::String(value.into()));
    assert_eq!(form.issues(), []);
    assert!(form.node("name").focused);
    let hints = ["name-hint", "email-hint", "course-hint"];
    assert!(hints.iter().all(|hint| !form.node(hint).visible));

    // Enter in a field presses the primary button.
    form.act("name", ActionKind::Submit, None);
    assert!(hints.iter().all(|hint| form.node(hint).visible));
    // A screen reader reads the line with its field.
    let fields = ["name", "email", "course"];
    for (field, hint) in fields.into_iter().zip(hints) {
        let line = form.text(hint);
        assert_eq!(description(&mut form, field), line);
    }
    assert_eq!(form.text("result"), "");

    form.act("name", ActionKind::SetValue, text(" Ada "));
    assert!(!form.node("name-hint").visible);
    assert_eq!(description(&mut form, "name"), "");
    form.act("send", ActionKind::Click, None);
    assert!(form.node("email").focused);
    form.act("email", ActionKind::SetValue, text("ada"));
    assert!(form.node("email-hint").visible);
    form.act("email", ActionKind::SetValue, text("ada@example.org"));
    assert!(!form.node("email-hint").visible);
    form.act("send", ActionKind::Click, None);
    assert!(form.node("course").focused);
    assert!(form.node("course-hint").visible);
    assert_eq!(form.text("result"), "");

    form.act("course", ActionKind::SetValue, text("Drawing"));
    form.act("send", ActionKind::Click, None);
    assert!(hints.iter().all(|hint| !form.node(hint).visible));
    for field in ["name", "email", "course"] {
        assert_eq!(description(&mut form, field), "");
    }
    assert_eq!(form.text("result"), "Thank you, Ada. Your course: Drawing.");
    assert_eq!(form.issues(), []);
    form.close();
}

#[test]
fn the_guide_records_are_sorted_selected_and_read() {
    let place = tempfile::tempdir().unwrap();
    let mut stock = Example::start("guide_records", place.path());
    assert_eq!(stock.issues(), []);
    let total = "10000 items, 2495000 pieces";
    assert_eq!(stock.text("total"), total);
    assert!(!stock.node("restock").enabled);
    stock.act("report", ActionKind::Click, None);
    assert_eq!(stock.text("ends"), "From Bolt 00000 to Washer 09997");

    stock.act("by-count", ActionKind::Click, None);
    assert_eq!(stock.column("stock", 1)[..3], ["0", "0", "0"]);
    stock.act("by-name", ActionKind::Click, None);
    let names = stock.column("stock", 0);
    assert_eq!(names[..2], ["Bolt 00000", "Bolt 00005"]);

    let keys = Argument::Strings(vec!["5".into(), "10".into()]);
    stock.act("stock", ActionKind::SetValue, Some(keys));
    assert_eq!(stock.text("chosen"), "2 chosen");
    stock.act("restock", ActionKind::Click, None);
    assert_eq!(stock.text("total"), "10000 items, 2495200 pieces");
    assert_eq!(stock.column("stock", 1)[1], "285");

    // By count, the two are far from the top, and still chosen.
    stock.act("by-count", ActionKind::Click, None);
    assert_eq!(stock.text("chosen"), "2 chosen");
    stock.act("restock", ActionKind::Click, None);
    assert_eq!(stock.text("total"), "10000 items, 2495400 pieces");
    stock.act("report", ActionKind::Click, None);
    // The second of them now has the most, and went to the end.
    assert_eq!(stock.text("ends"), "From Bolt 00000 to Bolt 00010");

    // A second click on the same header reverses.
    stock.act("by-count", ActionKind::Click, None);
    assert_eq!(stock.column("stock", 1)[0], "570");

    // A click of a real user on a header sorts too. Only Linux has one here who
    // can: on Windows `user` reaches controls of the application's own only.
    if cfg!(target_os = "linux") {
        stock.user_acts_until("by-name", user::Does::Click(20.0), |it| {
            it.column("stock", 0)[0] == "Bolt 00000"
        });
    }
    stock.close();
}

#[test]
fn the_guide_document_is_saved_opened_and_not_lost() {
    let place = tempfile::tempdir().unwrap();
    let mut editor = Example::start("guide_document", place.path());
    let text = |value: &str| Some(Argument::String(value.into()));
    assert_eq!(editor.issues(), []);
    assert_eq!(editor.title(), "Untitled");
    let written = "Dear reader,\nthe second line: \u{e4}\u{20ac}.";
    editor.act("text", ActionKind::SetValue, text(written));
    assert_eq!(editor.title(), "Untitled (changed)");

    // Neither the window nor "Quit" or "New" loses the text without asking.
    for ask in ["menu-quit", "menu-new"] {
        editor.act(ask, ActionKind::Click, None);
        editor.act("unsaved", ActionKind::Click, text("cancel"));
    }
    editor.act("main", ActionKind::Close, None);
    editor.act("unsaved", ActionKind::Click, text("cancel"));
    assert_eq!(editor.value("text"), written);

    // "Save" in the question writes the file, and then goes on.
    let file = place.path().join("l\u{e4}ngere notiz.txt");
    let path = file.to_str().unwrap();
    editor.act("menu-new", ActionKind::Click, None);
    editor.act("unsaved", ActionKind::Click, text("confirm"));
    editor.act("save-dialog", ActionKind::SetValue, text(path));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
    assert_eq!(editor.value("text"), "");
    assert_eq!(editor.title(), "Untitled");

    editor.act("menu-open", ActionKind::Click, None);
    editor.act("open-dialog", ActionKind::SetValue, text(path));
    assert_eq!(editor.value("text"), written);
    assert_eq!(editor.title(), "l\u{e4}ngere notiz.txt");

    // With a file, "Save" asks for no path.
    editor.act("text", ActionKind::SetValue, text("Shorter."));
    editor.act("menu-save", ActionKind::Click, None);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "Shorter.");
    assert_eq!(editor.title(), "l\u{e4}ngere notiz.txt");

    // What is thrown away is not written, and the window closes.
    editor.act("text", ActionKind::SetValue, text("Not this."));
    editor.act("main", ActionKind::Close, None);
    editor.act("unsaved", ActionKind::Click, text("reject"));
    assert!(editor.process.wait().unwrap().success());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "Shorter.");
}

#[test]
fn the_guide_list_adds_removes_and_focuses_the_new_row() {
    let place = tempfile::tempdir().unwrap();
    let mut shop = Example::start("guide_list", place.path());
    let text = |value: &str| Some(Argument::String(value.into()));
    assert_eq!(shop.issues(), []);
    assert_eq!(shop.keys("items"), ["1", "2", "3"]);
    assert_eq!(shop.text("left"), "3 to buy");
    shop.act("bought-2", ActionKind::Toggle, None);
    assert_eq!(shop.text("left"), "2 to buy");
    shop.act("name-1", ActionKind::SetValue, text("Rye bread"));
    shop.act("remove-3", ActionKind::Click, None);
    assert_eq!(shop.keys("items"), ["1", "2"]);

    shop.act("add", ActionKind::Click, None);
    assert!(shop.node("name-4").focused);
    shop.act("name-4", ActionKind::SetValue, text("Eggs"));
    assert_eq!(shop.text("left"), "2 to buy");

    // So many rows that the first ones are far out of view, and are gone.
    for number in 5..=64 {
        shop.act("add", ActionKind::Click, None);
        assert!(shop.node(&format!("name-{number}")).focused, "{number}");
    }
    assert!(!shop.keys("items").contains(&"1".to_owned()));
    shop.act("items", ActionKind::ScrollTo, text("1"));
    assert_eq!(shop.value("name-1"), "Rye bread");
    shop.act("items", ActionKind::ScrollTo, text("4"));
    assert_eq!(shop.value("name-4"), "Eggs");
    assert_eq!(shop.text("left"), "62 to buy");
    assert_eq!(shop.issues(), []);
    shop.close();
}

#[test]
fn the_guide_work_is_cancelled_fails_ends_and_stops_with_the_window() {
    let place = tempfile::tempdir().unwrap();
    let mut parcels = Example::start("guide_thread", place.path());
    assert_eq!(parcels.issues(), []);
    assert_eq!(parcels.text("status"), "Ready");
    assert!(!parcels.node("cancel").enabled);

    parcels.act("start", ActionKind::Click, None);
    assert!(!parcels.node("start").enabled);
    first_drawn(|| parcels.number("progress"), |sent| *sent > 0.0);
    parcels.act("cancel", ActionKind::Click, None);
    parcels.wait_for_text("status", |status| status == "Cancelled");
    assert!(parcels.node("start").enabled);
    assert!(parcels.number("progress") < 100.0);

    parcels.act("broken", ActionKind::Toggle, None);
    parcels.act("start", ActionKind::Click, None);
    parcels.wait_for_text("status", |status| {
        status == "Failed: parcel 30 has no address"
    });

    parcels.act("broken", ActionKind::Toggle, None);
    parcels.act("start", ActionKind::Click, None);
    parcels.wait_for_text("status", |status| status == "All parcels are sent");
    assert_eq!(parcels.number("progress"), 100.0);
    assert!(parcels.node("start").enabled);
    assert!(!parcels.node("cancel").enabled);

    // The window closes while the thread is at work, and the program ends.
    parcels.act("start", ActionKind::Click, None);
    first_drawn(|| parcels.number("progress"), |sent| *sent < 100.0);
    parcels.close();
}

#[test]
fn the_guide_check_has_two_faults_and_then_none() {
    let place = tempfile::tempdir().unwrap();
    let text = |value: &str| Some(Argument::String(value.into()));

    let mut first = Example::start("guide_check_first", place.path());
    let found = first.issues();
    let [found] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(found.issue.defect, Defect::MissingAccessibleName);
    assert_eq!(found.id, "amount");
    first.act("amount", ActionKind::SetValue, text("50"));
    first.act("tip", ActionKind::Toggle, None);
    assert_eq!(first.text("share"), "Each pays 25.00");
    // The tip turns up only when something else changes.
    first.act("people", ActionKind::SetValue, text("4"));
    assert_eq!(first.text("share"), "Each pays 13.75");
    first.close();

    let mut repaired = Example::start("guide_check", place.path());
    assert_eq!(repaired.issues(), []);
    repaired.act("amount", ActionKind::SetValue, text("50"));
    repaired.act("tip", ActionKind::Toggle, None);
    assert_eq!(repaired.text("share"), "Each pays 27.50");
    repaired.close();
}

/// What the skill for coding agents shows of the command `nativane` is what it
/// prints with GTK4. With the variable `UPDATE_SESSION` the output in the files
/// is written anew. Without that backend this checks nothing.
#[test]
fn the_sessions_of_the_skill_are_what_the_command_prints() {
    #[cfg(all(target_os = "linux", feature = "gtk"))]
    for (example, session) in [("draft", "find.txt"), ("tasks", "operate.txt")] {
        session::check(example, &format!("docs/reference/session/{session}"));
    }
}

/// The guide "A control of your own": what a NativeHost has in it is drawn by the
/// application. Without a screen the host is empty.
#[test]
fn the_guide_own_control_is_rated_by_an_agent_the_mouse_and_the_keys() {
    let place = tempfile::tempdir().unwrap();
    let mut film = Example::start("guide_own_control", place.path());
    let expected = if cfg!(all(windows, feature = "win32")) {
        Some("msctls_trackbar32")
    } else if cfg!(any(
        all(target_os = "linux", feature = "gtk"),
        all(target_os = "macos", feature = "appkit")
    )) {
        Some("OwnStars")
    } else {
        None
    };
    let stars = film.node("stars");
    assert_eq!(stars.content.as_deref(), expected);
    assert_eq!(film.text("rating"), "3 stars");
    // What an agent is told, also where nothing is drawn.
    let told: Vec<_> = stars
        .parts
        .iter()
        .map(|part| (&*part.name, &*part.text))
        .collect();
    assert_eq!(told[..2], [("1", "1 star"), ("2", "2 stars")]);
    assert_eq!(stars.parts[4].frame.x, 112.0);

    let has_screen = expected.is_some();
    if has_screen {
        assert_eq!(film.size("stars"), [136.0, 24.0]);
        assert_eq!(film.issues(), vec![]);
        film.act("stars", ActionKind::Focus, None);
        assert!(film.node("stars").focused);
    }
    // What has the focus while pictures are compared. Windows draws a line around it,
    // but only in the active window, and another program can become that at any time:
    // there the stars are compared without the line.
    let holds_focus = if cfg!(windows) { "locked" } else { "stars" };
    if has_screen {
        film.act(holds_focus, ActionKind::Focus, None);
    }
    // It draws what the application says.
    let three = has_screen.then(|| film.picture("stars"));
    film.act(
        "stars",
        ActionKind::Click,
        Some(Argument::String("5".into())),
    );
    assert_eq!(film.text("rating"), "5 stars");
    if let Some(three) = &three {
        film.wait_for_another_picture("stars", three);
    }
    film.act(
        "stars",
        ActionKind::SetValue,
        Some(Argument::String("3".into())),
    );
    if let Some(three) = &three {
        // A star is filled little by little, and is then as if it had always been.
        film.wait_for_picture("stars", three);
    }

    // A screen reader says what it is and what is chosen, and can choose.
    if has_screen {
        film.wait_until_heard(3.0, true);
        if user::says(film.process.id(), "Rating", 4.0) {
            film.wait_for_text("rating", |text| text == "4 stars");
            film.wait_until_heard(4.0, true);
        }
    }

    // An agent has both for the control itself. GTK has it too, in the tests of its backend.
    if cfg!(any(
        all(windows, feature = "win32"),
        all(target_os = "macos", feature = "appkit")
    )) {
        for (action, value, text) in [
            (ActionKind::Press, "100,12", "4 stars"),
            (ActionKind::Press, "1", "1 star"),
            (ActionKind::Key, "4", "4 stars"),
            (ActionKind::Key, "Right", "5 stars"),
            (ActionKind::Type, "2", "2 stars"),
            (ActionKind::Hover, "5", "2 stars"),
        ] {
            film.act("stars", action, Some(Argument::String(value.into())));
            assert_eq!(film.text("rating"), text);
        }
    }

    // The user has a mouse and keys, and the application hears of it.
    use user::Does;
    for (does, text) in [
        (Does::Click(100.0), "4 stars"),
        (Does::Click(5.0), "1 star"),
        (Does::Digit(4), "4 stars"),
        (Does::Right, "5 stars"),
        (Does::Digit(2), "2 stars"),
        // Where the program is slow, a key was pressed twice. The last ones may arrive
        // after what comes next, so they ask for the same.
        (Does::Digit(3), "3 stars"),
    ] {
        film.user_acts("stars", does, text);
    }
    // A click has given the stars the focus.
    if has_screen {
        film.act(holds_focus, ActionKind::Focus, None);
    }

    film.act(
        "stars",
        ActionKind::SetValue,
        Some(Argument::String("3".into())),
    );
    film.act("locked", ActionKind::Toggle, None);
    assert!(!film.node("stars").enabled);
    let locked = has_screen.then(|| film.picture("stars"));
    if has_screen {
        film.wait_until_heard(3.0, false);
    }
    film.act("locked", ActionKind::Toggle, None);
    assert_eq!(film.text("rating"), "3 stars");
    if let (Some(three), Some(locked)) = (&three, &locked) {
        // The stars have lost the focus as they were disabled.
        film.wait_for_another_picture("stars", locked);
        film.act(holds_focus, ActionKind::Focus, None);
        film.wait_for_picture("stars", three);
    }
    // The button knows nothing of the control, which follows the state.
    film.act("clear", ActionKind::Click, None);
    assert_eq!(film.text("rating"), "No stars");
    if let Some(three) = &three {
        film.wait_for_another_picture("stars", three);
        film.wait_until_heard(0.0, true);
        film.act(
            "stars",
            ActionKind::SetValue,
            Some(Argument::String("3".into())),
        );
        film.wait_for_picture("stars", three);
    }
    film.close();
}

/// The guide "Show 3D": what the graphics card draws in a NativeHost. Without a screen the
/// host is empty.
#[test]
fn the_guide_3d_is_turned_by_nodes_by_the_user_and_by_itself() {
    let place = tempfile::tempdir().unwrap();
    let mut crystal = Example::start("guide_3d", place.path());
    let expected = if cfg!(all(target_os = "linux", feature = "gtk")) {
        Some("GtkGLArea")
    } else if cfg!(any(
        all(windows, feature = "win32"),
        all(target_os = "macos", feature = "appkit")
    )) {
        Some("OwnSolid")
    } else {
        None
    };
    assert_eq!(crystal.node("solid").content.as_deref(), expected);
    let has_screen = expected.is_some();
    // With a locked screen, such as that of a Mac that somebody has left, macOS composes no
    // picture, and the crystal rests.
    let is_seen = has_screen && (!cfg!(target_os = "macos") || std::env::var_os("CI").is_some());
    if has_screen {
        let [width, height] = crystal.size("solid");
        assert!(width >= 240.0 && height >= 240.0, "{width} x {height}");
        assert_eq!(crystal.issues(), vec![]);
    }

    // The nodes turn and paint it.
    let set = |crystal: &mut Example, node: &str, value: Argument| {
        crystal.act(node, ActionKind::SetValue, Some(value));
    };
    let is_amber = |[red, green, blue]: [u8; 3]| red > green && green > blue && red - blue > 50;
    let is_sea = |[red, green, blue]: [u8; 3]| blue > green && green > red && blue - red > 50;
    assert_eq!(crystal.text("degrees"), "Turned by 20°");
    let first = is_seen.then(|| {
        let looks = || crystal.picture("solid");
        first_drawn(looks, |picture| is_amber(middle_and_corners(picture)[0]))
    });
    if let Some(first) = &first {
        // The window is seen around it.
        let [_, corners @ ..] = middle_and_corners(first);
        assert!(!is_amber(corners[0]), "{corners:?}");
        assert_eq!(corners, [corners[0]; 4]);
    }
    set(&mut crystal, "angle", Argument::Number(50.0));
    assert_eq!(crystal.text("degrees"), "Turned by 50°");
    if let Some(first) = &first {
        first_drawn(|| crystal.picture("solid"), |picture| picture != first);
    }
    set(&mut crystal, "color", Argument::String("Sea".into()));
    if is_seen {
        let looks = || crystal.picture("solid");
        first_drawn(looks, |picture| is_sea(middle_and_corners(picture)[0]));
    }
    set(&mut crystal, "color", Argument::String("Amber".into()));
    set(&mut crystal, "angle", Argument::Number(20.0));
    if let Some(first) = &first {
        crystal.wait_for_picture("solid", first);
    }

    // It stands still, and nothing runs, until it is to turn by itself.
    crystal.wait_until_idle();
    if is_seen {
        for _ in 0..2 {
            crystal.act("turns", ActionKind::Toggle, None);
            let before = crystal.text("degrees");
            crystal.wait_for_text("degrees", |text| text != before);
            let before = crystal.text("degrees");
            crystal.wait_for_text("degrees", |text| text != before);
            crystal.act("turns", ActionKind::Toggle, None);
            crystal.wait_until_idle();
            let rests = (crystal.text("degrees"), crystal.lasting_picture("solid"));
            crystal.wait_until_idle();
            assert_eq!(rests.0, crystal.text("degrees"));
            assert!(rests.1 == crystal.picture("solid"), "it looks different");
        }
    }

    // An agent does so with its own.
    if cfg!(any(
        all(windows, feature = "win32"),
        all(target_os = "macos", feature = "appkit")
    )) {
        let before = crystal.text("degrees");
        let way = ["100,100", "120,100", "140,110"].map(String::from);
        let way = Some(Argument::Strings(way.into()));
        crystal.act("solid", ActionKind::Drag, way);
        let dragged = crystal.text("degrees");
        assert_ne!(dragged, before);
        let key = Some(Argument::String("Right".into()));
        crystal.act("solid", ActionKind::Key, key);
        assert_ne!(crystal.text("degrees"), dragged);
    }

    // The user turns it with the mouse and the keys. Where the program is slow, it is turned
    // more than once, so the text is only another one.
    for does in [user::Does::Drag(40.0), user::Does::Right] {
        let before = crystal.text("degrees");
        crystal.user_acts_until("solid", does, |it| it.text("degrees") != before);
    }
    if let Some(first) = &first {
        // What is still to come of the user comes first.
        crystal.wait_until_idle();
        set(&mut crystal, "angle", Argument::Number(200.0));
        set(&mut crystal, "angle", Argument::Number(20.0));
        // Without the line around what has the focus.
        crystal.act("angle", ActionKind::Focus, None);
        crystal.wait_for_picture("solid", first);
    }
    crystal.close();
}

/// The colours in the middle of a picture and in its corners.
fn middle_and_corners(png: &[u8]) -> [[u8; 3]; 5] {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let [right, bottom] = [info.width - 3, info.height - 3];
    let places = [
        [info.width / 2, info.height / 2],
        [2, 2],
        [right, 2],
        [2, bottom],
        [right, bottom],
    ];
    places.map(|[x, y]| {
        let at = y as usize * info.line_size + x as usize * info.color_type.samples();
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    })
}

/// What the guide "Check an application" shows of the command is what it prints,
/// and its test script passes for the repaired program. As above, only with
/// GTK4.
#[test]
fn the_sessions_and_the_script_of_the_guide_are_right() {
    #[cfg(all(target_os = "linux", feature = "gtk"))]
    {
        session::check("guide_check_first", "docs/guides/check/first.txt");
        session::check("guide_check", "docs/guides/check/repaired.txt");
        session::check("guide_own_control", "docs/guides/own-control/session.txt");
        session::script("guide_check", "docs/guides/check/test.sh");
    }
}

#[cfg(all(target_os = "linux", feature = "gtk"))]
mod session {
    use std::path::Path;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::{Example, PLACE};

    /// A file of lines `$ nativane ...`, each followed by what the command
    /// prints, to stdout or, if that is nothing, to stderr.
    pub fn check(example: &str, session: &str) {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(session);
        let expected = std::fs::read_to_string(&file).unwrap();
        let update = std::env::var_os("UPDATE_SESSION").is_some();
        // Built before this test, by cargo build -p nativane-cli.
        let nativane = built().join("nativane");
        let place = tempfile::tempdir().unwrap();
        let _app = Example::start(example, place.path());

        let mut printed = String::new();
        for command in expected.lines().filter_map(|line| line.strip_prefix("$ ")) {
            let mut words = words(command);
            assert_eq!(words.remove(0), "nativane", "{command}");
            let run = || {
                let output = Command::new(&nativane)
                    .args(&words)
                    .env(PLACE, place.path())
                    .current_dir(place.path())
                    .output()
                    .unwrap();
                let text = match output.stdout.is_empty() {
                    true => output.stderr,
                    false => output.stdout,
                };
                format!("$ {command}\n{}", String::from_utf8(text).unwrap())
            };
            let mut answer = run();
            // A question can be asked again: a picture may be late on a busy
            // machine.
            let is_question = ["tree", "node", "issues"].contains(&words[0].as_str());
            let deadline = Instant::now() + Duration::from_secs(10);
            let after = &expected[printed.len().min(expected.len())..];
            while is_question && !update && !after.starts_with(&answer) {
                if Instant::now() > deadline {
                    break;
                }
                answer = run();
            }
            printed.push_str(&answer);
        }
        if update {
            std::fs::write(&file, &printed).unwrap();
        } else {
            assert_eq!(printed, expected, "{session}: run with UPDATE_SESSION=1");
        }
    }

    /// Where cargo puts the programs.
    fn built() -> std::path::PathBuf {
        let tests = std::env::current_exe().unwrap();
        tests.ancestors().nth(2).unwrap().to_owned()
    }

    /// Runs a script that tests the program it is given, with `nativane` on
    /// the PATH.
    pub fn script(example: &str, script: &str) {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(script);
        let place = tempfile::tempdir().unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let path =
            std::env::join_paths(std::iter::once(built()).chain(std::env::split_paths(&path)));
        let status = Command::new("timeout")
            .args(["--kill-after=5", "60", "sh"])
            .arg(file)
            .arg(built().join("examples").join(example))
            .env("PATH", path.unwrap())
            .env(PLACE, place.path())
            .env("NATIVANE_BACKGROUND", "1")
            .status()
            .unwrap();
        assert!(status.success(), "{script}: {status}");
    }

    /// The arguments as a shell reads them, with double quotes only.
    fn words(command: &str) -> Vec<String> {
        let mut words = vec![String::new()];
        let mut is_quoted = false;
        for c in command.chars() {
            match c {
                '"' => is_quoted = !is_quoted,
                ' ' if !is_quoted => words.push(String::new()),
                c => words.last_mut().unwrap().push(c),
            }
        }
        words
    }
}

/// As often as the variable `NATIVANE_TRIES` says.
#[test]
fn the_first_answer_of_an_application_is_right() {
    let tries = std::env::var("NATIVANE_TRIES").ok();
    let tries = tries.map_or(4, |tries| tries.parse().unwrap());
    let start = |name| {
        let place = tempfile::tempdir().unwrap();
        (Example::start(name, place.path()), place)
    };
    let names = ["form", "counter"];
    for round in 0..tries {
        let (mut example, _place) = start(names[round % 2]);
        assert_eq!(example.issues(), vec![], "{round}");
        let (mut example, _place) = start(names[round % 2]);
        let [wide, high] = example.size("main");
        assert!(wide > 100.0 && high > 50.0, "{round}: {wide} x {high}");
    }
}

/// Only a platform has widgets that could be refused, so this checks nothing
/// without one.
#[test]
fn a_widget_that_cannot_be_hosted_is_an_error_with_its_line() {
    #[cfg(all(target_os = "linux", feature = "gtk"))]
    {
        use nativane::gtk::{HostContent, gtk4};
        use nativane::{App, RunError};

        // Before the call, on the line of the first `content` below.
        let line = line!() + 5;
        let result = App::new("dev.nativane.Test").run(|ui| {
            let (area, row) = (gtk4::DrawingArea::new(), ui.row());
            let hosts = [ui.native_host(), ui.native_host()];
            hosts[0].content(&area).width(10);
            hosts[1].content(&area).height(10);
            hosts[0].remove_content();
            hosts[1].content(&area);
            hosts[0].destroy();
            hosts[0].remove_content();
            ui.window().child(row);
        });
        let Err(RunError::Interface { errors, .. }) = result else {
            panic!("{result:?}");
        };
        let errors: Vec<_> = errors.iter().map(ToString::to_string).collect();
        let [parent, gone] = &errors[..] else {
            panic!("{errors:?}");
        };
        assert!(
            parent.contains(&format!("examples.rs:{line}:"))
                && parent.ends_with(
                    "NativeHost.content: the widget cannot be hosted: it has a parent already"
                ),
            "{parent}"
        );
        assert!(gone.contains("NativeHost.remove_content: node"), "{gone}");
    }
}
