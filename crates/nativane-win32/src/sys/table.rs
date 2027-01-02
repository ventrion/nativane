//! The control of a Table: a list view in report mode that knows only the number of
//! its rows (`LVS_OWNERDATA`) and asks for each text as it draws. In it is a header
//! control, whose items are the headings of the columns.
//!
//! The list view keeps which of its rows are selected. So nothing here is done for
//! each row but what goes through a part of a selection.

use std::cell::{Cell, RefCell};
use std::ops::Range;

use nativane_core::{SortOrder, TextAlign};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HDC, MapWindowPoints};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_POSTPAINT, CDDS_PREPAINT, CDIS_SELECTED, CDRF_NOTIFYITEMDRAW,
    CDRF_NOTIFYPOSTPAINT, CLR_NONE, HDF_SORTDOWN, HDF_SORTUP, HDHITTESTINFO, HDI_FORMAT, HDI_WIDTH,
    HDITEMW, HDLAYOUT, HDM_GETITEM, HDM_GETITEMCOUNT, HDM_GETITEMRECT, HDM_HITTEST, HDM_LAYOUT,
    HDM_SETITEM, HDN_ITEMCHANGEDA, HDN_ITEMCHANGEDW, HDN_ITEMCLICKW, HHT_ONHEADER,
    LIST_VIEW_ITEM_STATE_FLAGS, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCFMT_CENTER, LVCFMT_LEFT,
    LVCFMT_RIGHT, LVCOLUMNW, LVHITTESTINFO, LVHT_ONITEMICON, LVHT_ONITEMLABEL,
    LVHT_ONITEMSTATEICON, LVIF_STATE, LVIF_TEXT, LVIR_BOUNDS, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW,
    LVM_APPROXIMATEVIEWRECT, LVM_DELETECOLUMN, LVM_ENSUREVISIBLE, LVM_GETCOLUMNWIDTH,
    LVM_GETCOUNTPERPAGE, LVM_GETHEADER, LVM_GETITEMCOUNT, LVM_GETITEMRECT, LVM_GETITEMSTATE,
    LVM_GETNEXTITEM, LVM_GETSELECTEDCOUNT, LVM_GETTOPINDEX, LVM_INSERTCOLUMN, LVM_REDRAWITEMS,
    LVM_SCROLL, LVM_SETBKCOLOR, LVM_SETCOLUMN, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETITEMCOUNT, LVM_SETITEMSTATE, LVM_SETSELECTIONMARK, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR,
    LVM_SUBITEMHITTEST, LVN_COLUMNCLICK, LVN_ENDSCROLL, LVN_GETDISPINFO, LVN_ITEMCHANGED,
    LVN_ODCACHEHINT, LVN_ODFINDITEM, LVN_ODSTATECHANGED, LVNI_FOCUSED, LVNI_SELECTED,
    LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_SINGLESEL, LVSICF_NOSCROLL, NM_CUSTOMDRAW,
    NM_DBLCLK, NMCUSTOMDRAW, NMHDR, NMHEADERW, NMLISTVIEW, NMLVCUSTOMDRAW, NMLVDISPINFOW,
    NMLVODSTATECHANGE, SetWindowTheme, WM_MOUSELEAVE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{PCWSTR, PWSTR, w};

use super::check::CheckState;
use super::class::tell;
use super::{Area, Font, Message, Theme, client_size, contains, wide};
use crate::ranges::{length, without};
use crate::scale::Scale;

/// What a Table asks or tells the window around it.
pub(crate) enum Notice<'a> {
    /// It needs the text of a cell to draw it.
    Text(Asked<'a>),
    /// The user has selected or left these rows, or all with `None`.
    Selected(Option<Range<usize>>, bool),
    /// This row was double-clicked.
    Activated(usize),
    /// A heading was clicked, the one at this place.
    Clicked(usize),
    /// Other rows may be in view.
    Scrolled,
    /// It looks for the row that begins with what the user has typed.
    Search,
    /// It is about to draw its rows, here, on the ground that it has drawn. The answer
    /// [`ASK_FOR_ROWS`] has it ask for each.
    Draw(HDC, Area),
    /// It is about to draw a row.
    DrawRow(RowColors<'a>),
}

pub(crate) const ASK_FOR_ROWS: isize = CDRF_NOTIFYITEMDRAW as isize;

/// The colours of a row that is about to be drawn.
pub(crate) struct RowColors<'a>(&'a mut NMLVCUSTOMDRAW);

/// The answer to [`Notice::Search`] that there is none.
pub(crate) const NOT_FOUND: isize = -1;

/// A cell whose text is wanted.
pub(crate) struct Asked<'a>(&'a mut LVITEMW);

/// How many texts live until the oldest is given up. The list view may use two more
/// after it has asked for one, by its documentation.
const TEXTS: usize = 4;

