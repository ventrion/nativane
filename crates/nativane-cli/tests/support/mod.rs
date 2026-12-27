//! A directory of the test's own, the applications in it, and the binary.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use socket2::{Domain, SockAddr, Socket, Type};

/// How long anything may take before the test fails.
const PATIENCE: Duration = Duration::from_secs(60);

pub const BINARY: &str = env!("CARGO_BIN_EXE_nativane");

/// The variable that says where the directory of the sockets is.
pub const PLACE: &str = if cfg!(windows) {
    "LOCALAPPDATA"
} else {
    "XDG_RUNTIME_DIR"
};

/// Where the sockets of one test are, never those of the user.
pub struct Place(tempfile::TempDir);

impl Place {
    pub fn new() -> Place {
        Place(tempfile::tempdir().unwrap())
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }

    pub fn prepare(&self, mut command: Command) -> Command {
        command
            .current_dir(self.path())
            .env(PLACE, self.path())
            .env_remove("NATIVANE_INSPECT")
            .stdin(Stdio::null());
        command
    }

    pub fn command(&self, arguments: &[&str]) -> Command {
        let mut command = self.prepare(Command::new(BINARY));
        command.args(arguments);
        command
    }

    pub fn run(&self, arguments: &[&str]) -> Output {
        let mut command = self.command(arguments);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        finish(command)
    }

    /// Runs a line of bash in this locale, in which `$NATIVANE` is the binary.
    #[cfg(unix)]
    pub fn shell(&self, locale: &str, line: &str) -> Output {
        let mut command = self.prepare(Command::new("bash"));
        command
            .args(["-c", line])
            .env("NATIVANE", BINARY)
            .env("LC_ALL", locale)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        finish(command)
    }
}

/// Waits for a command to end.
pub fn finish(mut command: Command) -> Output {
    let child = command.spawn().unwrap();
    // The command holds the other ends of what was given to the child.
    drop(command);
    within(move || child.wait_with_output().unwrap())
}

/// The result of something that blocks, if it does not take too long.
fn within<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, result) = mpsc::channel();
    std::thread::spawn(move || done.send(work()));
    result.recv_timeout(PATIENCE).expect("it takes too long")
}

pub fn code(output: &Output) -> i32 {
    output.status.code().expect("it was not killed")
}

pub fn out(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

pub fn err(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// The example `sign_up`, which `cargo test` has built.
pub struct App(Child);

impl App {
    /// Returns once it listens.
    pub fn start(place: &Place) -> App {
        let tests = std::env::current_exe().unwrap();
        let target = tests.ancestors().nth(2).unwrap();
        let mut process = place
            .prepare(Command::new(target.join("examples/cli_sign_up")))
            .env("NATIVANE_INSPECT", "1")
            .stdout(Stdio::piped())
            .spawn()
            .expect("the example cli_sign_up is built by `cargo test` without `--test`");
        let output = process.stdout.take().unwrap();
        let app = App(process);
        let says = within(move || {
            let mut says = String::new();
            BufReader::new(output).read_line(&mut says).unwrap();
            says
        });
        assert!(says.ends_with(".sock\n"), "{says:?}");
        app
    }

    pub fn pid(&self) -> u32 {
        self.0.id()
    }

    pub fn wait(&mut self) -> ExitStatus {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "it does not end");
            std::thread::yield_now();
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Answers with what a test says, for what the example cannot do or say.
pub struct FakeApp;

/// The result of a request, or its error.
pub type Answer = Result<Value, Value>;

/// The answer of an application that ends instead of giving one.
pub const HANG_UP: Answer = Err(Value::Null);

impl FakeApp {
    /// Serves until the tests end, under the number of this process.
    pub fn start(
        place: &Place,
        answer: impl Fn(&Value) -> Answer + Send + Sync + 'static,
    ) -> FakeApp {
        let directory = place.path().join("nativane");
        #[allow(unused_mut)]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&directory).unwrap();
        let socket = directory.join(format!("{}.sock", std::process::id()));
        let listener = Socket::new(Domain::UNIX, Type::STREAM, None).unwrap();
        listener.bind(&SockAddr::unix(socket).unwrap()).unwrap();
        listener.listen(128).unwrap();
        let answer = Arc::new(answer);
        std::thread::spawn(move || {
            loop {
                let (mut stream, _) = listener.accept().unwrap();
                let answer = Arc::clone(&answer);
                std::thread::spawn(move || {
                    let requests = BufReader::new(stream.try_clone().unwrap());
                    for request in requests.lines().map_while(Result::ok) {
                        let request: Value = serde_json::from_str(&request).unwrap();
                        let mut response = json!({ "jsonrpc": "2.0", "id": request["id"] });
                        match answer(&request) {
                            Err(Value::Null) => break,
                            Ok(result) => response["result"] = result,
                            Err(error) => response["error"] = error,
                        }
                        if writeln!(stream, "{response}").is_err() {
                            break;
                        }
                    }
                });
            }
        });
        FakeApp
    }
}
