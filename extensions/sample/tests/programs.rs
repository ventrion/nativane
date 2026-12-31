//! The program of the sample as an agent operates it, in each language: the one in Rust,
//! or with `NATIVANE_SAMPLE_PROGRAM` that of this command line, whose words have a `|`
//! between them.
#![cfg(any(unix, windows))]
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use nativane_inspect::client::{self, Client};
use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Argument, Call, Issues, Node, NodeParams, PropertyValue,
};

struct Program {
    process: Child,
    client: Client,
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn soon<T>(mut ask: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(answer) = ask() {
            return answer;
        }
        assert!(Instant::now() < deadline, "it has not happened in time");
        std::thread::yield_now();
    }
}

impl Program {
    fn start(directory: &std::path::Path) -> Program {
        let line = std::env::var("NATIVANE_SAMPLE_PROGRAM").unwrap_or_else(|_| {
            // `cargo test` has built it.
            let test = std::env::current_exe().unwrap();
            let examples: PathBuf = test.ancestors().nth(2).unwrap().join("examples/number");
            examples.to_str().unwrap().to_owned()
        });
        let mut words = line.split('|');
        let place = match cfg!(windows) {
            true => "LOCALAPPDATA",
            false => "XDG_RUNTIME_DIR",
        };
        let mut process = Command::new(words.next().unwrap())
            .args(words)
            .env("NATIVANE_INSPECT", "1")
            .env("NATIVANE_BACKGROUND", "1")
            .env(place, directory)
            .spawn()
            .unwrap();
        let sockets = directory.join("nativane");
        let client = soon(|| {
            assert!(process.try_wait().unwrap().is_none(), "it has ended");
            client::connect(&sockets, Some(process.id())).ok()
        });
        Program { process, client }
    }

    fn act(&mut self, target: &str, action: ActionKind, value: Option<&str>) {
        let action = Call::Action(ActionParams {
            target: target.into(),
            action,
            value: value.map(|text| Argument::String(text.into())),
        });
        let result: ActionResult = self.client.call(action).unwrap().read().unwrap();
        assert_eq!(result.turn_error, None);
    }

    fn node(&mut self, target: &str) -> Node {
        let node = Call::Node(NodeParams {
            target: target.into(),
            rows: None,
        });
        self.client.call(node).unwrap().read().unwrap()
    }

    fn text(&mut self, target: &str, property: &str) -> String {
        match self.node(target).properties.remove(property) {
            Some(PropertyValue::String(text)) => text,
            other => format!("{other:?}"),
        }
    }

    /// Waits for the number in the state of the application, and then in the control.
    #[track_caller]
    fn shows(&mut self, number: &str) {
        let text = format!("The number is {number}");
        soon(|| (self.text("shown", "text") == text).then_some(()));
        assert_eq!(self.text("number", "value"), number);
    }
}

#[test]
fn an_agent_reads_the_number_and_changes_it() {
    let place = tempfile::tempdir().unwrap();
    let mut program = Program::start(place.path());
    program.shows("3");
    let number = program.node("number");
    assert_eq!(program.text("number", "kind_name"), "Stepper");
    assert_eq!(number.content.is_some(), cfg!(feature = "widget"));
    let names: Vec<_> = number.parts.iter().map(|part| &*part.name).collect();
    assert_eq!(names, ["less", "more"]);
    if number.content.is_some() {
        // The buttons are inside of it, one beside the other.
        let [_, _, width, height] = number.frame.map(|f| [f.x, f.y, f.width, f.height]).unwrap();
        let [less, more] = [&number.parts[0].frame, &number.parts[1].frame];
        assert!(less.width > 20.0 && less.height > 12.0, "{less:?}");
        assert!(less.x >= 0.0 && less.x + less.width < more.x, "{more:?}");
        assert!(more.x + more.width <= width + 0.5 && more.y + more.height <= height + 0.5);
        let issues: Issues = program.client.call(Call::Issues).unwrap().read().unwrap();
        assert_eq!(issues.issues, vec![]);
    }

    program.act("number", ActionKind::SetValue, Some("7.5"));
    program.shows("7.5");
    program.act("number", ActionKind::Click, Some("less"));
    program.shows("6.5");
    program.act("number", ActionKind::Click, Some("more"));
    program.shows("7.5");
    // The application changes it, and so does its call.
    program.act("ten", ActionKind::Click, None);
    program.shows("10");
    program.act("reset", ActionKind::Click, None);
    program.shows("3");

    program.act("main", ActionKind::Close, None);
    let status = soon(|| program.process.try_wait().unwrap());
    assert!(status.success(), "{status}");
}
