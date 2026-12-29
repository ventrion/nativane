//! The dialogs of Windows for files, `IFileOpenDialog` and `IFileSaveDialog`.
//!
//! The call that shows one returns only when it is closed, and handles the messages of
//! its thread until then. On the thread of the interface it would keep the turns waiting,
//! and a second dialog over another window would keep the answer of the first. So each has
//! a thread of its own, and nothing but what is in [`Link`] passes between the two.
//!
//! A dialog disables its owner when it comes up and enables it when it goes. That is at any
//! moment for the thread of the interface, which may have another idea by then. So between the
//! two is a window that nobody sees, the [`Stopper`], which also takes the message to close.

use std::cell::RefCell;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nativane_core::Files;
use windows::Win32::Foundation::{
    ERROR_CANCELLED, HANDLE, HWND, LPARAM, LRESULT, MAX_PATH, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Storage::FileSystem::GetLongPathNameW;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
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

use super::class::{FILES_CLASS, create_window_over};
use super::looks::be_aware_of_the_scale;

/// Has a dialog closed, on its thread.
const STOP: u32 = wm::WM_APP;
/// Has the user operate a dialog, or not (`wparam`), on its thread.
const COVER: u32 = wm::WM_APP + 1;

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
    /// The thread of the dialog, once it runs.
    thread: AtomicU32,
    /// Whether the user has confirmed a choice, so the answer is on its way.
    is_chosen: AtomicBool,
    stop: Mutex<Stop>,
    answer: Mutex<Option<Files>>,
}

/// How the thread of the interface has the dialog closed.
#[derive(Default)]
struct Stop {
    is_asked: bool,
    /// Whether the user is kept from the dialog, as something is in front of it.
    is_covered: bool,
    /// The window over which the dialog is, see [`Stopper`], as long as it is there.
    window: Option<isize>,
    /// The window that gets the keyboard from the dialog as that closes, or 0.
    next: isize,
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
        let thread = self.link.thread.load(Ordering::SeqCst);
        // Without a number, Windows would name those of the calling thread.
        let dialog = (thread != 0).then(|| dialog_of(thread)).flatten();
        dialog.filter(|dialog| super::is_visible(*dialog))
    }

    /// Whether the dialog has yet to come up, which it would do in front of everything
    /// and with the keyboard.
    pub fn is_on_its_way(&self) -> bool {
        let is_answered = self.is_answered
            || self.link.is_chosen.load(Ordering::SeqCst)
            || lock(&self.link.answer).is_some();
        // Its thread hides the windows of a minimized one.
        !is_answered
            && self.window().is_none()
            && !super::is_minimized(super::root_owner(self.owner))
    }

    /// Has the user operate the dialog, or not, as its thread gets to it.
    pub fn cover(&self, is_covered: bool) {
        let mut stop = lock(&self.link.stop);
        if stop.is_covered != is_covered {
            stop.is_covered = is_covered;
            stop.post(COVER, usize::from(is_covered));
        }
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

    /// Has its thread, which has the keyboard, hand that on to a window as it closes the
    /// dialog. The thread of the interface would wait for a dialog that does not answer.
    /// `false` for one that has closed already.
    pub fn pass_on(&self, next: HWND) -> bool {
        if !self.is_answered {
            lock(&self.link.stop).next = next.0 as isize;
        }
        !self.is_answered
    }

    /// Has it closed. What it is about to answer is lost. The thread ends soon after.
    pub fn stop(self) -> Option<JoinHandle<()>> {
        let mut stop = lock(&self.link.stop);
        stop.is_asked = true;
        stop.close();
        drop(stop);
        self.thread
    }
}

impl Stop {
    fn close(&self) {
        self.post(STOP, self.next.cast_unsigned());
    }

    fn post(&self, message: u32, wparam: usize) {
        if let Some(window) = self.window {
            let window = Some(window_of(window));
            // SAFETY: takes a handle, valid or not. That of a window that is gone, with
            // its owner for example, only makes the call fail.
            let _ = unsafe { wm::PostMessageW(window, message, WPARAM(wparam), LPARAM(0)) };
        }
    }
}