thread_local! {
    /// Whether the backend itself changes a list view, which is then no input.
    static IS_QUIET: Cell<bool> = const { Cell::new(false) };
    /// The last texts that were answered, and which is the next to be given up.
    static ANSWERED: RefCell<([Vec<u16>; TEXTS], usize)> = RefCell::default();
}

impl RowColors<'_> {
    /// Has a row look as it should where it is dark. What Windows draws behind a row
    /// that is selected, while the control has not the focus, can hardly be seen there.
    pub fn darken(self, theme: &Theme) {
        let draw = &mut self.0.nmcd;
        let (list, row) = (draw.hdr.hwndFrom, draw.dwItemSpec);
        let is_enabled = super::is_enabled(list);
        if !is_enabled {
            self.0.clrText = theme.colors.table(false).1;
            self.0.clrTextBk = COLORREF(CLR_NONE.cast_unsigned());
        }
        let is_marked = is_selected(list, row) && super::focus() != list;
        if let Some((top, height)) = row_area(list, row).filter(|_| is_marked) {
            let area = RECT {
                left: 0,
                top,
                right: client_size(list).0,
                bottom: top + height,
            };
            theme.fill(draw.hdc, area, theme.colors.selected_row());
            draw.uItemState.0 &= !CDIS_SELECTED.0;
            self.0.clrTextBk = COLORREF(CLR_NONE.cast_unsigned());
        }
    }
}

impl Asked<'_> {
    /// The row, and which of the columns that are shown.
    pub fn cell(&self) -> (usize, usize) {
        let place = |number: i32| usize::try_from(number).unwrap_or(usize::MAX);
        (place(self.0.iItem), place(self.0.iSubItem))
    }

    pub fn answer(self, text: &str) {
        ANSWERED.with_borrow_mut(|(texts, next)| {
            let place = &mut texts[*next % TEXTS];
            place.clear();
            // A line break would be drawn as a box.
            let units = text.encode_utf16().map(|unit| match unit {
                0 => 0xfffd,
                0x09..=0x0d => 0x20,
                _ => unit,
            });
            place.extend(units.chain([0]));
            // The list view only reads it.
            self.0.pszText = PWSTR(place.as_mut_ptr());
            *next = (*next + 1) % TEXTS;
        });
    }
}

/// What a list view says with a `WM_NOTIFY`, if it means anything here.
///
/// The class of the sender decides how much there is to read. A code alone does not:
/// other controls have the same ones, and a control of the application any, with
/// nothing behind the header.
///
/// # Safety
///
/// `lparam` is that of a `WM_NOTIFY`.
pub(super) unsafe fn notice<'a>(lparam: LPARAM) -> Option<Message<'a>> {
    // SAFETY: by the contract of this function. For a list view, the code says what
    // follows the header, and nobody else uses it until the message is answered.
    unsafe {
        let header = (lparam.0 as *const NMHDR).as_ref()?;
        if super::class_name(header.hwndFrom) != "SysListView32" {
            return None;
        }
        let notice = match header.code {
            NM_CUSTOMDRAW => {
                let draw = (lparam.0 as *mut NMLVCUSTOMDRAW).as_mut()?;
                match draw.nmcd.dwDrawStage {
                    CDDS_PREPAINT => {
                        let (width, height) = client_size(header.hwndFrom);
                        let all = Area {
                            width,
                            height,
                            ..Area::default()
                        };
                        Notice::Draw(draw.nmcd.hdc, all)
                    }
                    CDDS_ITEMPREPAINT => Notice::DrawRow(RowColors(draw)),
                    _ => return None,
                }
            }
            LVN_GETDISPINFO => {
                let item = &mut (lparam.0 as *mut NMLVDISPINFOW).as_mut()?.item;
                if !item.mask.contains(LVIF_TEXT) {
                    return None;
                }
                Notice::Text(Asked(item))
            }
            LVN_ITEMCHANGED if !IS_QUIET.get() => {
                let change = (lparam.0 as *const NMLISTVIEW).as_ref()?;
                let is_selection = (change.uNewState ^ change.uOldState) & LVIS_SELECTED.0 != 0;
                // -1 stands for all rows.
                if !change.uChanged.contains(LVIF_STATE) || !(is_selection || change.iItem < 0) {
                    return None;
                }
                let row = usize::try_from(change.iItem).ok();
                let is_on = change.uNewState & LVIS_SELECTED.0 != 0;
                Notice::Selected(row.map(|row| row..row + 1), is_on)
            }
            LVN_ODSTATECHANGED if !IS_QUIET.get() => {
                let change = (lparam.0 as *const NMLVODSTATECHANGE).as_ref()?;
                let from = usize::try_from(change.iFrom).ok()?;
                let last = usize::try_from(change.iTo).ok()?;
                let is_on = change.uNewState.0 & LVIS_SELECTED.0 != 0;
                Notice::Selected(Some(from..last + 1), is_on)
            }
            NM_DBLCLK => {
                // Below the last row there is none.
                let row = (lparam.0 as *const NMLISTVIEW).as_ref()?.iItem;
                Notice::Activated(usize::try_from(row).ok()?)
            }
            LVN_COLUMNCLICK => {
                let column = (lparam.0 as *const NMLISTVIEW).as_ref()?.iSubItem;
                Notice::Clicked(usize::try_from(column).ok()?)
            }
            LVN_ODCACHEHINT | LVN_ENDSCROLL => Notice::Scrolled,
            LVN_ODFINDITEM => Notice::Search,
            _ => return None,
        };
        Some(Message::Table(header.hwndFrom, notice))
    }
}

