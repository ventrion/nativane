//! The calls of Windows for the pointer and keys of an agent: what is at a place, messages
//! that are posted to a window of this thread, and the hook that sees them come.
//!
//! A posted message carries a mark in the half of its `wParam` that no message of the mouse or
//! the keyboard uses. The hook of the thread takes it off as a loop, whosever it is, takes the
//! message out of the queue. So nothing of the person is ever mistaken for it, and nothing that
//! is no longer wanted arrives. For as long as the message is handled, the thread has the keys
//! that belong to it, and no other thread does.
//!
//! Loops that take only some messages, such as those of one window, leave what the backend has
//! posted to itself in the queue. So another thread, the [`Beat`], sends something as well when
//! nothing comes: whatever a loop asks Windows for, it is given what was sent first.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, FILETIME, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateRectRgn, DeleteObject, GetWindowRgn, PtInRegion, RGN_ERROR,
    ScreenToClient,
};
use windows::Win32::System::SystemServices::SS_NOTIFY;
use windows::Win32::System::Threading::{
    CloseThreadpoolTimer, CreateThreadpoolTimer, GetCurrentProcessId, GetCurrentThreadId,
    PTP_CALLBACK_INSTANCE, PTP_TIMER, SetThreadpoolTimer, WaitForThreadpoolTimerCallbacks,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Controls::{EM_GETPASSWORDCHAR, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, GetKeyboardLayout, GetKeyboardState, HKL, MAPVK_VK_TO_VSC,
    MapVirtualKeyExW, SetKeyboardState, TME_CANCEL, TME_LEAVE, TME_NONCLIENT, TME_QUERY,
    TRACKMOUSEEVENT, TRACKMOUSEEVENT_FLAGS, ToUnicodeEx, TrackMouseEvent, VIRTUAL_KEY, VK_CAPITAL,
    VK_CONTROL, VK_ESCAPE, VK_F10, VK_LBUTTON, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MBUTTON, VK_MENU, VK_PACKET, VK_PROCESSKEY, VK_RBUTTON, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
    VK_RWIN, VK_SHIFT, VK_XBUTTON1, VK_XBUTTON2, VkKeyScanExW,
};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{BOOL, PCWSTR, w};

use super::host::{has_style, is_own_window};
use super::{active_window, class_name, contains, is_visible, owner, top};

// ------------------------------------------------------ what is there -----

/// What the user would reach at a place of a window, of this thread's windows alone. Those of
/// other programs in front of it do not count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Found {
    /// This window, and what it says is there, such as [`CLIENT`].
    Window(HWND, u32),
    /// One that belongs to another thread, or to another process.
    Foreign(HWND),
    /// One that takes no input.
    Disabled(HWND),
    Nothing,
}

/// The inside of a window.
pub(crate) const CLIENT: u32 = wm::HTCLIENT;

/// Whether this part of a window is for its content: the inside, a scroll bar or a border that
/// does nothing. With the others the user moves, sizes or closes the window, in a loop that
/// follows the real pointer.
pub(crate) fn is_for_content(part: u32) -> bool {
    [wm::HTCLIENT, wm::HTVSCROLL, wm::HTHSCROLL, wm::HTBORDER].contains(&part)
}

/// Both numbers of a place as messages have them.
fn packed(x: i32, y: i32) -> isize {
    let low = |n: i32| (n as u32) & 0xffff;
    (low(x) | (low(y) << 16)) as i32 as isize
}

/// What is at this place of the screen in a window.
pub(crate) fn window_at(root: HWND, (x, y): (i32, i32)) -> Found {
    find_in(root, POINT { x, y }).unwrap_or(Found::Nothing)
}

/// As Windows looks for the window below the pointer: the one in front first, and through
/// those that say that they are transparent.
fn find_in(window: HWND, at: POINT) -> Option<Found> {
    if !is_visible(window) || !covers(window, at) {
        return None;
    }
    if !is_own_window(window) {
        return Some(Found::Foreign(window));
    }
    if has_style(window, wm::WS_DISABLED) {
        return Some(Found::Disabled(window));
    }
    let mut inside = at;
    let mut client = RECT::default();
    // SAFETY: take a handle, valid or not, and places for the answers.
    let is_inside = unsafe {
        ScreenToClient(window, &mut inside).as_bool()
            && wm::GetClientRect(window, &mut client).is_ok()
    };
    if is_inside && has(&client, inside) {
        // All of them first: asking one may change their order.
        for child in children(window) {
            if let Some(found) = find_in(child, at) {
                return Some(found);
            }
        }
    }
    let place = Some(LPARAM(packed(at.x, at.y)));
    // SAFETY: the message has no pointers, and the window is one of this thread.
    let part = unsafe { wm::SendMessageW(window, wm::WM_NCHITTEST, None, place) };
    (part.0 as i32 != wm::HTTRANSPARENT).then_some(Found::Window(window, part.0 as u32))
}

fn children(window: HWND) -> Vec<HWND> {
    // SAFETY: take handles, valid or not.
    let first = unsafe { wm::GetWindow(window, wm::GW_CHILD) }.ok();
    std::iter::successors(first, |child| {
        // SAFETY: as above.
        unsafe { wm::GetWindow(*child, wm::GW_HWNDNEXT) }.ok()
    })
    .collect()
}

fn has(area: &RECT, at: POINT) -> bool {
    (area.left..area.right).contains(&at.x) && (area.top..area.bottom).contains(&at.y)
}

/// Whether a window is at this place of the screen, with the shape that it has given itself.
fn covers(window: HWND, at: POINT) -> bool {
    let mut area = RECT::default();
    // SAFETY: takes a handle, valid or not, and a place for the answer.
    let is_known = unsafe { wm::GetWindowRect(window, &mut area) }.is_ok();
    if !is_known || !has(&area, at) {
        return false;
    }
    // SAFETY: takes a handle, valid or not.
    let styles = unsafe { wm::GetWindowLongPtrW(window, wm::GWL_EXSTYLE) } as u32;
    let through = (wm::WS_EX_LAYERED | wm::WS_EX_TRANSPARENT).0;
    if styles & through == through {
        return false;
    }
    // SAFETY: the region is made and deleted here, and the window keeps its own.
    unsafe {
        let shape = CreateRectRgn(0, 0, 0, 0);
        let has_shape = GetWindowRgn(window, shape) != RGN_ERROR;
        let is_in = PtInRegion(shape, at.x - area.left, at.y - area.top).as_bool();
        let _ = DeleteObject(shape.into());
        !has_shape || is_in
    }
}

/// Where a place in the inside of a window is on the screen.
pub(crate) fn on_screen(window: HWND, (x, y): (i32, i32)) -> (i32, i32) {
    let mut at = POINT { x, y };
    // SAFETY: takes a handle, valid or not, and a place for the answer.
    let _ = unsafe { ClientToScreen(window, &mut at) };
    (at.x, at.y)
}

/// Another window of the application that lies over a window at a place, as it belongs to
/// that, such as one that a control has opened. Not the small ones with a hint.
pub(crate) fn popup_over(root: HWND, (x, y): (i32, i32)) -> Option<HWND> {
    let belongs = |window: &HWND| owners(*window).any(|owner| owner == root);
    let mut all = windows_of_thread().into_iter();
    all.find(|window| {
        is_visible(*window)
            && covers(*window, POINT { x, y })
            && belongs(window)
            && !class_name(*window).contains("tooltip")
    })
}

/// Whether the list of a combo box is open, which has the keys of that.
pub(crate) fn is_a_list_open() -> bool {
    let mut all = windows_of_thread().into_iter();
    all.any(|window| is_visible(window) && class_name(window) == "ComboLBox")
}

unsafe extern "system" fn note(window: HWND, all: LPARAM) -> BOOL {
    // SAFETY: the two functions below give a vector that nobody else uses meanwhile.
    if let Some(all) = unsafe { (all.0 as *mut Vec<HWND>).as_mut() } {
        all.push(window);
    }
    true.into()
}

/// The windows of this thread that are in no other.
fn windows_of_thread() -> Vec<HWND> {
    let mut all = Vec::<HWND>::new();
    // SAFETY: `all` is there until the call returns, and `note` uses it as what it is.
    let _ = unsafe {
        let place = LPARAM(&raw mut all as isize);
        wm::EnumThreadWindows(GetCurrentThreadId(), Some(note), place)
    };
    all
}

