//! The control of Tabs: the tab control of Windows (`SysTabControl32`).
//!
//! It knows no page, no tab that is disabled and no dark look. The backend puts the
//! window of each page beside it, draws what Windows does not, and keeps the user from
//! what is disabled. Where a page is the control has a hole.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CombineRgn, CreateCompatibleBitmap, CreateCompatibleDC, CreateRectRgn,
    DeleteDC, DeleteObject, DrawFocusRect, EndPaint, GetDC, GetPixel, HDC, IntersectClipRect,
    PAINTSTRUCT, RGN_DIFF, ReleaseDC, RestoreDC, SRCCOPY, SaveDC, ScreenToClient, SelectObject,
    SetWindowRgn,
};
use windows::Win32::UI::Controls::{
    CloseThemeData, DrawThemeBackground, HTHEME, NMHDR, TABP_PANE, TABP_TABITEM, TCHITTESTINFO,
    TCIF_TEXT, TCITEMW, TCM_ADJUSTRECT, TCM_DELETEITEM, TCM_GETCURSEL, TCM_GETITEMCOUNT,
    TCM_GETITEMRECT, TCM_HITTEST, TCM_INSERTITEMW, TCM_SETCURFOCUS, TCM_SETCURSEL, TCM_SETITEMW,
    TCM_SETPADDING, TCN_SELCHANGE, TIS_NORMAL, TIS_SELECTED, UDM_GETPOS32, UDM_GETRANGE32,
};
use windows::Win32::UI::HiDpi::OpenThemeDataForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, VK_CONTROL, VK_END, VK_HOME, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RIGHT, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{PWSTR, w};

use super::class::{Message, tell};
use super::{Area, Font, Taken, Theme, client_size, shows_focus, text_size, wide};
use crate::scale::Scale;

/// Where a key leads in the row of tabs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TabWay {
    Before,
    After,
    First,
    Last,
}

/// A tab as it is shown.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TabText {
    /// Without line breaks.
    pub text: String,
    pub is_enabled: bool,
}

