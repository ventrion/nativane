//! The clipboard of macOS, for texts.
//!
//! macOS may ask the user before a program reads what another one has put there, and the
//! call returns once that is answered. So a thread of its own makes all these calls, one
//! after the other: Apple does not say that a pasteboard may be used by several at a time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nativane_core::{CopyRequest, PasteRequest};
use objc2::rc::{Retained, autoreleasepool};
use objc2::{ClassType, msg_send};
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;

use super::text::units;

/// How long the end of an application waits for what was copied right before it.
const PATIENCE: Duration = Duration::from_secs(2);

/// Which clipboard to use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Board {
    /// That of the user.
    General,
    /// One of this process, for tests on a machine that somebody works on.
    Own,
}

/// The thread that uses the clipboard, once something was asked for.
#[derive(Default)]
pub(crate) struct Clipboard {
    worker: Option<Worker>,
}

struct Worker {
    requests: Sender<(Request, Board)>,
    /// Closed when the thread is done with everything.
    done: Receiver<()>,
    /// Whether the application has ended, which nobody can answer any more.
    has_ended: Arc<AtomicBool>,
}

enum Request {
    Copy(CopyRequest),
    Paste(PasteRequest),
}

impl Clipboard {
    pub fn copy(&mut self, request: CopyRequest, board: Board) {
        self.ask(Request::Copy(request), board);
    }

    pub fn paste(&mut self, request: PasteRequest, board: Board) {
        self.ask(Request::Paste(request), board);
    }

    fn ask(&mut self, request: Request, board: Board) {
        if self.worker.is_none() {
            match start() {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => {
                    let reason = format!("there is no thread for it: {error}");
                    match request {
                        Request::Copy(request) => request.fail(reason),
                        Request::Paste(request) => request.fail(reason),
                    }
                    return;
                }
            }
        }
        if let Some(worker) = &self.worker {
            // Fails only if the thread has panicked. A question is then answered by its drop.
            let _ = worker.requests.send((request, board));
        }
    }
}

impl Drop for Clipboard {
    /// What was copied right before the end gets there, unless the user still has to answer
    /// a question of macOS.
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.has_ended.store(true, Ordering::SeqCst);
            drop(worker.requests);
            let _ = worker.done.recv_timeout(PATIENCE);
        }
    }
}

fn start() -> std::io::Result<Worker> {
    let (requests, waiting) = channel::<(Request, Board)>();
    let (is_done, done) = channel();
    let has_ended = Arc::new(AtomicBool::new(false));
    let is_late = Arc::clone(&has_ended);
    std::thread::Builder::new()
        .name("nativane-clipboard".into())
        .spawn(move || {
            let mut has_own = false;
            for (request, board) in waiting {
                has_own |= board == Board::Own;
                autoreleasepool(|_| match request {
                    Request::Paste(_) if is_late.load(Ordering::SeqCst) => {}
                    Request::Paste(request) => match read(board) {
                        Ok(text) => request.answer(text),
                        Err(reason) => request.fail(reason),
                    },
                    Request::Copy(request) => {
                        if let Err(reason) = write(board, request.text()) {
                            request.fail(reason);
                        }
                    }
                });
            }
            if has_own {
                autoreleasepool(|_| forget_own());
            }
            drop(is_done);
        })?;
    Ok(Worker {
        requests,
        done,
        has_ended,
    })
}

/// The one of macOS. `None` for a process that has no way to the server that keeps them, such
/// as one that was started over the network and is in no session of a user.
fn pasteboard(board: Board) -> Option<Retained<NSPasteboard>> {
    // The bindings take it that there always is one.
    match board {
        // SAFETY: the method takes nothing and gives an object or nil.
        Board::General => unsafe { msg_send![NSPasteboard::class(), generalPasteboard] },
        Board::Own => {
            let name = format!("dev.nativane.{}", std::process::id());
            let name = NSString::from_str(&name);
            // SAFETY: the method takes a string and gives an object or nil.
            unsafe { msg_send![NSPasteboard::class(), pasteboardWithName: &*name] }
        }
    }
}

/// Else it would stay with the server after the end of the process.
fn forget_own() {
    if let Some(board) = pasteboard(Board::Own) {
        // SAFETY: the method takes nothing and returns nothing.
        let () = unsafe { msg_send![&board, releaseGlobally] };
    }
}

const NONE: &str = "macOS gives this process no clipboard";

/// What stands in for the one of this process where macOS has none for it.
static IN_MEMORY: Mutex<String> = Mutex::new(String::new());

fn in_memory() -> MutexGuard<'static, String> {
    IN_MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The text there, empty if there is none.
fn read(board: Board) -> Result<String, &'static str> {
    let board = match pasteboard(board) {
        Some(found) => found,
        None if board == Board::Own => return Ok(in_memory().clone()),
        None => return Err(NONE),
    };
    // SAFETY: a constant of AppKit.
    let kind = unsafe { NSPasteboardTypeString };
    match board.stringForType(kind) {
        // With U+FFFD for each half of a pair that is alone, as other ways to get the text
        // fail there.
        Some(text) => Ok(String::from_utf16_lossy(&units(&text))),
        // Asking which kinds there are needs no permission.
        None if board
            .types()
            .is_some_and(|types| types.containsObject(kind)) =>
        {
            Err("macOS does not give the text: the user may have refused it")
        }
        None => Ok(String::new()),
    }
}

fn write(board: Board, text: &str) -> Result<(), &'static str> {
    let board = match pasteboard(board) {
        Some(found) => found,
        None if board == Board::Own => {
            text.clone_into(&mut in_memory());
            return Ok(());
        }
        None => return Err(NONE),
    };
    board.clearContents();
    // SAFETY: a constant of AppKit.
    let kind = unsafe { NSPasteboardTypeString };
    match board.setString_forType(&NSString::from_str(text), kind) {
        true => Ok(()),
        false => Err("macOS has not taken it"),
    }
}
