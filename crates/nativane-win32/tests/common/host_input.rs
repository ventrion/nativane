//! A control of the application that writes down what it is told, and the input for it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Once;

use nativane_core::{
    ActionError, EventKind, HostInput, Inputting, KeyPress, Modifiers, NodeId, Place,
    PointerButton, PropertyId, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use nativane_win32::windows::Win32::UI::Controls::WM_MOUSELEAVE;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE,
    TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_F24, VK_LBUTTON, VK_LCONTROL,
    VK_LMENU, VK_LSHIFT, VK_MENU, VK_RBUTTON, VK_RMENU, VK_SHIFT,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{PCWSTR, w};
use nativane_win32::{attach, control};

use super::support::Ui;
use super::user::move_the_pointer_away;

pub type Log = Rc<RefCell<Vec<String>>>;
/// What a control does with a message before all else. With an answer, that is all.
pub type Act = Rc<dyn Fn(HWND, u32, WPARAM, LPARAM) -> Option<isize>>;

#[derive(Clone)]
struct Logging {
    log: Log,
    act: Rc<RefCell<Option<Act>>>,
}

thread_local! {
    static LOGS: RefCell<HashMap<isize, Logging>> = RefCell::default();
}

const NAME: PCWSTR = w!("Nativane.Test.Logging");

/// The messages that are written down.
fn name(message: u32) -> Option<&'static str> {
    Some(match message {
        wm::WM_MOUSEMOVE => "move",
        wm::WM_LBUTTONDOWN => "left down",
        wm::WM_LBUTTONUP => "left up",
        wm::WM_LBUTTONDBLCLK => "left again",
        wm::WM_RBUTTONDOWN => "right down",
        wm::WM_RBUTTONUP => "right up",
        wm::WM_RBUTTONDBLCLK => "right again",
        wm::WM_MOUSEWHEEL => "wheel",
        wm::WM_MOUSEACTIVATE => "activate",
        wm::WM_PARENTNOTIFY => "notify",
        WM_MOUSELEAVE => "leave",
        wm::WM_CAPTURECHANGED => "capture",
        wm::WM_CONTEXTMENU => "menu",
        wm::WM_KEYDOWN => "key down",
        wm::WM_KEYUP => "key up",
        wm::WM_SYSKEYDOWN => "system down",
        wm::WM_SYSKEYUP => "system up",
        wm::WM_CHAR => "char",
        wm::WM_SYSCHAR => "system char",
        wm::WM_DEADCHAR | wm::WM_SYSDEADCHAR => "dead char",
        wm::WM_NCMOUSEMOVE => "frame move",
        wm::WM_NCLBUTTONDOWN => "frame down",
        _ => return None,
    })
}

/// The keys as the control sees them: of each whether it is down.
fn held() -> String {
    let keys = [
        (VK_SHIFT, "Shift"),
        (VK_LSHIFT, "LShift"),
        (VK_CONTROL, "Ctrl"),
        (VK_LCONTROL, "LCtrl"),
        (VK_MENU, "Alt"),
        (VK_LMENU, "LAlt"),
        (VK_RMENU, "RAlt"),
        (VK_LBUTTON, "Left"),
        (VK_RBUTTON, "Right"),
    ];
    // SAFETY: takes a number.
    let is_down = |(key, _): &&(VIRTUAL_KEY, &str)| unsafe { GetKeyState(key.0.into()) < 0 };
    let names = keys.iter().filter(is_down);
    names.map(|(_, name)| *name).collect::<Vec<_>>().join("+")
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let own = LOGS.with_borrow(|logs| logs.get(&(window.0 as isize)).cloned());
    // SAFETY: with what this function was called with, and with handles.
    unsafe {
        let Some(Logging { log, act }) = own else {
            return wm::DefWindowProcW(window, message, wparam, lparam);
        };
        if let Some(name) = name(message) {
            // The handle of another window says nothing.
            let (what, place) = match message {
                wm::WM_MOUSEACTIVATE => (0, lparam.0),
                wm::WM_CAPTURECHANGED | wm::WM_CONTEXTMENU => (0, 0),
                _ => (wparam.0, lparam.0),
            };
            let place = place as u32;
            let line = format!("{name} {what:x} {place:x} {}", held());
            log.borrow_mut().push(line.trim_end().to_owned());
        }
        let first = act.borrow().clone();
        if let Some(answer) = first.and_then(|act| act(window, message, wparam, lparam)) {
            return LRESULT(answer);
        }
        match message {
            wm::WM_MOUSEMOVE => {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track).unwrap();
            }
            wm::WM_LBUTTONDOWN
            | wm::WM_LBUTTONDBLCLK
            | wm::WM_RBUTTONDOWN
            | wm::WM_RBUTTONDBLCLK => {
                let _ = SetFocus(Some(window));
                SetCapture(window);
            }
            wm::WM_LBUTTONUP | wm::WM_RBUTTONUP => {
                let _ = ReleaseCapture();
            }
            // Not to the window around.
            wm::WM_CONTEXTMENU | wm::WM_MOUSEWHEEL => return LRESULT(0),
            wm::WM_GETDLGCODE => {
                return LRESULT((wm::DLGC_WANTARROWS | wm::DLGC_WANTCHARS) as isize);
            }
            wm::WM_NCDESTROY => {
                LOGS.with_borrow_mut(|logs| logs.remove(&(window.0 as isize)));
            }
            _ => {}
        }
        wm::DefWindowProcW(window, message, wparam, lparam)
    }
}