/// The dialog for files of a thread, on the screen or not: what it asks is over it.
fn dialog_of(thread: u32) -> Option<HWND> {
    let dialogs = dialogs_of(thread);
    // SAFETY: takes a handle, valid or not.
    let owner = |dialog: &HWND| unsafe { wm::GetWindow(*dialog, wm::GW_OWNER) };
    let is_lowest = |dialog: &&HWND| !owner(dialog).is_ok_and(|owner| dialogs.contains(&owner));
    dialogs.iter().find(is_lowest).copied()
}

/// The windows of a thread that are dialogs: that for files, and what it asks.
fn dialogs_of(thread: u32) -> Vec<HWND> {
    unsafe extern "system" fn note(window: HWND, found: LPARAM) -> BOOL {
        let mut class = [0_u16; 16];
        // SAFETY: takes a handle, and a buffer at whose end it cuts the name off.
        let length = unsafe { wm::GetClassNameW(window, &mut class) };
        let name = &class[..usize::try_from(length).unwrap_or(0)];
        // The class of all dialogs.
        if String::from_utf16_lossy(name) == "#32770" {
            // SAFETY: the list below, which is there until the call has returned.
            unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
        }
        true.into()
    }
    let mut found = Vec::new();
    // SAFETY: the function gets the list that it expects, which nothing else uses meanwhile.
    let _ = unsafe { wm::EnumThreadWindows(thread, Some(note), LPARAM(&raw mut found as isize)) };
    found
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
        // Not `is_finished`, after which it still leaves the libraries.
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            let mut message = wm::MSG::default();
            // SAFETY: the handle is that of `thread`, which is there, and `message` is there
            // to write into. The call handles what is sent, and takes nothing that is posted.
            unsafe {
                let limit = left.as_millis() as u32;
                let handles = Some(&[handle][..]);
                let kind = wm::QS_SENDMESSAGE;
                if wm::MsgWaitForMultipleObjects(handles, false, limit, kind) == WAIT_OBJECT_0 {
                    break;
                }
                let sent = wm::PM_NOREMOVE | wm::PM_QS_SENDMESSAGE;
                let _ = wm::PeekMessageW(&mut message, None, 0, 0, sent);
            }
        }
    }
}

// ----------------------------------------------- the thread of the dialog -----

thread_local! {
    /// The dialog of this thread, for [`procedure`].
    static CURRENT: RefCell<Option<IFileDialog>> = const { RefCell::new(None) };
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

/// The window between a dialog and its owner, for as long as this lives: the dialog is over
/// it, it is over the owner, and nobody sees it. It takes [`STOP`] and [`COVER`].
struct Stopper<'a>(&'a Link, HWND);

impl Stopper<'_> {
    /// `None` if the dialog is not wanted any more.
    fn new<'a>(dialog: &IFileDialog, owner: HWND, link: &'a Link) -> Result<Option<Stopper<'a>>> {
        let window = create_window_over(FILES_CLASS, owner)?;
        CURRENT.set(Some(dialog.clone()));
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
    let Some(stopper) = Stopper::new(&dialog, owner, link)? else {
        return Ok(Files::Cancelled);
    };
    // SAFETY: the dialog, its events and the window belong to this thread.
    let shown = unsafe {
        let cookie = dialog.Advise(&events)?;
        let shown = dialog.Show(Some(stopper.1));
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
    Ok(paths_of(&items))
}

fn paths_of(items: &[IShellItem]) -> Files {
    let mut paths = Vec::new();
    let mut nameless = Vec::new();
    for item in items {
        let path = text_of(item, SIGDN_FILESYSPATH).map(long_names);
        match path.map(|path| String::from_utf16(&path)) {
            Ok(Ok(path)) => paths.push(path),
            Ok(Err(_)) => nameless.push(lossy(item, SIGDN_FILESYSPATH)),
            Err(_) => nameless.push(lossy(item, SIGDN_NORMALDISPLAY)),
        }
    }
    if nameless.is_empty() {
        Files::Chosen(paths)
    } else {
        Files::WithoutPath(nameless)
    }
}

