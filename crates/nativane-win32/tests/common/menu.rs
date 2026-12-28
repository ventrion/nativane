//! What the tests of menu.rs share between the two programs.

use nativane_core::{EnumValue, EventKind, MenuRole, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_F10};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{BOOL, PWSTR};

use crate::common::resize::until;
use crate::support::{Ui, handled, is_in_menu, post, thread};
use crate::user::{bring_to_front, press};

pub fn role(role: MenuRole) -> (PropertyId, Value) {
    (PropertyId::Role, Value::Enum(EnumValue::MenuRole(role)))
}

pub fn keys(text: &str) -> (PropertyId, Value) {
    (PropertyId::Shortcut, text.into())
}

pub fn titled(title: &str) -> (PropertyId, Value) {
    (PropertyId::Text, title.into())
}

/// A window of 300 by 200 in front, with a TextInput and the Menu "File".
pub struct Scene {
    pub ui: Ui,
    pub window: NodeId,
    pub column: NodeId,
    pub input: NodeId,
    pub file: NodeId,
}

impl Scene {
    pub fn new() -> Scene {
        Scene::with(Ui::new())
    }

    pub fn with(ui: Ui) -> Scene {
        let input = ui.node(WidgetKind::TextInput, &[]);
        let (window, column) = ui.window(&[input]);
        ui.length(window, PropertyId::Width, 300.0);
        ui.length(window, PropertyId::Height, 200.0);
        let file = ui.node(WidgetKind::Menu, &[titled("File")]);
        ui.app.append(window, file).unwrap();
        Scene {
            ui,
            window,
            column,
            input,
            file,
        }
    }

    pub fn add(&self, to: NodeId, kind: WidgetKind, set: &[(PropertyId, Value)]) -> NodeId {
        let node = self.ui.node(kind, set);
        self.ui.app.append(to, node).unwrap();
        node
    }

    pub fn item(&self, menu: NodeId, set: &[(PropertyId, Value)]) -> NodeId {
        let item = self.add(menu, WidgetKind::MenuItem, set);
        self.ui.listen(item, EventKind::Click);
        item
    }

    pub fn show(&self) {
        self.ui.settle();
        bring_to_front(&self.ui, self.window);
    }

    pub fn handle(&self) -> HWND {
        self.ui.handle(self.window)
    }

    pub fn bar(&self) -> Menu {
        // SAFETY: takes a handle.
        Menu(unsafe { wm::GetMenu(self.handle()) }.0 as isize)
    }

    pub fn control(&self) -> HWND {
        self.ui.handle(self.input)
    }

    pub fn focus_input(&self) {
        handled(self.ui.app.focus(self.input));
        self.ui.settle();
        assert!(self.ui.is_focused(self.input));
    }

    /// Which items were chosen, once this many were.
    #[track_caller]
    pub fn chosen(&self, count: usize) -> Vec<NodeId> {
        self.ui.events(count).iter().map(|event| event.0).collect()
    }

    /// Opens the first menu with the keyboard, has a user act on another thread while
    /// Windows runs its loop, and returns once no menu is open.
    #[track_caller]
    pub fn in_menu(&self, act: impl FnOnce(User) + Send + 'static) {
        press(&[], VK_F10);
        self.with_menu(act);
    }

    /// The same where the menu is about to be opened.
    #[track_caller]
    pub fn with_menu(&self, act: impl FnOnce(User) + Send + 'static) {
        let own = thread();
        let (window, bar) = (self.handle().0 as isize, self.bar());
        let user = std::thread::spawn(move || {
            // Else the test would not end.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                until(|| is_in_menu(own));
                act(User { thread: own, bar });
            }));
            if is_in_menu(own) {
                post(HWND(window as *mut _), wm::WM_CANCELMODE, 0, 0);
            }
            if let Err(panic) = result {
                std::panic::resume_unwind(panic);
            }
        });
        self.ui.wait_for("the user is done", || {
            user.is_finished() && !is_in_menu(own)
        });
        user.join().unwrap();
        self.ui.settle();
    }
}