fn register() {
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| {
        // SAFETY: the name is static, and the procedure is a function of this module.
        unsafe {
            let class = wm::WNDCLASSW {
                style: wm::CS_DBLCLKS,
                lpfnWndProc: Some(procedure),
                hInstance: GetModuleHandleW(None).unwrap().into(),
                hCursor: wm::LoadCursorW(None, wm::IDC_ARROW).unwrap(),
                lpszClassName: NAME,
                ..Default::default()
            };
            assert_ne!(wm::RegisterClassW(&class), 0);
        }
    });
}

/// A control in no window that logs what it is told, as most that are drawn by themselves do
/// what they do: it takes the pointer and the focus with a press.
pub struct Logger {
    pub window: HWND,
    pub log: Log,
    act: Rc<RefCell<Option<Act>>>,
}

impl Logger {
    pub fn new(width: f64, height: f64) -> Logger {
        register();
        let window = control("Nativane.Test.Logging", "", wm::WS_TABSTOP, width, height).unwrap();
        Logger::of(window)
    }

    /// One that is a window of its own over another, at a place of the screen and not yet
    /// shown, such as the list that a control opens.
    pub fn popup(owner: HWND, (x, y): (i32, i32), (width, height): (i32, i32)) -> Logger {
        register();
        // SAFETY: takes handles and numbers, and the names are static.
        let window = unsafe {
            wm::CreateWindowExW(
                wm::WS_EX_NOACTIVATE | wm::WS_EX_TOOLWINDOW,
                NAME,
                w!(""),
                wm::WS_POPUP,
                x,
                y,
                width,
                height,
                Some(owner),
                None,
                None,
                None,
            )
        };
        Logger::of(window.unwrap())
    }

    fn of(window: HWND) -> Logger {
        let (log, act) = (Log::default(), Rc::<RefCell<Option<Act>>>::default());
        let own = Logging {
            log: Rc::clone(&log),
            act: Rc::clone(&act),
        };
        LOGS.with_borrow_mut(|logs| logs.insert(window.0 as isize, own));
        Logger { window, log, act }
    }

    pub fn act(&self, act: impl Fn(HWND, u32, WPARAM, LPARAM) -> Option<isize> + 'static) {
        self.act.replace(Some(Rc::new(act)));
    }

    /// What it has heard since. One that says the same again says nothing: Windows tells of
    /// the real pointer whenever something has moved below it.
    pub fn take(&self) -> Vec<String> {
        let mut log = self.log.take();
        log.dedup();
        log
    }

    pub fn has(&self, start: &str) -> bool {
        self.log.borrow().iter().any(|line| line.starts_with(start))
    }
}

/// A window with a host of 200 by 60 between two Buttons, and what its control has heard.
pub struct Form {
    pub ui: Ui,
    pub window: NodeId,
    pub host: NodeId,
    pub after: NodeId,
    pub logger: Logger,
}