/// All windows of the session that are in no other, whosever they are.
fn windows_of_all() -> Vec<HWND> {
    let mut all = Vec::<HWND>::new();
    // SAFETY: as above.
    let _ = unsafe { wm::EnumWindows(Some(note), LPARAM(&raw mut all as isize)) };
    all
}

/// The windows that a window is over, as it belongs to them. There is no end if a program
/// makes a circle.
fn owners(window: HWND) -> impl Iterator<Item = HWND> {
    std::iter::successors(owner(window), |next| owner(*next)).take(16)
}

/// How this thread has come to have its input together with another one: the same keys, the
/// same focus and the same active window, whichever of the two a window belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Joined {
    /// A window of the other is over one of this thread, such as a dialog for files.
    Over,
    /// One is in a window of the other, such as that of the browser of WebView2, or a program
    /// has asked for it (`AttachThreadInput`).
    Otherwise,
}

/// Windows has no function that tells it. It joins two threads as soon as a window of one is
/// in or over one of the other, which can be looked at. What a program or a hook has joined
/// shows once one of the windows is active, as both threads name the same one then.
pub(crate) fn joined(root: HWND) -> Option<Joined> {
    let is_foreign = |window: HWND| !is_own_window(window);
    let own = windows_of_thread();
    let has_foreign = |window: &HWND| {
        let mut all = Vec::<HWND>::new();
        // SAFETY: `all` is there until the call returns, and `note` uses it as what it is.
        let _ = unsafe {
            let place = LPARAM(&raw mut all as isize);
            wm::EnumChildWindows(Some(*window), Some(note), place)
        };
        all.into_iter().chain(owners(*window)).any(is_foreign)
    };
    if is_foreign(root) || own.iter().any(has_foreign) {
        return Some(Joined::Otherwise);
    }
    let mut others = windows_of_all();
    others.retain(|window| is_foreign(*window));
    let is_over = |window: &HWND| owners(*window).any(is_own_window);
    if others.iter().any(is_over) {
        return Some(Joined::Over);
    }
    // SAFETY: takes nothing.
    let ours = of_thread(unsafe { GetCurrentThreadId() })?;
    // SAFETY: takes a handle, valid or not.
    let thread = |window: &HWND| unsafe { wm::GetWindowThreadProcessId(*window, None) };
    let threads: HashSet<u32> = others.iter().map(thread).collect();
    let is_same = |one: HWND, other: HWND| !one.is_invalid() && one == other;
    let has_same = |other: wm::GUITHREADINFO| {
        is_same(ours.hwndActive, other.hwndActive)
            || is_same(ours.hwndFocus, other.hwndFocus)
            || is_same(ours.hwndCapture, other.hwndCapture)
    };
    let mut all = threads.into_iter().filter(|thread| *thread != 0);
    let is_joined = all.any(|thread| of_thread(thread).is_some_and(has_same));
    is_joined.then_some(Joined::Otherwise)
}

/// What Windows tells of the input of a thread.
fn of_thread(thread: u32) -> Option<wm::GUITHREADINFO> {
    let mut info = wm::GUITHREADINFO {
        cbSize: size_of::<wm::GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe { wm::GetGUIThreadInfo(thread, &mut info) }.ok()?;
    Some(info)
}

/// The window that the user moves or sizes: Windows has a loop then in which it follows the
/// real pointer.
pub(crate) fn moving() -> Option<HWND> {
    // SAFETY: takes nothing.
    let info = of_thread(unsafe { GetCurrentThreadId() })?;
    let is_moving = info.flags.0 & wm::GUI_INMOVESIZE.0 != 0;
    is_moving.then_some(info.hwndMoveSize)
}

/// The window of this thread that gets the pointer wherever it is.
pub(crate) fn capture() -> Option<HWND> {
    // SAFETY: takes nothing.
    let window = unsafe { GetCapture() };
    (!window.is_invalid()).then_some(window)
}

/// Who has the keyboard, in the eyes of a window of this thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum KeyboardAt {
    /// This window has it, or gets it once the person comes back to the application.
    Here,
    /// Another window of this thread, in which the person may be typing.
    Beside,
    /// Another program or thread.
    Away,
    /// A window of this thread is in front and is not the active one yet: Windows is in the
    /// middle of bringing it there, and it may be this one.
    Changing,
}

pub(crate) fn keyboard_at(window: HWND) -> KeyboardAt {
    // Each is asked once, as other programs can change it at any time, also between the two.
    // SAFETY: takes nothing.
    let front = unsafe { wm::GetForegroundWindow() };
    keyboard_with(top(window), active_window(), front, is_own_window(front))
}

fn keyboard_with(window: HWND, active: HWND, front: HWND, is_front_ours: bool) -> KeyboardAt {
    if active == window && !active.is_invalid() {
        KeyboardAt::Here
    } else if !is_front_ours {
        KeyboardAt::Away
    } else if front == active {
        KeyboardAt::Beside
    } else {
        KeyboardAt::Changing
    }
}

/// Whether the person holds a button of the mouse or a key, of whatever program.
pub(crate) fn is_anything_held() -> bool {
    // What programs make for characters and input methods is no key.
    let keys = (1..0xff).filter(|key| ![VK_PACKET.0, VK_PROCESSKEY.0].contains(key));
    // SAFETY: takes a number.
    keys.into_iter()
        .any(|key| unsafe { GetAsyncKeyState(key.into()) } < 0)
}

/// Whether the person holds a button of the mouse. Windows tells of those of the device, which
/// may be swapped for the programs.
pub(crate) fn is_button_held() -> bool {
    let buttons = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2];
    buttons.into_iter().any(is_held)
}

fn is_held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: takes a number.
    unsafe { GetAsyncKeyState(key.0.into()) < 0 }
}

/// Whether the person does something in the application with a button that they hold. They may
/// have let go of it already, which the thread does not know yet.
pub(crate) fn is_person_pressing() -> bool {
    let state = state();
    let is_theirs = state.is_person_last.get() || state.is_person_interrupted.get();
    is_theirs && (is_button_held() || is_waiting(wm::QS_MOUSEBUTTON))
}

/// What the person has pressed is over, though the thread has not heard of it: no loop asks for
/// that.
pub(crate) fn forget_press_of_person() {
    let state = state();
    state.is_person_last.set(false);
    state.is_person_interrupted.set(false);
}

/// Whether the person has pressed or let go of something of these kinds that the thread has not
/// heard of yet. What is posted does not count. `GetInputState` tells only of what nobody has
/// asked for.
fn is_waiting(kinds: wm::QUEUE_STATUS_FLAGS) -> bool {
    // SAFETY: takes a number.
    let all = unsafe { wm::GetQueueStatus(kinds) };
    all >> 16 & kinds.0 != 0
}

/// Whether the pointer is taken for what the person does, such as a list that they have opened,
/// or is about to be.
pub(crate) fn has_person_the_pointer() -> bool {
    state().is_capture_theirs.get() && capture().is_some() || is_person_pressing()
}

/// Whether the person is in a loop of Windows that takes each release of a button, or the key
/// Escape, for the own one, whatever window it is for: they move a window, have a menu open, or
/// drag something out of a control.
pub(crate) fn is_person_in_a_loop() -> bool {
    let state = state();
    state.is_loop_theirs.get() && super::has_windows_the_keys()
        || state.is_capture_theirs.get() && drag_window().is_some()
}

/// The window that is moved or sized because of what was given from here.
pub(crate) fn moving_from_here() -> Option<HWND> {
    moving().filter(|_| !state().is_loop_theirs.get())
}

