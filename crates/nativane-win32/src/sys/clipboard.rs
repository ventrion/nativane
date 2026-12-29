//! The clipboard of Windows, for texts.
//!
//! Only one program can have it open at a time, and Windows does not say when it is free:
//! who finds it taken tries again. A text that another program has only promised is made
//! when somebody asks for it, and Windows lets the caller wait for that. So a thread of its
//! own does both, one request after the other, and has each text read by one more thread, which
//! it can leave behind.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::{JoinHandle, sleep};
use std::time::{Duration, Instant};

use nativane_core::{CopyRequest, PasteRequest};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{Error, Result, w};

use super::files::wait_for;

/// How long another program may keep the clipboard open.
const PATIENCE: Duration = Duration::from_secs(1);
/// How long until the next try.
const PAUSE: Duration = Duration::from_millis(10);
/// How long a program may take to give a text that it has only promised, as with GTK.
const PROMISE: Duration = Duration::from_secs(30);

/// The thread that uses the clipboard, once something was asked for.
#[derive(Default)]
pub(crate) struct Clipboard {
    worker: Option<Worker>,
    /// What a test has chosen instead of [`PROMISE`].
    patience: Option<Duration>,
}

struct Worker {
    requests: Sender<Request>,
    thread: JoinHandle<()>,
    /// Whether the application has ended, which nobody can answer any more.
    has_ended: Arc<AtomicBool>,
}

enum Request {
    Copy(CopyRequest),
    /// With how long the text may take.
    Paste(PasteRequest, Duration),
}

impl Clipboard {
    pub fn copy(&mut self, request: CopyRequest) {
        self.ask(Request::Copy(request));
    }

    pub fn paste(&mut self, request: PasteRequest) {
        let patience = self.patience.unwrap_or(PROMISE);
        self.ask(Request::Paste(request, patience));
    }

    pub fn set_patience(&mut self, patience: Duration) {
        self.patience = Some(patience);
    }

    fn ask(&mut self, request: Request) {
        if self.worker.is_none() {
            match start() {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => {
                    request.fail(&format!("there is no thread for it: {error}"));
                    return;
                }
            }
        }
        if let Some(worker) = &self.worker {
            // Fails only if the thread has panicked. A question is then answered by its drop.
            let _ = worker.requests.send(request);
        }
    }
}

impl Drop for Clipboard {
    /// What was copied right before the end gets there.
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.has_ended.store(true, Ordering::SeqCst);
            drop(worker.requests);
            // It empties the clipboard, of which Windows tells the window that has filled
            // it, maybe one of this thread.
            wait_for(vec![worker.thread], PATIENCE * 2);
        }
    }
}

fn start() -> std::io::Result<Worker> {
    let (requests, waiting) = channel::<Request>();
    let has_ended = Arc::new(AtomicBool::new(false));
    let is_late = Arc::clone(&has_ended);
    let thread = std::thread::Builder::new()
        .name("nativane-clipboard".into())
        .spawn(move || {
            for request in waiting {
                match request {
                    Request::Paste(..) if is_late.load(Ordering::SeqCst) => {}
                    Request::Paste(request, patience) => match read_within(patience) {
                        Some(Ok(text)) => request.answer(text),
                        Some(Err(reason)) => request.fail(reason),
                        None => request.fail("the program that has the text does not give it"),
                    },
                    Request::Copy(request) => {
                        if let Err(error) = write(request.text()) {
                            request.fail(reason(&error));
                        }
                    }
                }
            }
        })?;
    Ok(Worker {
        requests,
        thread,
        has_ended,
    })
}

impl Request {
    fn fail(self, reason: &str) {
        match self {
            Request::Copy(request) => request.fail(reason),
            Request::Paste(request, _) => request.fail(reason),
        }
    }
}

fn reason(error: &Error) -> String {
    match error.code() == ERROR_ACCESS_DENIED.to_hresult() {
        true => "another program keeps it open".to_owned(),
        false => error.message(),
    }
}

/// The clipboard, open for this thread until this is dropped, together with a window that
/// nobody sees: only what belongs to a window can be put there.
struct Open(HWND);

