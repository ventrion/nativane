//! Serves an application on its socket.
//!
//! One thread accepts connections, and one for each connection reads
//! requests, hands them to the UI thread and writes the answers. The UI
//! thread itself neither reads nor writes: it only looks, without waiting,
//! whether the client of a request that waits is still there.

use std::io::{Error as IoError, ErrorKind, Result as IoResult, Write};
use std::net::Shutdown;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use nativane_core::{Application, Poster, TurnError};
use rustix::event::{PollFd, PollFlags, Timespec};

use super::directory::{Directory, DirectoryError, Socket};
use super::system::{UnixListener, UnixStream};
use super::{Line, Lines, is_own_user};
use crate::limits::{
    ANSWER_TIMEOUT, DRAWING_TIMEOUT, ENDING_TIMEOUT, IDLE_TIMEOUT, MAX_CONNECTIONS,
    MAX_REQUEST_BYTES, SETTLING_TIMEOUT, WRITE_TIMEOUT,
};
use crate::protocol::{Error, Id, Request, Response, codes};
use crate::{Handled, Handling, Progress, VARIABLE, Waiting, handle};

/// Lets clients inspect and operate the application, if the environment
/// variable `NATIVANE_INSPECT` is `1`. Otherwise it does nothing and returns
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
    /// Closing it wakes the thread that accepts connections, which has the
    /// other end.
    end: UnixStream,
}

/// Carries on with a request after a turn, of which it is given the result.
type Work = Box<dyn FnMut(&Application, &Result<(), TurnError>) -> Handled + Send>;

/// A request that waits for a turn. It has a [`Reply`] in `work`.
struct InLine {
    work: Work,
    /// The connection, to see whether the client is still there; `None` if that
    /// cannot be told.
    client: Option<UnixStream>,
    /// Whether the UI thread has begun with it, and waits for the application to
    /// settle.
    is_begun: bool,
    /// Whether it has waited for the application to settle, itself or behind
    /// another request.
    has_waited: bool,
}

/// Empty while the UI thread works on the request, and once somebody has taken it.
/// Only the callback that is posted to the application keeps it alive.
type Slot = Mutex<Option<InLine>>;

/// What the thread of a connection hears about its request.
enum Step {
    /// The request is carried out, and the answer waits for the platform to
    /// draw. This thread keeps the time, so that the UI thread needs no timer.
    Drawing(Waiting),
    Answer(Response, Sending),
}

/// Where the answer to a request goes. Dropped without one, however that comes
/// about, it answers that the application is ending: the server or the
/// application is gone, or the request has panicked.
struct Reply {
    /// `None` once answered.
    id: Option<Id>,
    steps: Sender<Step>,
    shared: Arc<Shared>,
}

impl Reply {
    fn send(mut self, response: Response) {
        self.id = None;
        self.deliver(response);
    }

    fn deliver(&self, response: Response) {
        // Nobody listens to one that has been given up.
        let sending = Sending::new(Arc::clone(&self.shared));
        let _ = self.steps.send(Step::Answer(response, sending));
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.deliver(ending(id));
        }
    }
}

