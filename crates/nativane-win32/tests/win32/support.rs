//! An application in the test itself, and what a test asks Windows.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nativane_core::{
    Application, EventKind, NodeId, Observed, PropertyId, UsageError, Value, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use nativane_win32::windows::Win32::Graphics::Gdi::{COLOR_BTNFACE, GetSysColor};
use nativane_win32::windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use nativane_win32::windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use nativane_win32::windows::Win32::UI::Controls::{EM_GETSEL, EM_REPLACESEL, EM_SETSEL};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{BOOL, PCWSTR, PWSTR, w};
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
    contrast: RefCell<Option<Contrast>>,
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

/// Has the user choose a contrast theme, while it lives.
struct Contrast {
    before: HIGHCONTRASTW,
    /// The colour of a button before.
    face: u32,
    _listener: Listener,
}

/// A window that nobody sees, which is told when the controls have another look.
/// Windows changes that a moment after the colours, and draws nothing right in
/// between.
struct Listener(HWND);

thread_local! {
    static NEW_LOOKS: Cell<u32> = const { Cell::new(0) };
}

unsafe extern "system" fn count_looks(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == wm::WM_THEMECHANGED {
        NEW_LOOKS.set(NEW_LOOKS.get() + 1);
    }
    // SAFETY: with what this function was called with.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

impl Listener {
    fn new() -> Listener {
        let (style, class) = (wm::WS_POPUP, w!("Static"));
        let extended = wm::WINDOW_EX_STYLE(0);
        // SAFETY: the class is one of Windows, the names are static, and the
        // procedure is a function that keeps nothing.
        unsafe {
            let window = wm::CreateWindowExW(
                extended, class, None, style, 0, 0, 0, 0, None, None, None, None,
            )
            .unwrap();
            assert!(SetWindowSubclass(window, Some(count_looks), 1, 0).as_bool());
            Listener(window)
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: made by `new`, on this thread.
        let _ = unsafe { wm::DestroyWindow(self.0) };
    }
}

impl Contrast {
    fn new() -> Contrast {
        let mut before = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        // SAFETY: `before` says how large it is, and is there for the call to
        // write into.
        let read = unsafe {
            wm::SystemParametersInfoW(
                wm::SPI_GETHIGHCONTRAST,
                before.cbSize,
                Some((&raw mut before).cast()),
                wm::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        read.unwrap();
        let face = button_face();
        let mut on = before;
        on.dwFlags |= HCF_HIGHCONTRASTON;
        let scheme = w!("High Contrast Black");
        on.lpszDefaultScheme = PWSTR(scheme.as_ptr().cast_mut());
        // Made before the choice, so that it is taken back whatever follows.
        let contrast = Contrast {
            before,
            face,
            _listener: Listener::new(),
        };
        let looks = NEW_LOOKS.get();
        choose(&on);
        wait_for_look("that of the theme", |now| {
            now != face && NEW_LOOKS.get() != looks
        });
        contrast
    }
}

impl Drop for Contrast {
    fn drop(&mut self) {
        let looks = NEW_LOOKS.get();
        choose(&self.before);
        let face = self.face;
        wait_for_look("as before", |now| now == face && NEW_LOOKS.get() != looks);
    }
}

/// Answers what Windows has sent to this thread.
fn answer() {
    let mut message = wm::MSG::default();
    // SAFETY: the message is there for the calls.
    unsafe {
        while wm::PeekMessageW(&mut message, None, 0, 0, wm::PM_REMOVE).as_bool() {
            wm::DispatchMessageW(&message);
        }
    }
    std::thread::yield_now();
}

fn choose(contrast: &HIGHCONTRASTW) {
    // SAFETY: it says how large it is, and its name lives until the call returns.
    let written = unsafe {
        wm::SystemParametersInfoW(
            wm::SPI_SETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw const *contrast).cast_mut().cast()),
            wm::SPIF_SENDCHANGE,
        )
    };
    written.unwrap();
}

fn button_face() -> u32 {
    // SAFETY: takes a constant.
    unsafe { GetSysColor(COLOR_BTNFACE) }
}

/// Answers what Windows sends, until this is so for the colour of a button.
fn wait_for_look(what: &str, is_so: impl Fn(u32) -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !is_so(button_face()) {
        let now = button_face();
        if Instant::now() > deadline {
            // No panic while a test fails, which would end the process.
            if std::thread::panicking() {
                eprintln!("gave up waiting for the look {what}: {now:06x}");
                return;
            }
            panic!("never {what}: {now:06x}");
        }
        answer();
    }
}

/// The procedure with which the windows of this thread are told of new settings.
unsafe extern "system" fn tell_settings(window: HWND, _: LPARAM) -> BOOL {
    send(window, wm::WM_SETTINGCHANGE, 0, 0);
    true.into()
}

impl Ui {
    /// Has the user choose dark or light applications while this one runs, which
    /// was started as [`dark`](Self::dark).
    pub fn choose_dark(&self, is_dark: bool) {
        assert!(self._dark.is_some(), "nobody would take the choice back");
        write_light(u32::from(!is_dark));
        // SAFETY: the procedure is a function that keeps nothing.
        let _ = unsafe { wm::EnumThreadWindows(thread(), Some(tell_settings), LPARAM(0)) };
        self.settle();
    }

    /// Has the user choose a contrast theme while this one runs, or the look before
    /// again.
    pub fn choose_contrast(&self, is_on: bool) {
        // The one before goes first, as each takes its choice back.
        drop(self.contrast.take());
        if is_on {
            self.contrast.replace(Some(Contrast::new()));
        }
        self.settle();
    }

    pub fn new() -> Ui {
        Ui::start(alone(), None, None)
    }

    /// One in a contrast theme.
    pub fn high_contrast() -> Ui {
        let serial = alone();
        Ui::start(serial, None, Some(Contrast::new()))
    }

    /// One whose windows are dark.
    pub fn dark() -> Ui {
        let serial = alone();
        Ui::start(serial, Some(Dark::new()), None)
    }

    fn start(
        serial: MutexGuard<'static, ()>,
        dark: Option<Dark>,
        contrast: Option<Contrast>,
    ) -> Ui {
        let (app, win32) = nativane_win32::application().unwrap();
        // SAFETY: the timer belongs to this thread.
        let timer = unsafe { wm::SetTimer(None, 0, 15, None) };
        Ui {
            app,
            win32,
            events: Rc::default(),
            timer,
            _dark: dark,
            contrast: RefCell::new(contrast),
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