/// Whether the person has pressed something, and no program has made the message up, as one does
/// that draws the title of its window itself.
fn is_press_of_person(message: &wm::MSG) -> bool {
    // After a short one the release is in the queue. One of the other kind says nothing.
    match message.message {
        wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN => {
            is_held(VIRTUAL_KEY(message.wParam.0 as u16)) || is_waiting(wm::QS_KEY)
        }
        wm::WM_LBUTTONDOWN
        | wm::WM_LBUTTONDBLCLK
        | wm::WM_RBUTTONDOWN
        | wm::WM_RBUTTONDBLCLK
        | wm::WM_MBUTTONDOWN
        | wm::WM_MBUTTONDBLCLK
        | wm::WM_XBUTTONDOWN
        | wm::WM_XBUTTONDBLCLK
        | wm::WM_NCLBUTTONDOWN
        | wm::WM_NCLBUTTONDBLCLK
        | wm::WM_NCRBUTTONDOWN
        | wm::WM_NCRBUTTONDBLCLK
        | wm::WM_NCMBUTTONDOWN
        | wm::WM_NCMBUTTONDBLCLK
        | wm::WM_NCXBUTTONDOWN
        | wm::WM_NCXBUTTONDBLCLK => is_button_held() || is_waiting(wm::QS_MOUSEBUTTON),
        // A finger or a pen, of which Windows makes a button afterwards.
        wm::WM_POINTERDOWN | wm::WM_NCPOINTERDOWN => true,
        _ => false,
    }
}

/// Whether the person goes on with what they have pressed: they let go of it, or move the mouse
/// with a button held. Only then it has the effect that it did not have at once.
fn is_from_a_press_before(message: &wm::MSG) -> bool {
    match message.message {
        wm::WM_KEYUP
        | wm::WM_SYSKEYUP
        | wm::WM_LBUTTONUP
        | wm::WM_RBUTTONUP
        | wm::WM_MBUTTONUP
        | wm::WM_XBUTTONUP
        | wm::WM_NCLBUTTONUP
        | wm::WM_NCRBUTTONUP
        | wm::WM_NCMBUTTONUP
        | wm::WM_NCXBUTTONUP
        | wm::WM_POINTERUP
        | wm::WM_NCPOINTERUP => true,
        wm::WM_MOUSEMOVE | wm::WM_NCMOUSEMOVE => is_button_held() || is_waiting(wm::QS_MOUSEBUTTON),
        _ => false,
    }
}

/// Whether what has the focus hides what is typed.
pub(crate) fn is_password(control: HWND) -> bool {
    let is_field = class_name(control).to_ascii_lowercase().contains("edit");
    // SAFETY: the message has no pointers. A window that does not know it answers 0.
    let sign = || unsafe { wm::SendMessageW(control, EM_GETPASSWORDCHAR, None, None) };
    is_field && has_style(control, wm::WINDOW_STYLE(wm::ES_PASSWORD as u32)) || sign().0 != 0
}

/// Whether Windows tells a window of a double click as such. Of one on its frame it always
/// does.
pub(crate) fn takes_double_clicks(window: HWND, part: u32) -> bool {
    // SAFETY: takes a handle, valid or not.
    let styles = unsafe { wm::GetClassLongPtrW(window, wm::GCL_STYLE) } as u32;
    part != CLIENT || styles & wm::CS_DBLCLKS.0 != 0
}

/// Asks a window whether it wants a press, as Windows does before each, and tells those around
/// it. Returns whether it does.
fn announce(window: HWND, part: u32, button: Button, at: (i32, i32)) -> bool {
    let message = button.message(part, Press::Down).0;
    let top = super::top(window);
    // SAFETY: the messages have no pointers.
    unsafe {
        let what = packed(part as i32, message as i32);
        let who = Some(WPARAM(top.0 as usize));
        let answer = wm::SendMessageW(window, wm::WM_MOUSEACTIVATE, who, Some(LPARAM(what)));
        let refusals = [wm::MA_ACTIVATEANDEAT, wm::MA_NOACTIVATEANDEAT];
        if refusals.iter().any(|no| answer.0 == *no as isize) {
            return false;
        }
        let mut inner = window;
        while part == CLIENT && inner != top && is_told_of_presses(inner) {
            let around = super::parent(inner);
            if !is_own_window(around) {
                break;
            }
            let mut place = POINT { x: at.0, y: at.1 };
            let _ = ScreenToClient(around, &mut place);
            let place = LPARAM(packed(place.x, place.y));
            let what = Some(WPARAM(message as usize));
            wm::SendMessageW(around, wm::WM_PARENTNOTIFY, what, Some(place));
            inner = around;
        }
    }
    true
}

/// Whether the window around one hears of a press in it.
fn is_told_of_presses(window: HWND) -> bool {
    // SAFETY: takes a handle, valid or not.
    let styles = unsafe { wm::GetWindowLongPtrW(window, wm::GWL_EXSTYLE) } as u32;
    styles & wm::WS_EX_NOPARENTNOTIFY.0 == 0
}

// ------------------------------------------------------- the keyboard -----

/// What is held, in the eyes of the windows of this thread, while one of them handles a
/// message.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Held {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// Whether that is the right one, which types the third character of a key.
    pub is_alt_gr: bool,
    pub button: Option<Button>,
    /// Another key, by its number.
    pub key: Option<u16>,
}

/// A button of the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Button {
    Left,
    Right,
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Press {
    Down,
    /// The second one of a double click.
    Again,
    Up,
}

impl Button {
    fn message(self, part: u32, press: Press) -> (u32, WPARAM) {
        use Press::{Again, Down, Up};
        let inside = match (self, press) {
            (Button::Left, Down) => wm::WM_LBUTTONDOWN,
            (Button::Left, Again) => wm::WM_LBUTTONDBLCLK,
            (Button::Left, Up) => wm::WM_LBUTTONUP,
            (Button::Right, Down) => wm::WM_RBUTTONDOWN,
            (Button::Right, Again) => wm::WM_RBUTTONDBLCLK,
            (Button::Right, Up) => wm::WM_RBUTTONUP,
        };
        match part {
            CLIENT => (inside, WPARAM(0)),
            // Those of the frame have the same order.
            _ => (
                inside - wm::WM_MOUSEMOVE + wm::WM_NCMOUSEMOVE,
                WPARAM(part as usize),
            ),
        }
    }
}

type Keyboard = [u8; 256];
const DOWN: u8 = 0x80;

fn keyboard() -> Keyboard {
    let mut keys = [0; 256];
    // SAFETY: the array is there for the call to write into.
    let _ = unsafe { GetKeyboardState(&mut keys) };
    keys
}

/// Gives this thread these keys. The documentation of Windows: no other thread sees them.
fn set_keyboard(keys: &Keyboard) {
    // SAFETY: the array is there until the call returns.
    let _ = unsafe { SetKeyboardState(keys) };
}

fn set(keys: &mut Keyboard, key: VIRTUAL_KEY, is_down: bool) {
    if let Some(key) = keys.get_mut(usize::from(key.0)) {
        let is_on = *key & 1 != 0;
        // Each press of a key also turns it on or off.
        *key = match is_down {
            true => DOWN | u8::from(!is_on),
            false => u8::from(is_on),
        };
    }
}

impl Held {
    /// What a user has done to the keyboard who holds this and nothing else.
    fn on(&self, mut keys: Keyboard) -> Keyboard {
        let is_right = self.is_alt_gr;
        let all = [
            (VK_SHIFT, self.shift),
            (VK_LSHIFT, self.shift),
            (VK_RSHIFT, false),
            (VK_CONTROL, self.ctrl),
            (VK_LCONTROL, self.ctrl),
            (VK_RCONTROL, false),
            (VK_MENU, self.alt),
            (VK_LMENU, self.alt && !is_right),
            (VK_RMENU, self.alt && is_right),
            (VK_LWIN, false),
            (VK_RWIN, false),
            (VK_LBUTTON, self.button == Some(Button::Left)),
            (VK_RBUTTON, self.button == Some(Button::Right)),
        ];
        for (key, is_down) in all {
            set(&mut keys, key, is_down);
        }
        if let Some(key) = self.key {
            set(&mut keys, VIRTUAL_KEY(key), true);
        }
        // Else it would make a capital letter of a small one.
        if let Some(key) = keys.get_mut(usize::from(VK_CAPITAL.0)) {
            *key = 0;
        }
        keys
    }

