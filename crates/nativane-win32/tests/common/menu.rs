//! What the tests of menu.rs share between the two programs.

use nativane_core::{EnumValue, EventKind, MenuRole, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, SIZE};
use nativane_win32::windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use nativane_win32::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use nativane_win32::windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, IUIAutomationElement6,
    TreeScope_Descendants, UIA_ControlTypePropertyId, UIA_MenuItemControlTypeId,
};
use nativane_win32::windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_F10};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{BOOL, Interface, PWSTR};

use crate::common::layout::rescale;
use crate::common::resize::until;
use crate::support::{Ui, client, handled, is_in_menu, outer, post, send, thread};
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

    /// The first menu that is open, which may be none of the bar.
    pub fn menu(self) -> Menu {
        const GET_MENU: u32 = 0x01e1;
        let popup = HWND(self.popups()[0] as *mut _);
        Menu(send(popup, GET_MENU, 0, 0))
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

/// Maximizes, minimizes or restores a window, as the user does.
pub fn show_as(ui: &Ui, window: HWND, how: wm::SHOW_WINDOW_CMD) {
    // SAFETY: takes a handle.
    let _ = unsafe { wm::ShowWindow(window, how) };
    ui.settle();
}

/// The names of the entries that UI Automation finds in a window.
fn names_in(automation: &IUIAutomation, window: HWND) -> Vec<(String, String)> {
    // SAFETY: the handle is one, and the interfaces are used on the thread that has got
    // them.
    unsafe {
        let root = automation.ElementFromHandle(window).unwrap();
        let kind = UIA_MenuItemControlTypeId.0.into();
        let is_entry = automation
            .CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)
            .unwrap();
        let all = root.FindAll(TreeScope_Descendants, &is_entry).unwrap();
        let entries = (0..all.Length().unwrap()).map(|place| all.GetElement(place).unwrap());
        let described = |entry: IUIAutomationElement| {
            let more: IUIAutomationElement6 = entry.cast().unwrap();
            let name = entry.CurrentName().unwrap();
            let description = more.CurrentFullDescription().unwrap();
            (
                String::from_utf16_lossy(&name),
                String::from_utf16_lossy(&description),
            )
        };
        entries.map(described).collect()
    }
}

/// Screen readers get the names of the entries, and a first letter finds one.
pub fn named_and_found(scene: Scene) {
    const P: VIRTUAL_KEY = VIRTUAL_KEY(b'P' as u16);
    const V: VIRTUAL_KEY = VIRTUAL_KEY(b'V' as u16);
    const Z: VIRTUAL_KEY = VIRTUAL_KEY(b'Z' as u16);
    let ui = &scene.ui;
    ui.set(scene.file, PropertyId::AccessibleLabel, "Files");
    let save = scene.item(scene.file, &[titled("Save"), keys("Ctrl+S")]);
    ui.set(save, PropertyId::AccessibleLabel, "Write to the disk");
    ui.set(save, PropertyId::AccessibleDescription, "All of it");
    let plain = scene.item(scene.file, &[titled("Plain")]);
    scene.item(scene.file, &[titled("This & that")]);
    let view = scene.add(scene.window, WidgetKind::Menu, &[titled("View")]);
    let zoom = scene.item(view, &[titled("Zoom")]);
    scene.show();
    let window = scene.handle().0 as isize;
    scene.in_menu(move |user| {
        user.press_for(VK_DOWN, || user.open() == 1);
        // SAFETY: goes with the call at the end. The class is that of the interface.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            {
                let automation: IUIAutomation =
                    CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
                let bar = names_in(&automation, HWND(window as *mut _));
                let menu = HWND(user.popups()[0] as *mut _);
                let entries = names_in(&automation, menu);
                let shown = format!("{bar:?} {entries:?}");
                let names = |all: &[(String, String)]| -> Vec<String> {
                    all.iter().map(|(name, _)| name.clone()).collect()
                };
                assert!(names(&bar).contains(&"Files".into()), "{shown}");
                assert!(names(&bar).contains(&"View".into()), "{shown}");
                let found = names(&entries);
                assert_eq!(found[0], "Write to the disk", "{shown}");
                assert!(found[1].starts_with("Plain"), "{shown}");
                assert!(found[2].starts_with("This & that"), "{shown}");
                assert_eq!(entries[0].1, "All of it", "{shown}");
            }
            CoUninitialize();
        }
        user.press_for(P, || user.is_over());
    });
    assert_eq!(scene.chosen(1), [plain], "the first letter in a menu");
    // And in the bar.
    scene.in_menu(move |user| {
        user.press_for(V, || user.open() == 1);
        user.press_for(Z, || user.is_over());
    });
    assert_eq!(scene.chosen(1), [zoom], "the first letter in the bar");
}

