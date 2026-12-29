//! The menu bar of a window, its menus, and the keys that choose something in them.

use std::cell::Cell;

use nativane_core::{Key, MenuRole, Shortcut};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ExcludeClipRect, GetWindowDC, HBRUSH, HDC, MapWindowPoints, ReleaseDC,
};
use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::WindowsProgramming::MulDiv;
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, EM_CANUNDO, EM_GETSEL, EM_SETSEL, ODS_DISABLED, ODS_FLAGS, ODS_GRAYED,
    ODS_HOTLIGHT, ODS_INACTIVE, ODS_SELECTED, ODT_MENU,
};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyNameTextW, GetKeyState, GetKeyboardLayout, MAPVK_VK_TO_VSC, MapVirtualKeyW, ToUnicodeEx,
    VIRTUAL_KEY, VK_ADD, VK_APPS, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_F1, VK_F10, VK_HOME,
    VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMPAD0, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN,
    VK_SHIFT, VK_SUBTRACT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::PWSTR;

use super::class::{Class, Message, tell};
use super::looks::Theme;
use super::switch::draw_separator;
use super::text::{Font, FontKey, draw_line, line_height, text_size};
use super::{
    Area, Taken, client_size, contains, is_maximized, is_minimized, place_on_screen,
    place_when_restored, wide,
};

/// A menu by its handle, which may be that of one that is gone: Windows refuses it.
pub(crate) type Handle = wm::HMENU;

/// A menu that opens. Those that open from its entries are not its own.
pub(crate) struct Popup(Handle);

impl Popup {
    pub fn new() -> windows::core::Result<Popup> {
        // SAFETY: takes nothing.
        unsafe { wm::CreatePopupMenu() }.map(Popup)
    }

    pub fn handle(&self) -> Handle {
        self.0
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        clear(self.0);
        // SAFETY: made by `new`, and destroyed once: no menu around it does that, as
        // each is cleared before it goes.
        let _ = unsafe { wm::DestroyMenu(self.0) };
    }
}

/// Takes all entries out of a menu, and leaves the menus that open from them.
fn clear(menu: Handle) {
    while remove_entry(menu, 0) {}
}

