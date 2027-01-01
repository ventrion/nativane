//! The transport with real sockets and directories. The clients run in
//! threads, the application on the thread of the test.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::Shutdown;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Barrier, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nativane_core::{
    Application, EventKind, MAX_DEPTH, NodeId, POST_BUDGET, PropertyId, WidgetKind,
};
use nativane_headless::Headless;
use serde_json::Value as Json;
use tempfile::TempDir;

use super::{
    Connection, Reply, Sending, Server, Shared, StartError, Work, carry_out, has_left, lock,
};
use crate::limits::{DRAWING_TIMEOUT, MAX_CONNECTIONS, MAX_REQUEST_BYTES, SETTLING_TIMEOUT};
use crate::protocol::{ActionKind, ActionParams, ActionResult, Call, Id, Tree, Version, codes};
use crate::protocol::{Outcome, Request, Response};
use crate::socket::client::{self, Client, ClientError};
use crate::socket::directory::{Directory, DirectoryError, Socket};
use crate::socket::system::{UnixListener, UnixStream, rights};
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
        let (app, headless) = nativane_headless::application().unwrap();
        let window = app.create(WidgetKind::Window).unwrap();
        app.set(window, PropertyId::Id, "main").unwrap();
        app.set(window, PropertyId::Title, "Main").unwrap();
        let column = app.create(WidgetKind::Column).unwrap();
        app.append(window, column).unwrap();
        let parent = tempfile::tempdir().unwrap();
        let server = Server::open(&app, &parent.path().join("nativane")).unwrap();
        Ui {
            app,
            headless,
            column,
            parent,
            server: Some(server),
        }
    }

    fn directory(&self) -> PathBuf {
        self.parent.path().join("nativane")
    }

    fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.server.as_ref().unwrap().shared)
    }

    /// Adds the button "button", which counts its clicks.
    fn button(&self) -> Rc<std::cell::Cell<usize>> {
        let button = self.app.create(WidgetKind::Button).unwrap();
        self.app.set(button, PropertyId::Id, "button").unwrap();
        self.app.append(self.column, button).unwrap();
        let clicked = Rc::new(std::cell::Cell::new(0));
        let count = Rc::clone(&clicked);
        let handler = move |_: &_| count.set(count.get() + 1);
        self.app
            .set_handler(button, EventKind::Click, handler)
            .unwrap();
        self.headless.run().unwrap();
        clicked
    }

    /// A client asks to click the button.
    fn click(&self, patience: Duration) -> JoinHandle<Response> {
        let shared = self.shared();
        let work = requested(act("button", ActionKind::Click));
        std::thread::spawn(move || {
            shared
                .ask(Id::String("a".into()), None, work, patience, PATIENCE)
                .0
        })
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

/// What a connection has the UI thread do for a request with the id "a".
fn requested(call: Call) -> impl FnOnce(Reply) -> Work + Send {
    requested_with(call, PATIENCE)
}

/// The same with another limit for the application to settle.
fn requested_with(call: Call, settling_patience: Duration) -> impl FnOnce(Reply) -> Work + Send {
    let request = Request {
        jsonrpc: Version::V2,
        id: Id::String("a".into()),
        call,
    };
    move |reply| Box::new(carry_out(request, settling_patience, reply))
}

fn panics(message: impl std::fmt::Debug + Send + 'static) -> impl FnOnce(Reply) -> Work + Send {
    move |reply| {
        Box::new(move |_, _| {
            let _held = &reply;
            panic!("{message:?}")
        })
    }
}

struct CloseLater(nativane_core::Poster, NodeId);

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
    let path = own(directory).join(format!("{}.sock", std::process::id()));
    Lines::new(UnixStream::connect(path).unwrap())
}

fn response(lines: &mut Lines) -> Json {
    let Line::Message(line) = lines.read(usize::MAX, Instant::now() + PATIENCE).unwrap() else {
        panic!("no response");
    };
    serde_json::from_slice(&line).unwrap()
}

/// The code of the error, if it is one.
fn code(response: &Response) -> Option<i32> {
    match &response.outcome {
        Outcome::Error(error) => Some(error.code),
        Outcome::Result(_) => None,
    }
}

/// The directory for applications with the rights of the tests, which is another
/// one on Windows if an administrator runs them. Creates it if needed.
fn own(directory: &Path) -> PathBuf {
    let directory = Directory::own(directory).unwrap();
    directory.place.path().into()
}

