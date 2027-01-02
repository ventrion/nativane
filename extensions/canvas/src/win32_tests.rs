//! What the canvas of Windows shows and does, without Nativane around it.
#![allow(clippy::unwrap_used)]

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, CreateSolidBrush,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetUpdateRect, SelectObject, SetBkColor,
    SetTextColor,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, VIRTUAL_KEY};

use super::*;
use crate::library::Canvas as _;
use crate::library::ShapeColor::{self, Rgba, Role};

type Shape = CanvasShape;
type Rgb = [u8; 3];

thread_local! {
    /// What the windows of the test think that the scale is.
    pub static DPI: Cell<Option<u32>> = const { Cell::new(None) };
    /// What the user wants, whatever the settings of this Windows are.
    pub static WANTS_ANIMATION: Cell<Option<bool>> = const { Cell::new(Some(true)) };
    /// Those of the window around the canvas, for a text and behind it.
    static LOOK: Cell<[Rgb; 2]> = const { Cell::new([[0; 3], [240; 3]]) };
}

const DARK: [Rgb; 2] = [[255; 3], [32; 3]];
const OWN: [ShapeColor; 2] = [Rgba(0xff00_00ff), Rgba(0x0000_ffff)];
const RED: Rgb = [255, 0, 0];
/// What fills.
const FILL: f64 = -1.0;

/// The window around, which answers for the colours as Nativane does.
unsafe extern "system" fn around(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == wm::WM_CTLCOLORSTATIC {
        let context = HDC(wparam.0 as *mut c_void);
        let code = |[r, g, b]: Rgb| COLORREF(u32::from_le_bytes([r, g, b, 0]));
        let [text, back] = LOOK.get().map(code);
        // SAFETY: Windows gives a context. The brush stays, as a test makes few.
        return unsafe {
            SetTextColor(context, text);
            SetBkColor(context, back);
            LRESULT(CreateSolidBrush(back).0 as isize)
        };
    }
    // SAFETY: passes on what it was called with.
    unsafe { wm::DefWindowProcW(window, message, wparam, lparam) }
}

fn make(class: PCWSTR, text: PCWSTR, style: wm::WINDOW_STYLE, parent: Option<HWND>) -> HWND {
    // SAFETY: the texts are constants.
    unsafe {
        let how = Default::default();
        wm::CreateWindowExW(
            how, class, text, style, 20, 20, 400, 300, parent, None, None, None,
        )
    }
    .unwrap()
}

/// Only one window of the tests has the focus, and another one that comes up takes it away. So
/// there is one at a time.
static ALONE: Mutex<()> = Mutex::new(());

/// A canvas in a window that is shown, and what it has told.
struct Shown {
    canvas: crate::platform::Canvas,
    widget: HWND,
    window: HWND,
    heard: Rc<RefCell<Vec<String>>>,
    /// Given back last, when the window is gone.
    _alone: MutexGuard<'static, ()>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        // SAFETY: takes a handle.
        let _ = unsafe { wm::DestroyWindow(self.window) };
    }
}

/// Does all that the loop has to do now, also the pictures.
fn turn() {
    let mut message = wm::MSG::default();
    // SAFETY: writes into `message`, and passes it on.
    unsafe {
        while wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE).as_bool() {
            wm::DispatchMessageW(&message);
        }
    }
}

#[track_caller]
fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !is_so() {
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        turn();
        std::thread::yield_now();
    }
}

fn place(window: HWND, [x, y, width, height]: [i32; 4]) {
    let how = wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
    // SAFETY: takes a handle and numbers.
    unsafe { wm::SetWindowPos(window, None, x, y, width, height, how) }.unwrap();
}

