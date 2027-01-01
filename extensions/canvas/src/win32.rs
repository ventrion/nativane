//! The canvas of Windows: a window of a class of its own, in which Direct2D draws the shapes
//! and DirectWrite the texts (`win32_paint.rs`). The parts are no windows but places in it,
//! which UI Automation gets from here as radio buttons (`win32_reader.rs`).
//!
//! The pen draws within `WM_SIZE`, so before anybody asks who takes the focus, and else when
//! the loop comes to it, or right before a picture if that is sooner.

// Win32 is called with `unsafe`: it has pointers, and handles that may be gone.
#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Instant;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetClipBox, GetDC, HDC, InvalidateRect, NULLREGION, PAINTSTRUCT,
    ReleaseDC,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, IsWindowEnabled, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL,
    VK_DOWN, VK_LEFT, VK_LWIN, VK_MENU, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{BOOL, PCWSTR, w};

use crate::library::{CanvasShape, Error, Part};
use crate::platform::Drawing;

pub use windows::Win32::Foundation::HWND as Widget;

#[path = "win32_paint.rs"]
mod paint;
#[path = "win32_reader.rs"]
mod reader;

use paint::Painter;
use reader::Reader;

/// What the window sends itself: something waits to be told or drawn.
const WAKE: u32 = wm::WM_APP;
/// What a screen reader wants, with the number of the part: that it gets the focus, or that it
/// is chosen. The answer is 1 if there is this part.
const FOCUS: u32 = wm::WM_APP + 1;
const CHOOSE: u32 = wm::WM_APP + 2;
/// The timer of what glides.
const TICK: usize = 1;

/// How far the ring of the focus is from its part, in logical pixels.
const RING: f64 = 2.0;

pub struct View {
    window: HWND,
    /// Shared, as the window has its address.
    own: Rc<Own>,
}

struct Own {
    window: Cell<HWND>,
    drawing: RefCell<Weak<Drawing>>,
    shapes: RefCell<Vec<CanvasShape>>,
    /// Those that can be chosen.
    parts: RefCell<Vec<Part>>,
    value: RefCell<String>,
    /// The place of the part that has the focus while the window has it.
    focus: Cell<usize>,
    /// The size in pixels, and the dots in an inch. None before the first layout.
    size: Cell<Option<([i32; 2], u32)>>,
    /// Whether a picture has shown a drawing.
    is_seen: Cell<bool>,
    /// Whether it was enabled at the last picture.
    was_enabled: Cell<bool>,
    /// The name of the part that the button of the mouse went down on.
    pressed: RefCell<Option<String>>,
    /// Whether [`WAKE`] is on its way.
    waits: Cell<bool>,
    /// Whether the timer runs, and whether the drawing wants another tick of it.
    is_ticking: Cell<bool>,
    wants_tick: Cell<bool>,
    painter: Painter,
    reader: Reader,
}

fn failed(error: windows::core::Error) -> Error {
    Error::Platform(error.to_string())
}

/// This library, which may be a DLL.
fn module() -> HINSTANCE {
    let mut found = Default::default();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let here = module as fn() -> HINSTANCE as *const u16;
    // SAFETY: with these flags the second argument is an address in the library, not a text.
    let _ = unsafe { GetModuleHandleExW(flags, PCWSTR(here), &mut found) };
    found.into()
}

/// The class of the window, which is made once and stays.
fn class() -> Result<PCWSTR, Error> {
    static IS_THERE: OnceLock<Result<(), Error>> = OnceLock::new();
    const NAME: PCWSTR = w!("NativaneCanvas");
    let made = IS_THERE.get_or_init(|| {
        // SAFETY: takes a constant.
        let cursor = unsafe { wm::LoadCursorW(None, wm::IDC_ARROW) }.map_err(failed)?;
        let class = wm::WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module(),
            hCursor: cursor,
            lpszClassName: NAME,
            ..Default::default()
        };
        // SAFETY: the name is a constant, and the procedure one of this library.
        match unsafe { wm::RegisterClassW(&class) } {
            0 => Err(failed(windows::core::Error::from_thread())),
            _ => Ok(()),
        }
    });
    made.clone().map(|()| NAME)
}