/// Windows suggests where a window that fills the screen goes at another scale, and one
/// that is minimized.
pub fn at_another_scale_with_the_whole_screen(scene: impl Fn() -> Scene) {
    for (how, has_bar) in [wm::SW_MAXIMIZE, wm::SW_MINIMIZE]
        .into_iter()
        .flat_map(|how| [(how, true), (how, false)])
    {
        let scene = scene();
        let ui = &scene.ui;
        ui.set(scene.file, PropertyId::Visible, has_bar);
        ui.settle();
        let handle = scene.handle();
        show_as(ui, handle, how);
        let place = outer(handle);
        let what = format!("{how:?}, a bar: {has_bar}");
        let mut size = SIZE::default();
        // WM_GETDPISCALEDSIZE: Windows knows how large it is to be.
        let wanted = send(handle, 740, 144, &raw mut size as isize);
        assert_eq!(wanted, 0, "{what}");
        // And back, where its content would be smaller than the screen.
        for dpi in [144, 96] {
            let both = (dpi | dpi << 16) as usize;
            send(handle, wm::WM_DPICHANGED, both, &raw const place as isize);
            ui.settle();
            assert_eq!(outer(handle), place, "{what}, {dpi}");
            if how == wm::SW_MAXIMIZE {
                let width = f64::from(client(handle).0) * 96.0 / f64::from(dpi);
                let seen = ui.observe(scene.window).frame.width;
                assert!((seen - width).abs() <= 1.0, "{what}: {seen} for {width}");
            }
        }
    }
}

/// What the frame of a window without a bar adds to its content at a scale.
fn frame_of(window: HWND, dpi: u32) -> (i32, i32) {
    let mut area = RECT::default();
    // SAFETY: take a handle, and a place for the answer.
    unsafe {
        let style = wm::WINDOW_STYLE(wm::GetWindowLongW(window, wm::GWL_STYLE) as u32);
        let more = wm::WINDOW_EX_STYLE(wm::GetWindowLongW(window, wm::GWL_EXSTYLE) as u32);
        AdjustWindowRectExForDpi(&mut area, style, false, more, dpi).unwrap();
    }
    (area.right - area.left, area.bottom - area.top)
}

/// The bar takes nothing from the content when Windows shows the window at another
/// scale, one that only the backend hears of.
pub fn the_bar_at_another_scale(scene: impl Fn() -> Scene) {
    for dpi in [120, 144] {
        let scene = scene();
        let ui = &scene.ui;
        ui.settle();
        let handle = scene.handle();
        rescale(ui, scene.window, dpi);
        ui.settle();
        // The frame stays that of the true scale, so the content has the difference in
        // its width. Its height has not, as the backend asks the window about the bar.
        let (to, from) = (frame_of(handle, dpi), frame_of(handle, 96));
        let pixels = |length: i32| length * dpi as i32 / 96;
        let wanted = (pixels(300) + to.0 - from.0, pixels(200));
        assert_eq!(client(handle), wanted, "{dpi}");
        // SAFETY: takes a handle.
        assert_eq!(unsafe { wm::GetMenu(handle) }.0 as isize, scene.bar().0);
        assert_eq!(scene.bar().count(), 1);
    }
}