impl Shown {
    fn new(width: i32, height: i32) -> Shown {
        const AROUND: PCWSTR = w!("NativaneCanvasAround");
        let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
        let class = wm::WNDCLASSW {
            lpfnWndProc: Some(around),
            lpszClassName: AROUND,
            ..Default::default()
        };
        // SAFETY: the name is a constant. It fails if another test has done it.
        unsafe { wm::RegisterClassW(&class) };
        let style = wm::WS_OVERLAPPEDWINDOW | wm::WS_VISIBLE;
        let window = make(AROUND, w!("Test"), style, None);
        let canvas = crate::platform::Canvas::new().unwrap();
        let widget = canvas.widget();
        let heard: Rc<RefCell<Vec<String>>> = Rc::default();
        let log = Rc::clone(&heard);
        canvas
            .on_change(Box::new(move |name| log.borrow_mut().push(name)))
            .unwrap();
        let log = Rc::clone(&heard);
        canvas
            .on_frame(Box::new(move || log.borrow_mut().push("frame".into())))
            .unwrap();
        turn();
        assert!(heard.borrow().is_empty(), "not before it has a size");
        // SAFETY: takes handles.
        unsafe { wm::SetParent(widget, Some(window)) }.unwrap();
        place(widget, [10, 10, width, height]);
        assert_eq!(heard.take(), ["frame"], "with the size");
        Shown {
            canvas,
            widget,
            window,
            heard,
            _alone: alone,
        }
    }

    fn view(&self) -> (f64, f64, f64, bool, bool) {
        self.canvas.view().unwrap()
    }

    fn draw(&self, shapes: Vec<Shape>) {
        self.canvas.draw(shapes).unwrap();
        turn();
    }

    fn picture(&self) -> Picture {
        picture(self.widget)
    }

    fn press(&self, key: VIRTUAL_KEY) {
        send(self.widget, wm::WM_KEYDOWN, key.0.into(), 0);
        turn();
    }

    fn mouse(&self, message: u32, x: i32, y: i32) {
        send(self.widget, message, 0, (y << 16 | x & 0xffff) as isize);
        turn();
    }

    fn own(&self) -> &Own {
        &self.canvas.0.view.own
    }

    /// The name of the part with the focus.
    fn focus(&self) -> Option<String> {
        let own = self.own();
        let parts = own.parts.borrow();
        let part = parts.get(own.focus.get()).filter(|_| own.has_focus());
        part.map(|part| part.name.clone())
    }

    /// What it has told of but drawings.
    fn choices(&self) -> Vec<String> {
        let mut all = self.heard.take();
        all.retain(|one| one != "frame");
        all
    }
}

fn focus_on(window: HWND) {
    // SAFETY: takes a handle.
    let _ = unsafe { SetFocus(Some(window)) };
    turn();
}

struct Picture {
    bytes: Vec<[u8; 4]>,
    width: usize,
}

impl Picture {
    fn at(&self, x: usize, y: usize) -> Rgb {
        let [blue, green, red, _] = self.bytes[y * self.width + x];
        [red, green, blue]
    }

    /// The pixels that are not as the first one: left, top, right and bottom, the last two
    /// exclusive.
    fn ink(&self) -> [usize; 4] {
        let mut ink = [usize::MAX, usize::MAX, 0, 0];
        let ground = LOOK.get()[1];
        for at in 0..self.bytes.len() {
            let (x, y) = (at % self.width, at / self.width);
            if self.at(x, y) != ground {
                let [left, top, right, bottom] = ink;
                ink = [left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)];
            }
        }
        ink
    }
}

/// What a control draws into a picture.
fn picture(window: HWND) -> Picture {
    let mut area = RECT::default();
    let mut info = BITMAPINFO::default();
    // SAFETY: writes into `area`.
    unsafe { wm::GetClientRect(window, &mut area) }.unwrap();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: area.right,
        biHeight: -area.bottom,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let count = (area.right * area.bottom) as usize;
    // SAFETY: the bitmap has four bytes for each pixel, which are read before it is deleted.
    unsafe {
        let mut start = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut start, None, 0).unwrap();
        let context = CreateCompatibleDC(None);
        let before = SelectObject(context, bitmap.into());
        let what = (wm::PRF_CLIENT | wm::PRF_ERASEBKGND) as isize;
        send(window, wm::WM_PRINT, context.0 as usize, what);
        let _ = GdiFlush();
        let bytes = std::slice::from_raw_parts(start.cast::<[u8; 4]>(), count).to_vec();
        SelectObject(context, before);
        let _ = DeleteDC(context);
        let _ = DeleteObject(bitmap.into());
        Picture {
            bytes,
            width: area.right as usize,
        }
    }
}

#[track_caller]
fn assert_near(found: Rgb, expected: Rgb) {
    let is_near = found.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2);
    assert!(is_near, "{found:?} instead of {expected:?}");
}