/// An entry of a bar or a menu.
#[derive(Clone, PartialEq)]
pub(crate) struct Entry {
    /// By which Windows names it, at most 16 bits.
    pub id: u32,
    pub kind: EntryKind,
    /// As it is, with its keys behind a tab.
    pub text: String,
    pub is_enabled: bool,
    pub is_checked: bool,
    /// The font if the backend draws it. Windows asks for its size only once.
    pub drawn_with: Option<FontKey>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum EntryKind {
    Item,
    Separator,
    Menu(Handle),
}

impl Entry {
    fn with_info<T>(&self, work: impl FnOnce(&wm::MENUITEMINFOW) -> T) -> T {
        // Windows takes the letter after a single one for a key.
        let mut text = wide(&self.text.replace('&', "&&"));
        let submenu = match self.kind {
            EntryKind::Menu(menu) => menu,
            _ => Handle::default(),
        };
        let mut state = wm::MFS_ENABLED;
        if !self.is_enabled {
            state |= wm::MFS_DISABLED;
        }
        if self.is_checked {
            state |= wm::MFS_CHECKED;
        }
        let mut info = wm::MENUITEMINFOW {
            cbSize: size_of::<wm::MENUITEMINFOW>() as u32,
            fMask: wm::MIIM_FTYPE | wm::MIIM_ID | wm::MIIM_STATE | wm::MIIM_SUBMENU,
            fType: wm::MFT_STRING,
            fState: state,
            wID: self.id,
            hSubMenu: submenu,
            ..Default::default()
        };
        if self.kind == EntryKind::Separator {
            info.fType = wm::MFT_SEPARATOR;
        } else {
            info.fMask |= wm::MIIM_STRING;
            info.dwTypeData = PWSTR(text.as_mut_ptr());
        }
        if self.drawn_with.is_some() {
            info.fType |= wm::MFT_OWNERDRAW;
        }
        work(&info)
    }
}

pub(crate) fn insert_entry(menu: Handle, place: usize, entry: &Entry) {
    entry.with_info(|info| {
        // SAFETY: the description says how large it is. Its text ends with a zero and
        // lives until the call returns.
        let _ = unsafe { wm::InsertMenuItemW(menu, place as u32, true, info) };
    });
}

/// Writes an entry anew, also in a menu that is open.
pub(crate) fn change_entry(menu: Handle, place: usize, entry: &Entry) {
    entry.with_info(|info| {
        // SAFETY: as in `insert_entry`.
        let _ = unsafe { wm::SetMenuItemInfoW(menu, place as u32, true, info) };
    });
}

/// Takes an entry out, and leaves the menu that opens from it.
pub(crate) fn remove_entry(menu: Handle, place: usize) -> bool {
    // SAFETY: takes a handle, valid or not, and numbers.
    unsafe { wm::RemoveMenu(menu, place as u32, wm::MF_BYPOSITION) }.is_ok()
}

/// Gives a window an empty bar, which goes with it. The entries have to be taken out
/// before that, as their menus would go too.
pub(crate) fn add_bar(window: HWND) -> Option<Handle> {
    // SAFETY: takes nothing, and then handles, valid or not. A menu that no window has
    // got is destroyed here.
    unsafe {
        let bar = wm::CreateMenu().ok()?;
        if wm::SetMenu(window, Some(bar)).is_err() {
            let _ = wm::DestroyMenu(bar);
            return None;
        }
        Some(bar)
    }
}

/// Takes the bar of a window away.
pub(crate) fn remove_bar(window: HWND, bar: Handle) {
    clear(bar);
    // SAFETY: takes handles, valid or not. No window has the bar when it is destroyed.
    unsafe {
        let _ = wm::SetMenu(window, None);
        let _ = wm::DestroyMenu(bar);
    }
}

/// Takes the entries out of a bar whose window is about to be destroyed.
pub(crate) fn clear_bar(bar: Handle) {
    clear(bar);
}

/// Shows what has changed in the bar of a window, which may need more lines then.
pub(crate) fn draw_bar(window: HWND) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { wm::DrawMenuBar(window) };
}

/// How high the bar of a window is that is so wide, with its frame. Windows breaks it
/// into lines. For a window that is minimized or maximized it is that of one line.
pub(crate) fn bar_height(window: HWND, class: Class, dpi: u32, width: i32) -> i32 {
    // More than any bar needs.
    const TALL: i32 = 30_000;
    let (style, extended) = class.styles();
    let frame = |has_bar| {
        let mut area = RECT::default();
        // SAFETY: `area` is there for the call to write into.
        let _ = unsafe { AdjustWindowRectExForDpi(&mut area, style, has_bar, extended, dpi) };
        area.bottom - area.top
    };
    if is_minimized(window) || is_maximized(window) {
        return frame(true) - frame(false);
    }
    // Windows lays the bar out for the frame that it is asked about.
    let ask = |mut area: RECT| {
        let place = LPARAM(&raw mut area as isize);
        // SAFETY: the message has the place of a rectangle, which it writes into
        // before it returns.
        unsafe { wm::SendMessageW(window, wm::WM_NCCALCSIZE, Some(WPARAM(0)), Some(place)) };
        area.bottom - area.top
    };
    let now = place_on_screen(window);
    let area = |width, height| RECT {
        left: now.x,
        top: now.y,
        right: now.x + width,
        bottom: now.y + height,
    };
    let content = ask(area(width, TALL));
    ask(area(now.width, now.height));
    (TALL - content - frame(false)).max(0)
}

/// Has a window that is minimized or maximized be so much higher once it is restored.
pub(crate) fn grow_when_restored(window: HWND, height: i32) {
    if height != 0 {
        place_when_restored(window, |normal| normal.bottom += height);
    }
}

/// Has a window do what it does when the user chooses this item.
pub(crate) fn command(window: HWND, id: u32) {
    let id = Some(WPARAM(id as usize));
    // SAFETY: the message has no pointers.
    unsafe { wm::SendMessageW(window, wm::WM_COMMAND, id, None) };
}