/// The dots in an inch of the window, which are 96 for each logical pixel.
fn dpi(window: HWND) -> u32 {
    #[cfg(test)]
    if let Some(dpi) = tests::DPI.get() {
        return dpi;
    }
    // SAFETY: takes any handle, and returns 0 for one that is gone.
    unsafe { GetDpiForWindow(window) }.max(96)
}

fn scale_of(dpi: u32) -> f64 {
    f64::from(dpi) / 96.0
}

/// Whether the user wants things to move.
fn wants_animation() -> bool {
    #[cfg(test)]
    if let Some(wants) = tests::WANTS_ANIMATION.get() {
        return wants;
    }
    let mut is_on = BOOL::from(true);
    // SAFETY: the setting is a `BOOL`, which lives until the call returns.
    let _ = unsafe {
        wm::SystemParametersInfoW(
            wm::SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut is_on).cast()),
            Default::default(),
        )
    };
    is_on.as_bool()
}

/// Whether the window and what it is in are enabled. Who disables a node of Nativane disables
/// the window around this one, which Windows tells nobody in it.
fn is_enabled(window: HWND) -> bool {
    // A window of its own is disabled while a Dialog is over it, which fades nothing.
    let is_child = |window: &HWND| {
        // SAFETY: takes a handle, valid or not. One that is none has no style.
        let style = unsafe { wm::GetWindowLongPtrW(*window, wm::GWL_STYLE) };
        style as u32 & wm::WS_CHILD.0 != 0
    };
    // SAFETY: take handles, valid or not.
    let around = |window: &HWND| Some(unsafe { wm::GetAncestor(*window, wm::GA_PARENT) });
    let mut all = std::iter::successors(Some(window), around).take_while(is_child);
    all.all(|window| unsafe { IsWindowEnabled(window) }.as_bool())
}

/// Whether the window that it is in is enabled, which it is not while a Dialog is over it.
fn is_in_reach(window: HWND) -> bool {
    // SAFETY: take handles, valid or not.
    unsafe { IsWindowEnabled(wm::GetAncestor(window, wm::GA_ROOT)) }.as_bool()
}

fn is_modified() -> bool {
    let keys = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN];
    // SAFETY: takes a number.
    keys.iter()
        .any(|key| unsafe { GetKeyState(key.0.into()) } < 0)
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> LRESULT {
    // SAFETY: the callers send numbers and handles.
    unsafe { wm::SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }
}

impl View {
    pub fn new() -> Result<View, Error> {
        let class = class()?;
        let own = Rc::new(Own {
            window: Cell::default(),
            drawing: RefCell::default(),
            shapes: RefCell::default(),
            parts: RefCell::default(),
            value: RefCell::default(),
            focus: Cell::default(),
            size: Cell::default(),
            is_seen: Cell::default(),
            was_enabled: Cell::new(true),
            pressed: RefCell::default(),
            waits: Cell::default(),
            is_ticking: Cell::default(),
            wants_tick: Cell::default(),
            painter: Painter::new().map_err(failed)?,
            reader: Reader::default(),
        });
        // It has no parent yet, and no size by itself. Tab stops at it once it has parts.
        let style = wm::WS_CHILD | wm::WS_VISIBLE;
        let (parent, module) = (Some(wm::HWND_MESSAGE), Some(module()));
        let (ex_style, title) = (Default::default(), PCWSTR::null());
        // SAFETY: the class is registered, and its name is a constant.
        let window = unsafe {
            wm::CreateWindowExW(
                ex_style, class, title, style, 0, 0, 0, 0, parent, None, module, None,
            )
        }
        .map_err(failed)?;
        own.window.set(window);
        own.reader.set_window(window);
        // SAFETY: an Rc keeps `Own` where it is while the view is moved, and the view lets go
        // of it only after it has destroyed the window.
        unsafe { wm::SetWindowLongPtrW(window, wm::GWLP_USERDATA, Rc::as_ptr(&own) as isize) };
        Ok(View { window, own })
    }

    pub(crate) fn connect(&self, drawing: Weak<Drawing>) {
        self.own.drawing.replace(drawing);
    }

    pub fn widget(&self) -> Widget {
        self.window
    }

    pub fn address(&self) -> *mut c_void {
        self.window.0
    }