fn take(slot: &Slot) -> Option<InLine> {
    lock(slot).take()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // No application code runs under these locks.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The answer to a request that the application will not carry out any more.
fn ending(id: Id) -> Response {
    Response::new(Some(id), Err(handle::ending()))
}

/// Whether a client can still read what it was sent when this side has closed
/// the connection without having read all that the client has sent. Windows
/// throws it away.
const KEEPS_WHAT_WAS_SENT: bool = !cfg!(windows);

/// Whether the system tells a client that has left from one that has only
/// stopped sending.
const TELLS_WHO_LEFT: bool = cfg!(any(
    target_os = "linux",
    target_os = "android",
    target_vendor = "apple"
));

/// Whether the other side has closed the connection, and not only stopped
/// sending, as `nc` does at the end of its input. `false` where the system does
/// not tell the two apart.
fn has_left(client: &UnixStream) -> bool {
    if !TELLS_WHO_LEFT {
        return false;
    }
    // Only for output: asked for input, Apple's systems report a hang-up also
    // when the other side has only stopped sending.
    let mut events = [PollFd::new(client, PollFlags::OUT)];
    let polled = rustix::event::poll(&mut events, Some(&Timespec::default()));
    polled.is_ok() && events[0].revents().contains(PollFlags::HUP)
}

struct Shared {
    poster: Poster,
    /// The requests that wait for a turn.
    in_line: Mutex<Vec<Weak<Slot>>>,
    /// The requests whose answer waits for the platform to draw.
    drawing: Mutex<Vec<Waiting>>,
    ended: AtomicBool,
    connections: AtomicUsize,
    /// The clients that are told that there are too many.
    refused: AtomicUsize,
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
        let prepare = || -> IoResult<_> {
            // A client may be gone between being announced and accepted.
            listener.set_nonblocking(true)?;
            socket.pair()
        };
        let (end, ended) = prepare().map_err(|source| DirectoryError::Io {
            path: socket.path(),
            source,
        })?;
        let shared = Arc::new(Shared {
            poster: app.poster(),
            in_line: Mutex::default(),
            drawing: Mutex::default(),
            ended: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            refused: AtomicUsize::new(0),
            unsent: Unsent::default(),
        });
        let server = Server {
            socket,
            shared: Arc::clone(&shared),
            end,
        };
        let accept = move || shared.accept(&listener, &ended);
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
        // The end of a fork must not end the inspection of the application.
        if !self.socket.is_own() {
            return;
        }
        let in_line = {
            let mut in_line = lock(&self.shared.in_line);
            self.shared.ended.store(true, Ordering::SeqCst);
            std::mem::take(&mut *in_line)
        };
        // Reaches the thread even if a fork still has a copy of this end.
        let _ = self.end.shutdown(Shutdown::Both);
        // No turn may ever come for these, so they are answered here.
        for slot in in_line.iter().filter_map(Weak::upgrade) {
            drop(take(&slot));
        }
        for waiting in std::mem::take(&mut *lock(&self.shared.drawing)) {
            waiting.cancel();
        }
        let count = lock(&self.shared.unsent.count);
        let is_waiting = |count: &mut usize| *count > 0;
        let changed = &self.shared.unsent.changed;
        drop(changed.wait_timeout_while(count, ENDING_TIMEOUT, is_waiting));
    }
}

fn spawn(work: impl FnOnce() + Send + 'static) -> IoResult<()> {
    let thread = thread::Builder::new().name("nativane-inspect".into());
    thread.spawn(work).map(drop)
}

/// Tells the developer why a connection has ended for which the client cannot know the
/// reason. An application is only inspected if it was started for that.
fn tell(error: &IoError) {
    // Not `eprintln!`, which panics if stderr is broken.
    let _ = writeln!(
        std::io::stderr(),
        "nativane-inspect: a connection was closed: {error}"
    );
}

/// Whether a connection fails because the client has left, or takes longer than it may.
fn is_up_to_client(error: &IoError) -> bool {
    let has_left = [
        ErrorKind::BrokenPipe,
        ErrorKind::ConnectionAborted,
        ErrorKind::ConnectionReset,
        ErrorKind::NotConnected,
    ];
    let takes_too_long = [ErrorKind::TimedOut, ErrorKind::WouldBlock];
    has_left.contains(&error.kind()) || takes_too_long.contains(&error.kind())
}