/// The pixels of a part of the screen, as rows of red, green and blue.
pub fn screen(area: RECT) -> Vec<Vec<[u8; 3]>> {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative for lines from the top.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bytes = vec![0_u8; (width * height * 4) as usize];
    // SAFETY: the contexts and the bitmap are given back, and there is room for as many
    // lines of 32 bits for each pixel as are asked for.
    unsafe {
        let shown = GetDC(None);
        let copy = CreateCompatibleDC(Some(shown));
        let bitmap = CreateCompatibleBitmap(shown, width, height);
        let before = SelectObject(copy, bitmap.into());
        let from = Some(shown);
        BitBlt(
            copy, 0, 0, width, height, from, area.left, area.top, SRCCOPY,
        )
        .unwrap();
        SelectObject(copy, before);
        let place = Some(bytes.as_mut_ptr().cast());
        let lines = height as u32;
        GetDIBits(shown, bitmap, 0, lines, place, &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(copy);
        ReleaseDC(None, shown);
    }
    let rows = bytes.chunks_exact(width as usize * 4);
    let color = |[blue, green, red, _]: &[u8; 4]| [*red, *green, *blue];
    rows.map(|row| row.as_chunks().0.iter().map(color).collect())
        .collect()
}

/// Somebody at the menus of a window, on another thread.
#[derive(Clone, Copy)]
pub struct User {
    thread: u32,
    pub bar: Menu,
}

impl User {
    /// The windows of the menus that are open, as numbers.
    pub fn popups(self) -> Vec<isize> {
        unsafe extern "system" fn note(window: HWND, found: LPARAM) -> BOOL {
            let mut class = [0; 20];
            // SAFETY: takes a handle and a slice to write into. The place is that of the
            // list below, which nobody else uses until this is done.
            unsafe {
                let length = wm::GetClassNameW(window, &mut class) as usize;
                let is_menu = String::from_utf16_lossy(&class[..length]) == "#32768";
                if is_menu && wm::IsWindowVisible(window).as_bool() {
                    (*(found.0 as *mut Vec<isize>)).push(window.0 as isize);
                }
            }
            true.into()
        }
        let mut found = Vec::new();
        let place = LPARAM(&raw mut found as isize);
        // SAFETY: the function gets the place of a list, which is there until the call
        // returns.
        let _ = unsafe { wm::EnumThreadWindows(self.thread, Some(note), place) };
        found
    }

    /// How many menus are open.
    pub fn open(self) -> usize {
        self.popups().len()
    }

    pub fn wait_open(self, count: usize) {
        until(|| self.open() == count);
    }

    /// Presses a key until this is so. Only for one that does nothing if it comes twice.
    pub fn press_for(self, key: VIRTUAL_KEY, is_so: impl Fn() -> bool) {
        press(&[], key);
        until(is_so);
    }

    pub fn is_over(self) -> bool {
        !is_in_menu(self.thread)
    }
}

/// A menu of Windows, which every thread may ask.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Menu(pub isize);

impl Menu {
    fn handle(self) -> wm::HMENU {
        wm::HMENU(self.0 as *mut _)
    }

    pub fn count(self) -> usize {
        // SAFETY: takes a handle, valid or not.
        let count = unsafe { wm::GetMenuItemCount(Some(self.handle())) };
        usize::try_from(count).unwrap_or(0)
    }

    /// The text of an entry as it is written, and its state.
    pub fn entry(self, place: usize) -> (String, u32) {
        let mut text = [0; 200];
        let mut info = wm::MENUITEMINFOW {
            cbSize: size_of::<wm::MENUITEMINFOW>() as u32,
            fMask: wm::MIIM_STRING | wm::MIIM_STATE,
            dwTypeData: PWSTR(text.as_mut_ptr()),
            cch: text.len() as u32,
            ..Default::default()
        };
        // SAFETY: the description says how large it and the text are.
        unsafe { wm::GetMenuItemInfoW(self.handle(), place as u32, true, &mut info) }.unwrap();
        let text = String::from_utf16(&text[..info.cch as usize]).unwrap();
        (text, info.fState.0)
    }

    pub fn texts(self) -> Vec<String> {
        (0..self.count()).map(|place| self.entry(place).0).collect()
    }

    pub fn is_enabled(self, place: usize) -> bool {
        self.entry(place).1 & wm::MFS_DISABLED.0 == 0
    }

    pub fn is_checked(self, place: usize) -> bool {
        self.entry(place).1 & wm::MFS_CHECKED.0 != 0
    }

    pub fn is_marked(self, place: usize) -> bool {
        self.entry(place).1 & wm::MFS_HILITE.0 != 0
    }

    pub fn is_separator(self, place: usize) -> bool {
        // SAFETY: takes a handle, valid or not, and numbers.
        let state = unsafe { wm::GetMenuState(self.handle(), place as u32, wm::MF_BYPOSITION) };
        state & wm::MF_SEPARATOR.0 != 0 && self.menu(place) == Menu(0)
    }

    /// The menu that opens from an entry.
    pub fn menu(self, place: usize) -> Menu {
        // SAFETY: takes a handle, valid or not, and a number.
        Menu(unsafe { wm::GetSubMenu(self.handle(), place as i32) }.0 as isize)
    }

    /// Where an entry is on the screen: of the bar of a window, or of a menu that is open.
    pub fn area(self, window: Option<HWND>, place: usize) -> RECT {
        let mut area = RECT::default();
        // SAFETY: `area` is there for the call to write into.
        unsafe { wm::GetMenuItemRect(window, self.handle(), place as u32, &mut area) }.unwrap();
        area
    }

    pub fn middle(self, window: Option<HWND>, place: usize) -> POINT {
        let area = self.area(window, place);
        POINT {
            x: (area.left + area.right) / 2,
            y: (area.top + area.bottom) / 2,
        }
    }
}