    /// Shows another drawing.
    pub fn show(&self, shapes: Vec<CanvasShape>, parts: Vec<Part>, value: &str) {
        let own = &self.own;
        own.shapes.replace(shapes);
        value.clone_into(&mut own.value.borrow_mut());
        own.set_parts(parts);
        own.repaint();
    }

    /// The drawing before the first layout is made within that, so there is none besides.
    pub fn tried(&self, _: [f64; 2]) {}

    /// Shows which part is chosen, as far as the drawing does not.
    pub fn choose(&self, value: &str) {
        let own = &self.own;
        value.clone_into(&mut own.value.borrow_mut());
        if let Some(place) = own.chosen() {
            own.focus.set(place);
        }
        own.tell_reader(false);
        own.repaint();
    }

    /// Has the pen draw before the next picture.
    pub fn draw_later(&self) -> bool {
        self.wake_later();
        true
    }

    /// Has the loop tell what waits to be told.
    pub fn wake_later(&self) {
        self.own.wake_later();
    }

    /// That of the last layout.
    pub fn size(&self) -> [f64; 2] {
        let (pixels, dpi) = self.own.size.get().unwrap_or(([0, 0], 96));
        pixels.map(|length| f64::from(length) / scale_of(dpi))
    }

    pub fn time(&self) -> f64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64()
    }

    pub fn is_animated(&self) -> bool {
        // Before the first picture there is nothing that could move.
        self.own.is_seen.get() && wants_animation() && self.own.is_in_view()
    }

    /// Tells the drawing when the next picture comes. Windows has no clock of the pictures
    /// that does not block, so it is a timer. That runs also while nothing is seen, where
    /// the next drawing ends all ways.
    pub fn animate(&self) {
        self.own.wants_tick.set(true);
        if !self.own.is_ticking.replace(true) {
            // SAFETY: takes a handle that may be gone, and numbers.
            let timer =
                unsafe { wm::SetTimer(Some(self.window), TICK, wm::USER_TIMER_MINIMUM, None) };
            // Without one the next drawing asks again.
            self.own.is_ticking.set(timer != 0);
        }
    }

    pub fn measure(&self, text: &str, size: f64) -> [f64; 2] {
        let dpi = self
            .own
            .size
            .get()
            .map_or_else(|| dpi(self.window), |of| of.1);
        // It fails only where nothing can be drawn either.
        self.own
            .painter
            .measure(text, size, dpi)
            .unwrap_or_default()
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: takes a handle that may be gone.
        let _ = unsafe { wm::DestroyWindow(self.window) };
    }
}

impl Own {
    fn drawing(&self) -> Option<Rc<Drawing>> {
        self.drawing.borrow().upgrade()
    }

    fn repaint(&self) {
        // SAFETY: takes a handle that may be gone.
        let _ = unsafe { InvalidateRect(Some(self.window.get()), None, false) };
    }

    fn wake_later(&self) {
        if !self.waits.replace(true) {
            // SAFETY: takes numbers, and a handle that may be gone.
            let sent =
                unsafe { wm::PostMessageW(Some(self.window.get()), WAKE, WPARAM(0), LPARAM(0)) };
            self.waits.set(sent.is_ok());
        }
    }

    /// Has the pen draw what is due, once there is a size.
    fn draw(&self) {
        if self.size.get().is_some()
            && let Some(drawing) = self.drawing()
        {
            drawing.draw();
        }
    }

    fn outdate(&self) {
        if let Some(drawing) = self.drawing() {
            drawing.set_outdated();
        }
    }

    /// The window has another size or scale, maybe.
    fn placed(&self) {
        let window = self.window.get();
        let mut area = RECT::default();
        // SAFETY: writes into `area`.
        let _ = unsafe { wm::GetClientRect(window, &mut area) };
        let size = Some(([area.right, area.bottom], dpi(window)));
        if self.size.replace(size) != size {
            self.reader.set_scale(scale_of(dpi(window)));
            self.outdate();
            self.draw();
            self.repaint();
        }
    }

    fn set_font(&self, font: isize) {
        // On it depends what `measure` returns.
        if self.painter.set_font(font) {
            self.outdate();
            self.wake_later();
            self.repaint();
        }
    }