impl Shared {
    /// Accepts connections until the other end of `ended` is closed.
    fn accept(self: &Arc<Self>, listener: &UnixListener, ended: &UnixStream) {
        loop {
            let mut events = [
                PollFd::new(listener, PollFlags::IN),
                PollFd::new(ended, PollFlags::IN),
            ];
            let polled = rustix::event::poll(&mut events, None);
            if !events[1].revents().is_empty() {
                return;
            }
            let accept = |_| -> IoResult<_> {
                let (stream, _) = listener.accept()?;
                // Some systems pass this on from the listener.
                stream.set_nonblocking(false)?;
                Ok(stream)
            };
            let stream = match polled.map_err(Into::into).and_then(accept) {
                Ok(stream) => stream,
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) =>
                {
                    continue;
                }
                Err(_) => {
                    // Too many open files, for example, which may pass.
                    thread::sleep(Duration::from_millis(100));
                    continue;
                }
            };
            if !is_own_user(&stream) {
                continue;
            }
            let connection = Connection(Arc::clone(self));
            if self.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                drop(connection);
                self.refuse(stream);
                continue;
            }
            let serve = move || {
                if let Err(error) = connection.serve(stream, IDLE_TIMEOUT) {
                    tell(&error);
                }
            };
            // Without a thread, the connection closes.
            if let Err(error) = spawn(serve) {
                tell(&error);
            }
        }
    }

    /// Tells one client too many why it is not served. The message fits into the
    /// socket's empty buffer, so this does not wait.
    fn refuse(self: &Arc<Self>, stream: UnixStream) {
        let message = format!("the application serves only {MAX_CONNECTIONS} clients at a time");
        let error = Error::new(codes::TOO_MANY_CONNECTIONS, message);
        let response = Response::new(None, Err(error)).to_json();
        let deadline = Instant::now() + WRITE_TIMEOUT;
        let is_nonblocking = stream.set_nonblocking(true).is_ok();
        let mut lines = Lines::new(stream);
        if !is_nonblocking || lines.write(&response, deadline).is_err() {
            return;
        }
        if !KEEPS_WHAT_WAS_SENT && lines.stream.set_nonblocking(false).is_ok() {
            self.see_off(lines, deadline);
        }
    }

    /// Closes a connection once the client has done so, which has then read what
    /// it was sent, but at `deadline` at the latest.
    fn see_off(self: &Arc<Self>, mut lines: Lines, deadline: Instant) {
        let shared = Arc::clone(self);
        let is_full = self.refused.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS;
        let wait = move || {
            let _ = lines.stream.shutdown(Shutdown::Write);
            while matches!(
                lines.read(0, deadline),
                Ok(Line::Message(_) | Line::TooLong)
            ) {}
            shared.refused.fetch_sub(1, Ordering::SeqCst);
        };
        if is_full || spawn(wait).is_err() {
            self.refused.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Has the UI thread carry out the request `id` with what `work` returns, and
    /// waits for the answer for as long as `patience`, and as part of that for the
    /// platform to draw for as long as `drawing_patience`. The request is dropped
    /// if it waits for the application to settle and `client` has been closed by
    /// the other side.
    fn ask<W>(
        self: &Arc<Self>,
        id: Id,
        client: Option<UnixStream>,
        work: impl FnOnce(Reply) -> W,
        patience: Duration,
        drawing_patience: Duration,
    ) -> (Response, Option<Sending>)
    where
        W: FnMut(&Application, &Result<(), TurnError>) -> Handled + Send + 'static,
    {
        let deadline = Instant::now() + patience;
        let (sender, steps) = channel();
        // Whoever takes it first, the UI thread to begin, this one to give up
        // or the end of the server, decides whether the request is carried out.
        // What was given up is freed at once, however long the UI thread is
        // busy.
        let reply = Reply {
            id: Some(id.clone()),
            steps: sender.clone(),
            shared: Arc::clone(self),
        };
        let slot: Arc<Slot> = Arc::new(Mutex::new(Some(InLine {
            work: Box::new(work(reply)),
            client,
            is_begun: false,
            has_waited: false,
        })));
        let given_up = Arc::downgrade(&slot);
        {
            let mut in_line = lock(&self.in_line);
            if self.ended.load(Ordering::SeqCst) {
                return (ending(id), None);
            }
            in_line.retain(|slot| slot.strong_count() > 0);
            in_line.push(Weak::clone(&given_up));
        }
        let shared = Arc::clone(self);
        // Without an application the callback is dropped, which answers.
        let _ = self.poster.follow_turns(move |app, turn| {
            if shared.ended.load(Ordering::SeqCst) {
                return ControlFlow::Break(Ok(()));
            }
            let Some(mut request) = take(&slot) else {
                return ControlFlow::Break(Ok(()));
            };
            // Nobody would get the answer, and those behind it should not wait.
            if request.has_waited && request.client.as_ref().is_some_and(has_left) {
                return ControlFlow::Break(Ok(()));
            }
            let handled = (request.work)(app, turn);
            if let Some(error) = handled.turn_after_action {
                // A turn has one error, so this one comes with a turn of its
                // own. Fails only without an application, which has no loop.
                let _ = shared.poster.post_after_turn(move |_| Err(error));
            }
            match handled.progress {
                Progress::Settling => {
                    request.is_begun = true;
                    request.has_waited = true;
                    *lock(&slot) = Some(request);
                    // Those behind it wait for the same.
                    for behind in lock(&shared.in_line).iter().filter_map(Weak::upgrade) {
                        if let Some(behind) = lock(&behind).as_mut() {
                            behind.has_waited = true;
                        }
                    }
                    return ControlFlow::Continue(handled.turn);
                }
                Progress::Drawing(waiting) => {
                    let mut drawing = lock(&shared.drawing);
                    drawing.retain(|waiting| !waiting.is_over());
                    drawing.push(waiting.clone());
                    // Nobody listens if the client's patience is over.
                    let _ = sender.send(Step::Drawing(waiting));
                }
                Progress::Answered => {}
            }
            ControlFlow::Break(handled.turn)
        });
        let mut drawing: Option<Waiting> = None;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let limit = match drawing {
                Some(_) => left.min(drawing_patience),
                None => left,
            };
            match steps.recv_timeout(limit) {
                Ok(Step::Answer(response, sending)) => return (response, Some(sending)),
                Ok(Step::Drawing(waiting)) => drawing = Some(waiting),
                Err(RecvTimeoutError::Disconnected) => return (ending(id), None),
                Err(RecvTimeoutError::Timeout) => match drawing.take() {
                    Some(waiting) => waiting.expire(),
                    None => break,
                },
            }
        }
        let unbegun = given_up
            .upgrade()
            .and_then(|slot| lock(&slot).take_if(|request| !request.is_begun));
        let state = match unbegun {
            None => "still busy with the request, which may take effect later",
            Some(_) => "busy with something else, and the request was dropped",
        };
        let message = format!("after {patience:?} the application is {state}");
        let error = Error::new(codes::TIMED_OUT, message);
        (Response::new(Some(id), Err(error)), None)
    }
}