/// Creates a directory that is closed to others, as an application does.
fn create_private(path: &Path) {
    fs::create_dir(path).unwrap();
    #[cfg(unix)]
    set_mode(path, 0o700);
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn wait_until(mut is_met: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !is_met() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
}

const TREE: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tree\"}\n";

#[test]
fn a_client_gets_the_answer_to_the_action_that_ends_the_application() {
    let mut ui = Ui::new();
    let directory = ui.directory();
    let socket = ui.server.as_ref().unwrap().path();
    #[cfg(unix)]
    {
        let mode = |path: &Path| fs::metadata(path).unwrap().mode() & 0o777;
        assert_eq!(mode(&directory), 0o700);
        assert_eq!(mode(&socket), 0o600);
    }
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
            nativane_core::Insets::uniform(1.0).unwrap(),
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
fn what_the_other_side_has_sent_before_it_went_can_be_read() {
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    theirs.write_all(b"one\ntwo").unwrap();
    drop(theirs);
    let mut lines = Lines::new(ours);
    let deadline = Instant::now() + PATIENCE;
    // Windows throws away what was not read when this side sends more.
    #[cfg(unix)]
    {
        // On macOS a process that another test starts may have a copy of
        // `theirs` for a moment.
        let mut write = || lines.write("to nobody", deadline).err();
        let error = std::iter::repeat_with(&mut write).find_map(|error| error);
        let kind = error.map(|error| error.kind());
        assert_eq!(kind, Some(std::io::ErrorKind::BrokenPipe));
    }
    for expected in ["one", "two"] {
        let line = lines.read(100, deadline);
        assert!(matches!(line, Ok(Line::Message(line)) if line == expected.as_bytes()));
    }
    assert!(matches!(lines.read(100, deadline), Ok(Line::End)));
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
    let clicked = ui.button();
    // Nobody runs the turns of the application in the meantime.
    let response = ui.click(Duration::from_millis(1)).join().unwrap();
    assert_eq!(code(&response), Some(codes::TIMED_OUT));
    ui.headless.run().unwrap();
    assert_eq!(clicked.get(), 0);

    let answer = ui.click(PATIENCE);
    while !answer.is_finished() {
        ui.headless.run().unwrap();
        std::thread::yield_now();
    }
    assert_eq!(code(&answer.join().unwrap()), None);
    assert_eq!(clicked.get(), 1);
}

/// While the UI thread is blocked, a client may send one after the other.
#[test]
fn a_request_that_timed_out_is_freed_at_once() {
    let ui = Ui::new();
    let content = Arc::new(());
    let held = Arc::clone(&content);
    let work = panics(held);
    let patience = Duration::from_millis(1);
    let (response, _) = ui
        .shared()
        .ask(Id::Number(1.into()), None, work, patience, PATIENCE);
    assert_eq!(code(&response), Some(codes::TIMED_OUT));
    assert_eq!(Arc::strong_count(&content), 1);
    ui.headless.run().unwrap();
}

#[test]
fn a_request_that_waits_at_the_end_is_not_carried_out() {
    let mut ui = Ui::new();
    let clicked = ui.button();
    let answer = ui.click(PATIENCE);
    wait_until(|| ui.app.is_turn_requested());
    ui.server = None;
    ui.headless.run().unwrap();
    assert_eq!(clicked.get(), 0);
    let response = answer.join().unwrap();
    assert_eq!(code(&response), Some(codes::APPLICATION_ENDED));
}

/// The process may live on after its loop, so no turn would come.
#[test]
fn a_request_that_waits_at_the_end_is_answered_without_a_turn() {
    let mut ui = Ui::new();
    let clicked = ui.button();
    let answer = ui.click(PATIENCE);
    wait_until(|| ui.app.is_turn_requested());
    ui.server = None;
    let response = answer.join().unwrap();
    assert_eq!(code(&response), Some(codes::APPLICATION_ENDED));
    assert_eq!(clicked.get(), 0);
}

/// The server may live on for a while, and then waits for the answer to be
/// sent.
#[test]
fn a_request_that_waits_is_answered_when_the_application_is_dropped() {
    let ui = Ui::new();
    // So that the next turn that is requested is that of the client.
    ui.headless.run().unwrap();
    let shared = ui.shared();
    let work = panics("carried out");
    let asked = std::thread::spawn(move || {
        shared.ask(Id::Number(1.into()), None, work, PATIENCE, PATIENCE)
    });
    wait_until(|| ui.app.is_turn_requested());
    let Ui {
        app,
        server,
        parent: _parent,
        ..
    } = ui;
    drop(app);
    let (response, sending) = asked.join().unwrap();
    assert_eq!(code(&response), Some(codes::APPLICATION_ENDED));
    assert!(
        sending.is_some(),
        "the end of the server does not wait for it"
    );
    drop(sending);
    drop(server);
}

/// The window is minimized, for example.
#[test]
fn a_request_does_not_wait_for_ever_for_a_window_to_be_drawn() {
    let mut ui = Ui::new();
    ui.headless.draw_later();
    let turns = Rc::new(std::cell::Cell::new(0));
    let count = Rc::clone(&turns);
    ui.app.watch(move |_, _| {
        count.set(count.get() + 1);
        std::ops::ControlFlow::Continue(())
    });
    let shared = ui.shared();
    ui.run(move |_| {
        let limit = Duration::from_millis(50);
        let asked = Instant::now();
        let work = requested(Call::Tree);
        let (response, _sending) = shared.ask(Id::Number(1.into()), None, work, PATIENCE, limit);
        assert!(asked.elapsed() >= limit);
        let answer = serde_json::from_str::<Json>(&response.to_json()).unwrap();
        assert_eq!(answer["result"]["roots"][0]["outdated"], true);
    });
    // The application slept in between.
    assert!(turns.get() < 10, "{turns:?}");
}

#[test]
fn a_request_that_waits_for_a_window_is_answered_at_the_end() {
    for is_server_first in [true, false] {
        let ui = Ui::new();
        ui.headless.draw_later();
        let shared = ui.shared();
        let work = requested(Call::Tree);
        let ask = move || {
            shared
                .ask(Id::Number(1.into()), None, work, PATIENCE, PATIENCE)
                .0
        };
        let asked = std::thread::spawn(ask);
        let window = ui.app.roots()[0];
        wait_until(|| {
            ui.headless.run().unwrap();
            ui.headless.is_drawing_wanted(window)
        });
        let Ui {
            app,
            server,
            parent: _parent,
            ..
        } = ui;
        // Whatever goes first, the other cannot answer any more.
        let kept = if is_server_first {
            drop(server);
            (Some(app), None)
        } else {
            drop(app);
            (None, Some(server))
        };
        let response = asked.join().unwrap();
        assert_eq!(code(&response), Some(codes::APPLICATION_ENDED));
        drop(kept);
    }
}

/// A binding may catch the panic and go on.
#[test]
fn a_request_whose_handling_panics_is_answered() {
    let ui = Ui::new();
    let shared = ui.shared();
    let work = panics("a handler panics");
    let asked = std::thread::spawn(move || {
        shared
            .ask(Id::Number(1.into()), None, work, PATIENCE, PATIENCE)
            .0
    });
    wait_until(|| {
        let run = std::panic::AssertUnwindSafe(|| ui.headless.run());
        std::panic::catch_unwind(run).is_err()
    });
    let response = asked.join().unwrap();
    assert_eq!(code(&response), Some(codes::APPLICATION_ENDED));
}

/// Keeps the application busy for the time of a turn.
fn piece(_: &Application) {
    let start = Instant::now();
    while start.elapsed() < POST_BUDGET {
        std::hint::spin_loop();
    }
}

/// Always leaves more to do.
fn flood(app: &Application) {
    for _ in 0..2 {
        app.poster().post(flood).unwrap();
    }
    piece(app);
}

impl Ui {
    /// Asks from a thread, and returns when the request is in line.
    fn ask(
        &self,
        work: impl FnOnce(Reply) -> Work + Send + 'static,
        patience: Duration,
        drawing_patience: Duration,
    ) -> JoinHandle<Response> {
        let shared = self.shared();
        let id = Id::String("a".into());
        let ask = move || shared.ask(id, None, work, patience, drawing_patience).0;
        let in_line = self.in_line();
        let asked = std::thread::spawn(ask);
        wait_until(|| self.in_line() > in_line);
        asked
    }

    fn in_line(&self) -> usize {
        let shared = self.shared();
        let in_line = lock(&shared.in_line);
        in_line.iter().filter(|s| s.strong_count() > 0).count()
    }
}

/// Also if what the first causes takes the application a while.
#[test]
fn requests_that_wait_take_effect_in_their_order() {
    let ui = Ui::new();
    let (sender, said) = channel();
    for id in ["first", "second"] {
        let button = ui.app.create(WidgetKind::Button).unwrap();
        ui.app.set(button, PropertyId::Id, id).unwrap();
        ui.app.append(ui.column, button).unwrap();
        let (poster, sender) = (ui.app.poster(), sender.clone());
        let handler = move |_: &_| {
            sender.send(id).unwrap();
            for _ in 0..3 {
                let sender = sender.clone();
                let after = move |app: &Application| {
                    piece(app);
                    sender.send("effect").unwrap();
                };
                poster.post(after).unwrap();
            }
        };
        ui.app
            .set_handler(button, EventKind::Click, handler)
            .unwrap();
    }
    ui.headless.run().unwrap();
    for _ in 0..3 {
        ui.app.poster().post(piece).unwrap();
    }
    let clicks = ["first", "second"].map(|id| {
        let work = requested(act(id, ActionKind::Click));
        ui.ask(work, PATIENCE, PATIENCE)
    });
    while !clicks.iter().all(JoinHandle::is_finished) {
        ui.headless.run().unwrap();
        std::thread::yield_now();
    }
    for click in clicks {
        let answer = serde_json::from_str::<Json>(&click.join().unwrap().to_json()).unwrap();
        assert_eq!(answer["result"]["turn_error"], Json::Null);
    }
    let said: Vec<_> = said.try_iter().collect();
    let effects = ["effect"; 3];
    let expected = [&["first"][..], &effects, &["second"], &effects].concat();
    assert_eq!(said, expected);
}

#[test]
fn a_request_does_not_wait_for_ever_for_the_application_to_settle() {
    let ui = Ui::new();
    let clicked = ui.button();
    ui.app.poster().post(flood).unwrap();
    let limit = Duration::from_millis(100);
    let start = Instant::now();
    let work = requested_with(act("button", ActionKind::Click), limit);
    let answer = ui.ask(work, PATIENCE, PATIENCE);
    while !answer.is_finished() {
        ui.app.run_turn().unwrap();
    }
    assert!(start.elapsed() >= limit);
    assert_eq!(clicked.get(), 1);
    let answer = serde_json::from_str::<Json>(&answer.join().unwrap().to_json()).unwrap();
    let message = answer["result"]["turn_error"].as_str().unwrap();
    assert!(message.contains("has not settled"), "{message}");
}

/// The time for the picture is over although another request waits, and so does
/// what is posted.
#[test]
fn a_request_that_waits_for_a_window_does_not_wait_for_the_next_request() {
    let ui = Ui::new();
    ui.headless.draw_later();
    ui.app.poster().post(flood).unwrap();
    let tree = requested_with(Call::Tree, Duration::ZERO);
    let first = ui.ask(tree, PATIENCE, Duration::from_millis(50));
    let second = ui.ask(requested(Call::Tree), PATIENCE, PATIENCE);
    while !first.is_finished() {
        ui.app.run_turn().unwrap();
    }
    assert!(!second.is_finished());
    let answer = serde_json::from_str::<Json>(&first.join().unwrap().to_json()).unwrap();
    assert_eq!(answer["result"]["roots"][0]["outdated"], true);
    drop(ui);
    assert_eq!(
        code(&second.join().unwrap()),
        Some(codes::APPLICATION_ENDED)
    );
}

#[test]
fn a_request_that_waits_for_the_application_to_settle_is_always_answered() {
    let begun = || {
        let ui = Ui::new();
        ui.button();
        ui.app.poster().post(flood).unwrap();
        ui
    };
    let click = || requested(act("button", ActionKind::Click));
    // The server ends first, or the application.
    for is_server_first in [true, false] {
        let mut ui = begun();
        let answer = ui.ask(click(), PATIENCE, PATIENCE);
        for _ in 0..3 {
            ui.app.run_turn().unwrap();
        }
        assert!(!answer.is_finished());
        let kept = if is_server_first {
            ui.server = None;
            (Some(ui.app), None)
        } else {
            drop(ui.app);
            (None, ui.server)
        };
        let response = answer.join().unwrap();
        assert_eq!(code(&response), Some(codes::APPLICATION_ENDED));
        drop(kept);
    }
    // The client gives up, and the request goes on.
    let ui = begun();
    let answer = ui.ask(click(), Duration::from_millis(50), PATIENCE);
    while !answer.is_finished() {
        ui.app.run_turn().unwrap();
    }
    let response = answer.join().unwrap();
    assert_eq!(code(&response), Some(codes::TIMED_OUT));
    assert!(response.to_json().contains("may take effect later"));
    assert_eq!(ui.in_line(), 1);
}

/// Posts itself again in every turn until it is told to stop.
fn restless(app: &Application, stop: Arc<AtomicBool>) {
    if !stop.load(Ordering::SeqCst) {
        let next = move |app: &Application| restless(app, stop);
        app.poster().post(next).unwrap();
    }
}

fn keep_busy(app: &Application) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    restless(app, Arc::clone(&stop));
    stop
}

const CLICK: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"action\",\
    \"params\":{\"target\":\"button\",\"action\":\"click\"}}\n";

impl Ui {
    /// A client that sends a click, and returns when it is in line.
    fn send_click(&self) -> Lines {
        let in_line = self.in_line();
        let mut client = raw(&self.directory());
        client.stream.write_all(CLICK).unwrap();
        wait_until(|| self.in_line() > in_line);
        client
    }

    /// Whether the system tells that the client of a request in line has left.
    fn has_somebody_left(&self) -> bool {
        let shared = self.shared();
        let in_line = lock(&shared.in_line);
        in_line.iter().filter_map(Weak::upgrade).any(|slot| {
            let request = lock(&slot);
            let client = request.as_ref().and_then(|r| r.client.as_ref());
            client.is_some_and(has_left)
        })
    }

    /// Far fewer turns than the application may take to settle for a request.
    fn run_some_turns(&self) {
        for _ in 0..20 {
            self.app.run_turn().unwrap();
        }
    }
}

/// And so holds up none of those that came later.
#[test]
#[cfg_attr(windows, ignore = "Windows does not tell that a client has left")]
fn a_request_whose_client_has_left_is_dropped_without_its_action() {
    let ui = Ui::new();
    let clicked = ui.button();
    keep_busy(&ui.app);
    let clients: Vec<_> = (0..7).map(|_| ui.send_click()).collect();
    ui.run_some_turns();
    assert_eq!(ui.in_line(), 7);
    drop(clients);
    // On macOS a few milliseconds may pass before the system tells.
    wait_until(|| {
        ui.app.run_turn().unwrap();
        ui.in_line() == 0
    });
    assert_eq!(clicked.get(), 0);
}

/// It has waited for the application as much as the one before it.
#[test]
#[cfg_attr(windows, ignore = "Windows does not tell that a client has left")]
fn a_request_that_waited_behind_another_is_dropped_if_its_client_has_left() {
    let ui = Ui::new();
    let clicked = ui.button();
    let stop = keep_busy(&ui.app);
    let mut staying = ui.send_click();
    ui.run_some_turns();
    let leaving = ui.send_click();
    ui.run_some_turns();
    drop(leaving);
    wait_until(|| ui.has_somebody_left());
    stop.store(true, Ordering::SeqCst);
    wait_until(|| {
        ui.app.run_turn().unwrap();
        ui.in_line() == 0
    });
    assert!(response(&mut staying)["result"].is_object());
    assert_eq!(clicked.get(), 1);
}

/// As `nc` does at the end of its input.
#[test]
fn a_client_that_only_stops_sending_is_still_answered() {
    let ui = Ui::new();
    let clicked = ui.button();
    let stop = keep_busy(&ui.app);
    let mut client = ui.send_click();
    client.stream.shutdown(Shutdown::Write).unwrap();
    ui.run_some_turns();
    assert_eq!(ui.in_line(), 1);
    stop.store(true, Ordering::SeqCst);
    wait_until(|| {
        ui.app.run_turn().unwrap();
        ui.in_line() == 0
    });
    assert!(response(&mut client)["result"].is_object());
    assert_eq!(clicked.get(), 1);
}

#[test]
fn the_loop_gets_the_errors_of_the_pending_turn_and_of_the_action() {
    let ui = Ui::new();
    ui.button();
    let button = ui.app.children(ui.column).unwrap()[0];
    let input = ui.app.create(WidgetKind::TextInput).unwrap();
    ui.app.append(ui.column, input).unwrap();
    ui.headless.run().unwrap();
    let app = ui.app.clone();
    ui.app
        .set_handler(button, EventKind::Click, move |_| {
            app.set(input, PropertyId::Value, "after").unwrap();
        })
        .unwrap();
    ui.headless.send_echoes(true);

    let answer = ui.click(PATIENCE);
    wait_until(|| ui.app.is_turn_requested());
    // Posted in the turn that the request follows, so that it is pending when
    // the request is carried out.
    let pending = move |app: &Application| {
        app.set(input, PropertyId::Value, "pending").unwrap();
    };
    let first = move |app: &Application| app.poster().post(pending).unwrap();
    ui.app.poster().post(first).unwrap();
    let mut errors = Vec::new();
    while !answer.is_finished() || ui.app.is_turn_requested() {
        errors.extend(ui.headless.run().err().map(|error| format!("{error:?}")));
        std::thread::yield_now();
    }
    assert_eq!(code(&answer.join().unwrap()), None);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].contains("\"pending\""), "{errors:?}");
    assert!(errors[1].contains("\"after\""), "{errors:?}");
}

