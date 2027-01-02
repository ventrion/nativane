//! The windows of an embedded Window, and what tells of the loop and the windows of the
//! program around it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLR_INVALID, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
    GetPixel, HDC, ReleaseDC, SelectObject, SetPixel,
};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Controls::{DrawThemeParentBackground, NMHDR};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_DOWN, VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{Error, PCWSTR, Result, w};

use super::class::{CLASS, SHELL_CLASS, module, register};
use super::{Taken, class_name, is_child, is_own_window, parent, top};

fn create(class: PCWSTR, inside: HWND, shown: wm::WINDOW_STYLE) -> Result<HWND> {
    register()?;
    // The flag has Tab go into it.
    let extended = wm::WS_EX_CONTROLPARENT | wm::WS_EX_NOPARENTNOTIFY;
    let style = wm::WS_CHILD | wm::WS_CLIPCHILDREN | wm::WS_CLIPSIBLINGS | shown;
    // SAFETY: the class is registered, and its name and the title are static.
    unsafe {
        wm::CreateWindowExW(
            extended,
            class,
            w!(""),
            style,
            0,
            0,
            0,
            0,
            Some(inside),
            None,
            Some(module()),
            None,
        )
    }
}

/// Makes the window that the program around gets, in no window yet, and the content area of
/// the Window in it, which is not shown yet. Both have the awareness of the scale that the
/// thread has.
pub(crate) fn create_shell() -> Result<(HWND, HWND)> {
    let shell = create(SHELL_CLASS, wm::HWND_MESSAGE, wm::WS_VISIBLE)?;
    let content = create(CLASS, shell, wm::WINDOW_STYLE(0));
    let content = content.inspect_err(|_| super::destroy(shell))?;
    Ok((shell, content))
}

/// Whether a window is one that a program has got for an embedded Window.
pub(crate) fn is_shell(window: HWND) -> bool {
    // SAFETY: the name is static, and ends with a zero.
    let name = unsafe { SHELL_CLASS.as_wide() };
    class_name(window).encode_utf16().eq(name.iter().copied())
}

/// Whether a window is in another one of this thread. One in no window is in one of Windows,
/// of another thread.
pub(crate) fn is_in_a_window(window: HWND) -> bool {
    is_own_window(parent(window))
}

/// The window on the screen that one is in, if it is in one.
pub(crate) fn window_around(window: HWND) -> Option<HWND> {
    let around = top(window);
    (is_own_window(around) && !is_child(around)).then_some(around)
}

/// The window that a window is over.
pub(crate) fn owner(window: HWND) -> Option<HWND> {
    // SAFETY: takes a handle, valid or not.
    unsafe { wm::GetWindow(window, wm::GW_OWNER) }.ok()
}

/// Whether nothing around a window is disabled, up to that on the screen.
pub(crate) fn is_enabled_within(window: HWND) -> bool {
    let end = top(window);
    let mut next = window;
    while next != end {
        if !super::is_enabled(next) {
            return false;
        }
        next = parent(next);
    }
    super::is_enabled(end)
}

/// The code of the `WM_NOTIFY` that says that the content asks for another size.
pub const SIZE_CHANGED: u32 = 0x4e41;

/// Tells the window around the shell that the content asks for another size.
pub(crate) fn tell_size_changed(shell: HWND) {
    if !is_in_a_window(shell) {
        return;
    }
    // SAFETY: the header is there until the call returns, and the rest are handles.
    unsafe {
        let id = wm::GetDlgCtrlID(shell).cast_unsigned() as usize;
        let header = NMHDR {
            hwndFrom: shell,
            idFrom: id,
            code: SIZE_CHANGED,
        };
        let header = LPARAM(&raw const header as isize);
        wm::SendMessageW(parent(shell), wm::WM_NOTIFY, Some(WPARAM(id)), Some(header));
    }
}

/// Draws what the window around a shell has behind it.
pub(crate) fn draw_behind(shell: HWND, context: HDC) {
    // SAFETY: take handles, valid or not.
    let _ = unsafe { DrawThemeParentBackground(shell, context, None) };
}

