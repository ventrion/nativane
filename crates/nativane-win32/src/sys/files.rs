//! The dialogs of Windows for files, `IFileOpenDialog` and `IFileSaveDialog`.
//!
//! The call that shows one returns only when it is closed, and handles the messages of
//! its thread until then. On the thread of the interface it would keep the turns waiting,
//! and a second dialog over another window would keep the answer of the first. So each has
//! a thread of its own, and nothing but what is in [`Link`] passes between the two.

use std::cell::RefCell;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nativane_core::Files;
use windows::Win32::Foundation::{ERROR_CANCELLED, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Ole::IOleWindow;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FDE_OVERWRITE_RESPONSE, FDE_SHAREVIOLATION_RESPONSE, FDEOR_DEFAULT, FDESVR_DEFAULT,
    FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PICKFOLDERS, FileOpenDialog,
    FileSaveDialog, IFileDialog, IFileDialogEvents, IFileDialogEvents_Impl, IFileOpenDialog,
    IShellItem, SIGDN, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{BOOL, HRESULT, HSTRING, Interface, PCWSTR, Ref, Result};
use windows_core::implement;

use super::class::{FILES_CLASS, create_message_window};
use super::looks::be_aware_of_the_scale;

/// Has a dialog closed, on its thread.
const STOP: u32 = wm::WM_APP;

/// What a dialog is to be like.
#[derive(Clone, Debug, Default)]
pub(crate) struct Wish {
    pub is_save: bool,
    pub title: String,
    pub extensions: Vec<String>,
    pub file_name: String,
    pub is_multiple: bool,
    pub is_for_folders: bool,
}

/// A dialog that is open, or about to be.
pub(crate) struct OpenFiles {
    link: Arc<Link>,
    thread: Option<JoinHandle<()>>,
    /// The window that it is over.
    pub owner: HWND,
    /// Whether the user has ended it.
    is_answered: bool,
}

/// What the thread of a dialog and that of the interface know of each other.
#[derive(Default)]
struct Link {
    /// The thread of the dialog, and its window, once they are there.
    thread: AtomicU32,
    dialog: AtomicIsize,
    stop: Mutex<Stop>,
    answer: Mutex<Option<Files>>,
}

/// How the thread of the interface has the dialog closed.
#[derive(Default)]
struct Stop {
    is_asked: bool,
    /// A window of the thread of the dialog that takes [`STOP`], as long as it can.
    window: Option<isize>,
}

/// What is behind a lock is always whole.
fn lock<T>(place: &Mutex<T>) -> MutexGuard<'_, T> {
    place.lock().unwrap_or_else(PoisonError::into_inner)
}

fn window_of(number: isize) -> HWND {
    HWND(number as *mut _)
}

impl OpenFiles {
    /// Shows a dialog over a window. `wake` is called on its thread once there is an answer.
    pub fn new(wish: Wish, owner: HWND, wake: impl Fn() + Send + 'static) -> OpenFiles {
        let link = Arc::new(Link::default());
        let (its, number) = (Arc::clone(&link), owner.0 as isize);
        let thread = std::thread::Builder::new()
            .name("nativane-files".into())
            .spawn(move || {
                // Also if this panics, so that the application hears of the end.
                let mut answer = Answering(&its, &wake, Files::Failed("it has crashed".into()));
                its.thread.store(this_thread(), Ordering::SeqCst);
                answer.2 = show(&wish, window_of(number), &its)
                    .unwrap_or_else(|error| Files::Failed(error.message()));
            });
        let thread = thread.map_err(|error| {
            *lock(&link.answer) = Some(Files::Failed(error.to_string()));
        });
        OpenFiles {
            link,
            thread: thread.ok(),
            owner,
            is_answered: false,
        }
    }

    /// Its window, once it is there.
    pub fn window(&self) -> Option<HWND> {
        let window = self.link.dialog.load(Ordering::SeqCst);
        (window != 0).then(|| window_of(window))
    }

    /// What the user has chosen, once.
    pub fn take_answer(&mut self) -> Option<Files> {
        let answer = lock(&self.link.answer).take()?;
        self.is_answered = true;
        Some(answer)
    }