#[test]
fn the_end_waits_for_the_answers_that_are_given() {
    let mut ui = Ui::new();
    let shared = ui.shared();
    let sending = Sending::new(ui.shared());
    let (sender, has_ended) = channel();
    let writer = std::thread::spawn(move || {
        wait_until(|| shared.ended.load(Ordering::SeqCst));
        // Much less than the application would wait.
        let ended = has_ended.recv_timeout(Duration::from_millis(50));
        drop(sending);
        ended
    });
    ui.server = None;
    // Fails if the other side is gone already, as it should be.
    let _ = sender.send(());
    assert_eq!(writer.join().unwrap(), Err(RecvTimeoutError::Timeout));
}

#[test]
fn a_client_that_takes_too_long_to_send_is_disconnected() {
    let ui = Ui::new();
    let shared = ui.shared();
    shared.connections.fetch_add(1, Ordering::SeqCst);
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    theirs.write_all(&TREE[..9]).unwrap();
    let connection = Connection(shared);
    let serve = move || connection.serve(ours, Duration::from_millis(1));
    let server = std::thread::spawn(serve);
    let end = Lines::new(theirs).read(100, Instant::now() + PATIENCE);
    // The time may be over before the other side has read anything. Then the system
    // resets the connection, as it does with whatever is closed unread.
    let is_reset = |error: &std::io::Error| error.kind() == ErrorKind::ConnectionReset;
    assert!(matches!(end, Ok(Line::End)) || end.is_err_and(|error| is_reset(&error)));
    // It is up to the client, so nobody else is told.
    server.join().unwrap().unwrap();
}

