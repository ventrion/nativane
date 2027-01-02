//! The example as an agent operates it, with pages of a server on the loopback address. With
//! `NATIVANE_BROWSER_PROGRAM` that of this command line, whose words have a `|` between them,
//! as those in the other languages are.
#![cfg(any(target_os = "linux", target_os = "macos"))]
#![allow(clippy::unwrap_used)]

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use nativane_inspect::client::{self, Client, ClientError};
use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Argument, Call, Issues, Node, NodeParams,
    PropertyValue, Refusal,
};

// The tests of the engine need more of it.
#[allow(dead_code)]
#[path = "engine/server.rs"]
mod server;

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
    fn start(place: &std::path::Path, address: &str) -> Program {
        let test = std::env::current_exe().unwrap();
        let line = std::env::var("NATIVANE_BROWSER_PROGRAM").unwrap_or_else(|_| {
            let example = test.ancestors().nth(2).unwrap().join("examples/browser");
            example.to_str().unwrap().to_owned()
        });
        let mut words = line.split('|');
        let mut process = Command::new(words.next().unwrap())
            .args(words)
            .arg(address)
            .env("NATIVANE_INSPECT", "1")
            .env("NATIVANE_BACKGROUND", "1")
            .env("XDG_RUNTIME_DIR", place)
            .spawn()
            .unwrap();
        let client = soon(|| {
            assert!(process.try_wait().unwrap().is_none(), "it has ended");
            client::connect(&place.join("nativane"), Some(process.id())).ok()
        });
        Program { process, client }
    }

    fn ask(
        &mut self,
        target: &str,
        action: ActionKind,
        value: Option<Argument>,
    ) -> Result<ActionResult, ClientError> {
        let action = Call::Action(ActionParams::new(target, action, value));
        self.client.call(action).map(|reply| reply.read().unwrap())
    }

    fn act(&mut self, target: &str, action: ActionKind, value: Option<&str>) {
        let value = value.map(|text| Argument::String(text.into()));
        let result = self.ask(target, action, value).unwrap();
        assert_eq!(result.turn_error, None);
    }

    fn text(&mut self, target: &str, property: &str) -> String {
        let node = Call::Node(NodeParams {
            target: target.into(),
            rows: None,
        });
        let mut node: Node = self.client.call(node).unwrap().read().unwrap();
        match node.properties.remove(property) {
            Some(PropertyValue::String(text)) => text,
            _ => String::new(),
        }
    }

    /// Waits for a page: its title, and its address in the text field and as the value.
    fn shows(&mut self, title: &str, address: &str) {
        soon(|| (self.text("main", "title") == title).then_some(()));
        soon(|| (self.text("page", "value") == address).then_some(()));
        assert_eq!(self.text("address", "value"), address);
    }
}

#[test]
fn an_agent_goes_from_page_to_page() {
    let server = server::Server::start();
    server.html("/one", "<title>One</title>One");
    server.html("/two", "<title>Two</title>Two");
    let place = tempfile::tempdir().unwrap();
    let mut program = Program::start(place.path(), &server.at("/one"));
    program.shows("One", &server.at("/one"));
    assert_eq!(program.text("page", "kind_name"), "Browser");
    program.act("page", ActionKind::SetValue, Some(&server.at("/two")));
    program.shows("Two", &server.at("/two"));
    program.act("back", ActionKind::Click, None);
    program.shows("One", &server.at("/one"));
    program.act("forward", ActionKind::Click, None);
    program.shows("Two", &server.at("/two"));
    program.act("notes", ActionKind::Click, None);
    // The title says what the page has from the application, which has its message.
    program.shows("Notes: 0 characters", "");
    let issues: Issues = program.client.call(Call::Issues).unwrap().read().unwrap();
    assert_eq!(issues.issues, vec![]);
    program.act("page", ActionKind::SetValue, Some("http://127.0.0.1:1/"));
    let problem = soon(|| Some(program.text("problem", "text")).filter(|text| !text.is_empty()));
    assert!(!problem.is_empty());
    program.act("main", ActionKind::Close, None);
    let status = soon(|| program.process.try_wait().unwrap());
    assert!(status.success(), "{status}");
}

/// Section 7 of the architecture document: the pointer and keys for what is in a NativeHost. A
/// page takes them as those of a user. The engine would drag the link out of the window, for
/// which GTK and macOS take the real pointer.
#[test]
fn a_page_gets_the_pointer_and_keys_but_no_drag() {
    let server = server::Server::start();
    server.html(
        "/input",
        "<title>Input</title><style>* { position: absolute; margin: 0; left: 10px }</style>
        <button style='top: 10px; width: 90px; height: 30px'
            onclick='document.title = `pressed ${event.isTrusted}`; note.focus()'>Press</button>
        <input id=note style='top: 60px' oninput='document.title = value'>
        <a href='/other' style='top: 100px'>A link</a>",
    );
    let place = tempfile::tempdir().unwrap();
    let mut program = Program::start(place.path(), &server.at("/input"));
    program.shows("Input", &server.at("/input"));
    let is_unsupported = |refused| {
        let Err(ClientError::Refused(error)) = refused else {
            panic!("{refused:?}");
        };
        let data = error.data.unwrap();
        assert_eq!((data.reason, data.done), (Some(Refusal::Unsupported), None));
    };
    // Until the page is painted, the view takes nothing, from a user either.
    soon(|| {
        program.act("page", ActionKind::Press, Some("50,25"));
        (program.text("main", "title") == "pressed true").then_some(())
    });
    program.act("page", ActionKind::Type, Some("abc"));
    soon(|| (program.text("main", "title") == "abc").then_some(()));
    let places = ["20,110", "60,200", "90,300"].map(String::from).to_vec();
    let drag = Some(Argument::Strings(places));
    is_unsupported(program.ask("page", ActionKind::Drag, drag));
    if cfg!(target_os = "macos") {
        // The engine asks the bar of the program for what the page does not take.
        let bold = Some(Argument::String("Ctrl+b".into()));
        is_unsupported(program.ask("page", ActionKind::Key, bold));
        // It follows the movements of the pointer, which are only told of the real one.
        let hover = Some(Argument::String("50,25".into()));
        is_unsupported(program.ask("page", ActionKind::Hover, hover));
    }
}
