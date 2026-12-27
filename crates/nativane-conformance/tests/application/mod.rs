//! Starts the application under test, as a program or as a page of a browser,
//! and reaches it through its socket. A page has none, so
//! `scripts/web/conformance.js` opens one for it and passes the messages on.

use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use nativane_conformance::{CallError, Transport};
use nativane_inspect::client::{self, Client, ClientError};
use nativane_inspect::protocol::{Call, codes};
use tempfile::TempDir;

/// How long an application may take to start or to end.
const PATIENCE: Duration = Duration::from_secs(30);

/// The variable that says where the directory of the sockets is.
const PLACE: &str = if cfg!(windows) {
    "LOCALAPPDATA"
} else {
    "XDG_RUNTIME_DIR"
};

/// Starts applications of one backend.
pub enum Launcher {
    /// Each is a process of this program: the command line, to which the name
    /// of a scenario is added.
    Programs(Vec<String>),
    /// Each is a page in the same browser.
    Pages(Mutex<Browser>),
}

/// The process of `scripts/web/conformance.js`, which ends with its input.
pub struct Browser {
    process: Child,
    input: Option<ChildStdin>,
}

impl Launcher {
    pub fn new() -> Launcher {
        if std::env::var_os("NATIVANE_WEB_PKG").is_none() {
            let program = env!("CARGO_BIN_EXE_nativane-conformance");
            return Launcher::Programs(vec![program.into()]);
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut process = Command::new("node")
            .arg(root.join("scripts/web/conformance.js"))
            .stdin(Stdio::piped())
            .spawn()
            .expect("the web needs Node.js");
        let input = process.stdin.take();
        Launcher::Pages(Mutex::new(Browser { process, input }))
    }

    /// The name by which the backend reports itself.
    pub fn backend(&self) -> &'static str {
        match self {
            Launcher::Pages(_) => "web",
            Launcher::Programs(_) if cfg!(all(target_os = "linux", feature = "gtk")) => "gtk4",
            Launcher::Programs(_) if cfg!(all(windows, feature = "win32")) => "win32",
            Launcher::Programs(_) if cfg!(all(target_os = "macos", feature = "appkit")) => "appkit",
            Launcher::Programs(_) => "headless",
        }
    }

    /// Starts the application with a scenario that it cannot show, and checks that
    /// it ends with an error that says `reason`.
    #[allow(dead_code)] // For the conformance suite.
    pub fn start_in_vain(&self, scenario: &str, reason: &str) -> Result<(), String> {
        let Launcher::Programs(command) = self else {
            return Err("only a program can be watched until it ends".into());
        };
        let (status, printed) = run_to_end(command, scenario)?;
        if !status.success() && printed.contains(reason) {
            return Ok(());
        }
        Err(format!(
            "it was to end because {reason}, and has ended with {status}:\n{printed}"
        ))
    }

    /// Starts the application with a scenario, and waits until it can be
    /// reached. `fault` breaks its backend, which only a program can be asked
    /// for.
    pub fn start(&self, scenario: &str, fault: Option<&str>) -> Result<Application, String> {
        let fail = |error: std::io::Error| format!("the application cannot start: {error}");
        let directory = tempfile::tempdir().map_err(fail)?;
        let output = directory.path().join("output");
        let running = match self {
            Launcher::Programs(command) => {
                let process = program(command, scenario, directory.path())?
                    .args(fault)
                    .stdout(Stdio::null())
                    .stderr(File::create(&output).map_err(fail)?)
                    .spawn();
                Running::Program(process.map_err(fail)?)
            }
            Launcher::Pages(browser) => {
                let mut browser = browser.lock().unwrap_or_else(PoisonError::into_inner);
                File::create(&output).map_err(fail)?;
                let place = directory.path().display();
                let input = browser.input.as_mut();
                let written = input.map(|input| writeln!(input, "{scenario} {place}"));
                written.transpose().map_err(fail)?;
                Running::Page(browser.process.id())
            }
        };
        let mut application = Application {
            running,
            client: None,
            output,
            directory,
        };
        application.connect()?;
        Ok(application)
    }
}

/// The command of a program that is to build `scenario`, with the place for its
/// socket.
fn program(command: &[String], scenario: &str, place: &Path) -> Result<Command, String> {
    let (program, arguments) = command.split_first().ok_or("the command is empty")?;
    let mut command = Command::new(program);
    command
        .args(arguments)
        .arg(scenario)
        .env("NATIVANE_INSPECT", "1")
        .env(PLACE, place)
        // Whoever runs the tests goes on with their work meanwhile.
        .env("NATIVANE_BACKGROUND", "1")
        .stdin(Stdio::null());
    Ok(command)
}