#[test]
fn a_client_that_leaves_before_its_answer_is_no_failure() {
    let ui = Ui::new();
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    theirs.write_all(b"no request\n").unwrap();
    drop(theirs);
    let shared = ui.shared();
    shared.connections.fetch_add(1, Ordering::SeqCst);
    Connection(shared).serve(ours, PATIENCE).unwrap();
}

/// Something that is no connection stands for one that the system has broken.
#[test]
#[cfg(unix)]
fn a_connection_that_fails_on_this_side_says_why() {
    let ui = Ui::new();
    let broken = std::os::fd::OwnedFd::from(fs::File::open("/dev/null").unwrap());
    let shared = ui.shared();
    shared.connections.fetch_add(1, Ordering::SeqCst);
    let error = Connection(shared).serve(broken.into(), PATIENCE);
    let expected = rustix::io::Errno::NOTSOCK.raw_os_error();
    assert_eq!(error.unwrap_err().raw_os_error(), Some(expected));
}

#[test]
fn the_end_does_not_need_the_socket_file() {
    let mut ui = Ui::new();
    let shared: Weak<Shared> = Arc::downgrade(&ui.shared());
    let path = ui.server.as_ref().unwrap().path();
    fs::remove_file(path).unwrap();
    // Windows keeps the directory for as long as somebody has opened it.
    #[cfg(unix)]
    fs::remove_dir_all(ui.directory()).unwrap();
    ui.server = None;
    // The thread that accepts connections has it, and the listener.
    wait_until(|| shared.strong_count() == 0);
}