/// Changes a list view without that being input.
pub(crate) fn quietly<T>(work: impl FnOnce() -> T) -> T {
    let before = IS_QUIET.replace(true);
    let result = work();
    IS_QUIET.set(before);
    result
}

fn send(list: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: none of the callers sends a pointer that is not valid until the call
    // returns. Windows refuses a handle that is none.
    unsafe { wm::SendMessageW(list, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

/// -1 stands for none, or for all.
const NO_ROW: usize = usize::MAX;

/// What a new list view needs before anything else is done with it.
pub(crate) fn prepare_table(list: HWND) {
    let styles = (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as usize;
    send(list, LVM_SETEXTENDEDLISTVIEWSTYLE, styles, styles as isize);
    // The header is there for certain once there was a column.
    insert_column(list, 0, &Heading::default());
    if let Some(header) = header(list) {
        // SAFETY: the procedure is a function of this module. It takes itself out when
        // the header goes, which does so with the list view.
        unsafe {
            let _ = SetWindowSubclass(header, Some(header_procedure), 1, list.0 as usize);
        }
    }
    send(list, LVM_DELETECOLUMN, 0, 0);
}

/// The window with the headings.
pub(crate) fn header(list: HWND) -> Option<HWND> {
    let header = HWND(send(list, LVM_GETHEADER, 0, 0) as *mut _);
    (!header.is_invalid()).then_some(header)
}

/// Gives the list view and its header the look and the colours of the theme.
pub(crate) fn dress_table(list: HWND, theme: &Theme) {
    let (own, of_header) = match (theme.is_dark, theme.colors.is_contrast()) {
        (true, _) => (w!("DarkMode_Explorer"), w!("DarkMode_ItemsView")),
        // As in the windows of folders.
        (false, false) => (w!("Explorer"), PCWSTR::null()),
        (false, true) => (PCWSTR::null(), PCWSTR::null()),
    };
    // SAFETY: the names are static, or there is none.
    unsafe {
        let _ = SetWindowTheme(list, own, PCWSTR::null());
        if let Some(header) = header(list) {
            let _ = SetWindowTheme(header, of_header, PCWSTR::null());
        }
    }
    color_table(list, theme);
}

/// Gives the list view the colours alone. It takes those of its look whenever it is told
/// that this is another one, which may be later.
pub(crate) fn color_table(list: HWND, theme: &Theme) {
    let (ground, text) = theme.colors.table(super::is_enabled(list));
    send(list, LVM_SETBKCOLOR, 0, ground.0 as isize);
    send(list, LVM_SETTEXTBKCOLOR, 0, ground.0 as isize);
    send(list, LVM_SETTEXTCOLOR, 0, text.0 as isize);
    super::repaint_all(list);
}

/// Has the user select several rows, or one at most.
pub(crate) fn set_multiple(list: HWND, is_multiple: bool) {
    // SAFETY: take a handle, valid or not, and numbers.
    unsafe {
        let old = wm::GetWindowLongPtrW(list, wm::GWL_STYLE);
        let single = LVS_SINGLESEL as isize;
        let new = if is_multiple {
            old & !single
        } else {
            old | single
        };
        if new != old {
            wm::SetWindowLongPtrW(list, wm::GWL_STYLE, new);
        }
    }
}

fn is_multiple(list: HWND) -> bool {
    has_style(list, LVS_SINGLESEL).is_some_and(|is_single| !is_single)
}

fn has_style(list: HWND, style: u32) -> Option<bool> {
    // SAFETY: takes a handle, valid or not, and a number.
    let styles = unsafe { wm::GetWindowLongPtrW(list, wm::GWL_STYLE) };
    (styles != 0).then_some(styles as u32 & style != 0)
}

// -------------------------------------------------------------- columns -----

/// What the header shows of a column. The text is one line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Heading {
    pub text: String,
    pub align: TextAlign,
    pub sort: SortOrder,
}

impl Default for Heading {
    fn default() -> Heading {
        Heading {
            text: String::new(),
            align: TextAlign::Start,
            sort: SortOrder::None,
        }
    }
}

/// Gives the message a column to read, whose text lives as long.
fn with_column(heading: &Heading, work: impl FnOnce(&LVCOLUMNW) -> isize) -> isize {
    let mut text = wide(&heading.text);
    let column = LVCOLUMNW {
        mask: LVCF_FMT | LVCF_TEXT,
        fmt: match heading.align {
            TextAlign::Start => LVCFMT_LEFT,
            TextAlign::Center => LVCFMT_CENTER,
            TextAlign::End => LVCFMT_RIGHT,
        },
        pszText: PWSTR(text.as_mut_ptr()),
        ..Default::default()
    };
    work(&column)
}

fn insert_column(list: HWND, place: usize, heading: &Heading) {
    with_column(heading, |column| {
        let column = LVCOLUMNW {
            mask: column.mask | LVCF_WIDTH,
            ..*column
        };
        send(list, LVM_INSERTCOLUMN, place, &raw const column as isize)
    });
}

/// Gives the list view these columns in place of those that it has, all without a
/// width.
pub(crate) fn set_columns(list: HWND, headings: &[Heading]) {
    let count = header(list).map_or(0, |header| send(header, HDM_GETITEMCOUNT, 0, 0));
    // The first column is always at the left, whatever it asks for, but a later one
    // that becomes the first keeps its place. So there is another before it, until
    // all are there. With that there also is a column at any time.
    insert_column(list, 0, &Heading::default());
    for _ in 0..count.max(0) {
        send(list, LVM_DELETECOLUMN, 1, 0);
    }
    for (place, heading) in headings.iter().enumerate() {
        insert_column(list, place + 1, heading);
    }
    send(list, LVM_DELETECOLUMN, 0, 0);
    for (place, heading) in headings.iter().enumerate() {
        set_arrow(list, place, heading.sort);
    }
}

/// Changes the text and the arrow of a column, but not where its texts are.
pub(crate) fn set_heading(list: HWND, place: usize, heading: &Heading) {
    with_column(heading, |column| {
        let column = LVCOLUMNW {
            mask: LVCF_TEXT,
            ..*column
        };
        send(list, LVM_SETCOLUMN, place, &raw const column as isize)
    });
    set_arrow(list, place, heading.sort);
}

fn set_arrow(list: HWND, place: usize, sort: SortOrder) {
    let Some(header) = header(list) else {
        return;
    };
    let mut item = HDITEMW {
        mask: HDI_FORMAT,
        ..Default::default()
    };
    send(header, HDM_GETITEM, place, &raw mut item as isize);
    item.fmt.0 &= !(HDF_SORTUP.0 | HDF_SORTDOWN.0);
    item.fmt.0 |= match sort {
        SortOrder::None => 0,
        SortOrder::Ascending => HDF_SORTUP.0,
        SortOrder::Descending => HDF_SORTDOWN.0,
    };
    send(header, HDM_SETITEM, place, &raw const item as isize);
}

/// Gives a column a width, if it has another one.
pub(crate) fn set_column_width(list: HWND, place: usize, width: i32) {
    if send(list, LVM_GETCOLUMNWIDTH, place, 0) != width as isize {
        send(list, LVM_SETCOLUMNWIDTH, place, width as isize);
    }
}

/// Where a heading is in the control.
pub(crate) fn heading_area(list: HWND, place: usize) -> Option<Area> {
    let header = header(list)?;
    let mut corners = item_area(header, place)?;
    // SAFETY: the points are there for the call to change.
    unsafe { MapWindowPoints(Some(header), Some(list), &mut corners) };
    let [from, to] = corners;
    Some(Area {
        x: from.x,
        y: from.y,
        width: to.x - from.x,
        height: to.y - from.y,
    })
}

/// The corners of an item of a header, in this.
fn item_area(header: HWND, place: usize) -> Option<[POINT; 2]> {
    let mut area = RECT::default();
    let is_there = send(header, HDM_GETITEMRECT, place, &raw mut area as isize) != 0;
    is_there.then_some([
        POINT {
            x: area.left,
            y: area.top,
        },
        POINT {
            x: area.right,
            y: area.bottom,
        },
    ])
}

/// How high the headings and how high a row is.
pub(crate) fn table_heights(list: HWND) -> (i32, i32) {
    let mut area = RECT {
        right: 1000,
        bottom: 1000,
        ..Default::default()
    };
    let mut place = wm::WINDOWPOS::default();
    let layout = HDLAYOUT {
        prc: &raw mut area,
        pwpos: &raw mut place,
    };
    if let Some(header) = header(list) {
        send(header, HDM_LAYOUT, 0, &raw const layout as isize);
    }
    // The upper half of the answer is how high the control would be. A part of it is
    // the same for any number of rows.
    let height = |rows| send(list, LVM_APPROXIMATEVIEWRECT, rows, -1) as u32 >> 16;
    let row = height(110).saturating_sub(height(10)) / 100;
    (place.cy, row as i32)
}

/// Whether the user is dragging the edge of a heading.
pub(crate) fn is_heading_dragged(list: HWND) -> bool {
    // SAFETY: takes nothing.
    header(list).is_some_and(|header| contains(header, unsafe { GetCapture() }))
}

/// Has the header tell of a click on a heading, as after one of the user.
pub(crate) fn click_heading(list: HWND, place: usize) {
    let Some(header) = header(list) else {
        return;
    };
    let click = NMHEADERW {
        hdr: NMHDR {
            hwndFrom: header,
            idFrom: 0,
            code: HDN_ITEMCLICKW,
        },
        iItem: place as i32,
        ..Default::default()
    };
    send(list, wm::WM_NOTIFY, 0, &raw const click as isize);
}

// ----------------------------------------------------------------- rows -----

/// Gives the list view this many rows. The first one in view stays, as far as there
/// still are so many.
pub(crate) fn set_row_count(list: HWND, count: usize) {
    keep_first_row(list, || {
        send(list, LVM_SETITEMCOUNT, count, LVSICF_NOSCROLL as isize);
    });
}

fn keep_first_row(list: HWND, work: impl FnOnce()) {
    let first = first_row(list);
    work();
    loop {
        let now = first_row(list);
        let Some((_, height)) = row_area(list, now).filter(|_| now != first) else {
            return;
        };
        // In steps, as the way to the row may not fit into 32 bits.
        let most = i64::from(i32::MAX / 2 / height);
        let rows = (first as i64 - now as i64).clamp(-most, most);
        send(list, LVM_SCROLL, 0, (rows * i64::from(height)) as isize);
        if first_row(list) == now {
            return;
        }
    }
}

fn row_count(list: HWND) -> usize {
    usize::try_from(send(list, LVM_GETITEMCOUNT, 0, 0)).unwrap_or(0)
}

fn first_row(list: HWND) -> usize {
    usize::try_from(send(list, LVM_GETTOPINDEX, 0, 0)).unwrap_or(0)
}

/// How many rows can be in view whole.
fn rows_per_page(list: HWND) -> usize {
    usize::try_from(send(list, LVM_GETCOUNTPERPAGE, 0, 0)).unwrap_or(0)
}

/// The top and the height of a row.
fn row_area(list: HWND, row: usize) -> Option<(i32, i32)> {
    let mut area = RECT {
        left: LVIR_BOUNDS as i32,
        ..Default::default()
    };
    let is_there = send(list, LVM_GETITEMRECT, row, &raw mut area as isize) != 0;
    let height = area.bottom - area.top;
    (is_there && height > 0).then_some((area.top, height))
}

/// The rows of which something is in view.
pub(crate) fn rows_in_view(list: HWND) -> Range<usize> {
    let first = first_row(list);
    let Some((top, height)) = row_area(list, first) else {
        return 0..0;
    };
    let room = client_size(list).1 - top;
    if room <= 0 {
        return 0..0;
    }
    let rows = room.cast_unsigned().div_ceil(height.cast_unsigned());
    first..(first + rows as usize).min(row_count(list)).max(first)
}

/// Has a row drawn again.
pub(crate) fn redraw_row(list: HWND, row: usize) {
    send(list, LVM_REDRAWITEMS, row, row as isize);
}

/// The row at a place on the screen, which may be behind its last cell.
pub(crate) fn row_at(list: HWND, place: (i32, i32)) -> Option<usize> {
    let (x, y) = super::place_in_content(list, place)?;
    row_under(list, POINT { x, y })
}

fn row_under(list: HWND, pt: POINT) -> Option<usize> {
    let mut hit = LVHITTESTINFO {
        pt,
        ..Default::default()
    };
    send(list, LVM_SUBITEMHITTEST, 0, &raw mut hit as isize);
    let on_item = LVHT_ONITEMICON.0 | LVHT_ONITEMLABEL.0 | LVHT_ONITEMSTATEICON.0;
    let is_on = hit.flags.0 & on_item != 0;
    usize::try_from(hit.iItem).ok().filter(|_| is_on)
}

/// Scrolls to the row that the keyboard is on, or the first that is selected, and
/// returns how far below the top of the Table it ends.
pub(crate) fn show_focused_row(list: HWND) -> Option<i32> {
    let next = |state: u32| send(list, LVM_GETNEXTITEM, NO_ROW, state as isize);
    let row = [LVNI_FOCUSED, LVNI_SELECTED].into_iter().map(next);
    let row = row.filter_map(|row| usize::try_from(row).ok()).next()?;
    show_row(list, row);
    row_area(list, row).map(|(top, height)| top + height)
}

/// Scrolls no further than needed to show a row whole.
pub(crate) fn show_row(list: HWND, row: usize) {
    send(list, LVM_ENSUREVISIBLE, row, 0);
}

// ------------------------------------------------------------ selection -----

pub(crate) fn has_selection(list: HWND) -> bool {
    send(list, LVM_GETSELECTEDCOUNT, 0, 0) > 0
}

pub(crate) fn is_selected(list: HWND, row: usize) -> bool {
    send(list, LVM_GETITEMSTATE, row, LVIS_SELECTED.0 as isize) != 0
}

/// The rows that are selected, in ascending order. The list view has no message that
/// gives a range, and to ask for each of 100,000 rows takes a quarter of a second. So
/// `guess` is what they should be by all that it has told, and is looked at first.
pub(crate) fn selected_rows(list: HWND, guess: &[Range<usize>]) -> Vec<Range<usize>> {
    let left = usize::try_from(send(list, LVM_GETSELECTEDCOUNT, 0, 0)).unwrap_or(0);
    if is_selection(list, guess, left) {
        return guess.to_vec();
    }
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut row = NO_ROW;
    for _ in 0..left {
        row = next_selected(list, row);
        if row == NO_ROW {
            break;
        }
        match ranges.last_mut() {
            Some(last) if last.end == row => last.end += 1,
            _ => ranges.push(row..row + 1),
        }
    }
    ranges
}

fn next_selected(list: HWND, row: usize) -> usize {
    send(list, LVM_GETNEXTITEM, row, LVNI_SELECTED as isize).cast_unsigned()
}

/// Whether the `count` rows that are selected are these: there are as many, and none is
/// between two of the ranges.
fn is_selection(list: HWND, ranges: &[Range<usize>], count: usize) -> bool {
    let mut before = NO_ROW;
    let mut has_gaps = ranges.iter().map(|range| {
        let is_right = next_selected(list, before) == range.start;
        before = range.end - 1;
        is_right
    });
    length(ranges) == count
        && has_gaps.all(|is_right| is_right)
        && (count == 0 || next_selected(list, before) == NO_ROW)
}

fn set_state(list: HWND, row: usize, state: LIST_VIEW_ITEM_STATE_FLAGS, is_on: bool) {
    let item = LVITEMW {
        state: if is_on { state } else { Default::default() },
        stateMask: state,
        ..Default::default()
    };
    send(list, LVM_SETITEMSTATE, row, &raw const item as isize);
}

/// Whether the user can select all rows of a Table.
pub(crate) fn takes_all_rows(list: HWND) -> bool {
    is_multiple(list) && super::is_enabled(list)
}

/// Selects all rows, where several can be.
pub(crate) fn select_all_rows(list: HWND) {
    set_state(list, NO_ROW, LVIS_SELECTED, true);
}

/// Selects these rows and no other. `old` is what is selected. The list view knows no
/// message for a range, so this takes the way with the fewest rows: from what is
/// selected, from none or from all.
pub(crate) fn select_rows(list: HWND, old: &[Range<usize>], new: &[Range<usize>]) {
    if old == new {
        return;
    }
    let all: Vec<Range<usize>> = std::iter::once(0..row_count(list)).collect();
    let (more, fewer) = (without(new, old), without(old, new));
    let rest = without(&all, new);
    let from_old = length(&more) + length(&fewer);
    let set = |ranges: &[Range<usize>], is_on| {
        for row in ranges.iter().cloned().flatten() {
            set_state(list, row, LVIS_SELECTED, is_on);
        }
    };
    if is_multiple(list) && length(&rest) < from_old.min(length(new)) {
        set_state(list, NO_ROW, LVIS_SELECTED, true);
        set(&rest, false);
    } else if !is_multiple(list) || length(new) < from_old {
        set_state(list, NO_ROW, LVIS_SELECTED, false);
        set(new, true);
    } else {
        set(&fewer, false);
        set(&more, true);
    }
    // The keys go on from what is selected, and not from where it was before.
    let focused = send(list, LVM_GETNEXTITEM, NO_ROW, LVNI_FOCUSED as isize).cast_unsigned();
    let is_there = new.iter().any(|range| range.contains(&focused));
    if let Some(first) = new.first().filter(|_| !is_there) {
        set_state(list, first.start, LVIS_FOCUSED, true);
        send(list, LVM_SETSELECTIONMARK, 0, first.start as isize);
    }
}

// -------------------------------------------------------------- drawing -----

/// A part of the header that is to be drawn.
pub(crate) enum HeaderPart {
    /// The drawing begins. The answer [`ASK_FOR_HEADINGS`] has the others follow.
    Start,
    Heading(usize, CheckState),
    /// What is behind the last heading.
    Rest,
}

pub(crate) const ASK_FOR_HEADINGS: isize = (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize;

/// The space beside the text of a heading, in logical pixels, about as Windows has it.
pub(crate) const HEADING_MARGIN: f64 = 6.0;

/// Draws a heading, for a dark look, in which Windows has black texts.
pub(crate) fn draw_heading(
    context: HDC,
    area: Area,
    heading: &Heading,
    state: CheckState,
    font: &Font,
    theme: &Theme,
    dpi: u32,
) {
    let scale = Scale::of(dpi);
    let (ground, edge) = theme.colors.heading(state);
    let whole = RECT {
        left: area.x,
        top: area.y,
        right: area.x + area.width,
        bottom: area.y + area.height,
    };
    theme.fill(context, whole, ground);
    let line = scale.up(1.0);
    let end = RECT {
        left: whole.right - line,
        ..whole
    };
    theme.fill(context, end, edge);
    let margin = scale.up(HEADING_MARGIN);
    let (width, height) = super::text_size(font, &heading.text, None);
    let room = (area.width - 2 * margin).max(0);
    let left = match heading.align {
        TextAlign::Start => 0,
        TextAlign::Center => (room - width) / 2,
        TextAlign::End => room - width,
    };
    let place = Area {
        x: area.x + margin + left.max(0),
        y: area.y + (area.height - height) / 2,
        width: width.min(room),
        height,
    };
    theme.color(context);
    super::draw_line(context, font, &heading.text, place);
    if heading.sort == SortOrder::None {
        return;
    }
    // Where Windows has it: in the middle, above the text.
    let rows = scale.up(3.0);
    let middle = area.x + area.width / 2;
    for row in 0..rows {
        let half = match heading.sort {
            SortOrder::Ascending => row,
            _ => rows - 1 - row,
        };
        let part = RECT {
            left: middle - half,
            top: area.y + line + row,
            right: middle + half + 1,
            bottom: area.y + line + row + 1,
        };
        theme.fill(context, part, theme.colors.text());
    }
}

/// Fills what is behind the last heading.
pub(crate) fn draw_behind_headings(context: HDC, area: Area, theme: &Theme) {
    let area = RECT {
        left: area.x,
        top: area.y,
        right: area.x + area.width,
        bottom: area.y + area.height,
    };
    let (ground, _) = theme.colors.heading(CheckState::default());
    theme.fill(context, area, ground);
}

// ----------------------------------------------------------- procedures -----

/// Whether the wheel, turned this way, would still scroll the rows, and whether it can
/// scroll them at all.
fn has_rows_left(list: HWND, wparam: WPARAM) -> (bool, bool) {
    let is_back = (wparam.0 >> 16) as u16 as i16 > 0;
    let first = first_row(list);
    // In numbers of rows: where the last one is, in pixels, may not fit into 32 bits.
    let has_last_whole = || first.saturating_add(rows_per_page(list)) >= row_count(list);
    let is_there = if is_back {
        first > 0
    } else {
        !has_last_whole()
    };
    (is_there, first > 0 || !has_last_whole())
}

/// What a list view does differently than Windows has it: Ctrl+A selects all, letters
/// search nothing, and the wheel moves nothing else at its end.
pub(super) unsafe extern "system" fn table_procedure(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    super::class::note_look(list, message);
    // SAFETY: the calls get what this function was called with, and what a message
    // points to is there until this returns.
    unsafe {
        let default = || DefSubclassProc(list, message, wparam, lparam);
        match message {
            wm::WM_KEYDOWN if wparam.0 == usize::from(b'A') => {
                let is_held = |key: u16| GetKeyState(key.into()) < 0;
                let others = is_held(VK_SHIFT.0) || is_held(VK_MENU.0);
                if is_held(VK_CONTROL.0) && !others && is_multiple(list) {
                    select_all_rows(list);
                    return LRESULT(0);
                }
            }
            wm::WM_CHAR => return LRESULT(0),
            // It would select none, and then the menu opens.
            wm::WM_RBUTTONDOWN | wm::WM_RBUTTONDBLCLK
                if row_under(list, place_in(lparam)).is_none()
                    && tell(list, Message::KeepsRows) == Some(1) =>
            {
                super::set_focus(list);
                return LRESULT(0);
            }
            // Sideways and in parts of a row, the list view does it itself.
            wm::WM_MOUSEWHEEL => {
                let (is_there, can_scroll) = has_rows_left(list, wparam);
                return match (is_there, can_scroll) {
                    (true, _) => default(),
                    (false, true) => LRESULT(0),
                    // On to what is around it, as every window does with it that has
                    // no use for it.
                    (false, false) => wm::DefWindowProcW(list, message, wparam, lparam),
                };
            }
            wm::WM_SIZE | wm::WM_THEMECHANGED | wm::WM_SYSCOLORCHANGE => {
                let answer = default();
                let is_size = message == wm::WM_SIZE;
                tell(
                    list,
                    if is_size {
                        Message::Sized
                    } else {
                        Message::Theme
                    },
                );
                return answer;
            }
            // The rows get another height, and the header does not know of it.
            wm::WM_SETFONT => {
                keep_first_row(list, || {
                    default();
                });
                if let Some(header) = header(list) {
                    wm::SendMessageW(header, message, Some(wparam), Some(lparam));
                }
                return LRESULT(0);
            }
            wm::WM_NOTIFY => {
                let Some(from) = (lparam.0 as *const NMHDR).as_ref() else {
                    return default();
                };
                if Some(from.hwndFrom) != header(list) {
                    return default();
                }
                match from.code {
                    NM_CUSTOMDRAW => {
                        let draw = lparam.0 as *const NMCUSTOMDRAW;
                        if let Some(answer) = draw.as_ref().and_then(|draw| draw_part(list, draw)) {
                            return LRESULT(answer);
                        }
                    }
                    HDN_ITEMCHANGEDW | HDN_ITEMCHANGEDA if !IS_QUIET.get() => {
                        let answer = default();
                        if let Some(change) = (lparam.0 as *const NMHEADERW).as_ref()
                            && let Some(item) = change.pitem.as_ref()
                            && item.mask.contains(HDI_WIDTH)
                            && let Ok(place) = usize::try_from(change.iItem)
                        {
                            tell(list, Message::Widened(place, item.cxy));
                        }
                        return answer;
                    }
                    _ => {}
                }
            }
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(list, Some(table_procedure), id);
            }
            _ => {}
        }
        default()
    }
}

/// Where in a control a message of the mouse is about.
fn place_in(lparam: LPARAM) -> POINT {
    POINT {
        x: (lparam.0 as u16 as i16).into(),
        y: ((lparam.0 >> 16) as u16 as i16).into(),
    }
}

/// Lets the backend draw a part of the header, if it wants to.
fn draw_part(list: HWND, draw: &NMCUSTOMDRAW) -> Option<isize> {
    let header = draw.hdr.hwndFrom;
    let (width, height) = client_size(header);
    let whole = Area {
        width,
        height,
        ..Area::default()
    };
    let (part, area) = match draw.dwDrawStage {
        CDDS_PREPAINT => (HeaderPart::Start, whole),
        CDDS_ITEMPREPAINT => {
            let state = CheckState::of(draw.uItemState);
            (
                HeaderPart::Heading(draw.dwItemSpec, state),
                Area::from(draw.rc),
            )
        }
        CDDS_POSTPAINT => {
            let count = usize::try_from(send(header, HDM_GETITEMCOUNT, 0, 0)).unwrap_or(0);
            let last = count
                .checked_sub(1)
                .and_then(|last| item_area(header, last));
            let end = last.map_or(0, |[_, to]| to.x);
            let rest = Area {
                x: end,
                width: (width - end).max(0),
                ..whole
            };
            (HeaderPart::Rest, rest)
        }
        _ => return None,
    };
    tell(list, Message::DrawHeader(draw.hdc, area, part))
}

/// A heading does not react to the user unless the application hears its click. Its
/// edges can be dragged in any case. While it has the mouse, the columns keep the
/// widths that they have. `list` is the control that the header is in.
unsafe extern "system" fn header_procedure(
    header: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    list: usize,
) -> LRESULT {
    // SAFETY: the calls get what this function was called with, and a place that is
    // there until the call returns.
    unsafe {
        let is_idle = || {
            if contains(header, GetCapture()) {
                return false;
            }
            let mut hit = HDHITTESTINFO {
                pt: place_in(lparam),
                ..Default::default()
            };
            send(header, HDM_HITTEST, 0, &raw mut hit as isize);
            let Ok(place) = usize::try_from(hit.iItem) else {
                return false;
            };
            let is_clickable = || tell(HWND(list as *mut _), Message::IsClickable(place));
            hit.flags == HHT_ONHEADER && is_clickable() != Some(1)
        };
        match message {
            wm::WM_LBUTTONDOWN | wm::WM_LBUTTONDBLCLK if is_idle() => return LRESULT(0),
            // It would light up.
            wm::WM_MOUSEMOVE if is_idle() => {
                return DefSubclassProc(header, WM_MOUSELEAVE, WPARAM(0), LPARAM(0));
            }
            // Let go or taken away: the widths follow now.
            wm::WM_LBUTTONUP | wm::WM_CAPTURECHANGED => {
                let answer = DefSubclassProc(header, message, wparam, lparam);
                tell(HWND(list as *mut _), Message::Sized);
                return answer;
            }
            wm::WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(header, Some(header_procedure), id);
            }
            _ => {}
        }
        DefSubclassProc(header, message, wparam, lparam)
    }
}