impl Form {
    pub fn new() -> Form {
        let ui = Ui::new();
        // The window would hear of it as it comes up below it.
        move_the_pointer_away();
        let before = ui.text(WidgetKind::Button, "Before");
        let host = ui.app.create(WidgetKind::NativeHost).unwrap();
        ui.length(host, PropertyId::Width, 200.0);
        ui.length(host, PropertyId::Height, 60.0);
        let after = ui.text(WidgetKind::Button, "After");
        ui.listen(after, EventKind::Click);
        let (window, _) = ui.window(&[before, host, after]);
        ui.set(window, PropertyId::Title, "Input");
        let logger = Logger::new(200.0, 60.0);
        attach(&ui.app, host, logger.window).unwrap();
        ui.settle();
        Form {
            ui,
            window,
            host,
            after,
            logger,
        }
    }

    pub fn begin(&self, input: &HostInput) -> Result<Inputting, ActionError> {
        self.ui.app.input(self.host, input)
    }

    #[track_caller]
    pub fn input(&self, input: &HostInput) -> Result<(), ActionError> {
        give(&self.ui, self.host, input)
    }

    /// Why it was refused, as the user of the command reads it.
    #[track_caller]
    pub fn refusal(&self, input: &HostInput) -> String {
        self.input(input).unwrap_err().to_string()
    }

    /// Puts another control into the host.
    pub fn attach(&self, window: HWND) {
        attach(&self.ui.app, self.host, window).unwrap();
        self.ui.settle();
    }

    /// Nobody has heard anything.
    #[track_caller]
    pub fn assert_silent(&self) {
        self.ui.settle();
        assert_eq!(self.logger.take(), Vec::<String>::new());
        assert_eq!(self.ui.take_events(), []);
    }
}

#[track_caller]
pub fn give(ui: &Ui, host: NodeId, input: &HostInput) -> Result<(), ActionError> {
    let begun = ui.app.input(host, input)?;
    ui.wait_for("the input is over", || begun.result().is_some());
    begun.result().unwrap()
}

/// All keys and buttons as this thread has them.
pub fn keyboard() -> [u8; 256] {
    let mut keys = [0; 256];
    // SAFETY: takes nothing, and then a place for the answer.
    unsafe {
        // Has Windows take note of what has changed meanwhile.
        GetKeyState(0);
        GetKeyboardState(&mut keys).unwrap();
    }
    // The tests come to the front with this one, and Windows tells of it when it likes.
    keys[usize::from(VK_F24.0)] = 0;
    keys
}

pub fn at(x: f64, y: f64) -> Place {
    Place::At { x, y }
}

pub fn hover(x: f64, y: f64) -> HostInput {
    HostInput::Hover(at(x, y))
}

pub fn press_with(x: f64, y: f64, button: PointerButton, with: &str) -> HostInput {
    let with = match with {
        "" => Modifiers::default(),
        with => with.parse().unwrap(),
    };
    HostInput::Press {
        place: at(x, y),
        button,
        with,
        is_double: false,
    }
}

pub fn press(x: f64, y: f64) -> HostInput {
    press_with(x, y, PointerButton::Primary, "")
}

pub fn double(x: f64, y: f64) -> HostInput {
    HostInput::Press {
        place: at(x, y),
        button: PointerButton::Primary,
        with: Modifiers::default(),
        is_double: true,
    }
}

pub fn wheel(x: f64, y: f64, notches: i32) -> HostInput {
    let place = at(x, y);
    HostInput::Wheel { place, notches }
}

pub fn drag(places: &[(f64, f64)]) -> HostInput {
    HostInput::Drag {
        places: places.iter().map(|(x, y)| at(*x, *y)).collect(),
        button: PointerButton::Primary,
        with: Modifiers::default(),
    }
}

pub fn keys(keys: &[&str]) -> HostInput {
    let keys = keys.iter().map(|key| key.parse::<KeyPress>().unwrap());
    HostInput::Keys(keys.collect())
}

pub fn text(text: &str) -> HostInput {
    HostInput::Text(text.into())
}
