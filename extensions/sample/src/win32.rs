//! The controls of Windows: a button, a text and another button in a window around them.

// Win32 is called with `unsafe`: it has pointers, and handles that may be gone.
#![allow(unsafe_code)]

use std::cell::{Cell, OnceCell};
use std::ffi::c_void;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::SystemServices::{SS_CENTER, SS_CENTERIMAGE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GA_PARENT, GWL_STYLE, GetAncestor, GetParent,
    GetWindowLongPtrW, GetWindowRect, HWND_MESSAGE, PostMessageW, SWP_NOACTIVATE, SWP_NOZORDER,
    SendMessageW, SetWindowPos, SetWindowTextW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_COMMAND,
    WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_PAINT, WM_SETFONT, WM_SIZE, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_CONTROLPARENT, WS_TABSTOP, WS_VISIBLE,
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

/// Whether the windows around this one are enabled. Who disables a node of Nativane disables
/// the window around the widget, of which Windows tells nobody in it.
fn is_enabled(window: HWND) -> bool {
    let around = |window: &HWND| {
        // SAFETY: takes a handle, valid or not.
        Some(unsafe { GetAncestor(*window, GA_PARENT) })
    };
    // Up to the window of the application, which is disabled while a Dialog is over it: that
    // greys nothing.
    let is_child = |window: &HWND| {
        // SAFETY: takes a handle, valid or not. One that is none has no style.
        let style = unsafe { GetWindowLongPtrW(*window, GWL_STYLE) };
        style as u32 & WS_CHILD.0 != 0
    };
    let mut all = std::iter::successors(around(&window), around).take_while(is_child);
    // SAFETY: takes a handle, valid or not.
    all.all(|window| unsafe { IsWindowEnabled(window) }.as_bool())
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
        // A NativeHost that is disabled has this window painted anew, and nothing more: the
        // buttons and the text look disabled only once they are themselves.
        WM_PAINT => {
            let is_enabled = is_enabled(window);
            for part in own.parts.get() {
                // SAFETY: takes a handle, valid or not.
                let _ = unsafe { EnableWindow(part, is_enabled) };
            }
            // SAFETY: passes on what it was called with.
            unsafe { DefSubclassProc(window, message, wparam, lparam) }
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

    use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SetParent, WM_PAINT,
    };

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
    fn the_controls_follow_what_is_disabled_around_them() -> Result<(), Error> {
        let view = View::new()?;
        // As the window around the widget that a NativeHost has.
        let around = child(
            HWND_MESSAGE,
            w!("STATIC"),
            w!(""),
            WINDOW_STYLE::default(),
            WINDOW_EX_STYLE::default(),
        )?;
        // SAFETY: both windows were just made.
        unsafe { SetParent(view.all, Some(around)) }.map_err(failed)?;
        for is_enabled in [false, true] {
            // SAFETY: takes a handle.
            let _ = unsafe { EnableWindow(around, is_enabled) };
            // What Nativane then has Windows do.
            send(view.all, WM_PAINT, WPARAM(0), LPARAM(0));
            for part in view.own.parts.get() {
                // SAFETY: takes a handle.
                let follows = unsafe { IsWindowEnabled(part) };
                assert_eq!(follows.as_bool(), is_enabled);
            }
        }
        drop(view);
        // SAFETY: made above, and destroyed once.
        unsafe { DestroyWindow(around) }.map_err(failed)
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
}
