//! Copying a text for other programs and reading theirs.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use nativane_core::{Action, EventKind, PropertyId, TurnError, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use nativane_win32::windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use nativane_win32::windows::Win32::System::Ole::CF_UNICODETEXT;
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::w;

use crate::support::{Ui, handled, send};

const TEXT: u32 = CF_UNICODETEXT.0 as u32;

/// Does something with the clipboard as another program does.
fn with_clipboard<T>(work: impl FnOnce() -> T) -> T {
    // SAFETY: it is closed once.
    unsafe {
        while OpenClipboard(None).is_err() {
            std::thread::yield_now();
        }
        let result = work();
        CloseClipboard().unwrap();
        result
    }
}

/// These units, as the clipboard takes them.
fn memory_with(units: &[u16]) -> HANDLE {
    // SAFETY: the memory is as large as the units.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(units)).unwrap();
        let place = GlobalLock(memory).cast::<u16>();
        place.copy_from_nonoverlapping(units.as_ptr(), units.len());
        let _ = GlobalUnlock(memory);
        HANDLE(memory.0)
    }
}

/// Puts these units there and nothing else, not even a NUL.
fn give(format: u32, units: &[u16]) {
    let memory = memory_with(units);
    with_clipboard(|| {
        // SAFETY: it is open, and the memory belongs to it once it has it.
        unsafe {
            EmptyClipboard().unwrap();
            SetClipboardData(format, Some(memory)).unwrap();
        }
    });
}

/// The text with its NUL, as another program finds it.
fn taken() -> String {
    // SAFETY: the memory belongs to the clipboard, which is open, and has the size that
    // Windows says.
    let units = with_clipboard(|| unsafe {
        let memory = HGLOBAL(GetClipboardData(TEXT).unwrap().0);
        let start = GlobalLock(memory).cast::<u16>();
        let units = std::slice::from_raw_parts(start, GlobalSize(memory) / 2).to_vec();
        let _ = GlobalUnlock(memory);
        units
    });
    let length = units.iter().position(|unit| *unit == 0).unwrap();
    String::from_utf16(&units[..=length]).unwrap()
}

type Pasted = Rc<RefCell<Vec<String>>>;

fn ask(ui: &Ui) -> Pasted {
    let pasted = Pasted::default();
    let note = Rc::clone(&pasted);
    handled(ui.app.paste_text(move |text| note.borrow_mut().push(text)));
    pasted
}

fn paste(ui: &Ui) -> String {
    let pasted = ask(ui);
    ui.wait_for("the answer", || !pasted.borrow().is_empty());
    let mut pasted = pasted.take();
    assert_eq!(pasted.len(), 1);
    pasted.remove(0)
}

#[test]
fn another_program_gets_what_was_copied() {
    let ui = Ui::new();
    let long = "0123456789 \u{e4}\u{1F600}\n".repeat(600_000);
    for text in ["https://example.org/?a=1", "a\n\nb\u{1F600}\n", &long, ""] {
        handled(ui.app.copy_text(text));
        // Goes through the clipboard after it.
        assert!(paste(&ui) == text, "in the application");
        let expected = text.replace('\n', "\r\n") + "\0";
        assert!(taken() == expected, "in another program");
    }
    ui.settle();
}

#[test]
fn the_text_of_another_program_is_pasted() {
    let ui = Ui::new();
    let half = 0xd83d;
    let cases: [(&[u16], &str); 5] = [
        (&[0x61, 0x0d, 0x0a, 0x62, 0x0d, 0x63, 0x0a, 0], "a\nb\nc\n"),
        (&[half, 0xde00, 0], "\u{1F600}"),
        (&[0x61, half, 0x62, 0], "a\u{fffd}b"),
        // What is behind the end, and a text without one.
        (&[0x61, 0, 0x62], "a"),
        (&[0], ""),
    ];
    for (units, expected) in cases {
        give(TEXT, units);
        assert_eq!(paste(&ui), expected, "{units:x?}");
    }
    let units = [0x61_u16; 2048];
    give(TEXT, &units);
    // Windows makes the last unit a NUL.
    assert!(paste(&ui).starts_with(&"a".repeat(2047)));
    ui.settle();
}