/// The place that a `WM_CONTEXTMENU` is about, on the screen. `None` if it came from the
/// keyboard.
pub(super) fn place_asked(lparam: LPARAM) -> Option<(i32, i32)> {
    let half = |bits: isize| i32::from(bits as u16 as i16);
    let place = (half(lparam.0), half(lparam.0 >> 16));
    (place != (-1, -1)).then_some(place)
}

/// Opens a menu at a place on the screen, and returns once it is closed. Windows tells
/// the window of it as of one of its bar.
pub(crate) fn open_menu(window: HWND, menu: Handle, (x, y): (i32, i32)) {
    // SAFETY: takes a number.
    let is_to_the_left = unsafe { wm::GetSystemMetrics(wm::SM_MENUDROPALIGNMENT) } != 0;
    let side = if is_to_the_left {
        wm::TPM_RIGHTALIGN
    } else {
        wm::TPM_LEFTALIGN
    };
    let flags = (side | wm::TPM_RIGHTBUTTON).0;
    // SAFETY: takes handles, valid or not, and numbers. Windows refuses a second one.
    let _ = unsafe { wm::TrackPopupMenuEx(menu, flags, x, y, window, None) };
}

/// Closes the menu that is open.
pub(crate) fn close_menu() {
    // SAFETY: takes nothing. It fails if there is none.
    let _ = unsafe { wm::EndMenu() };
}