/// A colour that is this much of one, and the rest of another.
fn mix(of: Rgb, share: f64, with: Rgb) -> Rgb {
    let part = |at: usize| f64::from(of[at]) * share + f64::from(with[at]) * (1.0 - share);
    [0, 1, 2].map(|at| part(at).round() as u8)
}

fn filled(color: [ShapeColor; 2], opacity: f64, frame: [f64; 4]) -> Shape {
    let width = FILL;
    Shape::Rect {
        color,
        opacity,
        width,
        frame,
    }
}

fn text(text: &str, width: f64, at: [f64; 2], size: f64) -> Shape {
    Shape::Text {
        color: [Role(2); 2],
        opacity: 1.0,
        width,
        at,
        size,
        text: text.into(),
    }
}

fn part(name: &str, frame: [f64; 4]) -> Shape {
    let text = format!("Part {name}");
    Shape::Part {
        name: name.into(),
        text,
        frame,
    }
}

fn row(names: &[&str]) -> Vec<Shape> {
    let one = |(at, name): (usize, &&str)| part(name, [20.0 * at as f64 + 10.0, 10.0, 15.0, 15.0]);
    names.iter().enumerate().map(one).collect()
}

#[test]
fn colours_follow_the_look_without_another_drawing() {
    let shown = Shown::new(80, 20);
    let role = |role: u32| {
        filled(
            [Role(role); 2],
            1.0,
            [f64::from(role) * 10.0, 0.0, 10.0, 10.0],
        )
    };
    let mut shapes: Vec<_> = (1..=5).map(role).collect();
    shapes.push(filled(OWN, 1.0, [60.0, 0.0, 10.0, 10.0]));
    shapes.push(filled(OWN, 0.5, [70.0, 0.0, 10.0, 10.0]));
    // More than all of it is all of it.
    shapes.push(filled(OWN, 7.0, [0.0, 10.0, 10.0, 10.0]));
    shown.draw(shapes);
    let mut accents = Vec::new();
    for (look, own) in [(LOOK.get(), RED), (DARK, [0, 0, 255])] {
        LOOK.set(look);
        let [front, back] = look;
        let picture = shown.picture();
        assert_eq!((picture.at(25, 5), picture.at(45, 5)), (front, back));
        assert_eq!((picture.at(65, 5), picture.at(5, 15)), (own, own));
        assert_near(picture.at(75, 5), mix(own, 0.5, back));
        assert_eq!(picture.at(5, 5), back, "nothing is there");
        // What steps back is between the two, and a line nearer to what is behind.
        let far = |x: usize| picture.at(x, 5)[0].abs_diff(back[0]);
        assert!(far(25) > far(35) && far(35) > far(55) && far(55) > 20);
        accents.push(picture.at(15, 5));

        // SAFETY: takes a handle.
        let _ = unsafe { EnableWindow(shown.widget, false) };
        let faded = shown.picture();
        // SAFETY: as above.
        let _ = unsafe { EnableWindow(shown.widget, true) };
        for x in [15, 25, 65] {
            assert_near(faded.at(x, 5), mix(picture.at(x, 5), 0.55, back));
        }
        assert_eq!(shown.picture().at(65, 5), own);
    }
    assert_ne!(accents[0], accents[1]);
    turn();
    assert!(!shown.view().4 && shown.heard.take().is_empty());
}