    /// As the messages of the mouse tell it.
    fn flags(&self) -> usize {
        const LEFT: usize = 0x1;
        const RIGHT: usize = 0x2;
        const SHIFT: usize = 0x4;
        const CONTROL: usize = 0x8;
        let button = match self.button {
            Some(Button::Left) => LEFT,
            Some(Button::Right) => RIGHT,
            None => 0,
        };
        let with = |is_held, flag| if is_held { flag } else { 0 };
        button | with(self.shift, SHIFT) | with(self.ctrl, CONTROL)
    }
}

/// A key of the keyboard of the user, or a character that none types.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Key {
    /// Its number in Windows.
    pub number: u16,
    scan: u32,
    is_extended: bool,
}

/// Those that the keyboards of today have twice, once beside the numbers.
const EXTENDED: std::ops::RangeInclusive<u16> = 0x21..=0x2e;

impl Key {
    pub fn of(number: u16) -> Key {
        // SAFETY: takes numbers, and the layout of this thread.
        let scan = unsafe { MapVirtualKeyExW(number.into(), MAPVK_VK_TO_VSC, Some(layout())) };
        Key {
            number,
            scan,
            is_extended: EXTENDED.contains(&number) || number == VK_RMENU.0,
        }
    }

    /// What stands for a character that is on no key, as Windows does it for the panel with
    /// emoji.
    pub fn without_a_key() -> Key {
        Key {
            number: VK_PACKET.0,
            scan: 0,
            is_extended: false,
        }
    }

    /// The message that this key goes down or up, with what is held then.
    fn message(self, held: Held, is_down: bool) -> (u32, WPARAM, LPARAM) {
        // AltGr is two keys, and as such no Alt.
        let is_alt = held.alt && !held.ctrl;
        let is_system = is_alt || self.number == VK_F10.0 && !held.ctrl;
        let message = match (is_system, is_down) {
            (false, true) => wm::WM_KEYDOWN,
            (false, false) => wm::WM_KEYUP,
            (true, true) => wm::WM_SYSKEYDOWN,
            (true, false) => wm::WM_SYSKEYUP,
        };
        let flag = |is_so: bool, bit: u32| if is_so { 1_u32 << bit } else { 0 };
        let more = 1
            | (self.scan & 0xff) << 16
            | flag(self.is_extended, 24)
            | flag(is_alt, 29)
            | flag(!is_down, 30)
            | flag(!is_down, 31);
        // Windows has one number for both of these.
        let number = match self.number == VK_RMENU.0 {
            true => VK_MENU.0,
            false => self.number,
        };
        let more = LPARAM(more as i32 as isize);
        (message, WPARAM(number.into()), more)
    }
}

fn layout() -> HKL {
    // SAFETY: takes a number, and 0 is this thread.
    unsafe { GetKeyboardLayout(0) }
}

/// The key that types a character, and what has to be held for it, if the keyboard has one in
/// the layout of this thread. Not one that waits for another key.
pub(crate) fn key_for(character: char) -> Option<(u16, Held)> {
    let mut units = [0; 2];
    let [unit] = *character.encode_utf16(&mut units) else {
        return None;
    };
    // SAFETY: takes a number and the layout.
    let found = unsafe { VkKeyScanExW(unit, layout()) };
    let [number, with] = found.to_le_bytes();
    let held = Held {
        shift: with & 1 != 0,
        ctrl: with & 2 != 0,
        alt: with & 4 != 0,
        is_alt_gr: with & 4 != 0,
        ..Held::default()
    };
    let is_known = found != -1 && with < 8 && held.ctrl == held.alt;
    (is_known && typed(number.into(), held) == [unit]).then_some((number.into(), held))
}

/// What a key types with this held.
pub(crate) fn typed(number: u16, held: Held) -> Vec<u16> {
    /// Windows forgets that it was asked, as the user may be in the middle of a character.
    const FORGET: u32 = 1 << 2;
    let mut text = [0; 8];
    let held = Held {
        key: Some(number),
        ..held
    };
    let keys = held.on([0; 256]);
    let scan = Key::of(number).scan;
    // SAFETY: the slices are there until the call returns.
    let length = unsafe {
        ToUnicodeEx(
            number.into(),
            scan,
            &keys,
            &mut text,
            FORGET,
            Some(layout()),
        )
    };
    let length = usize::try_from(length).unwrap_or(0);
    text.get(..length).unwrap_or_default().to_vec()
}

// ------------------------------------------------- what is on its way -----

/// What a window is to get.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    /// The pointer is here now, on the screen.
    Move {
        part: u32,
        at: (i32, i32),
    },
    /// A button does something here.
    Button {
        button: Button,
        press: Press,
        part: u32,
        at: (i32, i32),
    },
    /// The wheel turns by one notch here.
    Wheel {
        is_down: bool,
        at: (i32, i32),
    },
    /// The pointer has left the window.
    Leave(Left),
    Key {
        key: Key,
        is_down: bool,
    },
    /// A character, or half of one, that no key types.
    Character(u16),
}

/// How a window is told that the pointer has left it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Left(u32);

impl Event {
    /// Where the pointer is then.
    fn place(self) -> Option<(i32, i32)> {
        match self {
            Event::Move { at, .. } | Event::Button { at, .. } | Event::Wheel { at, .. } => Some(at),
            Event::Leave(_) | Event::Key { .. } | Event::Character(_) => None,
        }
    }

    fn message(self, window: HWND, held: Held) -> (u32, WPARAM, LPARAM) {
        let in_window = |part: u32, (x, y): (i32, i32)| {
            let mut at = POINT { x, y };
            if part == CLIENT {
                // SAFETY: takes a handle, valid or not, and a place for the answer.
                let _ = unsafe { ScreenToClient(window, &mut at) };
            }
            LPARAM(packed(at.x, at.y))
        };
        match self {
            Event::Move { part: CLIENT, at } => {
                let held = WPARAM(held.flags());
                (wm::WM_MOUSEMOVE, held, in_window(CLIENT, at))
            }
            Event::Move { part, at } => {
                let what = WPARAM(part as usize);
                (wm::WM_NCMOUSEMOVE, what, in_window(part, at))
            }
            Event::Button {
                button,
                press,
                part,
                at,
            } => {
                let (message, what) = button.message(part, press);
                let what = match part {
                    CLIENT => WPARAM(held.flags()),
                    _ => what,
                };
                (message, what, in_window(part, at))
            }
            Event::Wheel {
                is_down,
                at: (x, y),
            } => {
                const NOTCH: i16 = 120;
                let turned = if is_down { -NOTCH } else { NOTCH };
                let turned = usize::from(turned.cast_unsigned()) << 16;
                let place = LPARAM(packed(x, y));
                (wm::WM_MOUSEWHEEL, WPARAM(turned | held.flags()), place)
            }
            Event::Leave(Left(message)) => (message, WPARAM(0), LPARAM(0)),
            Event::Key { key, is_down } => key.message(held, is_down),
            Event::Character(unit) => (wm::WM_CHAR, WPARAM(unit.into()), LPARAM(1)),
        }
    }
}

/// Puts an event into the queue that nobody looks at again, as the application ends.
pub(crate) fn post_plain(window: HWND, event: Event, held: Held) {
    let (message, wparam, lparam) = event.message(window, held);
    // SAFETY: the message has no pointers.
    let _ = unsafe { wm::PostMessageW(Some(window), message, wparam, lparam) };
}

/// Has the window told [`Message::Timer`](super::Message::Timer) again and again. It is not
/// the one for the turns.
pub(crate) fn start_timer(window: HWND) {
    // SAFETY: the timer belongs to a window, and has no function of its own.
    unsafe { wm::SetTimer(Some(window), TIMER, wm::USER_TIMER_MINIMUM, None) };
}

pub(crate) fn stop_timer(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { wm::KillTimer(Some(window), TIMER) };
}

const TIMER: usize = 2;

/// Another thread that sends a message to a window of this one whenever that has not heard of
/// anything else for some time. Dropping it ends that, and so does the end of the window: one
/// that is left behind on purpose, as `nativane-ffi` does it, is never dropped.
///
/// It is one of those that Windows keeps for timers. The backend may be dropped while its thread
/// ends, by the destructor of a variable of the thread. Up to Rust 1.97, Windows calls those
/// while no other thread can end, so to wait for one would take for ever.
pub(crate) struct Beat {
    timer: PTP_TIMER,
    known: Arc<Known>,
}