/// A fork has a copy of the server, but another process number. Here the
/// server gets another number instead, because a fork needs unsafe code.
/// Windows has no forks.
#[test]
#[cfg(unix)]
fn the_end_of_a_fork_leaves_the_application_alone() {
    let mut ui = Ui::new();
    let mut server = ui.server.take().unwrap();
    // The application still has its own.
    let end = server.end.try_clone().unwrap();
    let path = server.path();
    server.socket.pid = dead_process();
    fs::rename(path, server.path()).unwrap();
    let path = server.path();
    drop(server);
    let mut lines = Lines::new(UnixStream::connect(&path).unwrap());
    lines.stream.write_all(b"hello\n").unwrap();
    assert_eq!(response(&mut lines)["error"]["code"], codes::PARSE_ERROR);
    drop(end);
}

/// Only another user could show that these are asked.
#[test]
#[cfg(unix)]
fn only_the_own_user_and_root_are_trusted() {
    use crate::socket::system::{is_same_user, is_trusted};

    let own = rustix::process::geteuid().as_raw();
    assert!(is_same_user(own) && is_trusted(own) && is_trusted(0));
    for other in [own + 1, own + 1000, u32::MAX] {
        assert!(!is_same_user(other) && !is_trusted(other));
    }
}

#[test]
fn a_directory_that_is_not_there_or_none_is_told() {
    let parent = tempfile::tempdir().unwrap();
    let at = |name: &str| parent.path().join(name);
    for name in ["", "nativane", "./nativane"] {
        let relative = Directory::open(Path::new(name));
        assert!(matches!(relative, Err(DirectoryError::Relative(_))));
    }
    assert!(Directory::open(&at("missing")).unwrap().is_none());
    assert!(Directory::open(&at("missing/nativane")).unwrap().is_none());
    fs::write(at("file"), "").unwrap();
    let opened = Directory::open(&at("file"));
    assert!(matches!(opened, Err(DirectoryError::NoDirectory(_))));
    let ui = Ui::new();
    fs::write(rights().unwrap().directory(&at("file")), "").unwrap();
    assert!(Server::open(&ui.app, &at("file")).is_err());
}