impl Open {
    fn new() -> Result<Open> {
        // SAFETY: the class is one of Windows, and nothing is passed to the window.
        let window = unsafe {
            wm::CreateWindowExW(
                wm::WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                None,
                wm::WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(wm::HWND_MESSAGE),
                None,
                None,
                None,
            )
        }?;
        let start = Instant::now();
        // SAFETY: the window is one of this thread.
        while let Err(error) = unsafe { OpenClipboard(Some(window)) } {
            if start.elapsed() > PATIENCE {
                // SAFETY: as above, and nothing has it any more.
                let _ = unsafe { wm::DestroyWindow(window) };
                return Err(error);
            }
            sleep(PAUSE);
        }
        Ok(Open(window))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: this thread has the clipboard open, and the window is its own. What was
        // put there stays without the window, as none of it is only promised.
        unsafe {
            let _ = CloseClipboard();
            let _ = wm::DestroyWindow(self.0);
        }
    }
}

/// What [`read`] says, or why it failed, from a thread of its own: `GetClipboardData` waits
/// for a program that has only promised its text, and nothing ends that wait. `None` after
/// `patience`. The thread is then left to itself, as it shares nothing with the application but
/// the clipboard. It has that open until Windows returns, so until then nobody else can use it,
/// and a later request of the application is told so.
fn read_within(patience: Duration) -> Option<std::result::Result<String, String>> {
    let (answer, waiting) = channel();
    let thread = std::thread::Builder::new()
        .name("nativane-paste".into())
        .spawn(move || {
            // Nobody hears it if it is late.
            let _ = answer.send(read().map_err(|error| reason(&error)));
        });
    match thread {
        Ok(_) => waiting.recv_timeout(patience).ok(),
        Err(error) => Some(Err(format!("there is no thread for it: {error}"))),
    }
}

/// The text on the clipboard, empty if there is none.
fn read() -> Result<String> {
    let format = CF_UNICODETEXT.0.into();
    // First, as another program may just be about to put something there.
    let _open = Open::new()?;
    // Windows makes this format from the older ones for texts.
    // SAFETY: takes a number.
    if unsafe { IsClipboardFormatAvailable(format) }.is_err() {
        return Ok(String::new());
    }
    // SAFETY: the clipboard is open. The memory belongs to it, has the size that Windows
    // says, and is copied before it is closed.
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format)?.0);
        let start = GlobalLock(memory).cast::<u16>();
        if start.is_null() {
            return Err(Error::from_thread());
        }
        let units = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
        // What follows the NUL is no part of the text.
        let length = units.iter().position(|unit| *unit == 0);
        let text = String::from_utf16_lossy(&units[..length.unwrap_or(units.len())]);
        let _ = GlobalUnlock(memory);
        Ok(text)
    }
}

/// Puts a text there whose line breaks are `\n`.
fn write(text: &str) -> Result<()> {
    let breaks = text.replace('\n', "\r\n");
    let units: Vec<u16> = breaks.encode_utf16().chain([0]).collect();
    // Before the other content goes.
    let memory = Memory::with(&units)?;
    let _open = Open::new()?;
    // SAFETY: the clipboard is open, with a window. It takes the memory only if the call
    // succeeds.
    unsafe {
        EmptyClipboard()?;
        SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0.0)))?;
    }
    std::mem::forget(memory);
    Ok(())
}

/// Memory as the clipboard takes it, until that has it.
struct Memory(HGLOBAL);

impl Memory {
    fn with(units: &[u16]) -> Result<Memory> {
        // SAFETY: the memory is as large as `units`, and nobody else has it.
        unsafe {
            let memory = Memory(GlobalAlloc(GMEM_MOVEABLE, size_of_val(units))?);
            let start = GlobalLock(memory.0).cast::<u16>();
            if start.is_null() {
                return Err(Error::from_thread());
            }
            start.copy_from_nonoverlapping(units.as_ptr(), units.len());
            let _ = GlobalUnlock(memory.0);
            Ok(memory)
        }
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: nobody has taken it.
        let _ = unsafe { GlobalFree(Some(self.0)) };
    }
}