    fn tick(&self) {
        self.wants_tick.set(false);
        if let Some(drawing) = self.drawing() {
            drawing.set_due();
            drawing.draw();
        }
        if !self.wants_tick.get() {
            self.is_ticking.set(false);
            // SAFETY: takes a handle that may be gone, and a number.
            let _ = unsafe { wm::KillTimer(Some(self.window.get()), TICK) };
        }
    }

    /// Whether the user could see something of it.
    fn is_in_view(&self) -> bool {
        let window = self.window.get();
        // SAFETY: the calls take handles, valid or not, and what the ones before have returned.
        unsafe {
            let root = wm::GetAncestor(window, wm::GA_ROOT);
            if !wm::IsWindowVisible(window).as_bool() || wm::IsIconic(root).as_bool() {
                return false;
            }
            // What the windows around it leave of it, such as the view of a ScrollView.
            let context = GetDC(Some(window));
            let seen = GetClipBox(context, &mut RECT::default());
            ReleaseDC(Some(window), context);
            seen != NULLREGION
        }
    }

    // ---------------------------------------------------- the parts -----

    fn set_parts(&self, parts: Vec<Part>) {
        let had_focus = self.has_focus();
        let is_same = {
            let before = self.parts.borrow();
            let names = before.iter().map(|part| &part.name);
            names.eq(parts.iter().map(|part| &part.name))
        };
        let is_empty = parts.is_empty();
        self.parts.replace(parts);
        if !is_same {
            // It stays in the canvas: on the chosen part, or on the first one.
            self.focus.set(self.chosen().unwrap_or(0));
            self.set_tab_stop(!is_empty);
        }
        self.tell_reader(!is_same);
        if had_focus && is_empty {
            // SAFETY: take handles, valid or not.
            let _ = unsafe {
                let around = wm::GetAncestor(self.window.get(), wm::GA_PARENT);
                SetFocus(Some(around))
            };
        }
    }

    /// Whether Tab stops at the window, and whoever gives it the focus can.
    fn set_tab_stop(&self, is_stop: bool) {
        let (window, bit) = (self.window.get(), wm::WS_TABSTOP.0 as isize);
        // SAFETY: take a handle, valid or not, and numbers.
        unsafe {
            let style = wm::GetWindowLongPtrW(window, wm::GWL_STYLE) & !bit;
            let new = style | if is_stop { bit } else { 0 };
            wm::SetWindowLongPtrW(window, wm::GWL_STYLE, new);
        }
    }

    fn place_of(&self, name: &str) -> Option<usize> {
        let parts = self.parts.borrow();
        parts.iter().position(|part| part.name == name)
    }

    /// The place of the chosen part.
    fn chosen(&self) -> Option<usize> {
        self.place_of(&self.value.borrow())
    }

    fn has_focus(&self) -> bool {
        // SAFETY: takes nothing.
        let focus = unsafe { GetFocus() };
        focus == self.window.get() && !self.parts.borrow().is_empty()
    }

    /// The part with the focus, if its ring is to be seen: Windows hides it until the user
    /// takes the keyboard.
    fn ringed(&self) -> Option<Part> {
        let hidden = send(self.window.get(), wm::WM_QUERYUISTATE, 0, 0).0 as u32;
        let is_shown = self.has_focus() && hidden & wm::UISF_HIDEFOCUS == 0;
        is_shown.then(|| self.parts.borrow().get(self.focus.get()).cloned())?
    }

    fn choose(&self, name: &str) {
        if let Some(drawing) = self.drawing() {
            drawing.choose(name);
        }
    }

    /// The uppermost part at this place, in pixels. While the button of the mouse is held that
    /// may lie beyond the canvas, where there is none.
    fn part_at(&self, x: i32, y: i32) -> Option<String> {
        let ([width, height], dpi) = self.size.get()?;
        if !(0..width).contains(&x) || !(0..height).contains(&y) {
            return None;
        }
        let [x, y] = [x, y].map(|pixels| f64::from(pixels) / scale_of(dpi));
        let parts = self.parts.borrow();
        let is_there = |part: &&Part| {
            (part.x..part.x + part.width).contains(&x)
                && (part.y..part.y + part.height).contains(&y)
        };
        parts
            .iter()
            .rev()
            .find(is_there)
            .map(|part| part.name.clone())
    }

    fn pressed_at(&self, x: i32, y: i32) {
        self.pressed.replace(self.part_at(x, y));
        // SAFETY: takes a handle, valid or not.
        unsafe { SetCapture(self.window.get()) };
    }