    /// Whether the user has just ended it, or would lose the keyboard with it.
    pub fn has_the_user(&self) -> bool {
        // SAFETY: take nothing, or a handle that may be of another process, or none.
        let front = unsafe { wm::GetWindowThreadProcessId(wm::GetForegroundWindow(), None) };
        let thread = self.link.thread.load(Ordering::SeqCst);
        self.is_answered || thread != 0 && thread == front
    }

    /// Has it closed. What it is about to answer is lost. The thread ends soon after.
    pub fn stop(self) -> Option<JoinHandle<()>> {
        let mut stop = lock(&self.link.stop);
        stop.is_asked = true;
        if let Some(window) = stop.window {
            // SAFETY: the window lives as long as its number is there.
            let _ =
                unsafe { wm::PostMessageW(Some(window_of(window)), STOP, WPARAM(0), LPARAM(0)) };
        }
        drop(stop);
        self.thread
    }
}

/// Gives the answer when it goes.
struct Answering<'a>(&'a Link, &'a dyn Fn(), Files);

impl Drop for Answering<'_> {
    fn drop(&mut self) {
        let answer = std::mem::replace(&mut self.2, Files::Cancelled);
        *lock(&self.0.answer) = Some(answer);
        (self.1)();
    }
}

fn this_thread() -> u32 {
    // SAFETY: takes nothing.
    unsafe { GetCurrentThreadId() }
}

/// Waits until these threads have ended, but no longer than the limit, and handles what
/// they send to the windows of this one meanwhile. A dialog tells its owner that it goes.
pub(crate) fn wait_for(threads: Vec<JoinHandle<()>>, limit: Duration) {
    let end = Instant::now() + limit;
    for thread in threads {
        let handle = HANDLE(thread.as_raw_handle());
        while !thread.is_finished() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            let mut message = wm::MSG::default();
            // SAFETY: the handle is that of `thread`, which is there, and `message` is there
            // to write into. The call handles what is sent, and takes nothing that is posted.
            unsafe {
                wm::MsgWaitForMultipleObjects(
                    Some(&[handle]),
                    false,
                    left.as_millis() as u32,
                    wm::QS_SENDMESSAGE,
                );
                let sent = wm::PM_NOREMOVE | wm::PM_QS_SENDMESSAGE;
                let _ = wm::PeekMessageW(&mut message, None, 0, 0, sent);
            }
        }
    }
}

// ----------------------------------------------- the thread of the dialog -----

/// The dialog of this thread, for [`procedure`].
struct Current {
    dialog: IFileDialog,
    link: Arc<Link>,
}

thread_local! {
    static CURRENT: RefCell<Option<Current>> = const { RefCell::new(None) };
}

/// COM on this thread, for as long as this lives.
struct Apartment;

impl Apartment {
    fn enter() -> Result<Apartment> {
        // SAFETY: the thread is a new one, without COM. It is left by the drop.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.ok()?;
        Ok(Apartment)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: `enter` has succeeded on this thread, to which this belongs, and what was
        // made since is gone.
        unsafe { CoUninitialize() };
    }
}

/// The window that takes [`STOP`], and all that it needs, for as long as this lives.
struct Stopper<'a>(&'a Link, HWND);

impl Stopper<'_> {
    /// `None` if the dialog is not wanted any more.
    fn new<'a>(dialog: &IFileDialog, link: &'a Arc<Link>) -> Result<Option<Stopper<'a>>> {
        let window = create_message_window(FILES_CLASS)?;
        let current = Current {
            dialog: dialog.clone(),
            link: Arc::clone(link),
        };
        CURRENT.set(Some(current));
        let stopper = Stopper(link, window);
        let mut stop = lock(&link.stop);
        stop.window = Some(window.0 as isize);
        let is_wanted = !stop.is_asked;
        drop(stop);
        Ok(is_wanted.then_some(stopper))
    }
}

impl Drop for Stopper<'_> {
    fn drop(&mut self) {
        lock(&self.0.stop).window = None;
        self.0.dialog.store(0, Ordering::SeqCst);
        CURRENT.set(None);
        super::destroy(self.1);
    }
}

