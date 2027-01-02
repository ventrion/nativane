//! A program with a window and a loop of its own, which has a Window of Nativane in it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::MutexGuard;
use std::sync::Once;
use std::time::Instant;

use nativane_core::{Application, EventKind, NodeId, Observed, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, HDC, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE,
    RedrawWindow,
};
use nativane_win32::windows::Win32::UI::Controls::NMHDR;
use nativane_win32::windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{PCWSTR, w};
use nativane_win32::{Running, SIZE_CHANGED};

use super::support::{PATIENCE, alone, client, desktop};
use super::user::bring_window_to_front;

/// The numbers of the buttons, and what the program is told of them.
pub const DEFAULT: usize = 10;
pub const LAST: usize = 11;

/// What a window of the program knows.
#[derive(Clone, Default)]
pub struct State {
    shell: Rc<Cell<HWND>>,
    /// What the window was told by its controls and the dialogs of Windows.
    pub commands: Rc<RefCell<Vec<usize>>>,
    /// How many times the content has asked for another size.
    pub resizes: Rc<Cell<usize>>,
    pub color: Rc<Cell<u32>>,
    /// Whether the loop ends with the window.
    pub is_last: Rc<Cell<bool>>,
}

thread_local! {
    static STATES: RefCell<HashMap<isize, State>> = RefCell::default();
    /// The windows that the loop asks `IsDialogMessage` for.
    static DIALOGS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    /// What the loop asks for with `PM_REMOVE`.
    static MORE: Cell<wm::PEEK_MESSAGE_REMOVE_TYPE> = const { Cell::new(wm::PM_NOREMOVE) };
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state = STATES.with_borrow(|states| states.get(&(window.0 as isize)).cloned());
    // SAFETY: with what this function was called with, and with what the messages point to.
    unsafe {
        let Some(state) = state else {
            return wm::DefWindowProcW(window, message, wparam, lparam);
        };
        match message {
            wm::WM_SIZE => {
                place(window, state.shell.get());
                return LRESULT(0);
            }
            wm::WM_ERASEBKGND => {
                let mut area = RECT::default();
                wm::GetClientRect(window, &mut area).unwrap();
                let brush = CreateSolidBrush(COLORREF(state.color.get()));
                FillRect(HDC(wparam.0 as *mut _), &area, brush);
                let _ = DeleteObject(brush.into());
                return LRESULT(1);
            }
            wm::WM_COMMAND if wparam.0 >> 16 == 0 => {
                state.commands.borrow_mut().push(wparam.0 & 0xffff);
                return LRESULT(0);
            }
            // As a dialog says which button Enter presses.
            wm::DM_GETDEFID => return LRESULT((wm::DC_HASDEFID << 16) as isize | DEFAULT as isize),
            wm::WM_NOTIFY => {
                let header = &*(lparam.0 as *const NMHDR);
                if header.code == SIZE_CHANGED && header.hwndFrom == state.shell.get() {
                    state.resizes.set(state.resizes.get() + 1);
                }
                return LRESULT(0);
            }
            wm::WM_DESTROY => {
                DIALOGS.with_borrow_mut(|all| all.retain(|one| *one != window));
                if state.is_last.get() {
                    wm::PostQuitMessage(0);
                }
            }
            wm::WM_NCDESTROY => {
                STATES.with_borrow_mut(|states| states.remove(&(window.0 as isize)));
            }
            _ => {}
        }
        wm::DefWindowProcW(window, message, wparam, lparam)
    }
}

/// The shell has all but a strip above and one below.
fn place(window: HWND, shell: HWND) {
    let (width, height) = client(window);
    let flags = wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
    // SAFETY: takes handles, valid or not, and numbers.
    let _ = unsafe { wm::SetWindowPos(shell, None, 0, 40, width, height - 80, flags) };
}

/// A window of the program: a text field above the shell, and two buttons below it.
pub struct Around {
    pub window: HWND,
    pub edit: HWND,
    pub button: HWND,
    pub last: HWND,
    pub state: State,
}