/// The path with the long names of its folders and of the file. The shell gives short
/// ones, such as `NATIVA~1`, for a path of more than 260 characters. One that does not
/// fit into `MAX_PATH` has `\\?\` before it, a shorter one not: only a program whose
/// manifest says that it is aware of long paths can open such a path without it, and
/// only where the registry allows it. Where Windows does not tell the long names, the
/// path stays as it is.
fn long_names(path: Vec<u16>) -> Vec<u16> {
    // The shell puts the prefix before a long file that is not there yet.
    let plain = without_prefix(path.clone());
    let long = if plain.contains(&u16::from(b'~')) {
        long_path(&plain).or_else(|| in_long_folder(&plain))
    } else {
        Some(plain)
    };
    long.map_or(path, with_prefix_if_long)
}

/// A file that need not exist, as a SaveDialog names one, in the long form of its
/// folder, which does.
fn in_long_folder(path: &[u16]) -> Option<Vec<u16>> {
    let end = path.iter().rposition(|&unit| unit == u16::from(b'\\'))?;
    let mut long = long_path(&path[..end])?;
    long.extend_from_slice(&path[end..]);
    Some(long)
}

/// With `\\?\` if the path of a disk or a share does not fit into `MAX_PATH`.
fn with_prefix_if_long(path: Vec<u16>) -> Vec<u16> {
    // It counts the zero at the end.
    if path.len() < MAX_PATH as usize {
        return path;
    }
    let (prefix, skipped) = prefix_for(&path);
    prefix
        .encode_utf16()
        .chain(path[skipped..].iter().copied())
        .collect()
}