#[test]
fn shapes_are_where_they_should_be_at_each_scale() {
    for dpi in [96, 144, 192] {
        DPI.set(Some(dpi));
        let times = |logical: f64| (logical * scale_of(dpi)).round() as usize;
        let shown = Shown::new(times(100.0) as i32, times(60.0) as i32);
        assert_eq!((shown.view().0, shown.view().1), (100.0, 60.0));
        let ground = LOOK.get()[1];
        let (color, opacity) = (OWN, 1.0);
        let only = |shape: Shape| {
            shown.draw(vec![shape]);
            shown.picture()
        };
        let at = |of: &Picture, x: f64, y: f64| of.at(times(x), times(y));
        let is_ink = |of: &Picture, edges: [f64; 4]| {
            // A half pixel is a smooth edge.
            let mut near = of.ink().into_iter().zip(edges);
            let is_near =
                |(found, edge): (usize, f64)| (found as f64 - edge * scale_of(dpi)).abs() <= 0.5;
            assert!(near.all(is_near), "{dpi}: {:?} {edges:?}", of.ink());
        };

        is_ink(
            &only(filled(OWN, 1.0, [10.0, 6.0, 20.0, 10.0])),
            [10.0, 6.0, 30.0, 16.0],
        );
        // Not moved to whole pixels: a half of one is a half of the colour.
        if dpi == 96 {
            let half = only(filled(OWN, 1.0, [10.5, 5.0, 20.0, 10.0]));
            assert_near(half.at(10, 8), mix(RED, 0.5, ground));
        }
        let out = only(filled(OWN, 1.0, [-10.0, 50.0, 500.0, 500.0]));
        is_ink(&out, [0.0, 50.0, 100.0, 60.0]);

        let corner = |radius: f64, width: f64| {
            only(Shape::RoundRect {
                color,
                opacity,
                width,
                frame: [20.0, 10.0, 30.0, 20.0],
                radius,
            })
        };
        let round = corner(8.0, FILL);
        is_ink(&round, [20.0, 10.0, 50.0, 30.0]);
        assert_eq!(
            (at(&round, 20.0, 10.0), at(&round, 35.0, 20.0)),
            (ground, RED)
        );
        // It cannot be rounder than round, and a radius below 0 shows nothing.
        assert_eq!(at(&corner(99.0, FILL), 35.0, 11.0), RED);
        for width in [FILL, 4.0] {
            assert_eq!(corner(-5.0, width).ink()[2..], [0, 0], "with {width}");
        }
        // Half of the line is on each side of the edge.
        for (radius, in_corner) in [(0.0, RED), (8.0, ground)] {
            let line = corner(radius, 4.0);
            is_ink(&line, [18.0, 8.0, 52.0, 32.0]);
            assert_eq!(at(&line, 18.0, 8.0), in_corner);
            assert_eq!(
                (at(&line, 35.0, 11.0), at(&line, 35.0, 13.0)),
                (RED, ground)
            );
        }

        let circle = |radius: f64, width: f64| {
            only(Shape::Circle {
                color,
                opacity,
                width,
                center: [50.0, 30.0],
                radius,
            })
        };
        let whole = circle(10.0, FILL);
        is_ink(&whole, [40.0, 20.0, 60.0, 40.0]);
        assert_eq!(
            (at(&whole, 50.0, 30.0), at(&whole, 41.0, 21.0)),
            (RED, ground)
        );
        let ring = circle(10.0, 2.0);
        is_ink(&ring, [39.0, 19.0, 61.0, 41.0]);
        assert_eq!(at(&ring, 50.0, 30.0), ground);

        // Down, and to the right.
        let lines = |width: f64, is_closed: bool| {
            let points = vec![[10.0, 10.0], [10.0, 50.0], [50.0, 50.0]];
            only(match is_closed {
                true => Shape::Polygon {
                    color,
                    opacity,
                    width,
                    points,
                },
                false => Shape::Polyline {
                    color,
                    opacity,
                    width,
                    points,
                },
            })
        };
        for is_closed in [true, false] {
            let area = lines(FILL, is_closed);
            assert_eq!(
                (at(&area, 15.0, 45.0), at(&area, 45.0, 15.0)),
                (RED, ground)
            );
            let line = lines(4.0, is_closed);
            assert_eq!((at(&line, 10.0, 30.0), at(&line, 30.0, 50.0)), (RED, RED));
            // The joint is round, and an open line ends with its last point.
            assert_ne!(at(&line, 8.0, 51.0), RED);
            let across = if is_closed { RED } else { ground };
            assert_eq!(at(&line, 30.0, 30.0), across);
            if !is_closed {
                is_ink(&line, [8.0, 10.0, 50.0, 52.0]);
            }
        }

        // Less than nothing, as in a small window, and lines without a width.
        let nothing = Shape::Polygon {
            color,
            opacity,
            width: FILL,
            points: Vec::new(),
        };
        let less = |width: f64, frame: [f64; 4]| {
            only(Shape::Rect {
                color,
                opacity,
                width,
                frame,
            })
        };
        let less_round = |width: f64, frame: [f64; 4]| {
            only(Shape::RoundRect {
                color,
                opacity,
                width,
                frame,
                radius: 3.0,
            })
        };
        let empty = [
            only(nothing),
            less(FILL, [30.0, 10.0, -8.0, 10.0]),
            less(FILL, [10.0, 30.0, 10.0, -8.0]),
            less(3.0, [30.0, 10.0, -8.0, 10.0]),
            less(3.0, [10.0, 30.0, 10.0, -8.0]),
            less_round(FILL, [30.0, 10.0, -8.0, 10.0]),
            less_round(3.0, [10.0, 30.0, 10.0, -8.0]),
            circle(-4.0, FILL),
            circle(-4.0, 3.0),
            lines(0.0, true),
        ];
        for (at, empty) in empty.into_iter().enumerate() {
            assert_eq!(empty.ink()[2..], [0, 0], "picture {at}");
        }
    }
    DPI.set(None);
}