/// Has the program know the scale of the monitors, as most do.
pub fn be_aware() {
    // SAFETY: takes a constant.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

impl Around {
    pub fn new() -> Around {
        static CLASS: Once = Once::new();
        const NAME: PCWSTR = w!("Test.Around");
        // SAFETY: the names are static, and the procedure is a function of this module.
        CLASS.call_once(|| unsafe {
            let class = wm::WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hCursor: wm::LoadCursorW(None, wm::IDC_ARROW).unwrap(),
                lpszClassName: NAME,
                ..Default::default()
            };
            assert_ne!(wm::RegisterClassW(&class), 0);
        });
        let create = |class, title, style, id: usize, place: [i32; 4], inside: Option<HWND>| {
            let [x, y, width, height] = place;
            let id = (id > 0).then_some(wm::HMENU(id as *mut _));
            // SAFETY: the names are static, and the class is registered.
            unsafe {
                let extended = wm::WINDOW_EX_STYLE(0);
                wm::CreateWindowExW(
                    extended, class, title, style, x, y, width, height, inside, id, None, None,
                )
            }
            .unwrap()
        };
        let style = wm::WS_OVERLAPPEDWINDOW | wm::WS_CLIPCHILDREN;
        let window = create(NAME, w!("Around"), style, 0, [60, 60, 500, 400], None);
        let state = State::default();
        state.color.set(0x00ff_ffff);
        STATES.with_borrow_mut(|states| states.insert(window.0 as isize, state.clone()));
        DIALOGS.with_borrow_mut(|all| all.push(window));
        let child = wm::WS_CHILD | wm::WS_VISIBLE | wm::WS_TABSTOP;
        let inside = Some(window);
        let edit = create(w!("Edit"), w!(""), child, 9, [5, 5, 100, 25], inside);
        let (_, height) = client(window);
        let below = |x| [x, height - 35, 90, 25];
        let normal = child | wm::WINDOW_STYLE(wm::BS_DEFPUSHBUTTON as u32);
        let (button, last) = (w!("Default"), w!("Last"));
        let button = create(w!("Button"), button, normal, DEFAULT, below(5), inside);
        let last = create(w!("Button"), last, child, LAST, below(100), inside);
        Around {
            window,
            edit,
            button,
            last,
            state,
        }
    }

    /// Puts the shell between the text field and the buttons, also for Tab.
    pub fn take(&self, shell: HWND) {
        self.state.shell.set(shell);
        // SAFETY: takes handles and numbers.
        unsafe {
            wm::SetParent(shell, Some(self.window)).unwrap();
            let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE;
            wm::SetWindowPos(shell, Some(self.edit), 0, 0, 0, 0, flags).unwrap();
        }
        place(self.window, shell);
    }

    pub fn show(&self) {
        // SAFETY: takes a handle.
        let _ = unsafe { wm::ShowWindow(self.window, wm::SW_SHOW) };
    }

    pub fn come_to_front(&self) {
        self.show();
        bring_window_to_front(self.window, |what, is_done| wait_for(what, is_done));
    }

    /// Has the loop of the program not ask `IsDialogMessage`.
    pub fn is_no_dialog(&self) {
        DIALOGS.with_borrow_mut(|all| all.retain(|one| *one != self.window));
    }

    /// Has the loop of the program ask for its messages with this as well.
    pub fn take_with(&self, more: wm::PEEK_MESSAGE_REMOVE_TYPE) {
        MORE.set(more);
    }

    pub fn paint(&self, color: u32) {
        self.state.color.set(color);
        let flags = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN;
        // SAFETY: takes a handle.
        let _ = unsafe { RedrawWindow(Some(self.window), None, None, flags) };
    }

    pub fn destroy(&self) {
        // SAFETY: takes a handle, valid or not.
        let _ = unsafe { wm::DestroyWindow(self.window) };
    }
}

impl Drop for Around {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// Handles one message as the loops of programs do. `false` if there is none, and `None` at
/// the end of the loop.
pub fn step() -> Option<bool> {
    let mut message = wm::MSG::default();
    // SAFETY: the message is there for the calls.
    unsafe {
        if !wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE | MORE.get()).as_bool() {
            return Some(false);
        }
        if message.message == wm::WM_QUIT {
            return None;
        }
        let dialogs = DIALOGS.with_borrow(Vec::clone);
        let is_for = |dialog: HWND| wm::IsDialogMessageW(dialog, &message).as_bool();
        if !dialogs.into_iter().any(is_for) {
            let _ = wm::TranslateMessage(&message);
            wm::DispatchMessageW(&message);
        }
    }
    Some(true)
}

/// Runs the loop of the program until this is so.
#[track_caller]
pub fn wait_for(what: &str, mut is_done: impl FnMut() -> bool) {
    let since = Instant::now();
    while !is_done() {
        assert!(since.elapsed() < PATIENCE, "never: {what}, {}", desktop());
        if step() == Some(false) {
            // SAFETY: waits for a message, or for 10 milliseconds.
            unsafe { wm::MsgWaitForMultipleObjectsEx(None, 10, wm::QS_ALLINPUT, wm::MWMO_NONE) };
        }
    }
}

pub fn focus() -> HWND {
    // SAFETY: takes nothing.
    unsafe { GetFocus() }
}

pub fn is_in(window: HWND, inner: HWND) -> bool {
    // SAFETY: takes handles, valid or not.
    window == inner || unsafe { wm::IsChild(window, inner) }.as_bool()
}