/// How it is on Windows is in `windows/tests.rs`.
#[test]
#[cfg(unix)]
fn a_directory_that_others_could_use_is_refused() {
    let parent = tempfile::tempdir().unwrap();
    let at = |name: &str| parent.path().join(name);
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
            Err(DirectoryError::Accessible { access, .. }) => {
                assert!(!is_safe);
                assert_eq!(access, format!("mode {mode:o}"));
            }
            Err(error) => panic!("{error}"),
        }
    }

    fs::create_dir(at("real")).unwrap();
    set_mode(&at("real"), 0o700);
    symlink(at("real"), at("link")).unwrap();
    symlink(at("nowhere"), at("dangling")).unwrap();
    let ui = Ui::new();
    for name in ["link", "dangling"] {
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
            Err(DirectoryError::ForeignOwner { owner, .. }) if owner == "0"
        ));
    }

    // Where others can rename a directory, only the sticky bit helps.
    fs::create_dir(at("shared")).unwrap();
    let path = at("shared/nativane");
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
    let mut command = Command::new(if cfg!(windows) { "cmd" } else { "true" });
    if cfg!(windows) {
        command.args(["/C", "exit"]);
    }
    let mut child = command.spawn().unwrap();
    child.wait().unwrap();
    let pid = child.id();
    // Windows gives the number to the next process as soon as nobody has a
    // handle to this one.
    #[cfg(windows)]
    std::mem::forget(child);
    pid
}