    fn released_at(&self, x: i32, y: i32) {
        // Before the capture ends, which forgets it.
        let pressed = self.pressed.take();
        // SAFETY: takes nothing.
        let _ = unsafe { ReleaseCapture() };
        // It keeps the mouse also if it was disabled or hidden meanwhile, or a Dialog came up.
        let window = self.window.get();
        if !is_enabled(window) || !is_in_reach(window) || !self.is_in_view() {
            return;
        }
        // As a button: with the mouse still on it. The parts may have moved meanwhile, and the
        // name that was pressed is what counts.
        if let Some(name) = self
            .part_at(x, y)
            .filter(|name| pressed.as_ref() == Some(name))
        {
            // SAFETY: takes a handle, valid or not.
            let _ = unsafe { SetFocus(Some(window)) };
            // Also to the chosen part, if a screen reader has moved it away from there.
            if let Some(place) = self.place_of(&name) {
                self.focus.set(place);
            }
            self.choose(&name);
            self.focus_changed();
        }
    }

    /// Whether the key means something here: the arrows go to the part before or behind and
    /// choose it, around at the ends, as those of a RadioGroup on Windows.
    fn key_pressed(&self, key: u16) -> bool {
        let count = self.parts.borrow().len();
        let step = match key {
            key if key == VK_LEFT.0 || key == VK_UP.0 => count.wrapping_sub(1),
            key if key == VK_RIGHT.0 || key == VK_DOWN.0 => 1,
            key if key == VK_SPACE.0 => 0,
            _ => return false,
        };
        if count == 0 || is_modified() || !is_enabled(self.window.get()) {
            return false;
        }
        let place = (self.focus.get() + step) % count;
        self.focus.set(place);
        // The user has taken the keyboard, so the ring is shown from now on.
        let cues = wm::UIS_CLEAR | wm::UISF_HIDEFOCUS << 16;
        send(self.window.get(), wm::WM_CHANGEUISTATE, cues as usize, 0);
        let name = self.parts.borrow().get(place).map(|part| part.name.clone());
        if let Some(name) = name {
            self.choose(&name);
        }
        self.tell_reader(false);
        self.repaint();
        true
    }

    fn focus_came(&self) {
        self.focus.set(self.chosen().unwrap_or(0));
        self.focus_changed();
    }

    fn focus_changed(&self) {
        self.tell_reader(false);
        self.repaint();
    }

    /// Does what a screen reader wants of the part with this number.
    fn read(&self, message: u32, id: i32) -> bool {
        let Some(name) = self.reader.name_of(id) else {
            return false;
        };
        let Some(place) = self.place_of(&name) else {
            return false;
        };
        if message == CHOOSE {
            self.choose(&name);
            return true;
        }
        // SAFETY: takes a handle, valid or not.
        let _ = unsafe { SetFocus(Some(self.window.get())) };
        self.focus.set(place);
        self.focus_changed();
        true
    }

    /// Gives a screen reader what there is now. It is told of it from the loop, as it may ask
    /// back at once.
    fn tell_reader(&self, are_others: bool) {
        let focus = self.has_focus().then(|| self.focus.get());
        let (parts, chosen) = (self.parts.borrow(), self.chosen());
        if self.reader.take(&parts, chosen, focus, are_others) {
            self.wake_later();
        }
    }

    // -------------------------------------------------- the picture -----

    fn paint(&self, onto: HDC, area: RECT) {
        let Some((size, dpi)) = self.size.get() else {
            return;
        };
        let window = self.window.get();
        let is_enabled = is_enabled(window);
        if self.was_enabled.replace(is_enabled) != is_enabled {
            self.reader.enabled_changed();
            self.wake_later();
        }
        // The ring stays inside, as a window cannot draw beyond its edge.
        let ring = self.ringed().and_then(|part| {
            let scale = scale_of(dpi);
            let around = (RING * scale).round() + 1.0;
            let low = |at: f64| ((at * scale).floor() - around).max(0.0) as i32;
            let high = |at: f64, end: i32| ((at * scale).ceil() + around).min(end.into()) as i32;
            let ring = RECT {
                left: low(part.x),
                top: low(part.y),
                right: high(part.x + part.width, size[0]),
                bottom: high(part.y + part.height, size[1]),
            };
            (ring.left < ring.right && ring.top < ring.bottom).then_some(ring)
        });
        self.painter
            .paint(window, onto, area, dpi, &self.shapes.borrow(), ring);
        let is_drawn = self.drawing().is_some_and(|drawing| drawing.is_drawn());
        self.is_seen.set(self.is_seen.get() || is_drawn);
    }