/// Closes the menu that the user has open in a window, or in a control in it.
pub(crate) fn close_menu_in(window: HWND) {
    let mut info = wm::GUITHREADINFO {
        cbSize: size_of::<wm::GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` says how large it is, and is there for the call to write into.
    unsafe {
        let is_known = wm::GetGUIThreadInfo(GetCurrentThreadId(), &mut info).is_ok();
        let is_open = is_known && info.flags.contains(wm::GUI_INMENUMODE);
        if is_open && contains(window, info.hwndMenuOwner) {
            let _ = wm::EndMenu();
        }
    }
}

// ------------------------------------------------------------- drawing -----

/// Gives a menu the background of a theme where that is dark, or that of Windows. It has
/// to be given another one before the theme goes.
pub(crate) fn color_menu(menu: Handle, theme: &Theme) {
    let info = wm::MENUINFO {
        cbSize: size_of::<wm::MENUINFO>() as u32,
        fMask: wm::MIM_BACKGROUND,
        hbrBack: if theme.is_dark {
            theme.brush()
        } else {
            HBRUSH::default()
        },
        ..Default::default()
    };
    // SAFETY: the description says how large it is.
    let _ = unsafe { wm::SetMenuInfo(menu, &info) };
}

/// How an entry looks that is to be drawn.
#[derive(Clone, Copy)]
pub(crate) struct EntryState {
    /// The pointer or the keys are on it.
    is_marked: bool,
    is_disabled: bool,
}

/// An entry that Windows asks for, by its number.
pub(super) fn entry_to_draw(asked: &DRAWITEMSTRUCT) -> Option<(u32, HDC, Area, EntryState)> {
    if asked.CtlType != ODT_MENU {
        return None;
    }
    let is = |state: ODS_FLAGS| asked.itemState.0 & state.0 != 0;
    let state = EntryState {
        is_marked: is(ODS_SELECTED) || is(ODS_HOTLIGHT),
        is_disabled: is(ODS_GRAYED) || is(ODS_DISABLED) || is(ODS_INACTIVE),
    };
    Some((asked.itemID, asked.hDC, asked.rcItem.into(), state))
}

/// The lengths in an entry of a menu, in logical pixels: before its text, where the mark
/// is, behind it, where the arrow is, and between it and its keys.
const BEFORE: i32 = 32;
const BEHIND: i32 = 28;
const BETWEEN: i32 = 24;

fn pixels(length: i32, dpi: u32) -> i32 {
    // SAFETY: takes numbers.
    unsafe { MulDiv(length, dpi as i32, 96) }
}

/// The text of an entry and its keys.
fn parts(entry: &Entry) -> (&str, &str) {
    entry.text.split_once('\t').unwrap_or((&entry.text, ""))
}

/// The size of an entry that the backend draws. In the bar, Windows adds a margin.
pub(crate) fn entry_size(entry: &Entry, is_in_bar: bool, font: &Font, dpi: u32) -> (i32, i32) {
    let length = |length| pixels(length, dpi);
    let (text, keys) = parts(entry);
    let (width, height) = text_size(font, text, None);
    let height = height.max(line_height(font));
    if is_in_bar {
        return (width, height + length(4));
    }
    if entry.kind == EntryKind::Separator {
        return (0, length(7));
    }
    let keys = match text_size(font, keys, None).0 {
        0 => 0,
        width => width + length(BETWEEN),
    };
    let around = length(BEFORE) + length(BEHIND);
    (width + keys + around, height + length(5))
}

/// Draws an entry where it is dark, for which the documentation of Windows has nothing.
pub(crate) fn draw_entry(
    context: HDC,
    area: Area,
    entry: &Entry,
    is_in_bar: bool,
    state: EntryState,
    (font, dpi): (&Font, u32),
    theme: &Theme,
) {
    let length = |length| pixels(length, dpi);
    let place = RECT {
        left: area.x,
        top: area.y,
        right: area.x + area.width,
        bottom: area.y + area.height,
    };
    if entry.kind == EntryKind::Separator {
        theme.erase(context, area);
        draw_separator(context, area, false, theme);
        return;
    }
    let is_marked = state.is_marked && !state.is_disabled;
    let behind = if is_marked {
        theme.colors.selected_row()
    } else {
        theme.colors.background()
    };
    theme.fill(context, place, behind);
    theme.color(context);
    if state.is_disabled {
        theme.color_disabled(context);
    }
    let (text, keys) = parts(entry);
    if is_in_bar {
        let width = text_size(font, text, None).0;
        let x = area.x + (area.width - width).max(0) / 2;
        draw_line(context, font, text, Area { x, width, ..area });
        return;
    }
    let from = |x: i32, to: i32| Area {
        x: area.x + x,
        width: to - x,
        ..area
    };
    let end = area.width - length(BEHIND);
    draw_line(context, font, text, from(length(BEFORE), end));
    let keys_width = text_size(font, keys, None).0;
    draw_line(context, font, keys, from(end - keys_width, end));
    // Signs of the font itself, in the colour of the text.
    let sign = |sign: &str, middle: i32| {
        let width = text_size(font, sign, None).0;
        let start = middle - width / 2;
        draw_line(context, font, sign, from(start, start + width));
    };
    if entry.is_checked {
        sign("\u{2713}", length(BEFORE) / 2);
    }
    if let EntryKind::Menu(_) = entry.kind {
        sign("\u{203a}", area.width - length(BEHIND) / 2);
        // Else Windows draws its own arrow over it, which is black.
        // SAFETY: Windows refuses a context that is none.
        unsafe {
            ExcludeClipRect(context, place.left, place.top, place.right, place.bottom);
        }
    }
}

/// Draws over the light line that Windows leaves between a bar and the content.
pub(crate) fn draw_below_bar(window: HWND, theme: &Theme) {
    let frame = place_on_screen(window);
    let mut corner = [POINT::default()];
    // SAFETY: the slice is there for the call to write into. The context is that of the
    // window with its frame, and is given back.
    unsafe {
        MapWindowPoints(Some(window), None, &mut corner);
        let (x, y) = (corner[0].x - frame.x, corner[0].y - frame.y);
        let context = GetWindowDC(Some(window));
        let line = RECT {
            left: x,
            top: y - 1,
            right: x + client_size(window).0,
            bottom: y,
        };
        theme.fill(context, line, theme.colors.background());
        ReleaseDC(Some(window), context);
    }
}

// ------------------------------------------------------------- editing -----

/// Whether a control takes the messages for a selection of text, and so says what can
/// be done with it.
fn has_text(control: HWND) -> bool {
    // That of a TextArea says no, or Tab would select all of its text.
    if super::class_name(control).eq_ignore_ascii_case("Edit") {
        return true;
    }
    // SAFETY: the message has no pointers.
    let answer = unsafe { wm::SendMessageW(control, wm::WM_GETDLGCODE, None, None) };
    answer.0 as u32 & wm::DLGC_HASSETSEL != 0
}

/// Whether an editing role can do something in a control. `None` if that does not say.
pub(crate) fn can_edit(control: HWND, role: MenuRole) -> Option<bool> {
    if role == MenuRole::Redo {
        return Some(false);
    }
    if !has_text(control) {
        return None;
    }
    let (mut start, mut end) = (0_u32, 0_u32);
    let places = (&raw mut start as usize, &raw mut end as isize);
    // SAFETY: the messages have the places of two numbers, which are written before
    // they return, or no pointers.
    let (style, can_undo) = unsafe {
        let (start, end) = (WPARAM(places.0), LPARAM(places.1));
        wm::SendMessageW(control, EM_GETSEL, Some(start), Some(end));
        (
            wm::GetWindowLongPtrW(control, wm::GWL_STYLE) as i32,
            wm::SendMessageW(control, EM_CANUNDO, None, None).0 != 0,
        )
    };
    let can_write = style & wm::ES_READONLY == 0;
    let can_copy = start != end && style & wm::ES_PASSWORD == 0;
    // SAFETY: takes a number.
    let has_copy = || unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT.0.into()) }.is_ok();
    // SAFETY: the message has no pointers.
    let length = || unsafe { wm::SendMessageW(control, wm::WM_GETTEXTLENGTH, None, None) }.0;
    Some(match role {
        MenuRole::Copy => can_copy,
        MenuRole::Cut => can_copy && can_write,
        MenuRole::Paste => can_write && has_copy(),
        MenuRole::SelectAll => length() > 0,
        MenuRole::Undo => can_write && can_undo,
        _ => false,
    })
}

/// Does an editing role in a control.
pub(crate) fn edit(control: HWND, role: MenuRole) {
    let (message, end) = match role {
        MenuRole::Undo => (wm::WM_UNDO, 0),
        MenuRole::Cut => (wm::WM_CUT, 0),
        MenuRole::Copy => (wm::WM_COPY, 0),
        MenuRole::Paste => (wm::WM_PASTE, 0),
        MenuRole::SelectAll => (EM_SETSEL, -1),
        _ => return,
    };
    // SAFETY: the messages have no pointers.
    unsafe { wm::SendMessageW(control, message, Some(WPARAM(0)), Some(LPARAM(end))) };
}

// ---------------------------------------------------------------- keys -----

/// The keys with a name, and whether they are beside the number pad, where the same
/// ones have other names.
const NAMED: [(Key, VIRTUAL_KEY, bool); 10] = [
    (Key::Delete, VK_DELETE, true),
    (Key::Enter, VK_RETURN, false),
    (Key::Up, VK_UP, true),
    (Key::Down, VK_DOWN, true),
    (Key::Left, VK_LEFT, true),
    (Key::Right, VK_RIGHT, true),
    (Key::Home, VK_HOME, true),
    (Key::End, VK_END, true),
    (Key::PageUp, VK_PRIOR, true),
    (Key::PageDown, VK_NEXT, true),
];

/// The name of a key in the language of the keyboard, as the menus of Windows write it:
/// "Strg", where Windows says "STRG".
fn name_of(key: VIRTUAL_KEY, is_beside_pad: bool) -> String {
    let mut name = [0; 60];
    // SAFETY: takes numbers, and a slice to write into.
    let length = unsafe {
        let code = MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC) & 0xff;
        GetKeyNameTextW(
            (code << 16 | u32::from(is_beside_pad) << 24) as i32,
            &mut name,
        )
    };
    let name = String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)]);
    if name.chars().any(char::is_lowercase) {
        return name;
    }
    let mut is_in_word = false;
    let mut write = |letter: char| {
        let is_later = std::mem::replace(&mut is_in_word, letter.is_alphabetic());
        let lower = is_later.then(|| letter.to_lowercase());
        lower.map_or_else(|| letter.to_string(), |lower| lower.collect())
    };
    name.chars().map(&mut write).collect()
}

/// The keys of a shortcut as a menu shows them.
pub(crate) fn shown_keys(shortcut: Shortcut) -> String {
    let mut shown = String::new();
    let held = [
        (shortcut.ctrl, VK_CONTROL),
        (shortcut.alt, VK_MENU),
        (shortcut.shift, VK_SHIFT),
    ];
    for (_, key) in held.into_iter().filter(|(is_held, _)| *is_held) {
        shown.push_str(&name_of(key, false));
        shown.push('+');
    }
    match shortcut.key {
        Key::Character(character) => shown.push(character),
        Key::Plus => shown.push('+'),
        Key::Minus => shown.push('-'),
        Key::Function(number) => shown.push_str(&format!("F{number}")),
        named => {
            let known = NAMED.iter().find(|(key, ..)| *key == named);
            let name = known.map(|(_, key, is_beside)| name_of(*key, *is_beside));
            shown.push_str(&name.unwrap_or_default());
        }
    }
    shown
}

/// A key that has gone down, with those that are held.
#[derive(Clone, Copy)]
pub(crate) struct Press {
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: VIRTUAL_KEY,
    /// Its place on the keyboard.
    code: u32,
    /// Whether it was up before.
    pub is_first: bool,
}

impl Press {
    /// Whether these are the keys that open a menu, the menu key or Shift and F10, and are
    /// still held. Each repetition would close that menu or open the next one.
    pub fn is_menu_key_held(&self) -> bool {
        !self.is_first && (self.key == VK_APPS || self.key == VK_F10 && self.shift)
    }

    /// Which key it is, to know it again.
    pub fn number(&self) -> u16 {
        self.key.0
    }

    /// Whether the key can choose an entry in a menu that is open: Enter, Space, or the
    /// letter that its text begins with, also with Alt.
    pub fn is_choice(&self) -> bool {
        !self.ctrl && (self.key == VK_RETURN || self.typed(self.shift, false).is_some())
    }

    /// What the key types with these held, in the layout of the keyboard. A dead key,
    /// which waits for another one, types U+0000.
    fn typed(&self, shift: bool, alt_gr: bool) -> Option<char> {
        /// Not to forget a dead key that was typed before.
        const LEAVE_THE_KEYBOARD: u32 = 1 << 2;
        let mut held = [0_u8; 256];
        let mut hold = |key: VIRTUAL_KEY, is_held| {
            held[usize::from(key.0)] = if is_held { 0x80 } else { 0 };
        };
        hold(VK_SHIFT, shift);
        hold(VK_CONTROL, alt_gr);
        hold(VK_MENU, alt_gr);
        let mut typed = [0; 8];
        // SAFETY: takes numbers and two slices.
        let length = unsafe {
            let layout = Some(GetKeyboardLayout(0));
            let key = self.key.0.into();
            ToUnicodeEx(
                key,
                self.code,
                &held,
                &mut typed,
                LEAVE_THE_KEYBOARD,
                layout,
            )
        };
        match usize::try_from(length) {
            Err(_) => Some('\0'),
            Ok(length) => {
                let mut typed = char::decode_utf16(typed[..length].iter().copied());
                let typed = typed.next()?.ok()?;
                (!typed.is_control()).then_some(typed)
            }
        }
    }

    /// Whether Ctrl and Alt are held, which is what AltGr is, and the key types something
    /// with them.
    pub fn is_typing(&self) -> bool {
        self.ctrl && self.alt && self.typed(self.shift, true).is_some()
    }

    /// Whether these are the keys of a shortcut.
    pub fn is(&self, shortcut: &Shortcut) -> bool {
        if (self.ctrl, self.alt) != (shortcut.ctrl, shortcut.alt) {
            return false;
        }
        let same_shift = self.shift == shortcut.shift;
        // Whether Shift is held for the key to type this, and so not a part of the keys.
        let types = |character| self.typed(self.shift, false) == Some(character);
        let number = |first: VIRTUAL_KEY, digit: char| first.0 + (digit as u16 - u16::from(b'0'));
        match shortcut.key {
            // Windows has them by their letter, wherever the layout has that.
            Key::Character(letter @ 'A'..='Z') => {
                self.key.0 == u16::from(letter as u8) && same_shift
            }
            Key::Character(digit @ '0'..='9') => {
                if self.key.0 == number(VK_NUMPAD0, digit) {
                    return same_shift;
                }
                if self.typed(false, false) == Some(digit) {
                    return same_shift;
                }
                self.shift && types(digit)
            }
            Key::Character(other) => types(other),
            Key::Plus => {
                let is_equals = !self.shift && types('=') && self.typed(true, false) == Some('+');
                self.key == VK_ADD && same_shift || self.key != VK_ADD && types('+') || is_equals
            }
            Key::Minus => {
                self.key == VK_SUBTRACT && same_shift || self.key != VK_SUBTRACT && types('-')
            }
            Key::Function(function) => {
                self.key.0 == VK_F1.0 + u16::from(function) - 1 && same_shift
            }
            named => {
                let known = NAMED.iter().find(|(key, ..)| *key == named);
                known.is_some_and(|(_, key, _)| *key == self.key) && same_shift
            }
        }
    }
}

impl Taken {
    /// The key that has gone down. `None` also with the Windows key, whose combinations
    /// are those of the system.
    pub fn press(&self) -> Option<Press> {
        let message = &self.0;
        if !self.is_key_press() {
            return None;
        }
        // SAFETY: takes a number.
        let is_held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) } < 0;
        if is_held(VK_LWIN) || is_held(VK_RWIN) {
            return None;
        }
        Some(Press {
            ctrl: is_held(VK_CONTROL),
            alt: is_held(VK_MENU),
            shift: is_held(VK_SHIFT),
            key: VIRTUAL_KEY(message.wParam.0 as u16),
            code: (message.lParam.0 >> 16) as u32 & 0xff,
            is_first: message.lParam.0 & (1 << 30) == 0,
        })
    }

    /// Tells Windows of a key that was used with Alt: when that is let go, it would open
    /// the menu if it knew of no other key. Not which one it was: Windows would close the
    /// window for F4, and open the menu as F10 is let go.
    pub fn note_with_alt(&self, window: HWND) {
        let message = &self.0;
        if message.message == wm::WM_SYSKEYDOWN {
            // SAFETY: the message has no pointers.
            unsafe { wm::DefWindowProcW(window, message.message, WPARAM(0), message.lParam) };
        }
    }
}

thread_local! {
    /// The window whose menu is open, and what watches its keys.
    static WATCHED: Cell<Option<(HWND, wm::HHOOK)>> = const { Cell::new(None) };
}

/// Has a window hear of the keys while Windows runs the loop of its menu, or no more.
pub(super) fn watch_menu(window: Option<HWND>) {
    // SAFETY: the procedure is a function of this module, and is called on this thread
    // alone. What watches is taken away once.
    unsafe {
        if let Some((_, hook)) = WATCHED.take() {
            let _ = wm::UnhookWindowsHookEx(hook);
        }
        if let Some(window) = window {
            let thread = GetCurrentThreadId();
            let hook = wm::SetWindowsHookExW(wm::WH_MSGFILTER, Some(watch), None, thread);
            WATCHED.set(hook.ok().map(|hook| (window, hook)));
        }
    }
}

unsafe extern "system" fn watch(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == wm::MSGF_MENU as i32
        && let Some((window, _)) = WATCHED.get()
        // SAFETY: with this code, it is the place of a message.
        && let Some(message) = unsafe { (lparam.0 as *const wm::MSG).as_ref() }
    {
        let taken = Taken(*message);
        if taken.is_key_press() && tell(window, Message::KeyInMenu(&taken)) == Some(1) {
            return LRESULT(1);
        }
    }
    // SAFETY: with what this function was called with.
    unsafe { wm::CallNextHookEx(None, code, wparam, lparam) }
}