/// Runs a program that is to end by itself before anybody inspects it, and
/// returns how it has ended and what it has printed, on both of its outputs.
pub fn run_to_end(command: &[String], scenario: &str) -> Result<(ExitStatus, String), String> {
    let fail = |error: std::io::Error| format!("the application cannot start: {error}");
    let directory = tempfile::tempdir().map_err(fail)?;
    let output = directory.path().join("output");
    let file = File::create(&output).map_err(fail)?;
    let mut process = program(command, scenario, directory.path())?
        .stdout(file.try_clone().map_err(fail)?)
        .stderr(file)
        .spawn()
        .map_err(fail)?;
    let deadline = Instant::now() + PATIENCE;
    let status = loop {
        if let Some(status) = process.try_wait().map_err(fail)? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = process.kill();
            let _ = process.wait();
            return Err(format!("it is still running after {PATIENCE:?}"));
        }
        std::thread::yield_now();
    };
    let printed = std::fs::read(&output).map_err(fail)?;
    Ok((status, String::from_utf8_lossy(&printed).into_owned()))
}

impl Drop for Browser {
    fn drop(&mut self) {
        drop(self.input.take());
        let _ = self.process.wait();
    }
}

/// An application under test. It ends when this is dropped.
pub struct Application {
    running: Running,
    /// `None` before the connection. Closing it closes the page.
    client: Option<Client>,
    output: PathBuf,
    directory: TempDir,
}

enum Running {
    Program(Child),
    /// The process that has the socket of the page.
    Page(u32),
}

impl Application {
    fn connect(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + PATIENCE;
        let sockets = self.directory.path().join("nativane");
        let process = match &self.running {
            Running::Program(process) => process.id(),
            Running::Page(process) => *process,
        };
        loop {
            let error = match client::connect(&sockets, Some(process)) {
                Ok(client) => {
                    self.client = Some(client);
                    return Ok(());
                }
                Err(error) => error,
            };
            let reason = match self.ending() {
                Some(how) => how,
                None if Instant::now() < deadline => {
                    std::thread::yield_now();
                    continue;
                }
                None => format!("no answer after {PATIENCE:?}: {error}"),
            };
            let output = self.output();
            return Err(format!(
                "the application does not start: {reason}\n{output}"
            ));
        }
    }

    /// How the application has ended, if it has: `Err`, unless by itself and
    /// without an error.
    fn ended(&mut self) -> Option<Result<(), String>> {
        let how = |status: ExitStatus| match status.success() {
            true => Ok(()),
            false => Err(format!("it has ended with {status}")),
        };
        match &mut self.running {
            Running::Program(process) => process.try_wait().ok()?.map(how),
            Running::Page(_) => {
                let ended = std::fs::read_to_string(self.directory.path().join("ended")).ok()?;
                Some(match ended.trim() {
                    // Being written.
                    "" => return None,
                    "ok" => Ok(()),
                    reason => Err(reason.to_owned()),
                })
            }
        }
    }

    fn ending(&mut self) -> Option<String> {
        let ended = self.ended()?;
        Some(ended.err().unwrap_or_else(|| "it has ended".into()))
    }
}

impl Transport for Application {
    fn call(&mut self, call: Call) -> Result<String, CallError> {
        let client = self.client.as_mut();
        let client = client.ok_or_else(|| CallError::Lost("there is no connection".into()))?;
        match client.call(call) {
            Ok(reply) => Ok(reply.json().to_owned()),
            Err(ClientError::Refused(error)) if error.code != codes::APPLICATION_ENDED => {
                Err(CallError::Refused(error))
            }
            Err(error) => {
                let how = self.wait_for_end().err();
                let how = how.unwrap_or_else(|| "it has ended".into());
                let reason = format!("the application does not answer, {how}: {error}");
                Err(CallError::Lost(reason))
            }
        }
    }

    fn wait_for_end(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(ended) = self.ended() {
                return ended;
            }
            if Instant::now() >= deadline {
                return Err(format!("it is still running after {PATIENCE:?}"));
            }
            std::thread::yield_now();
        }
    }

    fn output(&self) -> String {
        std::fs::read_to_string(&self.output).unwrap_or_default()
    }
}

impl Drop for Application {
    fn drop(&mut self) {
        if let Running::Program(process) = &mut self.running {
            let _ = process.kill();
            let _ = process.wait();
        }
    }
}
