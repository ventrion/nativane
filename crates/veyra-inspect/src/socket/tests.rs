//! The transport with real sockets and directories. The clients run in
//! threads, the application on the thread of the test.

use std::fs::{self, Permissions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value as Json;
use tempfile::TempDir;
use veyra_core::{Application, EventKind, MAX_DEPTH, NodeId, PropertyId, WidgetKind};
use veyra_headless::Headless;

use super::{Server, StartError};
use crate::protocol::{ActionKind, ActionParams, ActionResult, Call, Id, Tree, Version, codes};
use crate::protocol::{Outcome, Request};
use crate::socket::client::{self, Client, ClientError};
use crate::socket::directory::{Directory, DirectoryError};
use crate::socket::limits::{MAX_CONNECTIONS, MAX_REQUEST_BYTES};
use crate::socket::{Line, Lines};

const PATIENCE: Duration = Duration::from_secs(20);

struct Ui {
    app: Application,
    headless: Headless,
    column: NodeId,
    parent: TempDir,
    server: Option<Server>,
}

impl Ui {
    /// A window "main" that is served in a directory of its own.
    fn new() -> Ui {
        let (app, headless) = veyra_headless::application().unwrap();
        let window = app.create(WidgetKind::Window).unwrap();
        app.set(window, PropertyId::Id, "main").unwrap();
        app.set(window, PropertyId::Title, "Main").unwrap();
        let column = app.create(WidgetKind::Column).unwrap();
        app.append(window, column).unwrap();
        let parent = tempfile::tempdir().unwrap();
        let server = Server::open(&app, &parent.path().join("veyra")).unwrap();
        Ui {
            app,
            headless,
            column,
            parent,
            server: Some(server),
        }
    }

    fn directory(&self) -> PathBuf {
        self.parent.path().join("veyra")
    }

    /// Runs the application until `client` is done and has closed it.
    fn run(&mut self, client: impl FnOnce(PathBuf) + Send + 'static) {
        let directory = self.directory();
        let poster = self.app.poster();
        let window = self.app.roots()[0];
        let client = std::thread::spawn(move || {
            // Also if the client panics.
            let _close = CloseLater(poster, window);
            client(directory);
        });
        self.headless.run_until_finished().unwrap();
        self.server = None;
        client.join().unwrap();
    }
}

struct CloseLater(veyra_core::Poster, NodeId);

impl Drop for CloseLater {
    fn drop(&mut self) {
        let window = self.1;
        let _ = self.0.post(move |app| {
            let _ = app.close(window);
        });
    }
}

fn act(target: &str, action: ActionKind) -> Call {
    Call::Action(ActionParams {
        target: target.into(),
        action,
        value: None,
    })
}

fn connect(directory: &Path) -> Client {
    client::connect(directory, None).unwrap()
}

/// The stream of a client that does not keep to the protocol.
fn raw(directory: &Path) -> Lines {
    let path = directory.join(format!("{}.sock", std::process::id()));
    Lines::new(UnixStream::connect(path).unwrap())
}

fn response(lines: &mut Lines) -> Json {
    let Line::Message(line) = lines.read(usize::MAX, Instant::now() + PATIENCE).unwrap() else {
        panic!("no response");
    };
    serde_json::from_slice(&line).unwrap()
}

const TREE: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tree\"}\n";

#[test]
fn a_client_gets_the_answer_to_the_action_that_ends_the_application() {
    let mut ui = Ui::new();
    let directory = ui.directory();
    let socket = ui.server.as_ref().unwrap().path();
    let mode = |path: &Path| fs::metadata(path).unwrap().mode() & 0o777;
    assert_eq!(mode(&directory), 0o700);
    assert_eq!(mode(&socket), 0o600);
    // The same process cannot take its own place.
    let again = Server::open(&ui.app, &directory);
    let in_use = |error| matches!(error, StartError::Socket(DirectoryError::InUse(_)));
    assert!(again.is_err_and(in_use));
    assert!(socket.exists());

    ui.run(|directory| {
        let mut client = connect(&directory);
        assert_eq!(client.pid(), std::process::id());
        let tree: Tree = client.call(Call::Tree).unwrap().read().unwrap();
        assert_eq!(tree.roots[0].id, "main");
        let refused = client.call(act("nothing", ActionKind::Click)).unwrap_err();
        let code = |error| match error {
            ClientError::Refused(error) => error.code,
            other => panic!("{other}"),
        };
        assert_eq!(code(refused), codes::TARGET_NOT_FOUND);
        let closed = client.call(act("main", ActionKind::Close)).unwrap();
        assert_eq!(closed.json(), r#"{"node":null}"#);
        let closed: ActionResult = closed.read().unwrap();
        assert!(closed.node.is_none());
    });
    assert!(!socket.exists());
    let gone = client::connect(&directory, None);
    assert!(matches!(gone, Err(ClientError::NoApplication { .. })));
}

#[test]
fn the_deepest_tree_reaches_the_client() {
    let mut ui = Ui::new();
    let mut parent = ui.column;
    for _ in 2..MAX_DEPTH {
        let child = ui.app.create(WidgetKind::Column).unwrap();
        ui.app.append(parent, child).unwrap();
        parent = child;
    }
    ui.app
        .set(
            parent,
            PropertyId::Padding,
            veyra_core::Insets::uniform(1.0).unwrap(),
        )
        .unwrap();
    ui.run(|directory| {
        let tree: Tree = connect(&directory)
            .call(Call::Tree)
            .unwrap()
            .read()
            .unwrap();
        let first = |node: &crate::protocol::Node| node.children.first().cloned();
        let levels = std::iter::successors(first(&tree.roots[0]), first).count() + 1;
        assert_eq!(levels, MAX_DEPTH);
    });
}

#[test]
fn a_bad_message_gets_an_error_and_the_connection_goes_on() {
    let mut ui = Ui::new();
    ui.run(|directory| {
        let too_long = vec![b'x'; MAX_REQUEST_BYTES + 1];
        let deep = vec![b'['; MAX_REQUEST_BYTES];
        // Close enough to the limit to be read, and refused as no JSON.
        let long = vec![b'x'; MAX_REQUEST_BYTES];
        let mut lines = raw(&directory);
        for (message, code) in [
            (&b"hello"[..], codes::PARSE_ERROR),
            (b"\xff\x00\xfe", codes::PARSE_ERROR),
            (b"{\"jsonrpc\":\"2.0\",\"id\":7,", codes::PARSE_ERROR),
            (b"[1, 2]", codes::INVALID_REQUEST),
            (&deep, codes::PARSE_ERROR),
            (&long, codes::PARSE_ERROR),
            (&too_long, codes::MESSAGE_TOO_LONG),
            (
                &[&too_long[..], &too_long, &too_long].concat(),
                codes::MESSAGE_TOO_LONG,
            ),
        ] {
            lines.stream.write_all(message).unwrap();
            lines.stream.write_all(b"\n\r\n\n").unwrap();
            assert_eq!(response(&mut lines)["error"]["code"], code);
            lines.stream.write_all(TREE).unwrap();
            let answer = response(&mut lines);
            assert_eq!((&answer["id"], &answer["error"]), (&7.into(), &Json::Null));
        }
        // Two at once, and half of a third before the end.
        lines
            .stream
            .write_all(&[TREE, TREE, &TREE[..9]].concat())
            .unwrap();
        lines.stream.shutdown(std::net::Shutdown::Write).unwrap();
        assert_eq!(response(&mut lines)["id"], 7);
        assert_eq!(response(&mut lines)["id"], 7);
        assert_eq!(response(&mut lines)["error"]["code"], codes::PARSE_ERROR);
        let end = lines.read(100, Instant::now() + PATIENCE);
        assert!(matches!(end, Ok(Line::End)));
    });
}

#[test]
fn clients_that_do_not_send_or_read_do_not_hold_up_others() {
    let mut ui = Ui::new();
    // So that a few answers fill the buffer of a socket.
    let text = "x".repeat(100_000);
    let label = ui.app.create(WidgetKind::Label).unwrap();
    ui.app.set(label, PropertyId::Text, text).unwrap();
    ui.app.append(ui.column, label).unwrap();
    ui.run(|directory| {
        let mut deaf = raw(&directory);
        for _ in 0..100 {
            deaf.stream.write_all(TREE).unwrap();
        }
        // One place is for the client that works.
        let mut silent: Vec<Lines> = (2..MAX_CONNECTIONS).map(|_| raw(&directory)).collect();
        for lines in &mut silent {
            lines.stream.write_all(b"{\"jsonrpc\"").unwrap();
        }
        let mut client = connect(&directory);
        for _ in 0..20 {
            client.call(act("main", ActionKind::Focus)).unwrap_err();
            client.call(Call::Issues).unwrap();
        }

        let mut late = raw(&directory);
        let code = &response(&mut late)["error"]["code"];
        assert_eq!(*code, codes::TOO_MANY_CONNECTIONS);
        let refused = connect(&directory).call(Call::Tree).unwrap_err();
        assert!(matches!(refused, ClientError::Refused(error)
            if error.code == codes::TOO_MANY_CONNECTIONS));
        // Whoever leaves makes room, as soon as its thread has noticed.
        drop(silent);
        let deadline = Instant::now() + PATIENCE;
        while connect(&directory).call(Call::Issues).is_err() {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
    });
}

#[test]
fn a_connection_ends_at_its_deadline_however_busy_it_is() {
    let soon = || Instant::now() + Duration::from_millis(50);
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    let writer = std::thread::spawn(move || while theirs.write_all(b"x").is_ok() {});
    let mut lines = Lines::new(ours);
    let read = lines.read(usize::MAX, soon());
    let is_late = |error: &std::io::Error| {
        matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
    };
    assert!(read.is_err_and(|error| is_late(&error)));
    drop(lines);
    writer.join().unwrap();

    let (ours, mut theirs) = UnixStream::pair().unwrap();
    let reader = std::thread::spawn(move || while theirs.read(&mut [0; 1]).is_ok_and(|n| n > 0) {});
    let mut lines = Lines::new(ours);
    let written = lines.write(&"x".repeat(50_000_000), soon());
    assert!(is_late(&written.unwrap_err()));
    drop(lines);
    reader.join().unwrap();
}

#[test]
fn a_request_that_timed_out_is_not_carried_out_later() {
    let ui = Ui::new();
    let button = ui.app.create(WidgetKind::Button).unwrap();
    ui.app.set(button, PropertyId::Id, "button").unwrap();
    ui.app.append(ui.column, button).unwrap();
    let clicked = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = std::rc::Rc::clone(&clicked);
    ui.app
        .set_handler(button, EventKind::Click, move |_| {
            count.set(count.get() + 1)
        })
        .unwrap();
    let shared = std::sync::Arc::clone(&ui.server.as_ref().unwrap().shared);
    let ask = |patience| {
        let shared = std::sync::Arc::clone(&shared);
        let request = Request {
            jsonrpc: Version::V2,
            id: Id::String("a".into()),
            call: act("button", ActionKind::Click),
        };
        std::thread::spawn(move || shared.ask(request, patience).0)
    };
    // Nobody runs the turns of the application in the meantime.
    let response = ask(Duration::from_millis(1)).join().unwrap();
    assert!(matches!(response.outcome, Outcome::Error(error) if error.code == codes::TIMED_OUT));
    ui.headless.run().unwrap();
    assert_eq!(clicked.get(), 0);

    let answer = ask(PATIENCE);
    while !answer.is_finished() {
        ui.headless.run().unwrap();
        std::thread::yield_now();
    }
    assert!(matches!(answer.join().unwrap().outcome, Outcome::Result(_)));
    assert_eq!(clicked.get(), 1);
}

#[test]
fn a_directory_that_others_could_use_is_refused() {
    let parent = tempfile::tempdir().unwrap();
    let at = |name: &str| parent.path().join(name);
    let set_mode = |path: &Path, mode| {
        fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
    };
    assert!(Directory::open(&at("missing")).unwrap().is_none());
    assert!(Directory::open(&at("missing/veyra")).unwrap().is_none());

    for (mode, is_safe) in [
        (0o700, true),
        (0o710, false),
        (0o701, false),
        (0o720, false),
        (0o704, false),
        (0o755, false),
        (0o777, false),
    ] {
        let path = at("mode");
        let _ = fs::create_dir(&path);
        set_mode(&path, mode);
        match Directory::open(&path) {
            Ok(directory) => assert!(is_safe && directory.is_some()),
            Err(DirectoryError::Accessible { mode: found, .. }) => {
                assert!(!is_safe);
                assert_eq!(found, mode);
            }
            Err(error) => panic!("{error}"),
        }
    }

    fs::create_dir(at("real")).unwrap();
    set_mode(&at("real"), 0o700);
    symlink(at("real"), at("link")).unwrap();
    symlink(at("nowhere"), at("dangling")).unwrap();
    fs::write(at("file"), "").unwrap();
    let ui = Ui::new();
    for name in ["link", "dangling", "file"] {
        let opened = Directory::open(&at(name));
        assert!(matches!(opened, Err(DirectoryError::NoDirectory(_))));
        // An application refuses it as well, and repairs nothing.
        assert!(Server::open(&ui.app, &at(name)).is_err());
    }
    assert!(!at("nowhere").exists());
    assert_eq!(fs::read_dir(at("real")).unwrap().count(), 0);

    // One of root's, unless the tests run as root.
    if !rustix::process::geteuid().is_root() {
        let opened = Directory::open(Path::new("/usr"));
        assert!(matches!(
            opened,
            Err(DirectoryError::ForeignOwner { owner: 0, .. })
        ));
    }

    // Where others can rename a directory, only the sticky bit helps.
    fs::create_dir(at("shared")).unwrap();
    let path = at("shared/veyra");
    for (mode, is_safe) in [
        (0o777, false),
        (0o770, false),
        (0o1777, true),
        (0o755, true),
    ] {
        set_mode(&at("shared"), mode);
        match Server::open(&ui.app, &path) {
            Ok(server) => {
                assert!(is_safe);
                drop(server);
                fs::remove_dir(&path).unwrap();
            }
            Err(StartError::Socket(DirectoryError::UnsafeParent(_))) => {
                assert!(!is_safe);
                assert!(!path.exists());
            }
            Err(error) => panic!("{error:?}"),
        }
    }
}

/// The number of a process that has ended.
fn dead_process() -> u32 {
    let mut child = Command::new("true").spawn().unwrap();
    child.wait().unwrap();
    child.id()
}

#[test]
fn only_sockets_of_dead_processes_are_removed() {
    let parent = tempfile::tempdir().unwrap();
    let directory = parent.path().join("veyra");
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, Permissions::from_mode(0o700)).unwrap();
    let path = |pid: u32| directory.join(format!("{pid}.sock"));
    let [dead, answering] = [dead_process(), dead_process()];
    let leave = |path: &Path| drop(UnixListener::bind(path).unwrap());
    // Such as a process in another container, whose number means nothing here.
    let listener = UnixListener::bind(path(answering)).unwrap();
    // The number is in use again, by a process that is no application, and by
    // the one that starts.
    leave(&path(std::os::unix::process::parent_id()));
    leave(&path(std::process::id()));
    let own = fs::metadata(path(std::process::id())).unwrap().ino();
    let others = [directory.join("007.sock"), directory.join("notes.sock")];
    others.iter().for_each(|path| leave(path));
    fs::write(path(dead_process()), "no socket").unwrap();

    leave(&path(dead));
    let client = client::connect(&directory, None).unwrap();
    assert!(!path(dead).exists());
    assert_eq!(client.pid(), answering);

    leave(&path(dead));
    let (app, _headless) = veyra_headless::application().unwrap();
    let server = Server::open(&app, &directory).unwrap();
    assert!(!path(dead).exists());
    assert!(path(answering).exists());
    assert!(others.iter().all(|path| path.exists()));
    assert_ne!(fs::metadata(server.path()).unwrap().ino(), own);
    drop(listener);

    // The end removes only the own socket, not one in its place.
    fs::remove_file(server.path()).unwrap();
    leave(&server.path());
    let replaced = server.path();
    drop(server);
    assert!(replaced.exists());
}

#[test]
fn with_several_applications_the_client_has_to_choose() {
    let mut ui = Ui::new();
    let path = ui.directory().join(format!("{}.sock", dead_process()));
    let other = UnixListener::bind(&path).unwrap();
    // Answers nobody, but does not let them wait either.
    std::thread::spawn(move || while other.accept().is_ok() {});
    ui.run(|directory| {
        let Err(ClientError::Several(apps)) = client::connect(&directory, None) else {
            panic!("chose one");
        };
        assert_eq!(apps.len(), 2);
        let own = apps.iter().find(|app| app.answers).unwrap();
        assert_eq!(own.pid, std::process::id());
        assert_eq!(own.titles, ["Main"]);
        assert!(own.name.as_ref().unwrap().starts_with("veyra_inspect"));
        assert!(client::connect(&directory, Some(own.pid)).is_ok());
        let missing = client::connect(&directory, Some(1));
        assert!(matches!(
            missing,
            Err(ClientError::NoApplication { pid: Some(1), .. })
        ));
    });
}

#[test]
fn a_broken_application_cannot_break_the_client() {
    let parent = tempfile::tempdir().unwrap();
    let directory = parent.path().join("veyra");
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, Permissions::from_mode(0o700)).unwrap();
    let path = directory.join(format!("{}.sock", dead_process()));
    let listener = UnixListener::bind(&path).unwrap();
    let deep = format!(
        r#"{{"id":1,"result":{}{}}}"#,
        "[".repeat(1_000_000),
        "]".repeat(1_000_000)
    );
    let answers = [
        "nonsense".to_string(),
        r#"{"id":2,"result":{}}"#.into(),
        r#"{"id":1}"#.into(),
        r#"{"id":1,"result":{"node":5}}"#.into(),
        deep,
        String::new(),
    ];
    let count = answers.len();
    let server = std::thread::spawn(move || {
        for answer in answers {
            // A client first looks whether anyone listens.
            let mut lines = loop {
                let mut lines = Lines::new(listener.accept().unwrap().0);
                let request = lines.read(1000, Instant::now() + PATIENCE);
                if matches!(request, Ok(Line::Message(_))) {
                    break lines;
                }
            };
            if !answer.is_empty() {
                let _ = lines.write(&answer, Instant::now() + PATIENCE);
            }
        }
    });
    for _ in 0..count {
        let reply = connect(&directory).call(Call::Tree);
        let result = reply.and_then(|reply| reply.read::<ActionResult>());
        assert!(matches!(
            result,
            Err(ClientError::Response(_) | ClientError::Connection(_))
        ));
    }
    server.join().unwrap();
}