/// Shows a dialog and returns once it is closed.
fn show(wish: &Wish, owner: HWND, link: &Arc<Link>) -> Result<Files> {
    be_aware_of_the_scale()?;
    let _apartment = Apartment::enter()?;
    let class = match wish.is_save {
        true => &FileSaveDialog,
        false => &FileOpenDialog,
    };
    // SAFETY: the class is one of Windows, and this thread has entered an apartment.
    let dialog: IFileDialog = unsafe { CoCreateInstance(class, None, CLSCTX_INPROC_SERVER) }?;
    wish.apply(&dialog)?;
    let events: IFileDialogEvents = Events(Arc::clone(link)).into();
    let Some(_stopper) = Stopper::new(&dialog, link)? else {
        return Ok(Files::Cancelled);
    };
    // SAFETY: the dialog and its events belong to this thread. The owner may be of another
    // one, or gone, which Windows finds out.
    let shown = unsafe {
        let cookie = dialog.Advise(&events)?;
        let shown = dialog.Show(Some(owner));
        let _ = dialog.Unadvise(cookie);
        shown
    };
    match shown {
        Ok(()) => chosen(&dialog, wish.is_save),
        Err(error) if error.code() == cancelled() => Ok(Files::Cancelled),
        Err(error) => Err(error),
    }
}

fn cancelled() -> HRESULT {
    ERROR_CANCELLED.to_hresult()
}

impl Wish {
    fn apply(&self, dialog: &IFileDialog) -> Result<()> {
        let patterns: Vec<_> = self.extensions.iter().map(|e| format!("*.{e}")).collect();
        // The user sees the name, and it needs no translation.
        let name = HSTRING::from(patterns.join(", "));
        let patterns = HSTRING::from(patterns.join(";"));
        let filter = COMDLG_FILTERSPEC {
            pszName: PCWSTR(name.as_ptr()),
            pszSpec: PCWSTR(patterns.as_ptr()),
        };
        // SAFETY: the texts live until the end of this function, and the dialog copies them.
        unsafe {
            // What is no file is refused by the dialog, which stays open. The folder in which
            // the process works is not that of the dialog.
            let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
            if self.is_multiple {
                options |= FOS_ALLOWMULTISELECT;
            }
            if self.is_for_folders {
                options |= FOS_PICKFOLDERS;
            }
            dialog.SetOptions(options)?;
            if !self.title.is_empty() {
                dialog.SetTitle(&HSTRING::from(&self.title))?;
            }
            if !self.file_name.is_empty() {
                // A proposal that Windows does not take is none.
                let _ = dialog.SetFileName(&HSTRING::from(&self.file_name));
            }
            let first = self.extensions.first().filter(|_| !self.is_for_folders);
            if let Some(first) = first {
                dialog.SetFileTypes(&[filter])?;
                if self.is_save {
                    // Added to a name without one, before the question whether to replace.
                    dialog.SetDefaultExtension(&HSTRING::from(first))?;
                }
            }
        }
        Ok(())
    }
}

/// The paths as texts, or the names of those that have none.
fn chosen(dialog: &IFileDialog, is_save: bool) -> Result<Files> {
    let mut items: Vec<IShellItem> = Vec::new();
    // SAFETY: the dialog has ended with a choice, and belongs to this thread.
    unsafe {
        if is_save {
            items.push(dialog.GetResult()?);
        } else {
            let all = dialog.cast::<IFileOpenDialog>()?.GetResults()?;
            for index in 0..all.GetCount()? {
                items.push(all.GetItemAt(index)?);
            }
        }
    }
    let mut paths = Vec::new();
    let mut nameless = Vec::new();
    for item in &items {
        match text_of(item, SIGDN_FILESYSPATH).map(|text| String::from_utf16(&text)) {
            Ok(Ok(path)) => paths.push(path),
            Ok(Err(_)) => nameless.push(lossy(item, SIGDN_FILESYSPATH)),
            Err(_) => nameless.push(lossy(item, SIGDN_NORMALDISPLAY)),
        }
    }
    Ok(if nameless.is_empty() {
        Files::Chosen(paths)
    } else {
        Files::WithoutPath(nameless)
    })
}

/// What the user knows an item by.
fn lossy(item: &IShellItem, form: SIGDN) -> String {
    text_of(item, form).map_or_else(|_| "?".into(), |text| String::from_utf16_lossy(&text))
}

fn text_of(item: &IShellItem, form: SIGDN) -> Result<Vec<u16>> {
    // SAFETY: the item belongs to this thread. The text ends with a zero and is ours to free.
    unsafe {
        let text = item.GetDisplayName(form)?;
        let copy = text.as_wide().to_vec();
        CoTaskMemFree(Some(text.0.cast()));
        Ok(copy)
    }
}