/// What both threads know.
struct Known {
    /// The number of the window, and the thread that it was made on.
    window: isize,
    thread: u32,
    message: u32,
    /// Since when it is silent.
    since: Mutex<Instant>,
    /// Whether the window has heard of something since the other thread has looked last.
    is_awake: AtomicBool,
    /// Whether the last one has not come yet, as this thread does something else. There is
    /// never more than one.
    is_on_its_way: AtomicBool,
    /// How many are wanted without that time between them.
    wanted: AtomicU32,
    /// Whether the window is gone.
    is_over: AtomicBool,
}

impl Beat {
    /// Between two that are wanted, and how often the other thread looks.
    const PAUSE: Duration = Duration::from_millis(50);
    /// How long it is silent first. `DragDetect`, and Windows itself after a press on the title
    /// of a window, wait for the next input of the person, and give up after 500 ms without
    /// any message, whatever the time for a double click is. Each that comes has them begin
    /// again.
    const SILENCE: Duration = Duration::from_millis(750);

    /// For a window of this thread. `None` if Windows has no timer for it.
    pub fn new(window: HWND, message: u32) -> Option<Beat> {
        let known = Arc::new(Known {
            window: window.0 as isize,
            thread: thread_of(window),
            message,
            since: Mutex::new(Instant::now()),
            is_awake: AtomicBool::default(),
            is_on_its_way: AtomicBool::default(),
            wanted: AtomicU32::default(),
            is_over: AtomicBool::default(),
        });
        let its = Arc::into_raw(Arc::clone(&known));
        // SAFETY: `beat` uses what it is given as what it is, and that stays until `drop` has
        // waited for the last call, or for ever.
        let timer = unsafe { CreateThreadpoolTimer(Some(beat), Some(its as *mut c_void), None) };
        let Ok(timer) = timer else {
            // SAFETY: from `into_raw` above, and nobody else has got it.
            drop(unsafe { Arc::from_raw(its) });
            return None;
        };
        // At once for the first time.
        let first = FILETIME::default();
        // SAFETY: the timer was made above, and the time is there until the call returns.
        unsafe { SetThreadpoolTimer(timer, Some(&first), Beat::PAUSE.as_millis() as u32, None) };
        Some(Beat { timer, known })
    }

    /// The window has heard of it.
    pub fn come(&self) {
        self.known.is_on_its_way.store(false, Ordering::SeqCst);
    }

    /// So many more are to come soon.
    pub fn hurry(&self, count: u32) {
        self.known.wanted.store(count, Ordering::SeqCst);
    }

    /// The window has heard of something else.
    pub fn heard(&self) {
        self.known.is_awake.store(true, Ordering::SeqCst);
    }
}

impl Drop for Beat {
    fn drop(&mut self) {
        // SAFETY: the timer was made by `new` and is closed once. After the second call nothing
        // is called any more. What is waited for never waits for this thread.
        unsafe {
            SetThreadpoolTimer(self.timer, None, 0, None);
            WaitForThreadpoolTimerCallbacks(self.timer, true);
            CloseThreadpoolTimer(self.timer);
            // What the other thread was given.
            drop(Arc::from_raw(Arc::as_ptr(&self.known)));
        }
    }
}

unsafe extern "system" fn beat(_: PTP_CALLBACK_INSTANCE, known: *mut c_void, timer: PTP_TIMER) {
    // SAFETY: `Beat::new` gives it, and it is there as long as this is called.
    let Some(known) = (unsafe { known.cast::<Known>().as_ref() }) else {
        return;
    };
    if !known.look() {
        known.is_over.store(true, Ordering::SeqCst);
        // SAFETY: the timer is not closed before this has returned.
        unsafe { SetThreadpoolTimer(timer, None, 0, None) };
    }
}

impl Known {
    /// Sends one if it is time. Returns whether the window is still there.
    fn look(&self) -> bool {
        let window = HWND(self.window as *mut _);
        // The number may belong to another window one day.
        if self.thread == 0 || thread_of(window) != self.thread {
            return false;
        }
        // Another call may still be at it.
        let Ok(mut since) = self.since.try_lock() else {
            return true;
        };
        if self.is_awake.swap(false, Ordering::SeqCst) {
            *since = Instant::now();
            return true;
        }
        let one_less = |wanted: u32| wanted.checked_sub(1);
        let (set, get) = (Ordering::SeqCst, Ordering::SeqCst);
        let is_wanted = self.wanted.fetch_update(set, get, one_less).is_ok();
        if !is_wanted && since.elapsed() < Beat::SILENCE
            || self.is_on_its_way.swap(true, Ordering::SeqCst)
        {
            return true;
        }
        *since = Instant::now();
        super::class::send_from_outside(window, self.message)
    }
}

/// The thread that a window belongs to, or 0 if there is none.
fn thread_of(window: HWND) -> u32 {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::GetWindowThreadProcessId(window, None) }
}

/// What the hook waits for.
struct Awaited {
    serial: u16,
    held: Held,
    place: Option<(i32, i32)>,
    /// Asked once more as it comes.
    is_allowed: Box<dyn FnOnce() -> bool>,
}

/// What the characters are checked for that Windows makes of a key.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Typing {
    window: HWND,
    held: Held,
    /// What was asked for, if that is a character.
    wanted: Option<u16>,
}

/// The window in which the pointer of the agent is, in the eyes of that window.
#[derive(Clone, Copy, Debug)]
struct Inside {
    window: HWND,
    /// Where that of the person was then.
    person: POINT,
    /// Windows has said that the pointer has left it, which is true of the real one.
    left: Option<Left>,
}

/// The keys that were there before, and those that are there instead.
struct Borrowed {
    before: Keyboard,
    instead: Keyboard,
}

#[derive(Default)]
struct State {
    hook: Cell<Option<wm::HHOOK>>,
    /// Whether an input is being given.
    is_taken: Cell<bool>,
    last_serial: Cell<u16>,
    /// Those that are in the queue, also if nobody waits for them any more.
    posted: RefCell<HashSet<u16>>,
    awaited: RefCell<Option<Awaited>>,
    /// Those that nobody waits for any more, but that are still to come.
    late: RefCell<Vec<Awaited>>,
    /// Whether what was awaited could go on, once it has come.
    come: Cell<Option<bool>>,
    typing: Cell<Option<Typing>>,
    /// How many characters have come for that, and whether one was another.
    characters: Cell<usize>,
    is_other: Cell<bool>,
    /// The widget, while a button is held in it, and what is held.
    holding: Cell<Option<(HWND, Held)>>,
    guard: RefCell<Option<Rc<Guard>>>,
    /// Whether the person has pressed something in the application since the last event from
    /// here has come.
    is_person_last: Cell<bool>,
    /// Whether they were in the middle of that as the event came. What begins with the event is
    /// not theirs, but what begins as they go on is.
    is_person_interrupted: Cell<bool>,
    /// Whether that was so as the pointer was taken, and as a window began to be moved or a
    /// menu to open, since the button went down.
    is_capture_theirs: Cell<bool>,
    /// The window that has taken the pointer last because of what was given from here.
    capturer: Cell<Option<HWND>>,
    is_loop_theirs: Cell<bool>,
    has_dragged_out: Cell<bool>,
    inside: Cell<Option<Inside>>,
    borrowed: RefCell<Option<Borrowed>>,
}

thread_local! {
    static STATE: Rc<State> = Rc::default();
}

/// That of this thread. A new one that nobody else has if the thread is ending.
fn state() -> Rc<State> {
    STATE.try_with(Rc::clone).unwrap_or_default()
}

/// The upper half of `wParam`, which a 32 bit Windows does not have. There the messages are
/// told by their number alone.
fn mark(serial: u16) -> usize {
    const SIGN: usize = 0x4e56;
    let high = SIGN.checked_shl(48).unwrap_or(0);
    high | usize::from(serial).checked_shl(32).unwrap_or(0)
}

/// The number of a message that is one of these.
fn serial_of(message: &wm::MSG) -> Option<u16> {
    let upper = message.wParam.0.checked_shr(32)?;
    let serial = upper as u16;
    (mark(serial).checked_shr(32) == Some(upper)).then_some(serial)
}