#[test]
fn a_text_is_that_of_a_label() {
    let shown = Shown::new(120, 40);
    let label = make(w!("STATIC"), w!("Jan 40"), wm::WS_CHILD, Some(shown.window));
    place(label, [10, 60, 120, 40]);
    // SAFETY: the font stays, as a test makes one.
    let font =
        unsafe { windows::Win32::Graphics::Gdi::CreateFontIndirectW(&paint::message_font(96)) };
    for window in [label, shown.widget] {
        send(window, wm::WM_SETFONT, font.0 as usize, 1);
    }
    shown.draw(vec![text("Jan 40", FILL, [0.0, 0.0], 0.0)]);
    let (own, of_label) = (shown.picture(), picture(label));
    assert_eq!(own.ink(), of_label.ink());
    let [left, top, right, bottom] = own.ink();
    // Each is smooth in its own way.
    let mut far = 0;
    for (x, y) in (left..right).flat_map(|x| (top..bottom).map(move |y| (x, y))) {
        let of = |picture: &Picture| picture.at(x, y).map(u32::from).iter().sum::<u32>();
        far += of(&own).abs_diff(of(&of_label)) / 3;
    }
    let far = far as usize / ((right - left) * (bottom - top));
    assert!(
        far < 12,
        "{far} of 255 between a pixel and that of the Label"
    );

    let (width, height) = shown.canvas.measure("Jan 40", 0.0).unwrap();
    assert!((right as f64 - width).abs() <= 2.0, "{right} {width}");
    assert_eq!(height, 15.0, "a line of the font of Windows");
    assert!(shown.canvas.measure("Jan 40  ", 0.0).unwrap().0 > width + 3.0);

    // Of another size, at another place, and as an outline.
    let (wide, high) = shown.canvas.measure("Jan 40", 20.0).unwrap();
    assert!(wide > width * 1.4 && high > height * 1.4);
    shown.draw(vec![text("Jan 40", FILL, [10.0, 5.0], 20.0)]);
    let [left, top, right, bottom] = shown.picture().ink().map(|edge| edge as f64);
    assert!(left >= 8.0 && top >= 5.0 && bottom <= 5.0 + high);
    assert!(right <= 12.0 + wide && right > 5.0 + wide, "{right} {wide}");
    shown.draw(vec![text("I", 1.0, [10.0, -20.0], 80.0)]);
    let outline = shown.picture();
    let [left, top, right, bottom] = outline.ink();
    assert!(
        left >= 10 && right > left + 3 && right < 40,
        "{left} {right}"
    );
    assert!(top < 25 && bottom == 40, "{top} {bottom}");
    let middle = outline.at((left + right) / 2, 30);
    assert_eq!(middle, LOOK.get()[1]);
    // Nothing of these is in the way of C.
    let one = shown.canvas.measure("ab", 0.0).unwrap();
    let two = shown.canvas.measure("a\0b\nc", 0.0).unwrap();
    assert!(two.0 == one.0 && two.1 == 2.0 * one.1, "{one:?} {two:?}");
}

