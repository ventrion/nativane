//! The classes of the backend's own windows, and what arrives in them.

use std::any::Any;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, HDC, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW,
};
use windows::Win32::System::SystemServices::{SS_LEFT, SS_LEFTNOWORDWRAP, SS_NOPREFIX};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{Error, PCWSTR, Result, w};

use super::{Area, Styles, wide};

/// The styles of a window: a frame to resize it with, a title bar and its
/// buttons. It does not draw where its controls are.
pub(super) const WINDOW_STYLES: (wm::WINDOW_STYLE, wm::WINDOW_EX_STYLE) = (
    wm::WINDOW_STYLE(wm::WS_OVERLAPPEDWINDOW.0 | wm::WS_CLIPCHILDREN.0),
    wm::WINDOW_EX_STYLE(0),
);

/// The bits of the style of a Label that say what kind of `STATIC` it is.
pub(super) const LABEL_KIND: u32 = 0x1f;

/// How a Label breaks its lines.
pub(super) fn label_kind(wraps: bool) -> u32 {
    if wraps {
        SS_LEFT.0
    } else {
        SS_LEFTNOWORDWRAP.0
    }
}

/// What tells a window of the backend something.
pub(crate) enum Message<'a> {
    /// The content area has another size.
    Sized,
    /// Somebody asks for a place or a size, which may still be changed.
    Placing(&'a mut wm::WINDOWPOS),
    /// The user drags the border: the frame that the window is to get. `true` if
    /// the left, and the top, border moves.
    Dragging([bool; 2], &'a mut RECT),
    /// How small and large the user can make the window.
    Limits(&'a mut wm::MINMAXINFO),
    /// The window has another scale, and is to go to a place that suits it.
    Rescaled(u32, Area),
    /// How large the window wants to be with another scale.
    Rescaling(u32, &'a mut SIZE),
    CloseRequested,
    /// Another window gets the keyboard.
    Deactivating,
    /// The window itself has got the focus, and not a control in it.
    Focused,
    /// A control tells something.
    Notified(HWND, u32),
    /// The background is to be drawn.
    Erase(HDC),
    /// A control asks for the colours of its text and background.
    Colors(HDC),
    /// A Label for which [`draw_when_disabled`] was called is to be drawn, here.
    Draw(HDC, Area),
    /// The user has changed a setting of Windows.
    Settings,
    /// The look of the controls or the colours have changed.
    Theme,
    /// From [`post`].
    Posted(u32),
    Timer,
}

/// The first number for a message of an application.
pub(super) const POSTED: u32 = wm::WM_APP;

thread_local! {
    /// A panic that is on its way around Windows.
    static PANIC: RefCell<Option<Box<dyn Any + Send>>> = const { RefCell::new(None) };
}

/// The panic that has happened while a window was told something. Windows calls
/// the window, and a panic must not go through it.
pub(crate) fn take_panic() -> Option<Box<dyn Any + Send>> {
    PANIC.try_with(RefCell::take).ok().flatten()
}

/// Tells the backend something, and keeps a panic from going any further.
fn tell(window: HWND, message: Message) -> Option<isize> {
    let work = AssertUnwindSafe(|| crate::window::handle(window, message));
    catch_unwind(work).unwrap_or_else(|panic| {
        // Without the variable, the thread is ending.
        let _ = PANIC.try_with(|place| {
            place.borrow_mut().get_or_insert(panic);
        });
        Modal::current().into_iter().for_each(Modal::cancel);
        None
    })
}

/// Has the backend draw a Label while it is disabled. Windows gives such a text a
/// white edge, which cannot be read on a dark background.
pub(crate) fn draw_when_disabled(label: HWND) {
    // SAFETY: the procedure is a function of this module. It takes itself out when
    // the label goes. To put it there twice changes nothing.
    let _ = unsafe { SetWindowSubclass(label, Some(label_procedure), 1, 0) };
}

unsafe extern "system" fn label_procedure(
    label: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: the calls get what this function was called with. The painting is
    // ended where it has begun.
    unsafe {
        let is_own = || !IsWindowEnabled(label).as_bool();
        let draw = |context| {
            let mut area = RECT::default();
            let _ = wm::GetClientRect(label, &mut area);
            tell(label, Message::Draw(context, area.into()));
            LRESULT(0)
        };
        match message {
            wm::WM_PAINT if is_own() => {
                let mut paint = PAINTSTRUCT::default();
                let answer = draw(BeginPaint(label, &mut paint));
                let _ = EndPaint(label, &paint);
                return answer;
            }
            wm::WM_PRINTCLIENT if is_own() => return draw(HDC(wparam.0 as *mut _)),
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(label, Some(label_procedure), id);
            }
            _ => {}
        }
        DefSubclassProc(label, message, wparam, lparam)
    }
}

/// Windows takes the second of two fast clicks for a double click. A button with
/// `BS_NOTIFY`, which it needs to tell of the focus, only reports that one, and no
/// click follows. So it is a click like any other.
unsafe extern "system" fn button_procedure(
    button: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    let message = match message {
        wm::WM_LBUTTONDBLCLK => wm::WM_LBUTTONDOWN,
        _ => message,
    };
    // SAFETY: the calls get what this function was called with.
    unsafe {
        if message == wm::WM_NCDESTROY {
            let _ = RemoveWindowSubclass(button, Some(button_procedure), id);
        }
        DefSubclassProc(button, message, wparam, lparam)
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Windows has called this function, or somebody who sends the same as it
    // does, with these four.
    let message_read = unsafe { read(message, wparam, lparam) };
    match message_read.and_then(|message| tell(window, message)) {
        Some(answer) => LRESULT(answer),
        // SAFETY: with what this function was called with.
        None => unsafe { wm::DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// What a message says.
///
/// # Safety
///
/// The arguments are those of a window procedure, so that what the message
/// says is a pointer is one that is valid until the procedure returns.
unsafe fn read<'a>(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Message<'a>> {
    let low = wparam.0 as u32 & 0xffff;
    let high = (wparam.0 as u32) >> 16;
    let context = HDC(wparam.0 as *mut _);
    // SAFETY: by the contract of this function. Nobody else uses what the
    // pointers point to until the procedure returns.
    unsafe {
        Some(match message {
            wm::WM_SIZE => Message::Sized,
            wm::WM_WINDOWPOSCHANGING => {
                Message::Placing((lparam.0 as *mut wm::WINDOWPOS).as_mut()?)
            }
            wm::WM_SIZING => {
                let left = [wm::WMSZ_LEFT, wm::WMSZ_TOPLEFT, wm::WMSZ_BOTTOMLEFT];
                let top = [wm::WMSZ_TOP, wm::WMSZ_TOPLEFT, wm::WMSZ_TOPRIGHT];
                let moves = [left.contains(&low), top.contains(&low)];
                Message::Dragging(moves, (lparam.0 as *mut RECT).as_mut()?)
            }
            wm::WM_GETMINMAXINFO => Message::Limits((lparam.0 as *mut wm::MINMAXINFO).as_mut()?),
            wm::WM_DPICHANGED => {
                Message::Rescaled(low, (*(lparam.0 as *const RECT).as_ref()?).into())
            }
            wm::WM_GETDPISCALEDSIZE => Message::Rescaling(low, (lparam.0 as *mut SIZE).as_mut()?),
            wm::WM_CLOSE => Message::CloseRequested,
            wm::WM_ACTIVATE if low == wm::WA_INACTIVE => Message::Deactivating,
            wm::WM_SETFOCUS => Message::Focused,
            wm::WM_COMMAND if lparam.0 != 0 => Message::Notified(HWND(lparam.0 as *mut _), high),
            wm::WM_ERASEBKGND => Message::Erase(context),
            wm::WM_CTLCOLORSTATIC | wm::WM_CTLCOLORBTN => Message::Colors(context),
            wm::WM_SETTINGCHANGE => Message::Settings,
            wm::WM_THEMECHANGED | wm::WM_SYSCOLORCHANGE => Message::Theme,
            wm::WM_TIMER => Message::Timer,
            POSTED.. if message < POSTED + 16 => Message::Posted(message - POSTED),
            _ => return None,
        })
    }
}

/// The classes of the backend's own windows.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Class {
    /// A Window.
    Window,
    /// The window that nobody sees: see [`hub`](crate::backend::Shared::hub).
    Hub,
}

/// The module that this code is in, which may be a library.
fn module() -> HINSTANCE {
    let mut module = Default::default();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let address = PCWSTR(procedure as *const () as *const u16);
    // SAFETY: the address is one of this module, as the flag says, and the
    // module stays as long as its code runs.
    let _ = unsafe { GetModuleHandleExW(flags, address, &mut module) };
    module.into()
}

const CLASS: PCWSTR = w!("Nativane.Window");

/// Registers the class of the windows, once per process.
fn register() -> Result<()> {
    static RESULT: OnceLock<Result<()>> = OnceLock::new();
    let register = || {
        // SAFETY: `class` says how large it is, its name is static, and the
        // procedure is a function of this module.
        unsafe {
            let class = wm::WNDCLASSEXW {
                cbSize: size_of::<wm::WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(procedure),
                hInstance: module(),
                hCursor: wm::LoadCursorW(None, wm::IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            };
            match wm::RegisterClassExW(&class) {
                0 => Err(Error::from_thread()),
                _ => Ok(()),
            }
        }
    };
    RESULT.get_or_init(register).clone()
}

/// Makes a window that is not shown yet. It is told nothing before the backend
/// knows it.
pub(crate) fn create_window(class: Class) -> Result<HWND> {
    register()?;
    let (style, extended) = match class {
        Class::Window => WINDOW_STYLES,
        Class::Hub => (wm::WS_POPUP, wm::WS_EX_TOOLWINDOW),
    };
    let place = wm::CW_USEDEFAULT;
    let (x, size) = match class {
        Class::Window => (place, place),
        Class::Hub => (0, 0),
    };
    // SAFETY: the class is registered, and its name and the title are static.
    let window = unsafe {
        wm::CreateWindowExW(
            extended,
            CLASS,
            w!(""),
            style,
            x,
            x,
            size,
            size,
            None,
            None,
            Some(module()),
            None,
        )
    }?;
    // Shows the focus from the start only if the user has started the
    // application with the keyboard, as in a dialog.
    let cues = wm::UIS_INITIALIZE as usize;
    // SAFETY: the message has no pointers.
    unsafe { wm::SendMessageW(window, wm::WM_CHANGEUISTATE, Some(WPARAM(cues)), None) };
    Ok(window)
}

/// Makes the control of a Label, or that of a Button.
pub(crate) fn create_control(
    styles: &Styles,
    window: HWND,
    label: Option<bool>,
    text: &str,
    is_enabled: bool,
) -> Result<HWND> {
    let (class, own) = match label {
        Some(wraps) => (w!("Static"), label_kind(wraps) | SS_NOPREFIX.0),
        None => {
            let style = wm::BS_PUSHBUTTON | wm::BS_NOTIFY;
            (w!("Button"), style as u32 | wm::WS_TABSTOP.0)
        }
    };
    let disabled = if is_enabled { 0 } else { wm::WS_DISABLED.0 };
    let style = wm::WS_CHILD.0 | wm::WS_CLIPSIBLINGS.0 | own | disabled;
    let text = wide(text);
    let _active = styles.activate();
    // SAFETY: the class is one of Windows, and the text ends with a zero and
    // lives until the call returns.
    let control = unsafe {
        wm::CreateWindowExW(
            wm::WS_EX_NOPARENTNOTIFY,
            class,
            PCWSTR(text.as_ptr()),
            wm::WINDOW_STYLE(style),
            0,
            0,
            0,
            0,
            Some(window),
            None,
            Some(module()),
            None,
        )
    }?;
    if label.is_none() {
        // SAFETY: the procedure is a function of this module. It takes itself
        // out when the button goes.
        let _ = unsafe { SetWindowSubclass(control, Some(button_procedure), 1, 0) };
    }
    Ok(control)
}

/// Puts a message into the queue of a window's thread, from any thread. `false`
/// if the queue is full or the window is gone.
pub(crate) fn post(window: HWND, message: u32) -> bool {
    // SAFETY: the message has no pointers.
    unsafe { wm::PostMessageW(Some(window), POSTED + message, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Has the window told [`Message::Timer`] once there is nothing else to do, after
/// the shortest time that Windows knows for this.
pub(crate) fn start_timer(window: HWND) {
    // SAFETY: the timer belongs to a window, and has no function of its own.
    unsafe { wm::SetTimer(Some(window), 1, wm::USER_TIMER_MINIMUM, None) };
}

pub(crate) fn stop_timer(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { wm::KillTimer(Some(window), 1) };
}

/// A loop of Windows itself, in which the user moves or resizes a window or has a
/// menu open.
pub(crate) struct Modal(HWND);

impl Modal {
    /// That of this thread.
    pub fn current() -> Option<Modal> {
        let mut info = wm::GUITHREADINFO {
            cbSize: size_of::<wm::GUITHREADINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` says how large it is, and is there for the call to
        // write into.
        unsafe {
            let thread = windows::Win32::System::Threading::GetCurrentThreadId();
            wm::GetGUIThreadInfo(thread, &mut info).ok()?;
        }
        let windows = [info.hwndMoveSize, info.hwndMenuOwner];
        windows.into_iter().find(|w| !w.is_invalid()).map(Modal)
    }

    /// Ends it, as if the user had pressed Escape.
    pub fn cancel(self) {
        // SAFETY: the message has no pointers.
        let _ = unsafe { wm::PostMessageW(Some(self.0), wm::WM_CANCELMODE, WPARAM(0), LPARAM(0)) };
    }
}