/// The thread gives input to one widget at a time, whichever application that is in. Dropping
/// it lets the next one begin.
pub(crate) struct Alone(Rc<State>);

impl Alone {
    /// `None` while another has it.
    pub fn new() -> Option<Alone> {
        let state = state();
        if state.is_taken.replace(true) {
            return None;
        }
        // Again each time: the one that was put there last comes first.
        unhook(&state);
        // SAFETY: the procedure is a function of this module, and is called on this thread
        // alone.
        let hook = unsafe {
            wm::SetWindowsHookExW(wm::WH_GETMESSAGE, Some(taken), None, GetCurrentThreadId())
        };
        state.hook.set(hook.ok());
        state.has_dragged_out.set(false);
        state.is_person_last.set(false);
        state.is_person_interrupted.set(false);
        Some(Alone(state))
    }

    /// Whether Windows lets this thread see its messages.
    pub fn is_possible(&self) -> bool {
        cfg!(target_pointer_width = "64") && self.0.hook.get().is_some()
    }

    /// Puts an event into the queue of this thread. `is_allowed` is asked as it comes out, and
    /// if it is not, nobody gets it. `false` if the queue is full or the window is gone.
    pub fn post(
        &self,
        window: HWND,
        event: Event,
        held: Held,
        is_allowed: impl FnOnce() -> bool + 'static,
    ) -> bool {
        self.0.come.set(None);
        let next = self.next(event, held, is_allowed);
        let serial = next.serial;
        let before = self.0.awaited.replace(Some(next));
        drop(before);
        self.put(window, event, held, serial)
    }

    /// The same for one that nobody waits for: whenever a loop takes it.
    pub fn post_late(
        &self,
        window: HWND,
        event: Event,
        held: Held,
        is_allowed: impl FnOnce() -> bool + 'static,
    ) {
        let next = self.next(event, held, is_allowed);
        let serial = next.serial;
        if self.put(window, event, held, serial) {
            self.0.late.borrow_mut().push(next);
        }
    }

    fn next(
        &self,
        event: Event,
        held: Held,
        is_allowed: impl FnOnce() -> bool + 'static,
    ) -> Awaited {
        let serial = self.0.last_serial.get().wrapping_add(1);
        self.0.last_serial.set(serial);
        Awaited {
            serial,
            held,
            place: event.place(),
            is_allowed: Box::new(is_allowed),
        }
    }

    fn put(&self, window: HWND, event: Event, held: Held, serial: u16) -> bool {
        let state = &self.0;
        let (message, wparam, lparam) = event.message(window, held);
        state.posted.borrow_mut().insert(serial);
        let marked = WPARAM(wparam.0 | mark(serial));
        // SAFETY: the message has no pointers.
        let is_posted = unsafe { wm::PostMessageW(Some(window), message, marked, lparam) }.is_ok();
        if !is_posted {
            state.posted.borrow_mut().remove(&serial);
        }
        is_posted
    }

    /// Asks a window whether it wants a press, as Windows does before each, with these keys.
    pub fn announce_press(
        &self,
        window: HWND,
        part: u32,
        button: Button,
        at: (i32, i32),
        held: Held,
    ) -> bool {
        borrow(&self.0, held);
        let _after = KeysAfter;
        announce(window, part, button, at)
    }

    /// Whether the last one has come out of the queue, and whether it could go on.
    pub fn come(&self) -> Option<bool> {
        self.0.come.get()
    }

    /// Nobody gets the last one any more, if it has not come.
    pub fn forget(&self) {
        drop(self.0.awaited.take());
    }

    /// What Windows makes of the next key is for this window, and this character if there is
    /// one.
    pub fn expect(&self, window: HWND, held: Held, wanted: Option<u16>) {
        self.0.typing.set(Some(Typing {
            window,
            held,
            wanted,
        }));
        self.0.characters.set(0);
        self.0.is_other.set(false);
    }

    /// How many characters have come since, and whether one was not the one wanted, which
    /// nobody has got.
    pub fn typed(&self) -> (usize, bool) {
        (self.0.characters.get(), self.0.is_other.get())
    }

    pub fn end_typing(&self) {
        self.0.typing.set(None);
    }

    /// While a button is held in this widget, it has the keys and the button as they are then
    /// whatever it is told, and hears nothing of the real pointer.
    pub fn hold(&self, holding: Option<(HWND, Held)>) {
        self.0.holding.set(holding);
        if holding.is_none() {
            // It goes on to see what begins, as the release may lead to something as well.
            let guard = self.0.guard.borrow().clone();
            guard.iter().for_each(|guard| guard.take_shield_away());
            return;
        }
        self.0.is_capture_theirs.set(false);
        self.0.capturer.set(None);
        self.0.is_loop_theirs.set(false);
        let before = self.0.guard.replace(Some(Rc::new(Guard::new())));
        drop(before);
    }

    /// Whether the widget is dragging something out of itself, which is about to end.
    pub fn is_dragging_out(&self) -> bool {
        drag_window().is_some() && !self.0.is_capture_theirs.get()
    }

    /// Whether the widget has begun to drag something out of itself since, which was ended.
    pub fn has_dragged_out(&self) -> bool {
        self.0.has_dragged_out.get()
    }

    /// The pointer is in this window from now on, or in none. Returns the one that it was in,
    /// if that has asked to hear that it has left.
    pub fn enter(&self, window: Option<HWND>) -> Option<(HWND, Left)> {
        let last = self.0.inside.get();
        let person = pointer();
        if last.map(|last| last.window) == window {
            // That of the person may have moved elsewhere.
            self.0
                .inside
                .set(last.map(|last| Inside { person, ..last }));
            return None;
        }
        self.0.inside.set(window.map(|window| Inside {
            window,
            person,
            left: None,
        }));
        let last = last?;
        let left = last.left.or_else(|| end_tracking(last.window))?;
        Some((last.window, left))
    }
}

impl Drop for Alone {
    fn drop(&mut self) {
        let state = &self.0;
        drop(state.awaited.take());
        state.typing.set(None);
        state.holding.set(None);
        drop(state.guard.take());
        state.is_taken.set(false);
        put_back(state, None);
        rest(state);
    }
}

/// Takes the hook away once it has nothing to do.
fn rest(state: &State) {
    let is_idle = !state.is_taken.get()
        && state.posted.borrow().is_empty()
        && state.inside.get().is_none_or(|inside| !is_alive(inside));
    if is_idle {
        state.inside.set(None);
        unhook(state);
    }
}

fn is_alive(inside: Inside) -> bool {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::IsWindow(Some(inside.window)) }.as_bool()
}

fn unhook(state: &State) {
    if let Some(hook) = state.hook.take() {
        // SAFETY: made by `Alone::new`, and given back once.
        let _ = unsafe { wm::UnhookWindowsHookEx(hook) };
    }
}

fn pointer() -> POINT {
    let mut place = POINT::default();
    // SAFETY: takes a place for the answer.
    let _ = unsafe { wm::GetCursorPos(&mut place) };
    place
}

// --------------------------------------------------------- the hook -----

/// The same as [`borrow`] for what a widget is told, unless another thread would have these keys
/// as well, as it has come to share them since.
fn lend(state: &State, widget: HWND, held: Held) {
    match joined(super::top(widget)) {
        None => borrow(state, held),
        Some(_) => put_back(state, None),
    }
}

/// Gives the thread the keys that it has when a user holds these.
fn borrow(state: &State, held: Held) {
    put_back(state, None);
    let before = keyboard();
    let instead = held.on(before);
    set_keyboard(&instead);
    state.borrowed.replace(Some(Borrowed { before, instead }));
}

