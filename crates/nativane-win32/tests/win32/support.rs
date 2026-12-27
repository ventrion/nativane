//! An application in the test itself, and what a test asks Windows.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nativane_core::{Application, NodeId, Observed, PropertyId, UsageError, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::{Win32, run_until};

/// How long anything may take, on a busy machine.
const PATIENCE: Duration = Duration::from_secs(20);

/// One test after the other, as the focus and the keyboard are there only once.
static SERIAL: Mutex<()> = Mutex::new(());

pub struct Ui {
    pub app: Application,
    pub win32: Win32,
    /// Wakes the loop for the conditions that a test waits for.
    timer: usize,
    _serial: MutexGuard<'static, ()>,
}

pub fn alone() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Ui {
    pub fn new() -> Ui {
        let serial = alone();
        let (app, win32) = nativane_win32::application().unwrap();
        // SAFETY: the timer belongs to this thread.
        let timer = unsafe { wm::SetTimer(None, 0, 15, None) };
        Ui {
            app,
            win32,
            timer,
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
        assert!(!is_late, "never: {what}");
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