/// An application with one embedded Window, whose events are noted.
pub struct Page {
    pub app: Application,
    pub running: Running,
    pub window: NodeId,
    pub column: NodeId,
    pub shell: HWND,
    pub closed: Rc<Cell<usize>>,
    pub clicked: Rc<RefCell<Vec<NodeId>>>,
}

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Starts an application with an embedded Window, which has a Column.
pub fn page() -> Page {
    let mut made = None;
    let closed = Rc::new(Cell::new(0));
    let count = Rc::clone(&closed);
    let running = nativane_win32::start(|app| {
        let window = app.create(WidgetKind::Window)?;
        let column = app.create(WidgetKind::Column)?;
        app.append(window, column)?;
        app.set_handler(window, EventKind::Closed, move |_| {
            count.set(count.get() + 1);
        })?;
        app.set_handler(window, EventKind::CloseRequested, |_| {
            panic!("nobody has asked");
        })?;
        let shell = nativane_win32::widget(app, window)?;
        made = Some((app.clone(), window, column, shell));
        Ok::<_, BoxError>(())
    })
    .unwrap();
    let (app, window, column, shell) = made.unwrap();
    Page {
        app,
        running,
        window,
        column,
        shell,
        closed,
        clicked: Rc::default(),
    }
}

impl Page {
    pub fn node(&self, parent: NodeId, kind: WidgetKind, text: &str) -> NodeId {
        let node = self.app.create(kind).unwrap();
        if !text.is_empty() {
            self.app.set(node, PropertyId::Text, text).unwrap();
        }
        self.app.append(parent, node).unwrap();
        node
    }

    pub fn add(&self, kind: WidgetKind, text: &str) -> NodeId {
        self.node(self.column, kind, text)
    }

    pub fn button(&self, parent: NodeId, text: &str) -> NodeId {
        let button = self.node(parent, WidgetKind::Button, text);
        let clicked = Rc::clone(&self.clicked);
        let note = move |event: &nativane_core::Event| clicked.borrow_mut().push(event.node);
        let handler = self.app.set_handler(button, EventKind::Click, note);
        handler.unwrap();
        button
    }

    pub fn set(&self, node: NodeId, property: PropertyId, value: impl Into<Value>) {
        self.app.set(node, property, value).unwrap();
    }

    #[track_caller]
    pub fn handle(&self, node: NodeId) -> HWND {
        self.running.win32().handle(node).expect("a control")
    }

    pub fn observe(&self, node: NodeId) -> Option<Observed> {
        self.app.observe(node).unwrap()
    }

    pub fn has_focus(&self, node: NodeId) -> bool {
        self.observe(node).is_some_and(|seen| seen.focused)
    }

    #[track_caller]
    pub fn wait_focus(&self, node: NodeId) {
        wait_for("the focus", || self.has_focus(node));
    }

    #[track_caller]
    pub fn wait_shown(&self, node: NodeId) {
        wait_for("the node is shown", || {
            self.observe(node).is_some() && !self.app.is_turn_requested()
        });
    }

    #[track_caller]
    pub fn wait_click(&self, button: NodeId) {
        wait_for("the click", || !self.clicked.borrow().is_empty());
        assert_eq!(self.clicked.take(), [button]);
    }

    /// Red, green and blue of the corner of the Window, and the darkest and the brightest
    /// of all of it.
    pub fn colors(&self) -> ([u8; 3], u8, u8) {
        self.app.request_drawing(self.window).unwrap();
        let png = self.app.capture(self.window).unwrap().png;
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let mut reader = decoder.read_info().unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut bytes).unwrap();
        let all = || bytes.iter().copied();
        let corner = [bytes[0], bytes[1], bytes[2]];
        (corner, all().min().unwrap(), all().max().unwrap())
    }

    /// A Dialog over the Window, with a button that is the primary one.
    pub fn dialog(&self) -> (NodeId, NodeId) {
        let dialog = self.app.create(WidgetKind::Dialog).unwrap();
        let column = self.app.create(WidgetKind::Column).unwrap();
        self.app.append(dialog, column).unwrap();
        self.node(column, WidgetKind::TextInput, "");
        let button = self.button(column, "Accept");
        self.set(button, PropertyId::Primary, true);
        self.app.open(dialog, self.window).unwrap();
        wait_for("the dialog", || self.observe(dialog).is_some());
        (dialog, button)
    }
}

/// One page in one window, with nothing else on the desktop of the test.
pub struct Scene<T = MutexGuard<'static, ()>> {
    pub page: Page,
    pub around: Around,
    // Only the tests that change settings ask it for more.
    #[allow(dead_code)]
    pub serial: T,
}

impl Scene {
    pub fn new() -> Scene {
        Scene::with(alone())
    }
}

impl<T> Scene<T> {
    /// While this keeps the other tests from running.
    pub fn with(serial: T) -> Scene<T> {
        be_aware();
        let (page, around) = (page(), Around::new());
        around.take(page.shell);
        Scene {
            page,
            around,
            serial,
        }
    }
}

impl<T> Drop for Scene<T> {
    fn drop(&mut self) {
        // Before the window, so that nothing waits for a turn.
        self.page.running.quit();
    }
}
