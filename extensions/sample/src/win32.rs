//! The controls of Windows: a button, a text and another button in a window around them.

// Win32 is called with `unsafe`: it has pointers, and handles that may be gone.
#![allow(unsafe_code)]

use std::cell::{Cell, OnceCell};
use std::ffi::c_void;
use std::rc::Rc;

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::ApplicationInstallationAndServicing::{
    ACTCTXW, ActivateActCtx, CreateActCtxW, DeactivateActCtx, ReleaseActCtx,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::System::SystemServices::{SS_CENTER, SS_CENTERIMAGE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetParent, GetWindowRect, HWND_MESSAGE, PostMessageW,
    SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetWindowPos, SetWindowTextW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_SETFONT, WM_SIZE,
    WS_CHILD, WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::library::Error;

pub use windows::Win32::Foundation::HWND as Widget;

/// Where the button "Less", the number and the button "More" begin, and how wide they are,
/// in logical pixels.
const PLACES: [(i32, i32); 3] = [(0, 64), (70, 40), (116, 64)];
const WIDTH: i32 = 180;
const HEIGHT: i32 = 26;

pub struct View {
    all: HWND,
    /// Shared, as the window has its address.
    own: Rc<Own>,
}

struct Own {
    parts: Cell<[HWND; 3]>,
    step: OnceCell<Box<dyn Fn(f64)>>,
}

fn failed(error: windows::core::Error) -> Error {
    Error::Platform(error.to_string())
}

/// A child of `parent` with the size zero.
fn child(
    parent: HWND,
    class: PCWSTR,
    text: PCWSTR,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
) -> Result<HWND, Error> {
    let style = style | WS_CHILD | WS_VISIBLE;
    // SAFETY: the texts are constants, and Windows checks the parent.
    unsafe {
        CreateWindowExW(
            ex_style,
            class,
            text,
            style,
            0,
            0,
            0,
            0,
            Some(parent),
            None,
            None,
            None,
        )
    }
    .map_err(failed)
}

/// While it lives, Windows makes the buttons of today. Without it, or a manifest of the
/// application, they are those of Windows 95.
struct Styles(HANDLE, usize);

impl Styles {
    fn activate() -> Option<Styles> {
        // SAFETY: `context` names a manifest that has been in this library since Windows XP,
        // and the calls get what the ones before them have returned.
        unsafe {
            let context = ACTCTXW {
                cbSize: size_of::<ACTCTXW>() as u32,
                // ACTCTX_FLAG_HMODULE_VALID and ACTCTX_FLAG_RESOURCE_NAME_VALID.
                dwFlags: 0x80 | 0x08,
                hModule: LoadLibraryW(w!("shell32.dll")).ok()?,
                lpResourceName: PCWSTR(std::ptr::without_provenance(124)),
                ..Default::default()
            };
            let context = CreateActCtxW(&context).ok()?;
            let mut cookie = 0;
            let is_active = ActivateActCtx(Some(context), &mut cookie).is_ok();
            is_active.then_some(Styles(context, cookie))
        }
    }
}

impl Drop for Styles {
    fn drop(&mut self) {
        // SAFETY: undoes what `activate` has done, on the same thread.
        unsafe {
            let _ = DeactivateActCtx(0, self.1);
            ReleaseActCtx(self.0);
        }
    }
}

/// Pixels for each logical one.
fn scale(window: HWND) -> f64 {
    // SAFETY: takes any handle, and returns 0 for one that is gone.
    f64::from(unsafe { GetDpiForWindow(window) }.max(96)) / 96.0
}

fn place(window: HWND, x: i32, width: i32, scale: f64) {
    let pixels = |length: i32| (f64::from(length) * scale).round() as i32;
    let how = SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: takes numbers, and a handle that may be gone.
    let _ = unsafe {
        SetWindowPos(
            window,
            None,
            pixels(x),
            0,
            pixels(width),
            pixels(HEIGHT),
            how,
        )
    };
}

impl View {
    pub fn new() -> Result<View, Error> {
        // It has no parent yet. Tab goes on to the buttons in it.
        let all = child(
            HWND_MESSAGE,
            w!("STATIC"),
            w!(""),
            WS_CLIPCHILDREN,
            WS_EX_CONTROLPARENT,
        )?;
        // Ends the window also if something below fails.
        let view = View {
            all,
            own: Rc::new(Own {
                parts: Cell::default(),
                step: OnceCell::new(),
            }),
        };
        let _styles = Styles::activate();
        let plain = WINDOW_EX_STYLE::default();
        let centered = WINDOW_STYLE(SS_CENTER.0 | SS_CENTERIMAGE.0);
        view.own.parts.set([
            child(all, w!("BUTTON"), w!("Less"), WS_TABSTOP, plain)?,
            child(all, w!("STATIC"), w!(""), centered, plain)?,
            child(all, w!("BUTTON"), w!("More"), WS_TABSTOP, plain)?,
        ]);
        let own = Rc::as_ptr(&view.own);
        // SAFETY: an Rc keeps `Own` where it is while the view is moved, and the view lets go
        // of it only after it has destroyed the window.
        let is_ours = unsafe { SetWindowSubclass(all, Some(procedure), 1, own as usize) };
        is_ours.ok().map_err(failed)?;
        // Its natural size, which it keeps until it is in a node.
        place(all, 0, WIDTH, scale(all));
        Ok(view)
    }

    /// What a click on a button calls.
    pub fn connect(&self, step: impl Fn(f64) + 'static) {
        self.own.step.get_or_init(|| Box::new(step));
    }

    /// Calls that with 0 from the loop.
    pub fn later(&self) {
        // SAFETY: takes numbers, and a handle that may be gone.
        let _ = unsafe { PostMessageW(Some(self.all), WM_APP, WPARAM(0), LPARAM(0)) };
    }

    pub fn widget(&self) -> Widget {
        self.all
    }

    pub fn address(&self) -> *mut c_void {
        self.all.0
    }

    pub fn show(&self, number: &str) {
        // SAFETY: the text lives until the call returns.
        let _ = unsafe { SetWindowTextW(self.own.parts.get()[1], &HSTRING::from(number)) };
    }

    /// Where the buttons are: x, y, width and height.
    pub fn frames(&self) -> [[f64; 4]; 2] {
        let scale = scale(self.all);
        let [less, _, more] = self.own.parts.get();
        [less, more].map(|button| {
            let mut frame = RECT::default();
            // SAFETY: both write into `frame`, of which the second takes two points.
            unsafe {
                let _ = GetWindowRect(button, &mut frame);
                let points = (&raw mut frame).cast::<POINT>();
                MapWindowPoints(
                    None,
                    Some(self.all),
                    std::slice::from_raw_parts_mut(points, 2),
                );
            }
            let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
            [frame.left, frame.top, width, height].map(|pixels| f64::from(pixels) / scale)
        })
    }

    pub fn click(&self, button: usize) {
        // What a button sends when it is clicked. BM_CLICK would also take the focus.
        let from = self.own.parts.get()[button * 2];
        send(self.all, WM_COMMAND, WPARAM(0), LPARAM(from.0 as isize));
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: takes a handle that may be gone.
        let _ = unsafe { DestroyWindow(self.all) };
    }
}

fn send(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the callers send numbers, handles, and what Windows has given to a procedure.
    unsafe { SendMessageW(window, message, Some(wparam), Some(lparam)) }
}

/// What Windows and the buttons tell the window around them.
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    own: usize,
) -> LRESULT {
    let own = own as *const Own;
    // SAFETY: `View::new` has given the address of an Rc that the view holds as long as the
    // window lives. This is one more of it, so that `Own` stays also if what is called here
    // drops the view.
    let own = unsafe {
        Rc::increment_strong_count(own);
        Rc::from_raw(own)
    };
    match message {
        // A click: the upper half of `wparam` is BN_CLICKED, which is 0, and `lparam` the
        // button. A menu and a key send the same with neither.
        WM_COMMAND if wparam.0 >> 16 == 0 => {
            let [less, _, more] = own.parts.get().map(|part| part.0 as isize);
            let by = match lparam.0 {
                from if from == less => Some(-1.0),
                from if from == more => Some(1.0),
                _ => None,
            };
            if let (Some(step), Some(by)) = (own.step.get(), by) {
                step(by);
            }
            LRESULT(0)
        }
        WM_APP => {
            if let Some(step) = own.step.get() {
                step(0.0);
            }
            LRESULT(0)
        }
        WM_SIZE => {
            for (part, (x, width)) in own.parts.get().into_iter().zip(PLACES) {
                place(part, x, width, scale(window));
            }
            LRESULT(0)
        }
        // The font of Nativane, for all of them.
        WM_SETFONT => {
            for part in own.parts.get() {
                send(part, message, wparam, lparam);
            }
            // SAFETY: passes on what it was called with.
            unsafe { DefSubclassProc(window, message, wparam, lparam) }
        }
        // The colours, light or dark, are those of the window that this one is in.
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            // SAFETY: takes a handle, and fails if that has no parent.
            match unsafe { GetParent(window) } {
                Ok(parent) => send(parent, message, wparam, lparam),
                // SAFETY: passes on what it was called with.
                Err(_) => unsafe { DefSubclassProc(window, message, wparam, lparam) },
            }
        }
        // SAFETY: passes on what it was called with.
        _ => unsafe { DefSubclassProc(window, message, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

    use super::*;
    use crate::library::Stepper as _;
    use crate::platform::Stepper;

    type Heard = Rc<RefCell<Vec<f64>>>;

    /// One whose user has clicked before anybody listens, and what the one hears who does
    /// then.
    fn waiting() -> Result<(Stepper, Heard), Error> {
        let stepper = Stepper::new()?;
        stepper.click_part("more")?;
        let heard = Heard::default();
        let log = Rc::clone(&heard);
        stepper.on_change(Box::new(move |amount| log.borrow_mut().push(amount)))?;
        Ok((stepper, heard))
    }

    fn run_loop() {
        let mut message = MSG::default();
        // SAFETY: writes into `message`.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: passes on what Windows has just given.
            unsafe { DispatchMessageW(&message) };
        }
    }

    #[test]
    fn a_change_that_waits_is_told_from_the_loop_while_the_instance_lives() -> Result<(), Error> {
        let (_stepper, heard) = waiting()?;
        assert_eq!(heard.take(), [0.0; 0], "not within `on_change`");
        run_loop();
        assert_eq!(heard.take(), [1.0]);

        let (stepper, heard) = waiting()?;
        drop(stepper);
        run_loop();
        assert_eq!(heard.take(), [0.0; 0]);
        Ok(())
    }

    #[test]
    fn only_the_two_buttons_change_the_number() -> Result<(), Error> {
        let view = View::new()?;
        let steps: Rc<RefCell<Vec<f64>>> = Rc::default();
        let log = Rc::clone(&steps);
        view.connect(move |by| log.borrow_mut().push(by));
        let number = view.own.parts.get()[1].0 as isize;
        for other in [0, number] {
            send(view.all, WM_COMMAND, WPARAM(0), LPARAM(other));
        }
        assert_eq!(steps.take(), [0.0; 0]);
        view.click(1);
        view.click(0);
        assert_eq!(steps.take(), [1.0, -1.0]);
        Ok(())
    }

    #[test]
    fn the_buttons_are_those_of_today() -> Result<(), Error> {
        let view = View::new()?;
        // BCM_GETIDEALSIZE, which those of Windows 95 do not know.
        let mut size = [0_i32; 2];
        let place = LPARAM((&raw mut size) as isize);
        let button = view.own.parts.get()[0];
        // SAFETY: the message writes two numbers to `size`, which lives until it returns.
        let is_known = unsafe { SendMessageW(button, 0x1601, None, Some(place)) };
        assert_eq!(is_known.0, 1);
        assert!(size[0] > 20 && size[1] > 10, "{size:?}");
        Ok(())
    }
}