fn send(tabs: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: Windows refuses a handle that is none. What the callers below give the
    // address of is there until the call returns.
    unsafe { wm::SendMessageW(tabs, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

/// The space around the text of a tab, in logical pixels, as Windows has it at 96 dpi.
/// It does not follow the scale itself.
const PADDING: (f64, f64) = (6.0, 3.0);

/// Sets the space around the texts for a scale. It counts from the next font on that the
/// control gets.
pub(crate) fn set_tab_padding(tabs: HWND, dpi: u32) {
    let scale = Scale::of(dpi);
    let (x, y) = (scale.up(PADDING.0) as isize, scale.up(PADDING.1) as isize);
    send(tabs, TCM_SETPADDING, 0, y << 16 | x);
}

fn tab_count(tabs: HWND) -> usize {
    usize::try_from(send(tabs, TCM_GETITEMCOUNT, 0, 0)).unwrap_or(0)
}

/// Gives the control these tabs. Those that it has get other texts, so it stays where the
/// user has scrolled it to.
pub(crate) fn set_tabs<'a>(tabs: HWND, texts: impl ExactSizeIterator<Item = &'a str>) {
    let count = texts.len();
    let had = tab_count(tabs);
    for place in (count..had).rev() {
        send(tabs, TCM_DELETEITEM, place, 0);
    }
    for (place, text) in texts.enumerate() {
        // An `&` marks the letter after it as a shortcut.
        let mut text = wide(&text.replace('&', "&&"));
        let mut item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        let what = if place < had {
            TCM_SETITEMW
        } else {
            TCM_INSERTITEMW
        };
        send(tabs, what, place, &raw mut item as isize);
    }
}

pub(crate) fn chosen_tab(tabs: HWND) -> Option<usize> {
    usize::try_from(send(tabs, TCM_GETCURSEL, 0, 0)).ok()
}

/// Shows a tab as the chosen one, or none, and tells nobody.
pub(crate) fn choose_tab(tabs: HWND, tab: Option<usize>) {
    // -1 is none.
    send(tabs, TCM_SETCURSEL, tab.unwrap_or(usize::MAX), 0);
}

/// Chooses a tab as the arrow keys do: the control tells that it has another one.
pub(crate) fn turn_to_tab(tabs: HWND, tab: usize) {
    send(tabs, TCM_SETCURFOCUS, tab, 0);
}

/// Where a tab is in the control, also if it is scrolled out of view.
pub(crate) fn tab_area(tabs: HWND, tab: usize) -> Option<Area> {
    let mut area = RECT::default();
    let is_there = send(tabs, TCM_GETITEMRECT, tab, &raw mut area as isize) != 0;
    is_there.then(|| area.into())
}

/// The buttons that Windows adds where the tabs have no room.
fn arrows(tabs: HWND) -> Option<HWND> {
    // SAFETY: takes a handle, valid or not, and a static name.
    let arrows = unsafe { wm::FindWindowExW(Some(tabs), None, w!("msctls_updown32"), None) };
    arrows.ok().filter(|arrows| super::is_visible(*arrows))
}

/// Scrolls the row until the chosen tab is in view, if it is not.
pub(crate) fn reveal_tab(tabs: HWND) {
    let Some(chosen) = chosen_tab(tabs) else {
        return;
    };
    let Some(area) = tab_area(tabs, chosen) else {
        return;
    };
    let end = arrows(tabs).map(|arrows| super::place_in(tabs, arrows).x);
    let end = end.unwrap_or_else(|| client_size(tabs).0);
    if area.x < 0 || area.x + area.width > end {
        // The control does it for a tab that is chosen, and not for the one that is.
        choose_tab(tabs, None);
        choose_tab(tabs, Some(chosen));
    }
}

/// How wide the control has to be for all tabs to be beside each other.
pub(crate) fn tabs_width(tabs: HWND) -> i32 {
    /// Before the first tab and behind the last one, where Windows lets the one that is
    /// chosen stick out.
    const EDGE: i32 = 2;
    let last = tab_count(tabs).checked_sub(1);
    let ends = last.and_then(|last| Some((tab_area(tabs, 0)?, tab_area(tabs, last)?)));
    ends.map_or(0, |(first, last)| last.x + last.width - first.x + 2 * EDGE)
}

/// What the control keeps for the row of tabs and for the edge of the page: at the top,
/// the right, the bottom and the left.
pub(crate) fn tabs_insets(tabs: HWND) -> [i32; 4] {
    const LENGTH: i32 = 10_000;
    let mut area = RECT {
        right: LENGTH,
        bottom: LENGTH,
        ..Default::default()
    };
    send(tabs, TCM_ADJUSTRECT, 0, &raw mut area as isize);
    [
        area.top,
        LENGTH - area.right,
        LENGTH - area.bottom,
        area.left,
    ]
}

/// Leaves out the place of the page, so that the control is neither drawn nor clicked
/// there: the window of the page is behind it in the order of Tab, and with that below it.
pub(crate) fn leave_room(tabs: HWND, page: Option<Area>) {
    // SAFETY: takes numbers, and handles, valid or not. The window owns the region that it
    // is given, and the other is deleted once.
    unsafe {
        let Some(page) = page else {
            SetWindowRgn(tabs, None, true);
            return;
        };
        let (width, height) = client_size(tabs);
        let whole = CreateRectRgn(0, 0, width, height);
        let hole = CreateRectRgn(page.x, page.y, page.x + page.width, page.y + page.height);
        CombineRgn(Some(whole), Some(whole), Some(hole), RGN_DIFF);
        let _ = DeleteObject(hole.into());
        if SetWindowRgn(tabs, Some(whole), true) == 0 {
            let _ = DeleteObject(whole.into());
        }
    }
}

/// Whether Tab stops at the control, which it does not without a page.
pub(crate) fn stop_at_tabs(tabs: HWND, is_stop: bool) {
    let bit = wm::WS_TABSTOP.0;
    super::restyle(tabs, bit, if is_stop { bit } else { 0 });
}

/// Shows or hides the window of a page, without giving it the focus.
pub(crate) fn show_page(page: HWND, is_shown: bool) {
    let how = if is_shown { wm::SW_SHOWNA } else { wm::SW_HIDE };
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { wm::ShowWindow(page, how) };
}

/// The tab at a place in the control.
fn tab_at(tabs: HWND, pt: POINT) -> Option<usize> {
    let mut hit = TCHITTESTINFO {
        pt,
        ..Default::default()
    };
    usize::try_from(send(tabs, TCM_HITTEST, 0, &raw mut hit as isize)).ok()
}

/// Which control tells with a `WM_NOTIFY` that it has another tab.
///
/// # Safety
///
/// `lparam` is that of a `WM_NOTIFY`.
pub(super) unsafe fn chosen_in(lparam: LPARAM) -> Option<HWND> {
    // SAFETY: by the contract of this function, there is a header.
    let header = unsafe { (lparam.0 as *const NMHDR).as_ref() }?;
    let is_tabs = || super::class_name(header.hwndFrom).eq_ignore_ascii_case("SysTabControl32");
    (header.code == TCN_SELCHANGE && is_tabs()).then_some(header.hwndFrom)
}

impl Taken {
    /// Whether a key was pressed that shows the page beside from inside a page too, as in
    /// the property sheets of Windows: forwards or back, and whether it was Page Up or
    /// Page Down.
    pub fn page_key(&self) -> Option<(bool, bool)> {
        // SAFETY: takes a number.
        let is_held = |key: u16| unsafe { GetKeyState(key.into()) } < 0;
        let is_shift = is_held(VK_SHIFT.0);
        if self.0.message != wm::WM_KEYDOWN || !is_held(VK_CONTROL.0) || is_held(VK_MENU.0) {
            return None;
        }
        let key = self.0.wParam.0;
        if key == usize::from(VK_TAB.0) {
            return Some((!is_shift, false));
        }
        let is_next = key == usize::from(VK_NEXT.0);
        let is_page = is_next || key == usize::from(VK_PRIOR.0);
        (is_page && !is_shift).then_some((is_next, true))
    }
}

// ------------------------------------------------------------ drawing -----

/// Does something with the look that Windows has for tabs. `None` if it has none, as in
/// a contrast theme.
fn with_theme<T>(window: HWND, work: impl FnOnce(HTHEME) -> Option<T>) -> Option<T> {
    // SAFETY: the name is static, and the theme is closed once.
    unsafe {
        let theme = OpenThemeDataForDpi(Some(window), w!("Tab"), super::dpi(window));
        if theme.is_invalid() {
            return None;
        }
        let result = work(theme);
        let _ = CloseThemeData(theme);
        result
    }
}

/// The colour that Windows gives a page, which is not that of the window.
pub(crate) fn page_color(window: HWND) -> Option<COLORREF> {
    const SIDE: i32 = 32;
    with_theme(window, |theme| {
        let area = RECT {
            right: SIDE,
            bottom: SIDE,
            ..Default::default()
        };
        let mut color = None;
        // SAFETY: the theme is open, and the rectangle lives until the call returns.
        let draw = |context| unsafe {
            let drawn = DrawThemeBackground(theme, context, TABP_PANE.0, 0, &area, None);
            color = drawn.is_ok().then(|| GetPixel(context, SIDE / 2, SIDE / 2));
        };
        // SAFETY: the context of the screen is given back.
        unsafe {
            let screen = GetDC(None);
            beside(screen, (SIDE, SIDE), draw, false);
            ReleaseDC(None, screen);
        }
        color
    })
}

/// Has something drawn out of sight, and shows it at once if it is to be.
fn beside(context: HDC, (width, height): (i32, i32), work: impl FnOnce(HDC), is_shown: bool) {
    // SAFETY: what is made here is deleted here, once, after it is taken out of the
    // context. Windows refuses a context that is none.
    unsafe {
        let hidden = CreateCompatibleDC(Some(context));
        let bitmap = CreateCompatibleBitmap(context, width, height);
        let before = SelectObject(hidden, bitmap.into());
        work(hidden);
        if is_shown {
            let _ = BitBlt(context, 0, 0, width, height, Some(hidden), 0, 0, SRCCOPY);
        }
        SelectObject(hidden, before);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(hidden);
    }
}

fn rect(area: Area) -> RECT {
    RECT {
        left: area.x,
        top: area.y,
        right: area.x + area.width,
        bottom: area.y + area.height,
    }
}

/// The part of an area that is this far from its edges.
fn within(area: Area, edge: i32) -> Area {
    Area {
        x: area.x + edge,
        y: area.y + edge,
        width: (area.width - 2 * edge).max(0),
        height: (area.height - 2 * edge).max(0),
    }
}

/// Draws the text of a tab in the middle, in the colour that the context has, and around
/// it the line of the focus.
fn draw_label(context: HDC, area: Area, text: &str, font: &Font, has_focus: bool) {
    let (width, height) = text_size(font, text, None);
    let place = Area {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    super::draw_line(context, font, text, place);
    if has_focus {
        // SAFETY: the rectangle lives until the call returns.
        let _ = unsafe { DrawFocusRect(context, &rect(within(area, 1))) };
    }
}

/// Draws the control where it is dark, as Windows has no dark tabs, and else over what it
/// has drawn those tabs that are disabled, which it does not know.
pub(crate) fn draw_tabs(
    tabs: HWND,
    context: HDC,
    texts: &[TabText],
    font: &Font,
    theme: &Theme,
    dpi: u32,
) {
    let chosen = chosen_tab(tabs);
    let is_enabled = super::is_enabled(tabs);
    let has_focus = shows_focus(tabs);
    let areas = texts.iter().enumerate();
    let areas = areas.filter_map(|(place, text)| Some((place, text, tab_area(tabs, place)?)));
    if theme.is_dark {
        let areas: Vec<_> = areas.collect();
        draw_dark(tabs, context, &areas, chosen, is_enabled, font, theme);
        return;
    }
    for (place, text, area) in areas.filter(|(_, text, _)| !text.is_enabled || !is_enabled) {
        const EDGE: i32 = 3;
        /// How much further up Windows writes the text of the chosen one.
        const RAISED: i32 = 2;
        let inner = within(area, EDGE);
        let is_chosen = chosen == Some(place);
        // Windows has the space above the texts only there, and not below them.
        let space = Scale::of(dpi).up(PADDING.1) / 2;
        let lower = space - if is_chosen { RAISED } else { 0 };
        let line = Area {
            y: inner.y + lower,
            ..inner
        };
        let state = if is_chosen { TIS_SELECTED } else { TIS_NORMAL };
        // SAFETY: the theme is open, the rectangles live until the calls return, and the
        // context gets back what it had.
        let drawn = with_theme(tabs, |theme| unsafe {
            let saved = SaveDC(context);
            let RECT {
                left,
                top,
                right,
                bottom,
            } = rect(inner);
            IntersectClipRect(context, left, top, right, bottom);
            let part = TABP_TABITEM.0;
            let drawn = DrawThemeBackground(theme, context, part, state.0, &rect(area), None);
            let _ = RestoreDC(context, saved);
            drawn.is_ok().then_some(())
        });
        if drawn.is_none() {
            theme.fill(context, rect(inner), theme.colors.background());
        }
        theme.color_disabled(context);
        draw_label(context, line, &text.text, font, has_focus && is_chosen);
    }
}

fn draw_dark(
    tabs: HWND,
    context: HDC,
    areas: &[(usize, &TabText, Area)],
    chosen: Option<usize>,
    is_enabled: bool,
    font: &Font,
    theme: &Theme,
) {
    let (width, height) = client_size(tabs);
    let pointer = {
        let mut place = POINT::default();
        // SAFETY: `place` is there for the calls to write into.
        unsafe {
            let _ = wm::GetCursorPos(&mut place);
            let _ = ScreenToClient(tabs, &mut place);
        }
        tab_at(tabs, place).filter(|_| is_enabled)
    };
    let (page, line) = (theme.colors.background(), theme.colors.tab_line());
    theme.fill(
        context,
        rect(Area {
            x: 0,
            y: 0,
            width,
            height,
        }),
        page,
    );
    let [top, ..] = tabs_insets(tabs);
    let row_end = areas.first().map_or(top, |(.., area)| area.y + area.height);
    let frame = |area: Area, ground: COLORREF| {
        theme.fill(context, rect(area), line);
        theme.fill(context, rect(within(area, 1)), ground);
    };
    let page_area = Area {
        x: 0,
        y: row_end,
        width,
        height: (height - row_end).max(0),
    };
    frame(page_area, page);
    let has_focus = shows_focus(tabs);
    let draw = |place: usize, text: &TabText, area: Area| {
        let is_chosen = chosen == Some(place);
        let is_on = text.is_enabled && is_enabled;
        let state = super::CheckState {
            is_hot: pointer == Some(place) && is_on,
            ..Default::default()
        };
        // The chosen one is larger, as that of Windows, and open to its page.
        let edge = if is_chosen { 2 } else { 0 };
        let whole = Area {
            x: area.x - edge,
            y: area.y - edge,
            width: area.width + 2 * edge,
            height: area.height + edge + 1,
        };
        let ground = if is_chosen {
            page
        } else {
            theme.colors.tab(state)
        };
        frame(whole, ground);
        if is_chosen {
            let open = Area {
                y: whole.y + whole.height - 1,
                height: 1,
                ..within(whole, 1)
            };
            theme.fill(context, rect(open), page);
        }
        theme.color(context);
        if !is_on {
            theme.color_disabled(context);
        }
        draw_label(
            context,
            within(area, 2),
            &text.text,
            font,
            has_focus && is_chosen,
        );
    };
    let is_chosen = |place: &usize| chosen == Some(*place);
    for (place, text, area) in areas.iter().filter(|(place, ..)| !is_chosen(place)) {
        draw(*place, text, *area);
    }
    for (place, text, area) in areas.iter().filter(|(place, ..)| is_chosen(place)) {
        draw(*place, text, *area);
    }
}

/// Draws the buttons that scroll the tabs where it is dark: each has an arrow, which is
/// dim where there is nothing further.
pub(crate) fn draw_tab_arrows(arrows: HWND, context: HDC, theme: &Theme) {
    let (width, height) = client_size(arrows);
    let (mut first, mut last) = (0_i32, 0_i32);
    let ends = (&raw mut first as usize, &raw mut last as isize);
    send(arrows, UDM_GETRANGE32, ends.0, ends.1);
    let position = send(arrows, UDM_GETPOS32, 0, 0) as i32;
    // SAFETY: takes nothing.
    let is_pressed = unsafe { GetCapture() } == arrows;
    let half = width / 2;
    for (x, is_last) in [(0, false), (half, true)] {
        let area = Area {
            x,
            y: 0,
            width: half,
            height,
        };
        let state = super::CheckState {
            is_pressed,
            ..Default::default()
        };
        theme.fill(context, rect(area), theme.colors.tab_line());
        theme.fill(context, rect(within(area, 1)), theme.colors.tab(state));
        let is_at_end = position == if is_last { last } else { first };
        let color = if is_at_end {
            theme.colors.tab_line()
        } else {
            theme.colors.text()
        };
        // A triangle, column by column.
        let depth = (height / 5).max(2);
        let start = x + (half - depth) / 2;
        for column in 0..depth {
            let reach = if is_last { depth - 1 - column } else { column };
            let part = RECT {
                left: start + column,
                top: height / 2 - reach,
                right: start + column + 1,
                bottom: height / 2 + reach + 1,
            };
            theme.fill(context, part, color);
        }
    }
}

// --------------------------------------------------------- procedures -----

/// Draws the control itself where the backend says so, else after it over it.
///
/// # Safety
///
/// The arguments are those of a window procedure, for `WM_PAINT` or `WM_PRINTCLIENT`.
unsafe fn paint(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    draw: impl Fn(HDC),
) -> LRESULT {
    let is_ours = tell(window, Message::IsDrawnHere) == Some(1);
    let is_print = message == wm::WM_PRINTCLIENT;
    let given = HDC(wparam.0 as *mut _);
    // SAFETY: by the contract of this function. The painting is ended where it has begun,
    // and the context is given back.
    unsafe {
        if is_ours && is_print {
            draw(given);
            return LRESULT(0);
        }
        if is_ours {
            let mut paint = PAINTSTRUCT::default();
            let context = BeginPaint(window, &mut paint);
            beside(context, client_size(window), draw, true);
            let _ = EndPaint(window, &paint);
            return LRESULT(0);
        }
        let answer = DefSubclassProc(window, message, wparam, lparam);
        if is_print {
            draw(given);
        } else {
            let context = GetDC(Some(window));
            draw(context);
            ReleaseDC(Some(window), context);
        }
        answer
    }
}

pub(super) unsafe extern "system" fn tabs_procedure(
    tabs: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    super::class::note_look(tabs, message);
    // SAFETY: the calls get what this function was called with.
    unsafe {
        match message {
            wm::WM_PAINT | wm::WM_PRINTCLIENT => {
                if let Some(arrows) = arrows(tabs) {
                    // To put it there twice changes nothing.
                    let _ = SetWindowSubclass(arrows, Some(arrows_procedure), 1, 0);
                }
                return paint(tabs, message, wparam, lparam, |context| {
                    tell(tabs, Message::DrawTabs(context));
                });
            }
            wm::WM_ERASEBKGND => {
                if tell(tabs, Message::Erase(HDC(wparam.0 as *mut _))) == Some(1) {
                    return LRESULT(1);
                }
            }
            wm::WM_LBUTTONDOWN | wm::WM_LBUTTONDBLCLK => {
                let (x, y) = (lparam.0 as i16, (lparam.0 >> 16) as i16);
                let place = POINT {
                    x: x.into(),
                    y: y.into(),
                };
                let is_closed = |tab| tell(tabs, Message::IsTabClosed(tab)) == Some(1);
                if tab_at(tabs, place).is_some_and(is_closed) {
                    return LRESULT(0);
                }
            }
            wm::WM_KEYDOWN => {
                let ways = [
                    (VK_LEFT, TabWay::Before),
                    (VK_RIGHT, TabWay::After),
                    (VK_HOME, TabWay::First),
                    (VK_END, TabWay::Last),
                ];
                let way = ways
                    .into_iter()
                    .find(|(key, _)| wparam.0 == usize::from(key.0));
                if let Some((_, way)) = way {
                    let mut others = [VK_CONTROL, VK_SHIFT, VK_MENU].into_iter();
                    if !others.any(|key| GetKeyState(key.0.into()) < 0) {
                        tell(tabs, Message::TabKey(way));
                    }
                    return LRESULT(0);
                }
            }
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(tabs, Some(tabs_procedure), id);
            }
            _ => {}
        }
        DefSubclassProc(tabs, message, wparam, lparam)
    }
}

/// That of the buttons that scroll the tabs.
unsafe extern "system" fn arrows_procedure(
    arrows: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: the calls get what this function was called with.
    unsafe {
        match message {
            wm::WM_PAINT | wm::WM_PRINTCLIENT => {
                let tabs = super::parent(arrows);
                if tell(tabs, Message::IsDrawnHere) == Some(1) {
                    let draw = |context| {
                        tell(tabs, Message::DrawTabArrows(arrows, context));
                    };
                    if message == wm::WM_PRINTCLIENT {
                        draw(HDC(wparam.0 as *mut _));
                    } else {
                        let mut paint = PAINTSTRUCT::default();
                        let context = BeginPaint(arrows, &mut paint);
                        beside(context, client_size(arrows), draw, true);
                        let _ = EndPaint(arrows, &paint);
                    }
                    return LRESULT(0);
                }
            }
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(arrows, Some(arrows_procedure), id);
            }
            _ => {}
        }
        DefSubclassProc(arrows, message, wparam, lparam)
    }
}