/// The colour that the window around a shell has behind the corner of it. `None` if it does
/// not draw any when it is asked to erase its background.
pub(crate) fn color_behind(shell: HWND) -> Option<COLORREF> {
    if !is_in_a_window(shell) {
        return None;
    }
    // Nobody has it for a background.
    const UNTOUCHED: COLORREF = COLORREF(0x00fe_01fd);
    let corner = RECT {
        left: 0,
        top: 0,
        right: 1,
        bottom: 1,
    };
    // SAFETY: what is made here is given back here, after the bitmap has left the context.
    // The rectangle is there until the call returns.
    unsafe {
        let screen = GetDC(None);
        let context = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, 1, 1);
        let before = SelectObject(context, bitmap.into());
        SetPixel(context, 0, 0, UNTOUCHED);
        let _ = DrawThemeParentBackground(shell, context, Some(&corner));
        let color = GetPixel(context, 0, 0);
        SelectObject(context, before);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(context);
        ReleaseDC(None, screen);
        (color != UNTOUCHED && color.0 != CLR_INVALID).then_some(COLORREF(color.0 & 0x00ff_ffff))
    }
}

/// Whether a colour is nearer to black than to white.
pub(crate) fn is_dark_color(color: COLORREF) -> bool {
    let part = |shift: u32| (color.0 >> shift) & 0xff;
    299 * part(0) + 587 * part(8) + 114 * part(16) < 128_000
}

/// Follows what the loop of the thread takes out of its queue, whosever loop it is, and what
/// becomes of its windows. It ends when nobody has it any more.
pub(crate) struct Watch {
    messages: wm::HHOOK,
    events: Vec<HWINEVENTHOOK>,
}

thread_local! {
    static WATCH: RefCell<Weak<Watch>> = const { RefCell::new(Weak::new()) };
}

impl Watch {
    /// That of this thread.
    pub fn new() -> Result<Rc<Watch>> {
        if let Some(watch) = WATCH.with_borrow(Weak::upgrade) {
            return Ok(watch);
        }
        // SAFETY: the procedures are functions of this module, and are called on this
        // thread alone, until `drop`.
        let watch = unsafe {
            let thread = GetCurrentThreadId();
            let none: Option<HINSTANCE> = None;
            let messages = wm::SetWindowsHookExW(wm::WH_GETMESSAGE, Some(taken), none, thread)?;
            let ranges = [
                (wm::EVENT_SYSTEM_FOREGROUND, wm::EVENT_SYSTEM_FOREGROUND),
                (wm::EVENT_OBJECT_SHOW, wm::EVENT_OBJECT_HIDE),
                (wm::EVENT_OBJECT_PARENTCHANGE, wm::EVENT_OBJECT_PARENTCHANGE),
            ];
            let events = ranges.map(|(first, last)| {
                let process = GetCurrentProcessId();
                let how = wm::WINEVENT_OUTOFCONTEXT;
                SetWinEventHook(first, last, None, Some(changed), process, thread, how)
            });
            let watch = Watch {
                messages,
                events: events.to_vec(),
            };
            if watch.events.iter().any(HWINEVENTHOOK::is_invalid) {
                return Err(Error::from_thread());
            }
            Rc::new(watch)
        };
        WATCH.set(Rc::downgrade(&watch));
        Ok(watch)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: made by `new`, and given back once.
        unsafe {
            let _ = wm::UnhookWindowsHookEx(self.messages);
            for event in &self.events {
                let _ = UnhookWinEvent(*event);
            }
        }
    }
}