/// Learns the window of the dialog, and closes one that came up too late.
#[implement(IFileDialogEvents)]
struct Events(Arc<Link>);

impl Events {
    /// While the dialog opens, and later again.
    fn note(&self, dialog: Ref<IFileDialog>) {
        let window = dialog.ok().and_then(|dialog| dialog.cast::<IOleWindow>());
        // SAFETY: the dialog belongs to this thread, and calls this.
        let window = window.and_then(|window| unsafe { window.GetWindow() });
        if let Ok(window) = window {
            self.0.dialog.store(window.0 as isize, Ordering::SeqCst);
        }
        let stop = lock(&self.0.stop);
        if let Some(window) = stop.window.filter(|_| stop.is_asked) {
            // Once it is open: it cannot be closed before.
            // SAFETY: the window lives as long as its number is there.
            let _ =
                unsafe { wm::PostMessageW(Some(window_of(window)), STOP, WPARAM(0), LPARAM(0)) };
        }
    }
}

impl IFileDialogEvents_Impl for Events_Impl {
    fn OnFileOk(&self, _: Ref<IFileDialog>) -> Result<()> {
        Ok(())
    }

    fn OnFolderChanging(&self, _: Ref<IFileDialog>, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }

    fn OnFolderChange(&self, dialog: Ref<IFileDialog>) -> Result<()> {
        self.note(dialog);
        Ok(())
    }

    fn OnSelectionChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        Ok(())
    }

    fn OnShareViolation(
        &self,
        _: Ref<IFileDialog>,
        _: Ref<IShellItem>,
    ) -> Result<FDE_SHAREVIOLATION_RESPONSE> {
        Ok(FDESVR_DEFAULT)
    }

    fn OnTypeChange(&self, dialog: Ref<IFileDialog>) -> Result<()> {
        self.note(dialog);
        Ok(())
    }

    fn OnOverwrite(
        &self,
        _: Ref<IFileDialog>,
        _: Ref<IShellItem>,
    ) -> Result<FDE_OVERWRITE_RESPONSE> {
        Ok(FDEOR_DEFAULT)
    }
}

/// The procedure of the window that takes [`STOP`]. It runs in whatever loop the dialog has,
/// also that of a question of its own.
pub(super) unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == STOP {
        // Nothing is borrowed while Windows is called, which may come back here.
        let current = CURRENT.with_borrow(|current| {
            let current = current.as_ref()?;
            let window = current.link.dialog.load(Ordering::SeqCst);
            Some((current.dialog.clone(), window_of(window)))
        });
        if let Some((dialog, window)) = current.filter(|(_, window)| !window.is_invalid()) {
            close(&dialog, window);
        }
        return LRESULT(0);
    }
    // SAFETY: passes on what Windows has called this with.
    unsafe { wm::DefWindowProcW(window, message, wparam, lparam) }
}

/// Closes a dialog, and before that the menu and the questions that it has open, such as
/// whether to replace a file: each of them has a loop of its own, and as long as one runs, the
/// dialog cannot return.
fn close(dialog: &IFileDialog, window: HWND) {
    // SAFETY: the windows are those of this thread, `end_question` gets the number that it
    // expects, and the dialog belongs to this thread.
    unsafe {
        let _ = wm::EndMenu();
        let number = LPARAM(window.0 as isize);
        let _ = wm::EnumThreadWindows(GetCurrentThreadId(), Some(end_question), number);
        if dialog.Close(cancelled()).is_err() {
            let _ = wm::PostMessageW(Some(window), wm::WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Ends a window that is a dialog, unless it is the one with this number.
unsafe extern "system" fn end_question(window: HWND, dialog: LPARAM) -> BOOL {
    let mut class = [0_u16; 16];
    // SAFETY: the window is there, as Windows has just named it, and is of this thread. The
    // name is cut off where the buffer ends.
    unsafe {
        let length = wm::GetClassNameW(window, &mut class);
        let name = &class[..usize::try_from(length).unwrap_or(0)];
        // The class of all dialogs.
        let is_question = String::from_utf16_lossy(name) == "#32770";
        if window.0 as isize != dialog.0 && is_question && wm::IsWindowVisible(window).as_bool() {
            let _ = wm::EndDialog(window, wm::IDCANCEL.0 as isize);
        }
    }
    true.into()
}