/// The number of a process that runs and is no application.
fn other_process() -> u32 {
    #[cfg(unix)]
    return std::os::unix::process::parent_id();
    // The system itself.
    #[cfg(windows)]
    return 4;
}

/// Leaves a socket at which nobody listens.
fn leave(path: &Path) {
    drop(UnixListener::bind(path).unwrap());
    // A process that another test is just starting may still have a copy.
    wait_until(|| UnixStream::connect(path).is_err());
}

#[test]
fn only_sockets_of_dead_processes_are_removed() {
    let parent = tempfile::tempdir().unwrap();
    let directory = parent.path().join("nativane");
    let place = own(&directory);
    let path = |pid: u32| place.join(format!("{pid}.sock"));
    let [dead, answering] = [dead_process(), dead_process()];
    // Such as a process in another container, whose number means nothing here.
    let listener = UnixListener::bind(path(answering)).unwrap();
    // The number is in use again, by a process that is no application, and by
    // the one that starts.
    leave(&path(other_process()));
    leave(&path(std::process::id()));
    let own_name = format!("{}.sock", std::process::id());
    let identity = || {
        let directory = Directory::own(&directory).unwrap();
        directory.place.socket(&own_name).unwrap()
    };
    let own = identity();
    // Keeps the inode in use, which some file systems give to the next file.
    #[cfg(unix)]
    fs::hard_link(path(std::process::id()), parent.path().join("own")).unwrap();
    let others = [place.join("007.sock"), place.join("notes.sock")];
    others.iter().for_each(|path| leave(path));
    fs::write(path(dead_process()), "no socket").unwrap();

    leave(&path(dead));
    let client = client::connect(&directory, None).unwrap();
    assert!(!path(dead).exists());
    assert_eq!(client.pid(), answering);

    leave(&path(dead));
    let (app, _headless) = nativane_headless::application().unwrap();
    let server = Server::open(&app, &directory).unwrap();
    assert!(!path(dead).exists());
    assert!(path(answering).exists());
    assert!(path(other_process()).exists());
    assert!(others.iter().all(|path| path.exists()));
    assert_ne!(identity(), own);
    drop(listener);

    // The end removes only the own socket, not one in its place.
    fs::remove_file(server.path()).unwrap();
    leave(&server.path());
    let replaced = server.path();
    drop(server);
    assert!(replaced.exists());
}