#[test]
fn something_else_or_nothing_is_an_empty_text() {
    let ui = Ui::new();
    // SAFETY: the name is a literal.
    let other = unsafe { RegisterClipboardFormatW(w!("Nativane.Test")) };
    give(other, &[0x61, 0]);
    assert_eq!(paste(&ui), "");
    // SAFETY: it is open.
    with_clipboard(|| unsafe { EmptyClipboard() }.unwrap());
    assert_eq!(paste(&ui), "");
    ui.settle();
}

/// Another program that keeps the clipboard open until it is told to go on.
fn hold() -> (Sender<()>, JoinHandle<()>) {
    let (is_open, opened) = channel();
    let (go_on, waiting) = channel::<()>();
    let holder = std::thread::spawn(move || {
        with_clipboard(|| {
            is_open.send(()).unwrap();
            let _ = waiting.recv();
        });
    });
    opened.recv().unwrap();
    (go_on, holder)
}

#[test]
fn a_program_that_has_the_clipboard_for_a_moment_is_waited_for() {
    let ui = Ui::new();
    give(TEXT, &[0x61, 0]);
    let (go_on, holder) = hold();
    let pasted = ask(&ui);
    handled(ui.app.copy_text("copied"));
    // Turns go on meanwhile.
    let clicks = Rc::new(Cell::new(0));
    let count = Rc::clone(&clicks);
    let button = ui.node(WidgetKind::Button, &[]);
    handled(ui.app.set_handler(button, EventKind::Click, move |_| {
        count.set(count.get() + 1)
    }));
    ui.window(&[button]);
    for click in 1..=3 {
        ui.settle();
        ui.app.perform(button, &Action::Click).unwrap();
        ui.wait_for("the click", || clicks.get() == click);
    }
    assert!(pasted.borrow().is_empty());
    drop(go_on);
    holder.join().unwrap();
    ui.wait_for("the answer", || !pasted.borrow().is_empty());
    assert_eq!(pasted.take(), ["a"]);
    assert_eq!(paste(&ui), "copied");
    ui.settle();
}

#[test]
fn a_program_that_keeps_the_clipboard_is_told_of() {
    let ui = Ui::new();
    give(TEXT, &[0x61, 0]);
    let (go_on, holder) = hold();
    let pasted = ask(&ui);
    handled(ui.app.copy_text("secret"));
    let errors = RefCell::new(Vec::new());
    ui.wait_for("both errors", || {
        errors.borrow_mut().extend(ui.win32.take_errors());
        errors.borrow().len() == 2
    });
    let reason = || "another program keeps it open".to_owned();
    assert_eq!(
        errors.take(),
        [
            TurnError::NotPasted(reason()),
            TurnError::NotCopied(reason())
        ]
    );
    assert_eq!(pasted.take(), [""]);
    drop(go_on);
    holder.join().unwrap();
    assert_eq!(paste(&ui), "a");
    ui.settle();
}

