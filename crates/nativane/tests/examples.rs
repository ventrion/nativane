//! The examples as their user meets them: in a process of their own, operated
//! through the inspection. With the backend that `App::run` chooses, so the
//! same test runs with and without a screen. With the variable
//! `NATIVANE_EXAMPLES` they are the programs in that directory, which were
//! written with another binding.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use nativane_inspect::client::{self, Client};
use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Call, Defect, FoundIssue, Issues, Node, NodeParams,
    PropertyValue, Scalar,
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
        let mut process = Command::new(examples.join(name))
            .env("NATIVANE_INSPECT", "1")
            .env("XDG_RUNTIME_DIR", directory)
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

    fn act(&mut self, target: &str, action: ActionKind, value: Option<Scalar>) -> Option<Node> {
        let target = target.into();
        let action = Call::Action(ActionParams {
            target,
            action,
            value,
        });
        let result: ActionResult = self.client.call(action).unwrap().read().unwrap();
        assert_eq!(result.turn_error, None);
        result.node
    }

    fn node(&mut self, target: &str) -> Node {
        let target = NodeParams {
            target: target.into(),
        };
        self.client
            .call(Call::Node(target))
            .unwrap()
            .read()
            .unwrap()
    }

    fn issues(&mut self) -> Vec<FoundIssue> {
        let ask = || self.client.call(Call::Issues).unwrap().read().unwrap();
        first_drawn(ask, |found: &Issues| found.outdated.is_empty()).issues
    }

    /// Asks until the text of a node is as expected, which work in a thread
    /// brings about.
    fn wait_for_text(&mut self, target: &str, is_expected: impl Fn(&str) -> bool) {
        first_drawn(|| self.text(target), |text| is_expected(text));
    }

    fn text(&mut self, target: &str) -> String {
        match self.node(target).properties.get("text") {
            Some(PropertyValue::String(text)) => text.clone(),
            _ => String::new(),
        }
    }

    /// The width and height of a node.
    fn size(&mut self, target: &str) -> [f64; 2] {
        let node = first_drawn(|| self.node(target), |node| !node.outdated);
        node.frame.map(|f| [f.width, f.height]).unwrap()
    }

    fn close(mut self) {
        assert!(self.act("main", ActionKind::Close, None).is_none());
        assert!(self.process.wait().unwrap().success());
    }
}

/// The first answer that is not `outdated`: on a busy machine a picture may take
/// longer than an answer waits for it.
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

#[test]
fn the_form_greets_whoever_accepts_the_terms() {
    let place = tempfile::tempdir().unwrap();
    let mut form = Example::start("form", place.path());
    assert!(form.node("name").focused);
    let name = Scalar::String(" Ada ".into());
    form.act("name", ActionKind::SetValue, Some(name));
    // Enter does nothing yet, and the button cannot be clicked.
    form.act("name", ActionKind::Submit, None);
    assert_eq!(form.text("result"), "");
    assert!(!form.node("submit").enabled);

    form.act("terms", ActionKind::Toggle, None);
    form.act("submit", ActionKind::Click, None);
    assert_eq!(form.text("result"), "Welcome, Ada!");
    let name = Scalar::String("Grace".into());
    form.act("name", ActionKind::SetValue, Some(name));
    form.act("name", ActionKind::Submit, None);
    assert_eq!(form.text("result"), "Welcome, Grace!");
    form.close();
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

/// With GTK there is a drawing area in the host; without a screen, nothing.
#[test]
fn the_dots_are_drawn_in_a_host_that_follows_the_layout() {
    let place = tempfile::tempdir().unwrap();
    let mut dots = Example::start("dots", place.path());
    let is_gtk = cfg!(all(target_os = "linux", feature = "gtk"));
    let content = dots.node("field").content;
    assert_eq!(content.as_deref(), is_gtk.then_some("GtkDrawingArea"));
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

/// As often as the variable `NATIVANE_TRIES` says.
#[test]
fn the_first_answer_of_an_application_is_right() {
    let tries = std::env::var("NATIVANE_TRIES").ok();
    let tries = tries.map_or(4, |tries| tries.parse().unwrap());
    let start = |name| {
        let place = tempfile::tempdir().unwrap();
        (Example::start(name, place.path()), place)
    };
    for round in 0..tries {
        let (mut example, _place) = start(["form", "counter"][round % 2]);
        assert_eq!(example.issues(), vec![], "{round}");
        let (mut example, _place) = start(["form", "counter"][round % 2]);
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