/// The thread has the keys of the person again. With a `message` of theirs, which Windows has
/// taken note of by now, they have what that says.
fn put_back(state: &State, message: Option<&wm::MSG>) {
    let Some(Borrowed { before, instead }) = state.borrowed.take() else {
        return;
    };
    let mut keys = keyboard();
    for (number, key) in keys.iter_mut().enumerate() {
        let (Some(before), Some(instead)) = (before.get(number), instead.get(number)) else {
            continue;
        };
        if before != instead {
            // What was held then and is not any more would stay held for this thread.
            // SAFETY: takes a number.
            let is_held = *before & DOWN != 0 && unsafe { GetAsyncKeyState(number as i32) } < 0;
            *key = *before & !DOWN | if is_held { DOWN } else { 0 };
        }
    }
    let is_key = |message: &&wm::MSG| {
        (wm::WM_KEYFIRST..=wm::WM_KEYLAST).contains(&message.message)
            && ![wm::WM_CHAR, wm::WM_SYSCHAR].contains(&message.message)
    };
    if let Some(message) = message.filter(is_key) {
        let is_down = message.lParam.0 & (1 << 31) == 0;
        let is_right = message.lParam.0 & (1 << 24) != 0;
        let number = VIRTUAL_KEY(message.wParam.0 as u16);
        let side = match number {
            VK_SHIFT => [VK_LSHIFT, VK_RSHIFT][usize::from(message.lParam.0 >> 16 & 0xff == 0x36)],
            VK_CONTROL => [VK_LCONTROL, VK_RCONTROL][usize::from(is_right)],
            VK_MENU => [VK_LMENU, VK_RMENU][usize::from(is_right)],
            other => other,
        };
        set(&mut keys, number, is_down);
        if side != number {
            set(&mut keys, side, is_down);
        }
    }
    set_keyboard(&keys);
}

/// Dropping it gives the thread the keys of the person again, if it has others: what has come
/// out of the queue is done with, or a panic has ended it.
pub(crate) struct KeysAfter;

impl Drop for KeysAfter {
    fn drop(&mut self) {
        put_back(&state(), None);
    }
}

fn erase(message: &mut wm::MSG) {
    message.message = wm::WM_NULL;
    (message.wParam, message.lParam) = (WPARAM(0), LPARAM(0));
}

/// The documentation of Windows lets a hook change the message that the loop gets.
unsafe extern "system" fn taken(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == wm::HC_ACTION as i32 {
        // SAFETY: the message is there until this returns, and nobody else uses it.
        if let Some(message) = unsafe { (lparam.0 as *mut wm::MSG).as_mut() } {
            // With whatever else the loop has asked for.
            look_at(message, wparam.0 & wm::PM_REMOVE.0 as usize != 0);
        }
    }
    // SAFETY: with what this function was called with.
    unsafe { wm::CallNextHookEx(None, code, wparam, lparam) }
}

fn look_at(message: &mut wm::MSG, is_removed: bool) {
    let state = state();
    let serial = serial_of(message);
    if serial.is_some() {
        message.wParam.0 &= u32::MAX as usize;
    }
    if !is_removed {
        return;
    }
    let Some(serial) = serial else {
        look_at_other(&state, message);
        return;
    };
    state.posted.borrow_mut().remove(&serial);
    // The keys of the message before it.
    put_back(&state, None);
    let awaited = state
        .awaited
        .borrow_mut()
        .take_if(|next| next.serial == serial);
    let is_awaited = awaited.is_some();
    let late = || {
        let mut all = state.late.borrow_mut();
        let index = all.iter().position(|next| next.serial == serial)?;
        Some(all.swap_remove(index))
    };
    let Some(next) = awaited.or_else(late) else {
        erase(message);
        rest(&state);
        return;
    };
    // Asks windows, which may ask for messages themselves.
    let has_dragged_out = end_drag_out(&state, message, true);
    let is_allowed = !has_dragged_out && (next.is_allowed)();
    if is_awaited {
        state.come.set(Some(is_allowed));
    }
    if has_dragged_out {
        return;
    }
    if !is_allowed {
        erase(message);
        return;
    }
    let was_person = state.is_person_last.replace(false) || state.is_person_interrupted.get();
    let is_interrupted =
        was_person && (is_anything_held() || is_waiting(wm::QS_KEY | wm::QS_MOUSEBUTTON));
    state.is_person_interrupted.set(is_interrupted);
    if let Some((x, y)) = next.place {
        message.pt = POINT { x, y };
    }
    lend(&state, message.hwnd, next.held);
}

/// Something that is not from here: of the person, of Windows or of the application.
fn look_at_other(state: &State, message: &mut wm::MSG) {
    let goes_on = state.is_person_interrupted.get() && is_from_a_press_before(message);
    if goes_on || is_press_of_person(message) {
        state.is_person_interrupted.set(false);
        state.is_person_last.set(true);
    }
    if end_drag_out(state, message, false) {
        return;
    }
    let inside = state.inside.get();
    let is_leave = [WM_MOUSELEAVE, wm::WM_NCMOUSELEAVE].contains(&message.message);
    if is_leave && inside.is_some_and(|inside| inside.window == message.hwnd) {
        // The real pointer is not there, which is known.
        state.inside.set(inside.map(|inside| Inside {
            left: Some(Left(message.message)),
            ..inside
        }));
        erase(message);
    }
    if [wm::WM_MOUSEMOVE, wm::WM_NCMOUSEMOVE].contains(&message.message) {
        follow_person(state, message);
    }
    let is_input = (wm::WM_KEYFIRST..=wm::WM_KEYLAST).contains(&message.message)
        || (wm::WM_MOUSEFIRST..=wm::WM_MOUSELAST).contains(&message.message);
    if [
        wm::WM_CHAR,
        wm::WM_SYSCHAR,
        wm::WM_DEADCHAR,
        wm::WM_SYSDEADCHAR,
    ]
    .contains(&message.message)
    {
        put_back(state, None);
        if let Some(typing) = state.typing.get()
            && typing.window == message.hwnd
        {
            look_at_character(state, typing, message);
        }
    } else if let Some((widget, held)) = state.holding.get()
        && !is_input
        && contains(widget, message.hwnd)
    {
        lend(state, widget, held);
    } else {
        put_back(state, Some(message));
    }
    if !state.is_taken.get() {
        rest(state);
    }
}

fn look_at_character(state: &State, typing: Typing, message: &mut wm::MSG) {
    let unit = message.wParam.0 as u16;
    state.characters.set(state.characters.get() + 1);
    let is_dead = [wm::WM_DEADCHAR, wm::WM_SYSDEADCHAR].contains(&message.message);
    let Some(wanted) = typing.wanted else {
        lend(state, typing.window, typing.held);
        return;
    };
    if is_dead || unit != wanted {
        // For a character without a key Windows has none either, or an old one.
        if typing.held.key == Some(VK_PACKET.0) {
            message.message = wm::WM_CHAR;
            message.wParam = WPARAM(wanted.into());
        } else {
            state.is_other.set(true);
            erase(message);
            return;
        }
    }
    lend(state, typing.window, typing.held);
}

/// The person moves the mouse, or Windows says where it is, as something has moved below it.
fn follow_person(state: &State, message: &mut wm::MSG) {
    let Some(inside) = state.inside.get() else {
        return;
    };
    let is_ours = |window: HWND| {
        let widget = state.holding.get();
        widget.is_some_and(|(widget, _)| contains(widget, window))
    };
    if message.pt == inside.person {
        if message.hwnd == inside.window || is_ours(message.hwnd) {
            erase(message);
        }
        return;
    }
    if state.is_taken.get() {
        // Comes to an end first. A window with the pointer would jump to and fro.
        if is_ours(message.hwnd) {
            erase(message);
        }
        return;
    }
    state.inside.set(None);
    let Some(left) = inside.left else {
        return;
    };
    if message.hwnd == inside.window {
        track(inside.window, left);
    } else {
        // SAFETY: the message has no pointers.
        let _ = unsafe { wm::PostMessageW(Some(inside.window), left.0, WPARAM(0), LPARAM(0)) };
    }
}

fn tracking(window: HWND, flags: TRACKMOUSEEVENT_FLAGS) -> TRACKMOUSEEVENT {
    TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: flags,
        hwndTrack: window,
        dwHoverTime: 0,
    }
}

/// Windows tells the window again when the real pointer leaves it.
fn track(window: HWND, left: Left) {
    let flags = match left.0 == wm::WM_NCMOUSELEAVE {
        true => TME_LEAVE | TME_NONCLIENT,
        false => TME_LEAVE,
    };
    // SAFETY: the structure says how large it is, and is there until the call returns.
    let _ = unsafe { TrackMouseEvent(&mut tracking(window, flags)) };
}