#[test]
fn a_drawing_is_wanted_for_a_reason_only() {
    let shown = Shown::new(60, 40);
    let is_outdated = || shown.view().4;
    assert!(is_outdated() && !shown.view().3, "it has shown nothing yet");
    shown.draw(row(&["a", "b"]));
    assert!(!is_outdated() && shown.heard.take().is_empty());

    // Not out of the function, but once the loop comes to it.
    shown.canvas.set_value("a").unwrap();
    assert!(is_outdated() && shown.heard.borrow().is_empty());
    turn();
    assert_eq!(shown.heard.take(), ["frame"]);
    shown.canvas.set_value("a").unwrap();
    shown.draw(row(&["a", "b"]));
    assert!(shown.heard.take().is_empty());
    // At once with another size, also of a scale, and not with another place or none.
    place(shown.widget, [10, 10, 70, 40]);
    assert_eq!(shown.heard.take(), ["frame"]);
    assert_eq!(shown.view().0, 70.0);
    place(shown.widget, [20, 10, 70, 40]);
    DPI.set(Some(192));
    send(shown.widget, wm::WM_DPICHANGED_AFTERPARENT, 0, 0);
    assert_eq!(
        (shown.heard.take(), shown.view().0),
        (vec!["frame".into()], 35.0)
    );
    DPI.set(None);
    send(shown.widget, wm::WM_DPICHANGED_AFTERPARENT, 0, 0);
    shown.draw(row(&["a", "b"]));
    shown.heard.take();

    // One for each question, with a later time, and nothing runs after it.
    let (before, own) = (shown.view().2, shown.own());
    shown.canvas.animate().unwrap();
    shown.canvas.animate().unwrap();
    assert!(shown.heard.borrow().is_empty() && own.is_ticking.get());
    wait_until("the picture", || !own.is_ticking.get());
    assert_eq!(shown.heard.take(), ["frame"]);
    assert!(!is_outdated() && shown.view().2 > before);
    let since = Instant::now();
    wait_until("three ticks more", || {
        since.elapsed() > Duration::from_millis(60)
    });
    assert!(shown.heard.take().is_empty());

    // Hidden on the way, it is told that it is over.
    assert!(shown.view().3, "{} {}", own.is_seen.get(), own.is_in_view());
    WANTS_ANIMATION.set(Some(false));
    assert!(!shown.view().3);
    WANTS_ANIMATION.set(Some(true));
    shown.canvas.animate().unwrap();
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(shown.widget, wm::SW_HIDE) };
    assert!(shown.heard.borrow().is_empty() && !shown.view().3);
    wait_until("the end", || !shown.heard.borrow().is_empty());
    shown.canvas.set_value("b").unwrap();
    turn();
    assert_eq!(
        shown.heard.take(),
        ["frame"; 2],
        "a hidden one is drawn too"
    );
    // SAFETY: as above.
    let _ = unsafe { wm::ShowWindow(shown.widget, wm::SW_SHOW) };
    assert!(shown.view().3);
    // Where the window around does not show it.
    place(shown.widget, [-100, 10, 70, 40]);
    assert!(!shown.view().3);
    place(shown.widget, [-60, 10, 70, 40]);
    assert!(shown.view().3, "a part of it");

    // Another font, on which what was measured depends, and the same one again.
    let mut look = paint::message_font(96);
    look.lfHeight = -20;
    let font = || {
        // SAFETY: the fonts stay, as a test makes few.
        let font = unsafe { windows::Win32::Graphics::Gdi::CreateFontIndirectW(&look) };
        send(shown.widget, wm::WM_SETFONT, font.0 as usize, 1);
        turn();
        shown.heard.take().len()
    };
    assert_eq!([font(), font()], [1, 0]);

    // Whoever ends the instance hears nothing more.
    let other = crate::platform::Canvas::new().unwrap();
    other.on_frame(Box::new(|| panic!("it has ended"))).unwrap();
    other.set_value("b").unwrap();
    other.animate().unwrap();
    let window = other.widget();
    drop(other);
    turn();
    // SAFETY: takes a handle, valid or not.
    assert!(!unsafe { wm::IsWindow(Some(window)) }.as_bool());
}

