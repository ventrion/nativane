//! Serves an application on its socket.
//!
//! One thread accepts connections, and one for each connection reads
//! requests, hands them to the UI thread and writes the answers. The UI
//! thread itself never touches a connection.

use std::io::Result as IoResult;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use veyra_core::{Application, Poster};

use super::directory::{Directory, DirectoryError, Socket};
use super::limits::{
    ANSWER_TIMEOUT, ENDING_TIMEOUT, IDLE_TIMEOUT, MAX_CONNECTIONS, MAX_REQUEST_BYTES, WRITE_TIMEOUT,
};
use super::{Line, Lines, is_own_user};
use crate::protocol::{Error, Request, Response, codes};
use crate::{VARIABLE, handle};

/// Lets clients inspect and operate the application, if the environment
/// variable `VEYRA_INSPECT` is `1`. Otherwise it does nothing and returns
/// `None`.
///
/// Keep the server until the platform's loop has ended, and drop it then,
/// which removes the socket.
pub fn start(app: &Application) -> Result<Option<Server>, StartError> {
    if std::env::var_os(VARIABLE).is_none_or(|value| value != "1") {
        return Ok(None);
    }
    Server::open(app, &Directory::default_path()).map(Some)
}

/// Why the inspection could not start.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// The directory of the sockets is not safe, or the socket not possible.
    #[error("no socket for the inspection")]
    Socket(#[from] DirectoryError),
    /// The system gives no thread.
    #[error("no thread for the inspection")]
    Thread(#[source] std::io::Error),
}

/// The inspection of a running application. Dropping it ends the inspection
/// and removes the socket.
pub struct Server {
    socket: Socket,
    shared: Arc<Shared>,
}

struct Shared {
    poster: Poster,
    ended: AtomicBool,
    connections: AtomicUsize,
    unsent: Unsent,
}

/// Counts the answers that the UI thread has given and that are not sent yet.
#[derive(Default)]
struct Unsent {
    count: Mutex<usize>,
    changed: Condvar,
}

impl Server {
    pub(crate) fn open(app: &Application, directory: &Path) -> Result<Server, StartError> {
        let (socket, listener) = Socket::listen(directory)?;
        let shared = Arc::new(Shared {
            poster: app.poster(),
            ended: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            unsent: Unsent::default(),
        });
        let server = Server {
            socket,
            shared: Arc::clone(&shared),
        };
        let accept = move || shared.accept(&listener);
        spawn(accept).map_err(StartError::Thread)?;
        Ok(server)
    }

    /// The path of the socket.
    pub fn path(&self) -> PathBuf {
        self.socket.path()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.ended.store(true, Ordering::SeqCst);
        // Wakes the thread that accepts connections, so that it ends.
        drop(self.socket.connect());
        let count = self.shared.unsent.count.lock();
        let count = count.unwrap_or_else(PoisonError::into_inner);
        let is_waiting = |count: &mut usize| *count > 0;
        let changed = &self.shared.unsent.changed;
        drop(changed.wait_timeout_while(count, ENDING_TIMEOUT, is_waiting));
    }
}

fn spawn(work: impl FnOnce() + Send + 'static) -> IoResult<()> {
    let thread = thread::Builder::new().name("veyra-inspect".into());
    thread.spawn(work).map(drop)
}

impl Shared {
    fn accept(self: &Arc<Self>, listener: &UnixListener) {
        loop {
            let stream = listener.accept();
            if self.ended.load(Ordering::SeqCst) {
                return;
            }
            let Ok((stream, _)) = stream else {
                // Too many open files, for example, which may pass.
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            if !is_own_user(&stream) {
                continue;
            }
            let connection = Connection(Arc::clone(self));
            if self.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                refuse(stream);
                continue;
            }
            // Without a thread, the connection closes.
            let _ = spawn(move || connection.serve(stream));
        }
    }

    /// Has the UI thread carry a request out, and waits for the answer for as
    /// long as `patience`.
    fn ask(self: &Arc<Self>, request: Request, patience: Duration) -> (Response, Option<Sending>) {
        let id = Some(request.id.clone());
        let (sender, answers) = channel();
        // Whoever sets it first, the UI thread to begin or this one to give
        // up, decides whether the request is carried out.
        let taken = Arc::new(AtomicBool::new(false));
        let (shared, is_taken) = (Arc::clone(self), Arc::clone(&taken));
        let posted = self.poster.post_after_turn(move |app| {
            if shared.ended.load(Ordering::SeqCst) || is_taken.swap(true, Ordering::SeqCst) {
                return Ok(());
            }
            let answer = handle(app, request);
            let _ = sender.send((answer.response, Sending::new(shared)));
            answer.turn
        });
        let answer = match posted {
            Ok(()) => answers.recv_timeout(patience),
            Err(_) => Err(RecvTimeoutError::Disconnected),
        };
        let error = match answer {
            Ok((response, sending)) => return (response, Some(sending)),
            Err(RecvTimeoutError::Disconnected) => {
                Error::new(codes::APPLICATION_ENDED, "the application is ending")
            }
            Err(RecvTimeoutError::Timeout) => {
                let state = if taken.swap(true, Ordering::SeqCst) {
                    "still busy with the request, which may take effect later"
                } else {
                    "busy with something else, and the request was dropped"
                };
                let message = format!("after {patience:?} the application is {state}");
                Error::new(codes::TIMED_OUT, message)
            }
        };
        (Response::new(id, Err(error)), None)
    }
}

/// Tells one client too many why it is not served. The message fits into the
/// socket's empty buffer, so this does not wait.
fn refuse(stream: UnixStream) {
    let message = format!("the application serves only {MAX_CONNECTIONS} clients at a time");
    let error = Error::new(codes::TOO_MANY_CONNECTIONS, message);
    let response = Response::new(None, Err(error)).to_json();
    if stream.set_nonblocking(true).is_ok() {
        let deadline = Instant::now() + WRITE_TIMEOUT;
        let _ = Lines::new(stream).write(&response, deadline);
    }
}

/// Counts as a connection until it is dropped.
struct Connection(Arc<Shared>);

impl Drop for Connection {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Connection {
    /// Answers one request after the other until the client is gone or takes
    /// too long.
    fn serve(self, stream: UnixStream) {
        let mut lines = Lines::new(stream);
        loop {
            let deadline = Instant::now() + IDLE_TIMEOUT;
            let (response, sending) = match lines.read(MAX_REQUEST_BYTES, deadline) {
                Ok(Line::Message(message)) if message.trim_ascii().is_empty() => continue,
                Ok(Line::Message(message)) => match Request::parse(&message) {
                    Ok(request) => self.0.ask(request, ANSWER_TIMEOUT),
                    Err(response) => (*response, None),
                },
                Ok(Line::TooLong) => {
                    let message = format!("a request has at most {MAX_REQUEST_BYTES} bytes");
                    let error = Error::new(codes::MESSAGE_TOO_LONG, message);
                    (Response::new(None, Err(error)), None)
                }
                Ok(Line::End) | Err(_) => return,
            };
            let deadline = Instant::now() + WRITE_TIMEOUT;
            let written = lines.write(&response.to_json(), deadline);
            drop(sending);
            if written.is_err() {
                return;
            }
        }
    }
}

/// An answer on its way. The end of the application waits for it.
struct Sending(Arc<Shared>);

impl Sending {
    fn new(shared: Arc<Shared>) -> Sending {
        shared.unsent.change(|count| *count += 1);
        Sending(shared)
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        self.0.unsent.change(|count| *count -= 1);
    }
}

impl Unsent {
    fn change(&self, change: impl FnOnce(&mut usize)) {
        change(&mut self.count.lock().unwrap_or_else(PoisonError::into_inner));
        self.changed.notify_all();
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