/// The documentation of Windows lets a hook change the message that the loop gets: one that
/// is done with is `WM_NULL` for it. A panic ends the process here, as nothing of ours is
/// below that could take it.
unsafe extern "system" fn taken(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // With whatever else the loop has asked for, such as `PM_NOYIELD`.
    let is_removed = wparam.0 & wm::PM_REMOVE.0 as usize != 0;
    if code == wm::HC_ACTION as i32 && is_removed {
        // SAFETY: the message is there until this returns, and nobody else uses it.
        if let Some(message) = unsafe { (lparam.0 as *mut wm::MSG).as_mut() } {
            let mut ours = Taken(*message);
            if crate::event_loop::is_taken(&mut ours) {
                message.message = wm::WM_NULL;
                (message.wParam, message.lParam) = (WPARAM(0), LPARAM(0));
            } else {
                *message = ours.0;
            }
        }
    }
    // SAFETY: with what this function was called with.
    unsafe { wm::CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object == wm::OBJID_WINDOW.0 && child == 0 && !window.is_invalid() {
        crate::embedded::changed_around(window);
    }
}

impl Taken {
    /// The window that a key or a button of the mouse is for.
    pub fn input_target(&self) -> Option<HWND> {
        let is_key = (wm::WM_KEYFIRST..=wm::WM_KEYLAST).contains(&self.0.message);
        let is_mouse = (wm::WM_MOUSEFIRST..=wm::WM_MOUSELAST).contains(&self.0.message);
        let is_on_frame = (wm::WM_NCMOUSEMOVE..=wm::WM_NCXBUTTONDBLCLK).contains(&self.0.message);
        let is_input = is_key || is_mouse || is_on_frame;
        (is_input && !self.0.hwnd.is_invalid()).then_some(self.0.hwnd)
    }

    /// The same key as if it was Tab, for the character that Windows makes of Tab where the
    /// loop has not moved the focus with it. Ctrl+I makes the same one, which
    /// [`is_tab_for_dialog`](Self::is_tab_for_dialog) tells apart.
    pub fn unused_tab(&self) -> Option<Taken> {
        const TAB: usize = 0x09;
        let is_unused = self.0.message == wm::WM_CHAR && self.0.wParam.0 == TAB;
        is_unused.then_some(Taken(wm::MSG {
            message: wm::WM_KEYDOWN,
            wParam: WPARAM(VK_TAB.0.into()),
            ..self.0
        }))
    }

    /// The same message for another control. `IsDialogMessage` goes on from the one that the
    /// key is for, whatever has the focus.
    pub fn as_if_for(&self, control: HWND) -> Taken {
        Taken(wm::MSG {
            hwnd: control,
            ..self.0
        })
    }

    /// Whether this is a key that the dialogs of Windows have a use for, apart from Tab and
    /// Escape: Enter, which shortcuts may have with Ctrl or Alt, and the arrows.
    pub fn stays_in_dialog(&self) -> bool {
        // SAFETY: takes a number.
        let is_held = |key: u16| unsafe { GetKeyState(key.into()) } < 0;
        let keys = [VK_RETURN, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN];
        let is_one = keys.iter().any(|key| usize::from(key.0) == self.0.wParam.0);
        self.0.message == wm::WM_KEYDOWN && is_one && !is_held(VK_CONTROL.0) && !is_held(VK_MENU.0)
    }

    /// Whether a key has gone down that a dialog of Windows does something with.
    pub fn operates_dialog(&self) -> bool {
        let is_down = self.0.message == wm::WM_KEYDOWN;
        is_down && (self.is_tab() || self.key().is_some()) || self.stays_in_dialog()
    }
}

/// Whether the keys of this thread are those of Windows: while the user has a menu open, or
/// moves or sizes a window.
pub(crate) fn has_windows_the_keys() -> bool {
    let modes =
        wm::GUI_INMENUMODE | wm::GUI_SYSTEMMENUMODE | wm::GUI_POPUPMENUMODE | wm::GUI_INMOVESIZE;
    let mut info = wm::GUITHREADINFO {
        cbSize: size_of::<wm::GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    let is_known = unsafe { wm::GetGUIThreadInfo(GetCurrentThreadId(), &mut info) };
    is_known.is_ok() && info.flags.0 & modes.0 != 0
}