#[test]
fn a_picture_never_lacks_the_drawing() {
    let shown = Shown::new(60, 40);
    let canvas = Rc::downgrade(&shown.canvas.0);
    let frame = move || {
        let canvas = crate::platform::Canvas(canvas.upgrade().unwrap());
        let (width, ..) = canvas.view().unwrap();
        canvas
            .draw(vec![filled(OWN, 1.0, [0.0, 0.0, width, 40.0])])
            .unwrap();
    };
    shown.canvas.on_frame(Box::new(frame)).unwrap();
    shown.canvas.set_value("a").unwrap();
    // Before the loop has run.
    assert_eq!(shown.picture().at(59, 39), RED);
    place(shown.widget, [10, 10, 90, 40]);
    assert_eq!(shown.picture().at(89, 39), RED);
    // With a device that is gone it is made again.
    shown.own().painter.is_lost.set(true);
    assert_eq!(shown.picture().at(59, 39), RED);
    assert!(!shown.own().painter.is_lost.get());
}

#[test]
fn the_mouse_and_the_keys_choose_as_in_a_radio_group() {
    let shown = Shown::new(100, 40);
    let is_stop = || {
        // SAFETY: takes a handle.
        let style = unsafe { wm::GetWindowLongPtrW(shown.widget, wm::GWL_STYLE) };
        style & wm::WS_TABSTOP.0 as isize != 0
    };
    let wants = || send(shown.widget, wm::WM_GETDLGCODE, 0, 0).0 as u32;
    assert!(!is_stop() && wants() == 0);
    shown.draw(row(&["a", "b", "c"]));
    assert!(is_stop() && wants() == wm::DLGC_WANTARROWS);
    shown.heard.take();
    // On the first if none is chosen, which chooses nothing.
    focus_on(shown.widget);
    assert_eq!(shown.focus().as_deref(), Some("a"));
    assert!(shown.heard.borrow().is_empty());
    focus_on(shown.window);
    shown.canvas.set_value("b").unwrap();
    assert_eq!(shown.focus(), None);
    focus_on(shown.widget);
    assert_eq!(shown.focus().as_deref(), Some("b"));
    shown.choices();
    // The arrows go around at the ends, as on Windows.
    for (key, expected) in [
        (VK_RIGHT, "c"),
        (VK_DOWN, "a"),
        (VK_LEFT, "c"),
        (VK_UP, "b"),
    ] {
        shown.press(key);
        assert_eq!(shown.focus().as_deref(), Some(expected));
        assert_eq!(shown.choices(), [expected]);
    }
    shown.canvas.set_value("").unwrap();
    shown.press(VK_SPACE);
    assert_eq!(shown.choices(), ["b"]);
    // With other parts it stays in the canvas, on the first if the chosen one is gone.
    shown.draw(row(&["z", "b"]));
    assert_eq!(shown.focus().as_deref(), Some("b"));
    shown.draw(row(&["z", "y"]));
    assert_eq!(shown.focus().as_deref(), Some("z"));
    shown.draw(Vec::new());
    // SAFETY: takes nothing.
    let focus = unsafe { GetFocus() };
    assert!(focus == shown.window && !is_stop());

    // The upper one of two, and the name that was pressed.
    shown.draw(vec![
        part("below", [0.0, 0.0, 50.0, 40.0]),
        part("above", [20.0, 0.0, 200.0, 40.0]),
    ]);
    let click = |from: i32, to: i32| {
        shown.mouse(wm::WM_LBUTTONDOWN, from, 5);
        shown.mouse(wm::WM_LBUTTONUP, to, 5);
        shown.choices()
    };
    assert_eq!(click(30, 40), ["above"]);
    assert_eq!(shown.focus().as_deref(), Some("above"));
    assert_eq!(click(5, 5), ["below"]);
    // Neither on another part, nor beyond the canvas, on either side.
    for [from, to] in [[5, 30], [90, 110], [5, -3]] {
        assert_eq!(click(from, to), [""; 0]);
    }
    shown.mouse(wm::WM_LBUTTONDOWN, 90, 5);
    shown.draw(vec![part("above", [0.0, 0.0, 20.0, 40.0])]);
    shown.mouse(wm::WM_LBUTTONUP, 5, 5);
    assert_eq!(shown.choices(), ["above"], "it has moved");
    // Disabled while the button is down, which ends the click.
    shown.draw(row(&["a"]));
    shown.mouse(wm::WM_LBUTTONDOWN, 15, 15);
    // SAFETY: takes a handle.
    let _ = unsafe { EnableWindow(shown.widget, false) };
    shown.mouse(wm::WM_LBUTTONUP, 15, 15);
    assert_eq!(shown.choices(), [""; 0]);
    // SAFETY: as above.
    let _ = unsafe { EnableWindow(shown.widget, true) };
    // Nor behind a Dialog that has come up meanwhile, which disables the window.
    for (is_reached, expected) in [(false, &[][..]), (true, &["a"])] {
        shown.mouse(wm::WM_LBUTTONDOWN, 15, 15);
        // SAFETY: as above.
        let _ = unsafe { EnableWindow(shown.window, is_reached) };
        shown.mouse(wm::WM_LBUTTONUP, 15, 15);
        assert_eq!(shown.choices(), expected);
    }

    // A click on the chosen part, from which a screen reader has moved the focus.
    shown.draw(row(&["a", "b"]));
    let reader = &shown.own().reader;
    let id = (0..100).find(|id| reader.name_of(*id).as_deref() == Some("b"));
    send(shown.widget, FOCUS, id.unwrap() as usize, 0);
    assert_eq!(shown.focus().as_deref(), Some("b"));
    shown.mouse(wm::WM_LBUTTONDOWN, 15, 15);
    shown.mouse(wm::WM_LBUTTONUP, 15, 15);
    assert_eq!(shown.choices(), [""; 0], "it is chosen already");
    assert_eq!(shown.focus().as_deref(), Some("a"));
}