#[test]
fn nobody_changes_the_directory_while_another_has_the_lock() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("nativane");
    let dead = own(&path).join(format!("{}.sock", dead_process()));
    leave(&dead);
    let listen = |patience| {
        let directory = Directory::own(&path).unwrap();
        Socket::listen_in(directory, patience)
    };

    let other = Directory::own(&path).unwrap();
    let lock = other.lock(Duration::ZERO).unwrap().unwrap();
    let client = client::connect(&path, None);
    assert!(matches!(client, Err(ClientError::NoApplication { .. })));
    let is_locked = |error| {
        matches!(error, DirectoryError::Io { source, .. }
            if source.kind() == ErrorKind::WouldBlock)
    };
    assert!(listen(Duration::ZERO).is_err_and(is_locked));
    assert!(dead.exists());
    assert_eq!(other.processes().unwrap().len(), 1);

    drop(lock);
    let socket = listen(Duration::ZERO).unwrap();
    assert!(!dead.exists());
    // Nor does the application keep it.
    assert!(listen(Duration::ZERO).is_err_and(|error| matches!(error, DirectoryError::InUse(_))));
    drop(socket);
}

/// On Windows it cannot be: `windows/tests.rs`.
#[test]
#[cfg(unix)]
fn a_directory_that_was_exchanged_after_the_check_is_not_used() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("nativane");
    let create = || create_private(&path);
    create();
    let directory = Directory::open(&path).unwrap().unwrap();
    fs::rename(&path, parent.path().join("moved")).unwrap();
    create();
    assert!(Socket::listen_in(directory, PATIENCE).is_err());
    let socket = path.join(format!("{}.sock", std::process::id()));
    let refused = UnixStream::connect(&socket).unwrap_err();
    assert_eq!(refused.kind(), ErrorKind::ConnectionRefused);
    // Nothing was changed there, so it has the permissions of any new socket.
    let new = parent.path().join("new.sock");
    let _listener = UnixListener::bind(&new).unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().mode();
    assert_eq!(mode(&socket), mode(&new));
}

#[test]
fn with_several_applications_the_client_has_to_choose() {
    let mut ui = Ui::new();
    let path = own(&ui.directory()).join(format!("{}.sock", dead_process()));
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
        let program = std::env::current_exe().unwrap();
        let program = program.file_stem().unwrap().to_str();
        assert_eq!(own.name.as_deref(), program);
        assert!(client::connect(&directory, Some(own.pid)).is_ok());
        let missing = client::connect(&directory, Some(1));
        assert!(matches!(
            missing,
            Err(ClientError::NoApplication { pid: Some(1), .. })
        ));
    });
}

/// A settled application answers at once, and one that is not may take this long.
#[test]
fn an_application_has_as_long_to_introduce_itself_as_an_answer_may_take() {
    assert!(client::INTRODUCTION_TIMEOUT > SETTLING_TIMEOUT + DRAWING_TIMEOUT);
}

/// The connections in which a client asks something, each with its first request read, as
/// a client first looks whether anyone listens, and leaves.
///
/// Each is read on a thread of its own, as an application does it. Windows sometimes does
/// not wake a thread that begins to read in the moment in which the other side closes the
/// connection. One after the other, those that ask would wait behind the one that has left.
fn requests(listener: UnixListener) -> Receiver<Lines> {
    let (found, requests) = channel();
    std::thread::spawn(move || {
        while let Ok((stream, _)) = listener.accept() {
            let found = found.clone();
            std::thread::spawn(move || {
                let mut lines = Lines::new(stream);
                let request = lines.read(1000, Instant::now() + PATIENCE);
                if matches!(request, Ok(Line::Message(_))) {
                    let _ = found.send(lines);
                }
            });
        }
    });
    requests
}

/// So several slow ones take one limit together, and not one after the other.
#[test]
fn applications_are_asked_at_the_same_time() {
    let parent = tempfile::tempdir().unwrap();
    let directory = parent.path().join("nativane");
    create_private(&directory);
    // Each answers only when both have been asked.
    let both = Arc::new(Barrier::new(2));
    for _ in 0..2 {
        let path = directory.join(format!("{}.sock", dead_process()));
        let requests = requests(UnixListener::bind(&path).unwrap());
        let both = Arc::clone(&both);
        std::thread::spawn(move || {
            let mut lines = requests.recv().unwrap();
            both.wait();
            let tree = r#"{"id":1,"result":{"backend":"none","capabilities":[],"roots":[]}}"#;
            let _ = lines.write(tree, Instant::now() + PATIENCE);
        });
    }
    let apps = client::applications(&directory).unwrap();
    assert_eq!(apps.len(), 2);
    assert!(apps.iter().all(|app| app.answers), "{apps:?}");
}

#[test]
fn a_broken_application_cannot_break_the_client() {
    let parent = tempfile::tempdir().unwrap();
    let directory = parent.path().join("nativane");
    create_private(&directory);
    let path = directory.join(format!("{}.sock", dead_process()));
    let requests = requests(UnixListener::bind(&path).unwrap());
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
            let mut lines = requests.recv().unwrap();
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
