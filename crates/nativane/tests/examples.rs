//! The examples as their user meets them: in a process of their own, operated
//! through the inspection. With the backend that `App::run` chooses, so the
//! same test runs with and without a screen.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use nativane_inspect::client::{self, Client};
use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Call, Node, NodeParams, PropertyValue, Scalar,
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
    /// Starts an example, which `cargo test` has built.
    fn start(name: &str, directory: &Path) -> Example {
        let tests = std::env::current_exe().unwrap();
        let path = tests
            .ancestors()
            .nth(2)
            .unwrap()
            .join("examples")
            .join(name);
        let mut process = Command::new(path)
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

    fn text(&mut self, target: &str) -> String {
        match self.node(target).properties.get("text") {
            Some(PropertyValue::String(text)) => text.clone(),
            _ => String::new(),
        }
    }

    fn close(mut self) {
        assert!(self.act("main", ActionKind::Close, None).is_none());
        assert!(self.process.wait().unwrap().success());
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