#[test]
fn another_drawing_asks_for_a_picture() {
    let shown = Shown::new(60, 40);
    shown.draw(row(&["a"]));
    // SAFETY: takes a handle.
    let is_asked = || unsafe { GetUpdateRect(shown.widget, None, false) }.as_bool();
    assert!(!is_asked());
    shown.canvas.draw(row(&["a"])).unwrap();
    assert!(is_asked());
}

#[test]
fn the_ring_is_around_the_part_with_the_focus() {
    let shown = Shown::new(100, 40);
    shown.draw(vec![
        part("a", [0.0, 0.0, 10.0, 10.0]),
        part("b", [30.0, 10.0, 20.0, 15.0]),
    ]);
    let cues = |what: u32| {
        let change = (what | wm::UISF_HIDEFOCUS << 16) as usize;
        send(shown.window, wm::WM_CHANGEUISTATE, change, 0);
    };
    cues(wm::UIS_SET);
    focus_on(shown.widget);
    assert_eq!(shown.picture().ink()[2..], [0, 0], "before the first key");
    shown.press(VK_RIGHT);
    assert_eq!(shown.picture().ink(), [27, 7, 53, 28]);
    // At the edge it is inside, as a window cannot draw beyond that.
    shown.press(VK_RIGHT);
    assert_eq!(shown.picture().ink(), [0, 0, 13, 13]);
    focus_on(shown.window);
    assert_eq!(shown.picture().ink()[2..], [0, 0]);
}

#[test]
fn the_largest_numbers_leave_the_rest_of_the_drawing() {
    let shown = Shown::new(100, 60);
    let (color, opacity, most) = ([Rgba(0x00ff_00ff); 2], 1.0, 16_777_216.0);
    let is_there = |shape: Shape| {
        let small = filled(OWN, 1.0, [90.0, 50.0, 10.0, 10.0]);
        shown.draw(vec![shape.clone(), small]);
        assert_eq!(shown.picture().at(95, 58), RED, "{shape:?}");
    };
    for far in [most, -most] {
        for width in [FILL, most] {
            is_there(Shape::RoundRect {
                color,
                opacity,
                width,
                frame: [far, far, most, most],
                radius: most,
            });
            is_there(Shape::Circle {
                color,
                opacity,
                width,
                center: [far, far],
                radius: most,
            });
            is_there(Shape::Polygon {
                color,
                opacity,
                width,
                points: vec![[far, far], [0.0, far], [far, 0.0]],
            });
        }
    }
    for long in ["ab".to_owned(), "wide ".repeat(400)] {
        is_there(text(&long, FILL, [0.0, 0.0], 8_192.0));
        is_there(text(&long, 1.0, [0.0, 0.0], 8_192.0));
    }
}