/// Takes back what a window has asked for, and returns how it is to be told instead, if it has.
fn end_tracking(window: HWND) -> Option<Left> {
    let mut asked = tracking(HWND::default(), TME_QUERY);
    // SAFETY: as above.
    unsafe { TrackMouseEvent(&mut asked) }.ok()?;
    if asked.hwndTrack != window || !asked.dwFlags.contains(TME_LEAVE) {
        return None;
    }
    let is_on_frame = asked.dwFlags.contains(TME_NONCLIENT);
    let flags = match is_on_frame {
        true => TME_CANCEL | TME_LEAVE | TME_NONCLIENT,
        false => TME_CANCEL | TME_LEAVE,
    };
    // SAFETY: as above.
    let _ = unsafe { TrackMouseEvent(&mut tracking(window, flags)) };
    Some(Left(match is_on_frame {
        true => wm::WM_NCMOUSELEAVE,
        false => WM_MOUSELEAVE,
    }))
}

/// The window with which OLE follows the pointer in `DoDragDrop`.
const DRAG_CLASS: &str = "CLIPBRDWNDCLASS";

fn drag_window() -> Option<HWND> {
    capture().filter(|window| class_name(*window) == DRAG_CLASS)
}

/// Ends `DoDragDrop`, if the widget is in it: it follows the real pointer, and would drop what
/// is dragged on whatever program is there, once it hears that no button is held. So it gets
/// Escape, and until then whatever it is told of the pointer says that the button is held.
/// Returns whether it is so. What the person drags out of another control goes on.
fn end_drag_out(state: &State, message: &mut wm::MSG, is_from_here: bool) -> bool {
    let Some((_, held)) = state.holding.get() else {
        return false;
    };
    let Some(window) = drag_window().filter(|_| !state.is_capture_theirs.get()) else {
        return false;
    };
    borrow(state, held);
    if !state.has_dragged_out.replace(true) {
        let (number, wparam, lparam) = Key::of(VK_ESCAPE.0).message(Held::default(), true);
        // SAFETY: the message has no pointers.
        let _ = unsafe { wm::PostMessageW(Some(window), number, wparam, lparam) };
    }
    if is_from_here || (wm::WM_MOUSEFIRST..=wm::WM_MOUSELAST).contains(&message.message) {
        message.hwnd = window;
        message.message = wm::WM_MOUSEMOVE;
        message.wParam = WPARAM(held.flags());
    }
    true
}

/// From the press of a button in a widget on, this sees who takes the pointer and which loops of
/// Windows begin, at once and not with the next message.
struct Guard {
    event: HWINEVENTHOOK,
    shield: Cell<Option<HWND>>,
}

impl Guard {
    fn new() -> Guard {
        let (first, last) = (wm::EVENT_SYSTEM_MENUSTART, wm::EVENT_SYSTEM_MOVESIZEEND);
        // SAFETY: the procedure is a function of this module, which stays, and is called on
        // this thread alone.
        let event = unsafe {
            let (process, thread) = (GetCurrentProcessId(), GetCurrentThreadId());
            let module = Some(super::class::module().into());
            let how = wm::WINEVENT_INCONTEXT;
            SetWinEventHook(first, last, module, Some(begun), process, thread, how)
        };
        Guard {
            event,
            shield: Cell::new(None),
        }
    }

    /// OLE offers what is dragged to the window below the real pointer before it looks at any
    /// message, and that may be one of another program. So there is a window of this thread
    /// there, of one pixel, that wants nothing, until the drag is ended.
    fn shield(&self) {
        if self.shield.get().is_some() {
            return;
        }
        let place = pointer();
        let styles =
            wm::WS_EX_TOPMOST | wm::WS_EX_TOOLWINDOW | wm::WS_EX_NOACTIVATE | wm::WS_EX_LAYERED;
        // SAFETY: the class is one of Windows, and the texts are static. `drop` destroys the
        // window.
        let window = unsafe {
            wm::CreateWindowExW(
                styles,
                w!("Static"),
                PCWSTR::null(),
                // Else the pointer goes through it.
                wm::WS_POPUP | wm::WINDOW_STYLE(SS_NOTIFY.0),
                place.x,
                place.y,
                1,
                1,
                None,
                None,
                Some(super::class::module()),
                None,
            )
        };
        let Ok(window) = window else {
            return;
        };
        self.shield.set(Some(window));
        // SAFETY: take handles and numbers.
        unsafe {
            // Nearly nothing of it is seen. With 0 it would not be there for the pointer.
            let _ = wm::SetLayeredWindowAttributes(window, COLORREF(0), 1, wm::LWA_ALPHA);
            let _ = wm::ShowWindow(window, wm::SW_SHOWNOACTIVATE);
        }
    }

    fn take_shield_away(&self) {
        if let Some(shield) = self.shield.take() {
            // SAFETY: made by `shield` on this thread, and destroyed once.
            let _ = unsafe { wm::DestroyWindow(shield) };
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: made by `new`, and given back once.
        let _ = unsafe { UnhookWinEvent(self.event) };
        self.take_shield_away();
    }
}

unsafe extern "system" fn begun(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let state = state();
    // Windows takes the pointer first and looks whether it moves, before it moves a window. What
    // the person types meanwhile has not begun that.
    let is_theirs = state.is_person_last.get() && state.capturer.get() != Some(window);
    match event {
        wm::EVENT_SYSTEM_CAPTURESTART => {
            state.is_capture_theirs.set(is_theirs);
            if !is_theirs {
                state.capturer.set(Some(window));
            }
            if is_theirs || state.holding.get().is_none() || class_name(window) != DRAG_CLASS {
                return;
            }
            let guard = state.guard.borrow().clone();
            guard.iter().for_each(|guard| guard.shield());
        }
        wm::EVENT_SYSTEM_MENUSTART
        | wm::EVENT_SYSTEM_MENUPOPUPSTART
        | wm::EVENT_SYSTEM_MOVESIZESTART => state.is_loop_theirs.set(is_theirs),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seen once in 810 inputs, while another thread took the front and gave it back 991 times:
    /// the window is in front already, and the thread has no active one.
    #[test]
    fn only_another_window_that_has_the_keyboard_is_beside() {
        let [this, other, foreign] = [1, 2, 3].map(|number| HWND(number as *mut c_void));
        let none = HWND::default();
        for (active, front, is_ours, expected) in [
            (none, this, true, KeyboardAt::Changing),
            (none, other, true, KeyboardAt::Changing),
            (other, this, true, KeyboardAt::Changing),
            (other, other, true, KeyboardAt::Beside),
            (this, this, true, KeyboardAt::Here),
            (this, foreign, false, KeyboardAt::Here),
            (none, foreign, false, KeyboardAt::Away),
            (other, foreign, false, KeyboardAt::Away),
            (none, none, false, KeyboardAt::Away),
        ] {
            let found = keyboard_with(this, active, front, is_ours);
            assert_eq!(found, expected, "active {active:?}, front {front:?}");
        }
    }

    /// As with an application in C whose thread ends before it: nobody drops this one.
    #[test]
    fn what_is_sent_ends_with_the_window() {
        let thread = std::thread::spawn(|| {
            // SAFETY: the class is one of Windows, and the texts are static. The window goes
            // with its thread.
            let window = unsafe {
                let (class, name) = (w!("Static"), PCWSTR::null());
                let around = Some(wm::HWND_MESSAGE);
                let (extra, style) = (wm::WINDOW_EX_STYLE(0), wm::WINDOW_STYLE(0));
                wm::CreateWindowExW(
                    extra, class, name, style, 0, 0, 0, 0, around, None, None, None,
                )
            };
            let beat = Beat::new(window.unwrap(), 0).unwrap();
            let known = Arc::clone(&beat.known);
            std::mem::forget(beat);
            assert!(!known.is_over.load(Ordering::SeqCst));
            known
        });
        let known = thread.join().unwrap();
        let since = Instant::now();
        while !known.is_over.load(Ordering::SeqCst) {
            assert!(since.elapsed() < Duration::from_secs(20));
            std::thread::yield_now();
        }
    }
}
