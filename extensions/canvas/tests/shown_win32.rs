//! What a user sees and reaches of a canvas on Windows: the first focus, and a picture with
//! the drawing from the first one on and with each size.
#![cfg(all(windows, feature = "widget"))]
#![allow(clippy::unwrap_used, unsafe_code)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nativane::{App, Column, Running, Ui};
use nativane_canvas::{Color, Pen, Rect, canvas};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetPixel,
    GetUpdateRect, ReleaseDC, SelectObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{HSTRING, PCWSTR, w};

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

fn window(title: &str) -> Option<HWND> {
    // SAFETY: the text lives until the call returns, and the other takes a handle.
    unsafe {
        let window = wm::FindWindowW(None, &HSTRING::from(title)).ok()?;
        wm::IsWindowVisible(window).as_bool().then_some(window)
    }
}

fn start<T>(title: &str, build: impl FnOnce(Ui) -> T) -> (Running, T, HWND) {
    let mut made = None;
    let running = App::new("dev.nativane.Shown")
        .on_error(|error| panic!("{error}"))
        .start(|ui| made = Some(build(ui)))
        .unwrap();
    wait_until("the window", || window(title).is_some());
    (running, made.unwrap(), window(title).unwrap())
}

fn end(running: Running, title: &str) {
    running.quit();
    wait_until("the end", || window(title).is_none());
}

/// The class of what has the focus, or the text of a button.
fn focused() -> String {
    let (mut class, mut text) = ([0; 64], [0; 64]);
    // SAFETY: the calls take a handle, valid or not, and write into the lists.
    unsafe {
        let focus = GetFocus();
        wm::GetClassNameW(focus, &mut class);
        wm::GetWindowTextW(focus, &mut text);
    }
    let word = |of: &[u16]| {
        let word = String::from_utf16_lossy(of);
        word.trim_end_matches('\0').to_owned()
    };
    match word(&class).as_str() {
        "Button" => word(&text),
        class => class.to_owned(),
    }
}

/// Two parts, which show themselves.
fn two(pen: &mut Pen, _: &()) {
    for (x, name) in [(5.0, "a"), (60.0, "b")] {
        let frame = Rect::new(x, 5.0, 40.0, 40.0);
        pen.part(name, name, frame);
        pen.fill(Color::Muted).rect(frame);
    }
}

fn nothing_to_choose(pen: &mut Pen, _: &()) {
    pen.fill(Color::Muted).circle(10.0, 10.0, 5.0);
}

/// The buttons of a question, of which the primary one gets the first focus.
fn keep_or_delete(ui: Ui, all: Column) {
    let delete = ui.button().text("Delete").primary(true);
    all.child(ui.button().text("Keep")).child(delete);
}

const CANVAS: &str = "NativaneCanvas";

/// One test, as the windows of several would take the focus from each other.
#[test]
fn it_takes_the_focus_as_other_controls_do() {
    type Draw = fn(&mut Pen, &());
    type Work = Box<dyn FnOnce()>;
    let title = "Behind";
    let work: Rc<RefCell<Option<Work>>> = Rc::default();
    let next = Rc::clone(&work);
    let dialog = |ui: Ui, title: &str, draw: Draw, is_question: bool| {
        let all = ui.column();
        all.child(canvas(ui, ui.state(()), draw).width(120).height(50));
        match is_question {
            true => keep_or_delete(ui, all),
            false => _ = all.child(ui.text_input().width(200)),
        }
        ui.dialog().title(title).child(all)
    };
    let kinds: [(&str, Draw, bool, &str); 4] = [
        ("Parts", two, false, CANVAS),
        ("No parts", nothing_to_choose, false, "Edit"),
        ("Question", nothing_to_choose, true, "Delete"),
        ("Parts in question", two, true, CANVAS),
    ];
    let (running, (ui, main, early), behind) = start(title, |ui| {
        let open = move || {
            let work = next.take();
            work.into_iter().for_each(|work| work());
        };
        let main = ui.window().title(title).width(300).height(200);
        main.child(ui.button().text("Open").on_click(open));
        let early = kinds.map(|(title, draw, is_question, _)| dialog(ui, title, draw, is_question));
        (ui, main, early)
    });
    let expect = |title: &str, expected: &str, when: &str| {
        wait_until("the dialog", || window(title).is_some());
        turn();
        assert_eq!(focused(), expected, "{title}, {when}");
        // SAFETY: takes a handle and numbers.
        unsafe { wm::SendMessageW(window(title).unwrap(), wm::WM_CLOSE, None, None) };
        wait_until("the end of it", || window(title).is_none());
    };
    for ((title, draw, is_question, expected), early) in kinds.into_iter().zip(early) {
        early.open(main);
        expect(title, expected, "made before");
        // As most are: made and opened in one turn.
        work.replace(Some(Box::new(move || {
            dialog(ui, title, draw, is_question).open(main);
        })));
        let button = find(behind, PCWSTR::null(), w!("Open")).unwrap();
        // SAFETY: takes a handle and numbers.
        unsafe { wm::SendMessageW(button, wm::BM_CLICK, None, None) };
        expect(title, expected, "made in a handler");
    }
    end(running, title);

    // While the interface is built, and not if there is nothing to choose.
    for (draw, expected) in [(two as Draw, CANVAS), (nothing_to_choose, "Edit")] {
        let (running, _, _) = start("Focus", |ui| {
            let new = canvas(ui, ui.state(()), draw).width(120).height(50);
            let input = ui.text_input();
            let all = ui.column().child(input).child(new);
            ui.window().title("Focus").child(all);
            input.focus();
            if expected == CANVAS {
                new.focus();
            }
        });
        wait_until("the focus", || focused() == expected);
        end(running, "Focus");
    }
}

