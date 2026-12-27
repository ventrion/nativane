//! An application in the test itself, and what a test asks Windows.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nativane_core::{
    Application, EventKind, NodeId, Observed, PropertyId, UsageError, Value, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use nativane_win32::windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use nativane_win32::windows::Win32::UI::Controls::{EM_GETSEL, EM_REPLACESEL, EM_SETSEL};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{PCWSTR, w};
use nativane_win32::{Win32, run_until};

/// How long anything may take, on a busy machine.
const PATIENCE: Duration = Duration::from_secs(20);

/// One test after the other, as the focus and the keyboard are there only once.
static SERIAL: Mutex<()> = Mutex::new(());

/// An event that a test listens to, and what it carries.
pub type Seen = (NodeId, EventKind, Option<Value>);

pub struct Ui {
    pub app: Application,
    pub win32: Win32,
    events: Rc<RefCell<Vec<Seen>>>,
    /// Wakes the loop for the conditions that a test waits for.
    timer: usize,
    _dark: Option<Dark>,
    _serial: MutexGuard<'static, ()>,
}

pub fn alone() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Has the user choose dark applications, while it lives.
struct Dark {
    before: Option<u32>,
}

const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const LIGHT: PCWSTR = w!("AppsUseLightTheme");

impl Dark {
    fn new() -> Dark {
        let (mut value, mut size) = (0_u32, size_of::<u32>() as u32);
        // SAFETY: the names are static, and the number and its size are there for
        // the call to write into.
        let found = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PERSONALIZE,
                LIGHT,
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut value).cast()),
                Some(&mut size),
            )
        };
        write_light(0);
        Dark {
            before: found.is_ok().then_some(value),
        }
    }
}

impl Drop for Dark {
    fn drop(&mut self) {
        match self.before {
            Some(value) => write_light(value),
            // SAFETY: the names are static.
            None => {
                let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, LIGHT) };
            }
        }
    }
}

fn write_light(value: u32) {
    let size = size_of::<u32>() as u32;
    let data = Some((&raw const value).cast());
    // SAFETY: the names are static, and the number lives until the call returns.
    let written = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PERSONALIZE,
            LIGHT,
            REG_DWORD.0,
            data,
            size,
        )
    };
    written.ok().unwrap();
}

impl Ui {
    pub fn new() -> Ui {
        Ui::start(alone(), None)
    }

    /// One whose windows are dark.
    pub fn dark() -> Ui {
        let serial = alone();
        Ui::start(serial, Some(Dark::new()))
    }

    fn start(serial: MutexGuard<'static, ()>, dark: Option<Dark>) -> Ui {
        let (app, win32) = nativane_win32::application().unwrap();
        // SAFETY: the timer belongs to this thread.
        let timer = unsafe { wm::SetTimer(None, 0, 15, None) };
        Ui {
            app,
            win32,
            events: Rc::default(),
            timer,
            _dark: dark,
            _serial: serial,
        }
    }

    pub fn node(&self, kind: WidgetKind, properties: &[(PropertyId, Value)]) -> NodeId {
        let node = self.app.create(kind).unwrap();
        for (property, value) in properties {
            self.app.set(node, *property, value.clone()).unwrap();
        }
        node
    }

    pub fn text(&self, kind: WidgetKind, text: &str) -> NodeId {
        self.node(kind, &[(PropertyId::Text, text.into())])
    }

    /// Notes the events of this kind for [`take_events`](Self::take_events).
    pub fn listen(&self, node: NodeId, kind: EventKind) {
        let events = Rc::clone(&self.events);
        let note = move |event: &nativane_core::Event| {
            let seen = (event.node, kind, event.value.clone());
            events.borrow_mut().push(seen);
        };
        handled(self.app.set_handler(node, kind, note));
    }

    pub fn take_events(&self) -> Vec<Seen> {
        self.events.take()
    }

    /// Runs the loop until there are so many events, and takes them.
    #[track_caller]
    pub fn events(&self, count: usize) -> Vec<Seen> {
        self.wait_for("the events", || self.events.borrow().len() >= count);
        self.settle();
        self.take_events()
    }

    pub fn value(&self, node: NodeId, property: PropertyId) -> Value {
        self.app.property(node, property).unwrap()
    }

    /// A Window around these nodes, one below the other, and the Column with them.
    pub fn window(&self, children: &[NodeId]) -> (NodeId, NodeId) {
        let window = self.app.create(WidgetKind::Window).unwrap();
        let column = self.app.create(WidgetKind::Column).unwrap();
        for child in children {
            self.app.append(column, *child).unwrap();
        }
        self.app.append(window, column).unwrap();
        (window, column)
    }

    pub fn set(&self, node: NodeId, property: PropertyId, value: impl Into<Value>) {
        self.app.set(node, property, value).unwrap();
    }

    pub fn length(&self, node: NodeId, property: PropertyId, pixels: f64) {
        self.set(node, property, nativane_core::Length::px(pixels).unwrap());
    }

    /// Runs the loop until this is so.
    #[track_caller]
    pub fn wait_for(&self, what: &str, mut is_done: impl FnMut() -> bool) {
        let deadline = Instant::now() + PATIENCE;
        let mut is_late = false;
        let result = run_until(&self.app, &self.win32, || {
            is_late = Instant::now() > deadline;
            is_late || is_done()
        });
        result.unwrap();
        assert!(!is_late, "never: {what}, {}", desktop());
    }

