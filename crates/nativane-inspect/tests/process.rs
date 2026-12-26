//! An application in a process of its own: when it opens a socket, where, and
//! what is left of it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Call, PropertyValue, Scalar,
};
use nativane_inspect::{client, limits};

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

fn start(environment: &[(&str, &Path)]) -> App {
    start_in(Path::new("."), environment)
}

/// Starts the example `sign_up`, which `cargo test` has built.
fn start_in(directory: &Path, environment: &[(&str, &Path)]) -> App {
    let tests = std::env::current_exe().unwrap();
    let target = tests.ancestors().nth(2).unwrap();
    let mut process = Command::new(target.join("examples/sign_up"))
        .current_dir(directory)
        .env_remove("NATIVANE_INSPECT")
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
        environment.extend(value.map(|value| ("NATIVANE_INSPECT", Path::new(value))));
        assert_eq!(start(&environment).says, "off", "{value:?}");
        assert_eq!(std::fs::read_dir(place.path()).unwrap().count(), 0);
    }
}

#[test]
fn another_process_operates_the_application() {
    let place = tempfile::tempdir().unwrap();
    let on = ("NATIVANE_INSPECT", Path::new("1"));
    let user = rustix::process::geteuid().as_raw();
    for (variable, directory) in [
        ("XDG_RUNTIME_DIR", "nativane".to_string()),
        ("TMPDIR", format!("nativane-{user}")),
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
        let tree: nativane_inspect::protocol::Tree = status.unwrap().read().unwrap();
        assert_eq!(tree.name.as_deref(), Some("sign_up"));
        let status = &tree.roots[0].children[0].children[3];
        let ada = PropertyValue::String("Ada".into());
        assert_eq!(status.properties["text"], ada);

        assert!(act("main", ActionKind::Close, None).is_none());
        assert!(app.process.wait().unwrap().success());
        assert!(!socket.exists());
    }
}

#[test]
fn clients_that_never_pause_do_not_disturb_the_application() {
    const REQUESTS: usize = 3000;
    let place = tempfile::tempdir().unwrap();
    let on = ("NATIVANE_INSPECT", Path::new("1"));
    let mut app = start(&[on, ("XDG_RUNTIME_DIR", place.path())]);
    let directory = place.path().join("nativane");
    let answered = Arc::new(AtomicUsize::new(0));
    let deadline = Instant::now() + Duration::from_secs(60);
    // One place is for the client that ends it.
    let clients: Vec<_> = (1..limits::MAX_CONNECTIONS)
        .map(|_| {
            let mut client = client::connect(&directory, None).unwrap();
            let answered = Arc::clone(&answered);
            // Until the application is gone.
            std::thread::spawn(move || {
                while client.call(Call::Issues).is_ok() && Instant::now() < deadline {
                    answered.fetch_add(1, Ordering::SeqCst);
                }
            })
        })
        .collect();
    while answered.load(Ordering::SeqCst) < REQUESTS {
        assert!(app.process.try_wait().unwrap().is_none(), "it has ended");
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let close = ActionParams {
        target: "main".into(),
        action: ActionKind::Close,
        value: None,
    };
    let mut client = client::connect(&directory, None).unwrap();
    client.call(Call::Action(close)).unwrap();
    let status = loop {
        if let Some(status) = app.process.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    };
    assert!(status.success());
    clients
        .into_iter()
        .for_each(|client| client.join().unwrap());
}

/// An empty or relative one would put the sockets into the working directory,
/// where no client from another directory looks.
#[test]
fn a_temporary_directory_without_an_absolute_path_is_refused() {
    let place = tempfile::tempdir().unwrap();
    std::fs::create_dir(place.path().join("relative")).unwrap();
    let on = ("NATIVANE_INSPECT", Path::new("1"));
    for temporary in ["", ".", "relative"] {
        let mut app = start_in(place.path(), &[on, ("TMPDIR", Path::new(temporary))]);
        assert_eq!(app.says, "", "{temporary:?}");
        assert!(!app.process.wait().unwrap().success());
        let entries = std::fs::read_dir(place.path()).unwrap();
        assert_eq!(entries.count(), 1);
        let entries = std::fs::read_dir(place.path().join("relative")).unwrap();
        assert_eq!(entries.count(), 0);
    }
}
