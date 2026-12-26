//! An application in a process of its own: when it opens a socket, where, and
//! what is left of it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use veyra_inspect::client;
use veyra_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Call, PropertyValue, Scalar,
};

struct App {
    process: Child,
    /// What it says about its socket.
    says: String,
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// Starts the example `sign_up`, which `cargo test` has built.
fn start(environment: &[(&str, &Path)]) -> App {
    let tests = std::env::current_exe().unwrap();
    let target = tests.ancestors().nth(2).unwrap();
    let mut process = Command::new(target.join("examples/sign_up"))
        .env_remove("VEYRA_INSPECT")
        .env_remove("XDG_RUNTIME_DIR")
        .envs(environment.iter().copied())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the example sign_up is built by `cargo test` without `--test`");
    let mut says = String::new();
    let mut output = BufReader::new(process.stdout.take().unwrap());
    output.read_line(&mut says).unwrap();
    App {
        process,
        says: says.trim_end().into(),
    }
}

#[test]
fn an_application_is_silent_unless_the_variable_is_1() {
    let place = tempfile::tempdir().unwrap();
    for value in [None, Some(""), Some("0"), Some("true"), Some("11")] {
        let mut environment = vec![("XDG_RUNTIME_DIR", place.path())];
        environment.extend(value.map(|value| ("VEYRA_INSPECT", Path::new(value))));
        assert_eq!(start(&environment).says, "off", "{value:?}");
        assert_eq!(std::fs::read_dir(place.path()).unwrap().count(), 0);
    }
}

#[test]
fn another_process_operates_the_application() {
    let place = tempfile::tempdir().unwrap();
    let on = ("VEYRA_INSPECT", Path::new("1"));
    let user = rustix::process::geteuid().as_raw();
    for (variable, directory) in [
        ("XDG_RUNTIME_DIR", "veyra".to_string()),
        ("TMPDIR", format!("veyra-{user}")),
    ] {
        let directory = place.path().join(directory);
        // One that was killed leaves its socket to the next one.
        let killed = PathBuf::from(&start(&[on, (variable, place.path())]).says);
        assert!(killed.exists());
        let mut app = start(&[on, (variable, place.path())]);
        assert!(!killed.exists());
        let socket = directory.join(format!("{}.sock", app.process.id()));
        assert_eq!(Path::new(&app.says), socket);

        let mut client = client::connect(&directory, None).unwrap();
        let mut act = |target: &str, action, value| {
            let params = ActionParams {
                target: target.into(),
                action,
                value,
            };
            let reply = client.call(Call::Action(params)).unwrap();
            reply.read::<ActionResult>().unwrap().node
        };
        let name = Scalar::String("Ada".into());
        act("name", ActionKind::SetValue, Some(name)).unwrap();
        act("terms", ActionKind::Toggle, None).unwrap();
        act("submit", ActionKind::Click, None).unwrap();
        // What the click has changed is there when it returns.
        let form = act("main/column[0]/button[0]", ActionKind::Focus, None).unwrap();
        assert!(form.focused);
        let status = client::connect(&directory, None).unwrap().call(Call::Tree);
        let tree: veyra_inspect::protocol::Tree = status.unwrap().read().unwrap();
        assert_eq!(tree.name.as_deref(), Some("sign_up"));
        let status = &tree.roots[0].children[0].children[3];
        let ada = PropertyValue::String("Ada".into());
        assert_eq!(status.properties["text"], ada);

        assert!(act("main", ActionKind::Close, None).is_none());
        assert!(app.process.wait().unwrap().success());
        assert!(!socket.exists());
    }
}