    /// Runs the loop until nothing is left to do.
    #[track_caller]
    pub fn settle(&self) {
        self.wait_for("it settles", || {
            !self.app.is_turn_requested()
                && self
                    .app
                    .roots()
                    .iter()
                    .all(|root| self.app.is_current(*root) == Ok(true))
        });
    }

    #[track_caller]
    pub fn handle(&self, node: NodeId) -> HWND {
        self.win32.handle(node).expect("a control")
    }

    #[track_caller]
    pub fn observe(&self, node: NodeId) -> Observed {
        self.app.observe(node).unwrap().expect("it is shown")
    }

    pub fn is_focused(&self, node: NodeId) -> bool {
        self.app
            .observe(node)
            .unwrap()
            .is_some_and(|seen| seen.focused)
    }

    /// The pixels of a node, as rows of red, green and blue.
    #[track_caller]
    pub fn picture(&self, node: NodeId) -> Vec<Vec<[u8; 3]>> {
        for root in self.app.roots() {
            self.app.request_drawing(root).unwrap();
        }
        let png = self.app.capture(node).unwrap().png;
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut bytes).unwrap();
        let rows = bytes.chunks_exact(info.width as usize * 3);
        rows.map(|row| row.as_chunks().0.to_vec()).collect()
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        // SAFETY: the timer belongs to this thread.
        let _ = unsafe { wm::KillTimer(None, self.timer) };
    }
}

/// What is in front and below the pointer, which may be a window of another program.
pub fn desktop() -> String {
    let mut place = POINT::default();
    // SAFETY: take handles and places for the answers.
    unsafe {
        let _ = wm::GetCursorPos(&mut place);
        let [front, below] =
            [wm::GetForegroundWindow(), wm::WindowFromPoint(place)].map(|window| {
                let (mut class, mut title) = ([0; 80], [0; 80]);
                let class_length = wm::GetClassNameW(window, &mut class) as usize;
                let title_length = wm::GetWindowTextW(window, &mut title) as usize;
                let class = String::from_utf16_lossy(&class[..class_length]);
                let title = String::from_utf16_lossy(&title[..title_length]);
                format!("{class} {title:?}")
            });
        format!("in front: {front}, below the pointer at {place:?}: {below}")
    }
}

pub fn handled(result: Result<(), UsageError>) {
    result.unwrap();
}

pub fn client(window: HWND) -> (i32, i32) {
    let mut area = RECT::default();
    // SAFETY: `area` is there for the call to write into.
    unsafe { wm::GetClientRect(window, &mut area) }.unwrap();
    (area.right, area.bottom)
}

pub fn outer(window: HWND) -> RECT {
    let mut area = RECT::default();
    // SAFETY: `area` is there for the call to write into.
    unsafe { wm::GetWindowRect(window, &mut area) }.unwrap();
    area
}

pub fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: the tests send no pointer that is not valid until this returns.
    unsafe { wm::SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

pub fn post(window: HWND, message: u32, wparam: usize, lparam: isize) {
    // SAFETY: the tests post no pointers.
    unsafe { wm::PostMessageW(Some(window), message, WPARAM(wparam), LPARAM(lparam)) }.unwrap();
}

/// What a text control has in it.
pub fn content(control: HWND) -> String {
    let mut text = vec![0_u16; send(control, wm::WM_GETTEXTLENGTH, 0, 0) as usize + 1];
    let length = send(
        control,
        wm::WM_GETTEXT,
        text.len(),
        text.as_mut_ptr() as isize,
    );
    String::from_utf16(&text[..length as usize]).unwrap()
}

/// The selection of a text control, from its start to its end.
pub fn selection(control: HWND) -> (usize, usize) {
    let (mut start, mut end) = (0_u32, 0_u32);
    let places = (&raw mut start as usize, &raw mut end as isize);
    send(control, EM_GETSEL, places.0, places.1);
    (start as usize, end as usize)
}

/// Selects a part of a text, from where the user has begun to the caret.
pub fn select(control: HWND, from: usize, caret: usize) {
    send(control, EM_SETSEL, from, caret as isize);
}

/// Puts this in the place of the selection, as typing or an input method does.
pub fn insert(control: HWND, text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    send(control, EM_REPLACESEL, 1, text.as_ptr() as isize);
}

/// Whether the user is moving or resizing a window of this thread, in a loop of
/// Windows.
pub fn is_dragging(thread: u32) -> bool {
    let mut info = wm::GUITHREADINFO {
        cbSize: size_of::<wm::GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    let known = unsafe { wm::GetGUIThreadInfo(thread, &mut info) };
    known.is_ok() && !info.hwndMoveSize.is_invalid()
}

/// The same with a menu, such as that of a window.
pub fn is_in_menu(thread: u32) -> bool {
    let mut info = wm::GUITHREADINFO {
        cbSize: size_of::<wm::GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    let known = unsafe { wm::GetGUIThreadInfo(thread, &mut info) };
    known.is_ok() && (info.flags & wm::GUI_INMENUMODE).0 != 0
}

pub fn thread() -> u32 {
    // SAFETY: takes nothing.
    unsafe { nativane_win32::windows::Win32::System::Threading::GetCurrentThreadId() }
}