    /// What Windows tells the window. None leaves it to Windows.
    fn handle(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<isize> {
        let window = self.window.get();
        // Two signed numbers of 16 bits.
        let place = || {
            (
                i32::from(lparam.0 as i16),
                i32::from((lparam.0 >> 16) as i16),
            )
        };
        match message {
            wm::WM_PAINT => {
                // Never a picture without the drawing.
                self.draw();
                let mut paint = PAINTSTRUCT::default();
                // SAFETY: writes into `paint`, with which the painting ends.
                let context = unsafe { BeginPaint(window, &mut paint) };
                self.paint(context, paint.rcPaint);
                // SAFETY: as above.
                let _ = unsafe { EndPaint(window, &paint) };
            }
            wm::WM_PRINTCLIENT => {
                self.draw();
                let mut all = RECT::default();
                // SAFETY: writes into `all`.
                let _ = unsafe { wm::GetClientRect(window, &mut all) };
                self.paint(HDC(wparam.0 as *mut c_void), all);
            }
            // The picture has the background too, so nothing flickers.
            wm::WM_ERASEBKGND => return Some(1),
            wm::WM_SIZE | wm::WM_DPICHANGED_AFTERPARENT => self.placed(),
            wm::WM_SETFONT => self.set_font(wparam.0 as isize),
            wm::WM_GETFONT => return Some(self.painter.font()),
            wm::WM_ENABLE | wm::WM_SYSCOLORCHANGE | wm::WM_THEMECHANGED => self.repaint(),
            wm::WM_UPDATEUISTATE => {
                self.repaint();
                return None;
            }
            wm::WM_GETDLGCODE if !self.parts.borrow().is_empty() => {
                return Some(wm::DLGC_WANTARROWS as isize);
            }
            wm::WM_SETFOCUS => self.focus_came(),
            wm::WM_KILLFOCUS => self.focus_changed(),
            wm::WM_KEYDOWN if self.key_pressed(wparam.0 as u16) => {}
            wm::WM_LBUTTONDOWN => {
                let (x, y) = place();
                self.pressed_at(x, y);
            }
            wm::WM_LBUTTONUP => {
                let (x, y) = place();
                self.released_at(x, y);
            }
            wm::WM_CAPTURECHANGED => drop(self.pressed.take()),
            wm::WM_TIMER if wparam.0 == TICK => self.tick(),
            WAKE => {
                self.waits.set(false);
                if let Some(drawing) = self.drawing() {
                    drawing.tell_change();
                }
                self.draw();
                self.reader.tell();
            }
            FOCUS | CHOOSE => return Some(self.read(message, wparam.0 as i32).into()),
            wm::WM_GETOBJECT => return self.reader.answer(wparam, lparam),
            wm::WM_DESTROY => self.reader.end(),
            _ => return None,
        }
        Some(0)
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: takes a handle and a number.
    let own = unsafe { wm::GetWindowLongPtrW(window, wm::GWLP_USERDATA) } as *const Own;
    if !own.is_null() {
        // SAFETY: `View::new` has given the address of an Rc that the view holds as long as
        // the window lives. This is one more of it, so that `Own` stays also if what is called
        // here drops the view.
        let own = unsafe {
            Rc::increment_strong_count(own);
            Rc::from_raw(own)
        };
        if let Some(answer) = own.handle(message, wparam, lparam) {
            return LRESULT(answer);
        }
    }
    // SAFETY: passes on what it was called with.
    unsafe { wm::DefWindowProcW(window, message, wparam, lparam) }
}

/// Where a place in the window is on the screen, in pixels.
fn on_screen(window: HWND, x: i32, y: i32) -> POINT {
    let mut place = POINT { x, y };
    // SAFETY: writes into `place`, and takes a handle, valid or not.
    let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(window, &mut place) };
    place
}

#[cfg(test)]
#[path = "win32_tests.rs"]
mod tests;