/// What makes Windows take more than `MAX_PATH` characters, and how many of the path
/// it takes the place of. Nothing for one that has it already.
fn prefix_for(path: &[u16]) -> (&'static str, usize) {
    if starts_with(path, r"\\?\") || starts_with(path, r"\\.\") {
        ("", 0)
    } else if starts_with(path, r"\\") {
        (r"\\?\UNC\", 2)
    } else {
        (r"\\?\", 0)
    }
}

/// The usual form of a path of a disk or a share that begins with `\\?\`.
fn without_prefix(mut path: Vec<u16>) -> Vec<u16> {
    if starts_with(&path, r"\\?\UNC\") {
        path.drain(2..8);
    } else if starts_with(&path, r"\\?\") && path.get(5) == Some(&u16::from(b':')) {
        path.drain(..4);
    }
    path
}

fn starts_with(path: &[u16], prefix: &str) -> bool {
    path.len() >= prefix.len() && prefix.encode_utf16().zip(path).all(|(a, &b)| a == b)
}

/// `GetLongPathNameW` of something that is there, in the form in which it was given.
fn long_path(path: &[u16]) -> Option<Vec<u16>> {
    // It is put before the path for the question and taken from the answer.
    let (prefix, skipped) = prefix_for(path);
    let question: Vec<u16> = prefix
        .encode_utf16()
        .chain(path[skipped..].iter().copied())
        .chain([0])
        .collect();
    // The most that a path of Windows has.
    let mut answer = vec![0; 32_768];
    // SAFETY: the question ends with a zero, and the answer is written into the slice.
    let length = unsafe { GetLongPathNameW(PCWSTR(question.as_ptr()), Some(&mut answer)) };
    let answer = answer.get(prefix.len()..length as usize)?;
    // 0 says that there is no such thing.
    (length != 0).then(|| [&path[..skipped], answer].concat())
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

/// Closes a dialog that comes up although it is not wanted any more.
#[implement(IFileDialogEvents)]
struct Events(Arc<Link>);

impl Events {
    /// While the dialog opens, when it cannot be closed yet, and later again.
    fn note(&self) {
        let stop = lock(&self.0.stop);
        if stop.is_asked {
            stop.close();
        }
    }
}

impl IFileDialogEvents_Impl for Events_Impl {
    fn OnFileOk(&self, _: Ref<IFileDialog>) -> Result<()> {
        self.0.is_chosen.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn OnFolderChanging(&self, _: Ref<IFileDialog>, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }

    fn OnFolderChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        self.note();
        Ok(())
    }

    fn OnSelectionChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        self.note();
        Ok(())
    }

    fn OnShareViolation(
        &self,
        _: Ref<IFileDialog>,
        _: Ref<IShellItem>,
    ) -> Result<FDE_SHAREVIOLATION_RESPONSE> {
        Ok(FDESVR_DEFAULT)
    }

    fn OnTypeChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        self.note();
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

/// The windows that [`cover`] has disabled, and what had the keyboard then.
struct Covered {
    windows: Vec<HWND>,
    focus: HWND,
}

thread_local! {
    static COVERED: RefCell<Option<Covered>> = const { RefCell::new(None) };
}

/// Disables the dialog of this thread and what it asks, or enables them again.
fn cover(is_covered: bool) {
    if is_covered {
        let focus = super::focus();
        // SAFETY: takes nothing. A menu would go on taking input.
        let _ = unsafe { wm::EndMenu() };
        let mut windows = dialogs_of(this_thread());
        windows.retain(|window| super::is_enabled(*window));
        for window in &windows {
            super::enable(*window, false);
        }
        COVERED.set(Some(Covered { windows, focus }));
    } else if let Some(covered) = COVERED.take() {
        for window in &covered.windows {
            super::enable(*window, true);
        }
        // Windows may have given one of them the keyboard meanwhile, and does not again.
        if covered.windows.contains(&super::active_window()) && !covered.focus.is_invalid() {
            super::set_focus(covered.focus);
        }
    }
}

/// The procedure of the window that takes [`STOP`] and [`COVER`]. It runs in whatever loop
/// the dialog has, also that of a question of its own.
pub(super) unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == STOP {
        // Before the dialog goes, or Windows would choose a window of another program.
        if wparam.0 != 0 {
            super::bring_to_front(window_of(wparam.0.cast_signed()));
        }
        // Nothing is borrowed while Windows is called, which may come back here.
        let dialog = CURRENT.with_borrow(Clone::clone);
        if let Some((dialog, open)) = dialog.zip(dialog_of(this_thread())) {
            close(&dialog, open);
        }
        return LRESULT(0);
    }
    if message == COVER {
        cover(wparam.0 != 0);
        return LRESULT(0);
    }
    // SAFETY: passes on what Windows has called this with.
    unsafe { wm::DefWindowProcW(window, message, wparam, lparam) }
}

/// Closes a dialog, and before that the menu and the questions that it has open, such as
/// whether to replace a file: each of them has a loop of its own, and as long as one runs, the
/// dialog cannot return.
fn close(dialog: &IFileDialog, window: HWND) {
    // SAFETY: the windows and the dialog are those of this thread. The message is that of the
    // button to cancel, in case that `Close` comes too early; it is lost with the window.
    unsafe {
        let _ = wm::EndMenu();
        for question in dialogs_of(this_thread()) {
            if question != window && super::is_visible(question) {
                let _ = wm::EndDialog(question, wm::IDCANCEL.0 as isize);
            }
        }
        let _ = dialog.Close(cancelled());
        let cancel = WPARAM(wm::IDCANCEL.0 as usize);
        let _ = wm::PostMessageW(Some(window), wm::WM_COMMAND, cancel, LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    use windows::Win32::UI::Shell::SHCreateItemFromParsingName;

    use super::*;

    fn item(name: &[u16]) -> IShellItem {
        let name: Vec<u16> = name.iter().copied().chain([0]).collect();
        // SAFETY: the name ends with a zero, and this thread has entered an apartment.
        unsafe { SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None) }.unwrap()
    }

    #[test]
    fn one_item_without_a_path_that_is_a_text_spoils_the_choice() {
        let _apartment = Apartment::enter().unwrap();
        let folder = std::env::temp_dir();
        let folder = folder.join(format!("nativane-names-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // Half of a pair of UTF-16, which a name on Windows may have.
        let half = [u16::from(b'b'), 0xd800, u16::from(b'd')];
        let half = folder.join(OsString::from_wide(&half));
        let good = folder.join("a b é.txt");
        std::fs::write(&good, "").unwrap();
        std::fs::write(&half, "").unwrap();
        let wide = |path: &std::path::Path| path.as_os_str().encode_wide().collect::<Vec<_>>();
        let [good_item, half_item] = [&good, &half].map(|path| item(&wide(path)));
        // This PC, which is no folder of the disk.
        let nowhere: Vec<u16> = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"
            .encode_utf16()
            .collect();
        // The shell has the long names, the folder for temporary files may not.
        let path = std::fs::canonicalize(&good).unwrap();
        let path = path
            .to_str()
            .unwrap()
            .trim_start_matches(r"\\?\")
            .to_owned();
        let alone = paths_of(std::slice::from_ref(&good_item));
        let all = paths_of(&[good_item, half_item, item(&nowhere)]);
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!(alone, Files::Chosen(vec![path]));
        let Files::WithoutPath(names) = all else {
            panic!("{all:?}");
        };
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(names[0].ends_with("b\u{fffd}d"), "{names:?}");
        assert!(!names[1].is_empty() && !names[1].contains('?'), "{names:?}");
    }

    #[test]
    fn short_names_become_long_ones_in_every_form_of_a_path() {
        let folder = std::env::temp_dir();
        let folder = std::fs::canonicalize(folder).unwrap();
        let folder = folder.to_str().unwrap().trim_start_matches(r"\\?\");
        let top = format!(r"{folder}\nativane-long-{}", std::process::id());
        let deep = format!(r"{top}\{}\{}", "a".repeat(150), "b".repeat(150));
        std::fs::create_dir_all(&deep).unwrap();
        let file = format!(r"{deep}\a long name.document");
        std::fs::write(&file, "").unwrap();
        let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let long = |text: &str| String::from_utf16(&long_names(wide(text))).unwrap();
        let short = |text: &str| {
            let question = wide(&format!("\\\\?\\{text}\0"));
            let mut answer = vec![0; 32_768];
            // SAFETY: the question ends with a zero, the answer goes into the slice.
            let length = unsafe { GetShortPathNameW(PCWSTR(question.as_ptr()), Some(&mut answer)) };
            let answer = String::from_utf16(&answer[4..length as usize]).unwrap();
            assert!(
                answer.contains('~'),
                "the disk has no short names: {answer}"
            );
            answer
        };
        let short_file = short(&file);
        // The administrative share of the disk, which the tests on GitHub may use.
        let share = |path: &str| format!(r"\\localhost\{}${}", &path[..1], &path[2..]);
        let verbatim = |path: &str| format!(r"\\?\{path}");
        let unc = |path: &str| format!(r"\\?\UNC\{}", &share(path)[2..]);
        // A file that is not there yet, and a name with a `~` of its own.
        let new = |folder: &str| format!(r"{folder}\new~1.document");
        // What Windows cannot tell the long names of stays as it was.
        let nowhere = r"C:\nowhere~1\new~1";
        let mut results = vec![
            (long(&short_file), verbatim(&file)),
            (long(&verbatim(&short_file)), verbatim(&file)),
            (long(&share(&short_file)), unc(&file)),
            (long(&new(&short(&deep))), verbatim(&new(&deep))),
            (long(&new(&share(&short(&deep)))), unc(&new(&deep))),
            (long(&verbatim(&new(&deep))), verbatim(&new(&deep))),
            (long(&unc(&new(&deep))), unc(&new(&deep))),
            (long(nowhere), nowhere.into()),
            (long(&verbatim(nowhere)), verbatim(nowhere)),
        ];
        // 259 characters of UTF-16 and a zero fit into `MAX_PATH`, 260 do not.
        for units in [259, 260] {
            let name = "é a".to_owned() + &"x".repeat(units - wide(&top).len() - 4);
            let path = format!(r"{top}\{name}");
            assert_eq!(wide(&path).len(), units);
            std::fs::write(&path, "").unwrap();
            let expected = if units < 260 {
                path.clone()
            } else {
                verbatim(&path)
            };
            results.push((long(&short(&path)), expected.clone()));
            results.push((long(&path), expected.clone()));
            results.push((long(&verbatim(&path)), expected));
        }
        std::fs::remove_dir_all(verbatim(&top)).unwrap();
        for (given, expected) in results {
            assert_eq!(given, expected);
        }
    }
}