/// The work for a request, which waits for the application to settle for as long as
/// `settling_patience` in all.
fn carry_out(
    request: Request,
    settling_patience: Duration,
    reply: Reply,
) -> impl FnMut(&Application, &Result<(), TurnError>) -> Handled + Send + 'static {
    // From when it has to wait for the first time.
    let mut deadline = None;
    let is_late = move || {
        let now = Instant::now();
        now >= *deadline.get_or_insert_with(|| now + settling_patience)
    };
    let mut handling = Handling::new(request, is_late, move |response| reply.send(response));
    move |app, turn| handling.go_on(app, turn)
}

/// Counts as a connection until it is dropped.
struct Connection(Arc<Shared>);

impl Drop for Connection {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Connection {
    /// Answers one request after the other until the client is gone, takes
    /// longer than `idle` to send one, or takes too long to read an answer. An error is
    /// one of this side.
    fn serve(self, stream: UnixStream, idle: Duration) -> IoResult<()> {
        let mut lines = Lines::new(stream);
        loop {
            let deadline = Instant::now() + idle;
            let (response, sending) = match lines.read(MAX_REQUEST_BYTES, deadline) {
                Ok(Line::Message(message)) if message.trim_ascii().is_empty() => continue,
                Ok(Line::Message(message)) => match Request::parse(&message) {
                    Ok(request) => {
                        let id = request.id.clone();
                        let work = |reply| carry_out(request, SETTLING_TIMEOUT, reply);
                        // Without a second handle the request simply stays.
                        let client = match TELLS_WHO_LEFT {
                            true => lines.stream.try_clone().ok(),
                            false => None,
                        };
                        self.0
                            .ask(id, client, work, ANSWER_TIMEOUT, DRAWING_TIMEOUT)
                    }
                    Err(response) => (*response, None),
                },
                Ok(Line::TooLong) => {
                    let message = format!("a request has at most {MAX_REQUEST_BYTES} bytes");
                    let error = Error::new(codes::MESSAGE_TOO_LONG, message);
                    (Response::new(None, Err(error)), None)
                }
                Ok(Line::End) => return Ok(()),
                Err(error) if is_up_to_client(&error) => return Ok(()),
                Err(error) => return Err(error),
            };
            let deadline = Instant::now() + WRITE_TIMEOUT;
            let written = lines.write(&response.to_json(), deadline);
            drop(sending);
            match written {
                Err(error) if is_up_to_client(&error) => return Ok(()),
                written => written?,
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
        change(&mut lock(&self.count));
        self.changed.notify_all();
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
