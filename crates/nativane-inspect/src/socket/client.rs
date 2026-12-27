//! Finds running applications and talks to them.

use std::io::Error as IoError;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::value::RawValue;

use super::directory::{Directory, DirectoryError};
use super::{Line, Lines, is_own_user};
use crate::limits::{DRAWING_TIMEOUT, MAX_RESPONSE_BYTES, RESPONSE_TIMEOUT, SETTLING_TIMEOUT};
use crate::protocol::{self, Call, Id, PropertyValue, Request, Tree, Version};

/// How long an application may take to introduce itself: as long as it may wait
/// to have settled and then for its windows, and a little for the rest.
pub(super) const INTRODUCTION_TIMEOUT: Duration = SETTLING_TIMEOUT
    .saturating_add(DRAWING_TIMEOUT)
    .saturating_add(Duration::from_secs(2));

/// The nesting of the deepest result: an object and a list for each level of a
/// tree with [`MAX_DEPTH`](https://docs.rs/nativane-core) 128, and what is in the
/// last node.
const MAX_NESTING: usize = 300;

/// A running application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The number of its process.
    pub pid: u32,
    /// The name of its program, if it told.
    pub name: Option<String>,
    /// The titles of its windows.
    pub titles: Vec<String>,
    /// Whether it answered at all.
    pub answers: bool,
}