/// The window of [`promise`] makes its text when it is asked for.
unsafe extern "system" fn renders(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: Windows calls it on the thread of the window, and for `WM_RENDERFORMAT` with
    // the clipboard ready to take the text. The other calls pass on what they got.
    unsafe {
        match message {
            wm::WM_RENDERFORMAT => {
                let units: Vec<u16> = "promised\0".encode_utf16().collect();
                let _ = SetClipboardData(TEXT, Some(memory_with(&units)));
                LRESULT(0)
            }
            wm::WM_DESTROY => {
                wm::PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefSubclassProc(window, message, wparam, lparam),
        }
    }
}

/// Another program that has put a text on the clipboard without giving it: Windows asks for
/// it when somebody wants it. The program hears nothing until it is told to go on, as one
/// that hangs, and ends when the second sender is told or dropped.
fn promise() -> (Sender<()>, Sender<()>, JoinHandle<()>) {
    let (is_there, ready) = channel();
    let (go_on, hangs) = channel::<()>();
    let (end, ending) = channel::<()>();
    let owner = std::thread::spawn(move || {
        // SAFETY: the class is one of Windows, the window belongs to this thread, and its
        // function is there for as long as the program. `message` is there to write into.
        unsafe {
            let window = wm::CreateWindowExW(
                wm::WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                None,
                wm::WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(wm::HWND_MESSAGE),
                None,
                None,
                None,
            )
            .unwrap();
            assert!(SetWindowSubclass(window, Some(renders), 0, 0).as_bool());
            while OpenClipboard(Some(window)).is_err() {
                std::thread::yield_now();
            }
            EmptyClipboard().unwrap();
            // Returns no handle also when it succeeds.
            let _ = SetClipboardData(TEXT, None);
            CloseClipboard().unwrap();
            IsClipboardFormatAvailable(TEXT).unwrap();
            is_there.send(()).unwrap();
            let _ = hangs.recv();
            let mut message = wm::MSG::default();
            while ending.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                // Answers what is sent, such as the question for the text.
                wm::MsgWaitForMultipleObjects(None, false, 10, wm::QS_ALLINPUT);
                while wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE).as_bool() {
                    wm::DispatchMessageW(&message);
                }
            }
            wm::DestroyWindow(window).unwrap();
        }
    });
    ready.recv().unwrap();
    (go_on, end, owner)
}

#[test]
fn a_text_that_is_only_promised_is_pasted() {
    let ui = Ui::new();
    let (go_on, end, owner) = promise();
    let pasted = ask(&ui);
    ui.settle();
    assert!(pasted.borrow().is_empty());
    go_on.send(()).unwrap();
    ui.wait_for("the answer", || !pasted.borrow().is_empty());
    assert_eq!(pasted.take(), ["promised"]);
    drop(end);
    owner.join().unwrap();
    assert_eq!(ui.win32.take_errors(), []);
}

#[test]
fn a_program_that_does_not_give_its_text_is_not_waited_for_without_end() {
    let ui = Ui::new();
    // More than a request waits for a clipboard that another has open.
    ui.win32.set_clipboard_patience(Duration::from_secs(2));
    let (go_on, end, owner) = promise();
    // Taken while the test waits, as else the loop would end with the error.
    let errors = RefCell::new(Vec::new());
    let wait_for_error = || {
        ui.wait_for("an error", || {
            errors.borrow_mut().extend(ui.win32.take_errors());
            !errors.borrow().is_empty()
        });
        errors.take()
    };
    let pasted = ask(&ui);
    let reason = "the program that has the text does not give it".to_owned();
    assert_eq!(wait_for_error(), [TurnError::NotPasted(reason)]);
    assert_eq!(pasted.take(), [""]);
    // The question still has the clipboard open.
    handled(ui.app.copy_text("secret"));
    let reason = "another program keeps it open".to_owned();
    assert_eq!(wait_for_error(), [TurnError::NotCopied(reason)]);
    go_on.send(()).unwrap();
    // The other program goes on, and the clipboard is free again.
    assert_eq!(paste(&ui), "promised");
    handled(ui.app.copy_text("after all"));
    assert_eq!(paste(&ui), "after all");
    drop(end);
    owner.join().unwrap();
    ui.settle();
}

/// The clipboard belongs to a field of the application, which has to hear that somebody
/// else fills it, while the application waits for its thread.
#[test]
fn a_text_that_is_copied_right_before_the_end_stays() {
    use nativane_win32::windows::Win32::UI::Controls::EM_SETSEL;
    use nativane_win32::windows::Win32::UI::WindowsAndMessaging::WM_COPY;

    {
        let ui = Ui::new();
        let field = ui.node(
            WidgetKind::TextInput,
            &[(PropertyId::Value, "field".into())],
        );
        ui.window(&[field]);
        ui.settle();
        let control = ui.handle(field);
        send(control, EM_SETSEL, 0, -1);
        send(control, WM_COPY, 0, 0);
        assert_eq!(taken(), "field\0");
        handled(ui.app.copy_text("of the end"));
        ui.app.quit();
        nativane_win32::run_application(&ui.app, &ui.win32).unwrap();
    }
    assert_eq!(taken(), "of the end\0");
}