/// The control of this class and with this text in a window. Neither has to be there.
fn find(within: HWND, class: PCWSTR, text: PCWSTR) -> Option<HWND> {
    // SAFETY: the calls take handles, valid or not, and constants.
    unsafe {
        let own = wm::FindWindowExW(Some(within), None, class, text).ok();
        own.or_else(|| {
            let step = |from, way| wm::GetWindow(from, way).ok();
            let mut next = step(within, wm::GW_CHILD);
            while let Some(child) = next {
                if let Some(found) = find(child, class, text) {
                    return Some(found);
                }
                next = step(child, wm::GW_HWNDNEXT);
            }
            None
        })
    }
}

/// The width of the content, and what is in the picture of it at these places.
fn seen(window: HWND, places: impl FnOnce(i32) -> Vec<(i32, i32)>) -> (i32, Vec<u32>) {
    use windows::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
    let mut area = RECT::default();
    // SAFETY: the calls take handles and what lives until they return. What they make is
    // deleted once.
    unsafe {
        wm::GetClientRect(window, &mut area).unwrap();
        let screen = GetDC(None);
        let bitmap = CreateCompatibleBitmap(screen, area.right, area.bottom);
        let context = CreateCompatibleDC(Some(screen));
        let before = SelectObject(context, bitmap.into());
        assert!(PrintWindow(window, context, PW_CLIENTONLY).as_bool());
        let places = places(area.right).into_iter();
        let colors = places.map(|(x, y)| GetPixel(context, x, y).0).collect();
        SelectObject(context, before);
        let _ = DeleteDC(context);
        let _ = DeleteObject(bitmap.into());
        ReleaseDC(None, screen);
        (area.right, colors)
    }
}

#[test]
fn a_node_that_is_disabled_has_its_canvas_painted_anew() {
    let title = "Disabled";
    let (running, is_enabled, window) = start(title, |ui| {
        let is_enabled = ui.state(true);
        let new = canvas(ui, ui.state(()), two).enabled(is_enabled);
        ui.window().title(title).child(new.width(120).height(50));
        is_enabled
    });
    let canvas = find(window, w!("NativaneCanvas"), PCWSTR::null()).unwrap();
    // SAFETY: takes a handle.
    let is_asked = || unsafe { GetUpdateRect(canvas, None, false) }.as_bool();
    for now in [false, true] {
        wait_until("the picture before", || !is_asked());
        is_enabled.set(now);
        // One message after the other, as Windows asks for the picture after all of them.
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut message = wm::MSG::default();
        while !is_asked() {
            assert!(Instant::now() < deadline, "nobody asks for a picture");
            // SAFETY: writes into `message`, and passes it on.
            unsafe {
                if wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE).as_bool() {
                    wm::DispatchMessageW(&message);
                }
            }
        }
    }
    end(running, title);
}

#[test]
fn no_picture_is_without_the_drawing_or_has_that_of_another_size() {
    const BLUE: Color = Color::Own(0x0000ff, 0x0000ff);
    let drawn = Rc::new(Cell::new(0));
    let count = Rc::clone(&drawn);
    let mut made = None;
    let title = "Pictures";
    let running = App::new("dev.nativane.Shown")
        .on_error(|error| panic!("{error}"))
        .start(|ui| {
            let level = ui.state(40.0);
            let new = canvas(ui, level, move |pen, level| {
                count.set(count.get() + 1);
                pen.fill(BLUE).rect(Rect::new(20.0, 10.0, *level, 40.0));
                let right = Rect::new(pen.width() - 10.0, 60.0, 10.0, 10.0);
                pen.fill(BLUE).rect(right);
            });
            let main = ui.window().title(title).width(300).height(200);
            main.child(new);
            made = Some(level);
        })
        .unwrap();
    let level = made.unwrap();
    let blue = 0x00ff_0000;
    let places = |width: i32| vec![(21, 11), (width - 2, 65)];
    // As soon as it is there.
    wait_until("the window", || window(title).is_some());
    let window = window(title).unwrap();
    assert_eq!(seen(window, places), (300, vec![blue; 2]));
    turn();
    assert!((1..=2).contains(&drawn.take()), "{}", drawn.get());

    let mut outer = RECT::default();
    // SAFETY: the calls take a handle and numbers, and write into `outer`.
    unsafe {
        wm::GetWindowRect(window, &mut outer).unwrap();
        let (width, height) = (outer.right - outer.left + 120, outer.bottom - outer.top);
        let how = wm::SWP_NOMOVE | wm::SWP_NOZORDER;
        wm::SetWindowPos(window, None, 0, 0, width, height, how).unwrap();
    }
    // Whether Nativane lays out at once or in the next turn: what the canvas covers is right.
    wait_until("the new size", || drawn.get() > 0);
    assert_eq!(seen(window, places), (420, vec![blue; 2]));
    turn();
    assert_eq!(drawn.take(), 1, "once for the new size");

    level.set(20.0);
    wait_until("the new state", || drawn.get() > 0);
    let bar = |_| vec![(21, 11), (45, 11)];
    let (_, colors) = seen(window, bar);
    assert!(colors[0] == blue && colors[1] != blue);
    assert_eq!(drawn.take(), 1);
    end(running, title);
}