/// Why a request did not succeed.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// The directory of the sockets is not safe.
    #[error("cannot use the directory of the inspection sockets")]
    Directory(#[from] DirectoryError),
    /// There is no application, or none with the number that was asked for.
    #[error("no application{} answers in {}", of_process(*pid), directory.display())]
    NoApplication {
        /// The process that was asked for.
        pid: Option<u32>,
        /// Where the sockets are.
        directory: PathBuf,
    },
    /// The client has to choose one.
    #[error("several applications are running")]
    Several(Vec<App>),
    /// The application does not listen, or was gone before it answered.
    #[error("the connection to the application failed")]
    Connection(#[from] IoError),
    /// What arrived is not a response of this protocol.
    #[error("the application did not answer as expected: {0}")]
    Response(String),
    /// The application answered with an error.
    #[error(transparent)]
    Refused(#[from] protocol::Error),
}

fn of_process(pid: Option<u32>) -> String {
    pid.map(|pid| format!(" with pid {pid}"))
        .unwrap_or_default()
}

/// A connection to an application.
pub struct Client {
    pid: u32,
    lines: Lines,
    last_id: u64,
}

/// The result of a method, as the application has sent it.
#[derive(Debug)]
pub struct Reply(Box<RawValue>);

/// The running applications, and also removes the sockets of dead ones.
pub fn applications(directory: &Path) -> Result<Vec<App>, ClientError> {
    Ok(introduce_all(connect_all(directory, None)?))
}

/// Connects to the application with this process number, or else to the only
/// one that is running.
pub fn connect(directory: &Path, pid: Option<u32>) -> Result<Client, ClientError> {
    let mut clients = connect_all(directory, pid)?;
    if clients.len() > 1 {
        return Err(ClientError::Several(introduce_all(clients)));
    }
    match clients.pop() {
        Some((_, client)) => client.map_err(ClientError::Connection),
        None => Err(ClientError::NoApplication {
            pid,
            directory: directory.into(),
        }),
    }
}

type Connected = (u32, Result<Client, IoError>);

fn connect_all(path: &Path, only: Option<u32>) -> Result<Vec<Connected>, ClientError> {
    // A process has one socket. What another directory has under the number of one
    // with more rights was put there by somebody else.
    let mut seen = Vec::new();
    let mut clients = Vec::new();
    for directory in Directory::open_all(path)? {
        for pid in directory.tidy()? {
            if !seen.contains(&pid) {
                seen.push(pid);
                if only.is_none_or(|only| only == pid) {
                    clients.extend(reach(&directory, pid).map(|client| (pid, client)));
                }
            }
        }
    }
    clients.sort_unstable_by_key(|(pid, _)| *pid);
    Ok(clients)
}

/// Connects to a process. `None` if it is no application.
fn reach(directory: &Directory, pid: u32) -> Option<Result<Client, IoError>> {
    let stream = match directory.connect(pid) {
        Ok(stream) if is_own_user(&stream) => Ok(stream),
        Ok(_) => return None,
        // The number belongs to a new process that is no application.
        Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => return None,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => Err(error),
    };
    Some(stream.map(|stream| Client {
        pid,
        lines: Lines::new(stream),
        last_id: 0,
    }))
}

/// Asks all at the same time, so that several that are slow to answer take one
/// limit together.
fn introduce_all(clients: Vec<Connected>) -> Vec<App> {
    thread::scope(|scope| {
        let asked: Vec<_> = clients
            .into_iter()
            .map(|(pid, client)| {
                let ask = move || introduce((pid, client));
                (pid, thread::Builder::new().spawn_scoped(scope, ask))
            })
            .collect();
        let apps = asked.into_iter().map(|(pid, asked)| {
            // Without a thread, it is as if the application did not answer.
            let app = asked.ok().and_then(|thread| thread.join().ok());
            app.unwrap_or(App {
                pid,
                name: None,
                titles: Vec::new(),
                answers: false,
            })
        });
        apps.collect()
    })
}

fn introduce((pid, client): Connected) -> App {
    let ask = |mut client: Client| {
        let reply = client.call_within(Call::Tree, INTRODUCTION_TIMEOUT).ok()?;
        reply.read::<Tree>().ok()
    };
    let tree = client.ok().and_then(ask);
    let answers = tree.is_some();
    let (name, roots) = tree.map_or((None, Vec::new()), |tree| (tree.name, tree.roots));
    let titles = roots.iter().filter_map(|root| {
        let title = root.properties.get("title");
        match title {
            Some(PropertyValue::String(title)) => Some(title.clone()),
            _ => None,
        }
    });
    App {
        pid,
        name,
        titles: titles.collect(),
        answers,
    }
}

impl Client {
    /// The process number of the application.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Sends a request and waits for its response. After an error other than
    /// [`ClientError::Refused`] the connection cannot be used any more.
    pub fn call(&mut self, call: Call) -> Result<Reply, ClientError> {
        self.call_within(call, RESPONSE_TIMEOUT)
    }

    fn call_within(&mut self, call: Call, timeout: Duration) -> Result<Reply, ClientError> {
        self.last_id += 1;
        let id = Id::Number(self.last_id.into());
        let request = Request {
            jsonrpc: Version::V2,
            id: id.clone(),
            call,
        };
        let request = serde_json::to_string(&request).map_err(IoError::from)?;
        let deadline = Instant::now() + timeout;
        // An application that does not want this client says so and closes the
        // connection, so there may be an answer to a request it never read.
        let written = self.lines.write(&request, deadline);
        let line = match (self.lines.read(MAX_RESPONSE_BYTES, deadline), written) {
            (Ok(Line::Message(line)), _) => line,
            (Ok(Line::TooLong), _) => return Err(unexpected("the response is too long")),
            (_, Err(error)) | (Err(error), _) => return Err(error.into()),
            (Ok(Line::End), _) => {
                return Err(IoError::from(std::io::ErrorKind::UnexpectedEof).into());
            }
        };

        #[derive(Deserialize)]
        struct Envelope {
            id: Option<Id>,
            result: Option<Box<RawValue>>,
            error: Option<protocol::Error>,
        }
        let response: Envelope = serde_json::from_slice(&line).map_err(unexpected)?;
        match response {
            Envelope {
                error: Some(error),
                id: answered,
                ..
            } if answered.is_none() || answered.as_ref() == Some(&id) => Err(error.into()),
            Envelope {
                result: Some(result),
                id: Some(answered),
                ..
            } if answered == id => Ok(Reply(result)),
            _ => Err(unexpected("it is no response to the request")),
        }
    }
}

fn unexpected(reason: impl ToString) -> ClientError {
    ClientError::Response(reason.to_string())
}

impl Reply {
    /// The JSON text.
    pub fn json(&self) -> &str {
        self.0.get()
    }

    /// The result as the type that belongs to the method.
    pub fn read<T: DeserializeOwned>(&self) -> Result<T, ClientError> {
        // The parser's own limit is too low for a tree, and without a limit a
        // broken application could exhaust the stack.
        if nesting(self.json()) > MAX_NESTING {
            return Err(unexpected("the result is nested too deeply"));
        }
        let mut parser = serde_json::Deserializer::from_str(self.json());
        parser.disable_recursion_limit();
        T::deserialize(&mut parser).map_err(unexpected)
    }
}

/// How deeply lists and objects are nested in a valid JSON text.
fn nesting(json: &str) -> usize {
    let (mut depth, mut deepest) = (0_usize, 0);
    let (mut in_string, mut is_escaped) = (false, false);
    for byte in json.bytes() {
        match byte {
            _ if is_escaped => is_escaped = false,
            b'\\' => is_escaped = true,
            b'"' => in_string = !in_string,
            _ if in_string => {}
            b'[' | b'{' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}
