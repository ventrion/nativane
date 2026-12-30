//! The control of a Checkbox: its mark, and its look on a dark background. A
//! Toggle is such a control too, drawn by [`switch`](super::switch), and so is
//! the button of an option of a RadioGroup, with a round box.

use windows::Win32::Foundation::{HWND, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{DrawFocusRect, HDC};
use windows::Win32::UI::Controls::{
    BP_CHECKBOX, BP_RADIOBUTTON, BST_CHECKED, BST_HOT, BST_UNCHECKED, BUTTONPARTS,
    CBS_CHECKEDNORMAL, CBS_UNCHECKEDNORMAL, CDIS_DISABLED, CDIS_FOCUS, CDIS_HOT, CDIS_SELECTED,
    CDIS_SHOWKEYBOARDCUES, CloseThemeData, DrawThemeBackground, GetThemePartSize, HTHEME,
    NMCUSTOMDRAW_DRAW_STATE_FLAGS, TS_DRAW,
};
use windows::Win32::UI::HiDpi::OpenThemeDataForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_GETSTATE, BM_SETCHECK, BST_FOCUS, BST_PUSHED, SendMessageW, UISF_HIDEFOCUS,
    WM_QUERYUISTATE,
};
use windows::core::w;

use super::{Area, Font, draw_text, text_size, zero_width};

pub(crate) fn is_checked(control: HWND) -> bool {
    // SAFETY: the message has no pointers.
    let state = unsafe { SendMessageW(control, BM_GETCHECK, None, None) };
    state.0 == BST_CHECKED.0 as isize
}

/// Sets the mark. The control tells nobody.
pub(crate) fn set_checked(control: HWND, is_checked: bool) {
    let state = if is_checked {
        BST_CHECKED
    } else {
        BST_UNCHECKED
    };
    // SAFETY: the message has no pointers.
    unsafe { SendMessageW(control, BM_SETCHECK, Some(WPARAM(state.0 as usize)), None) };
}

/// What the user does with a Checkbox or a Toggle that is to be drawn.
#[derive(Clone, Copy, Default)]
pub(crate) struct CheckState {
    pub(super) is_hot: bool,
    pub(super) is_pressed: bool,
    pub is_disabled: bool,
    /// It has the focus, and the user has touched the keyboard.
    pub(super) shows_focus: bool,
}

impl CheckState {
    pub(super) fn of(state: NMCUSTOMDRAW_DRAW_STATE_FLAGS) -> CheckState {
        CheckState {
            is_hot: state.contains(CDIS_HOT),
            is_pressed: state.contains(CDIS_SELECTED),
            is_disabled: state.contains(CDIS_DISABLED),
            shows_focus: state.contains(CDIS_FOCUS) && state.contains(CDIS_SHOWKEYBOARDCUES),
        }
    }
}

/// What the user does with a button, as the button itself says, for one that
/// does not ask how it is to be drawn.
pub(crate) fn check_state(control: HWND) -> CheckState {
    // SAFETY: the messages have no pointers.
    let [state, cues] = [BM_GETSTATE, WM_QUERYUISTATE]
        .map(|message| unsafe { SendMessageW(control, message, None, None) }.0 as u32);
    CheckState {
        is_hot: state & BST_HOT != 0,
        is_pressed: state & BST_PUSHED != 0,
        // SAFETY: takes a handle, valid or not.
        is_disabled: !unsafe { IsWindowEnabled(control) }.as_bool(),
        shows_focus: state & BST_FOCUS != 0 && cues & UISF_HIDEFOCUS == 0,
    }
}

/// Does something with the look that Windows has for the box of a Checkbox.
/// `None` if it has none, as in a contrast theme.
fn with_theme<T>(control: HWND, work: impl FnOnce(HTHEME) -> Option<T>) -> Option<T> {
    // Not that of the control itself, which has none for a while after its style
    // was changed.
    // SAFETY: the name is static, and the theme is closed once.
    unsafe {
        let theme = OpenThemeDataForDpi(Some(control), w!("Button"), super::dpi(control));
        if theme.is_invalid() {
            return None;
        }
        let result = work(theme);
        let _ = CloseThemeData(theme);
        result
    }
}

/// Whether Windows draws a button with a theme, and then asks how.
pub(super) fn is_themed(control: HWND) -> bool {
    with_theme(control, |_| Some(())).is_some()
}

fn part_size(theme: HTHEME, part: BUTTONPARTS, state: i32) -> Option<(i32, i32)> {
    // SAFETY: the theme is open.
    let size = unsafe { GetThemePartSize(theme, None, part.0, state, None, TS_DRAW) };
    size.ok().map(|size| (size.cx, size.cy))
}

/// The size of the box alone.
pub(crate) fn box_size(control: HWND) -> Option<(i32, i32)> {
    with_theme(control, |theme| {
        part_size(theme, BP_CHECKBOX, CBS_UNCHECKEDNORMAL.0)
    })
}

/// Draws a Checkbox as Windows does, but with the colour of the text that the
/// context has: Windows takes black, whatever its window answers. Returns whether it
/// could.
pub(crate) fn draw_check(
    control: HWND,
    context: HDC,
    area: Area,
    state: CheckState,
    text: &str,
    font: &Font,
) -> bool {
    draw_box(BP_CHECKBOX, control, context, area, state, text, font)
}

/// The same for the button of an option.
pub(crate) fn draw_radio(
    control: HWND,
    context: HDC,
    area: Area,
    state: CheckState,
    text: &str,
    font: &Font,
) -> bool {
    draw_box(BP_RADIOBUTTON, control, context, area, state, text, font)
}

fn draw_box(
    part: BUTTONPARTS,
    control: HWND,
    context: HDC,
    area: Area,
    state: CheckState,
    text: &str,
    font: &Font,
) -> bool {
    // The states of a round box have the numbers of those of a square one.
    let first = if is_checked(control) {
        CBS_CHECKEDNORMAL
    } else {
        CBS_UNCHECKEDNORMAL
    };
    let kind = first.0
        + match state {
            CheckState {
                is_disabled: true, ..
            } => 3,
            CheckState {
                is_pressed: true, ..
            } => 2,
            CheckState { is_hot: true, .. } => 1,
            _ => 0,
        };
    let width = with_theme(control, |theme| {
        let (width, height) = part_size(theme, part, kind)?;
        let top = area.y + (area.height - height) / 2;
        let place = RECT {
            left: area.x,
            top,
            right: area.x + width,
            bottom: top + height,
        };
        // SAFETY: the theme is open, Windows refuses a context that is none, and
        // the rectangle lives until the call returns.
        let drawn = unsafe { DrawThemeBackground(theme, context, part.0, kind, &place, None) };
        drawn.is_ok().then_some(width)
    });
    let Some(box_width) = width else {
        return false;
    };
    if text.is_empty() {
        return true;
    }
    let (width, height) = text_size(font, text, None);
    let place = Area {
        x: area.x + box_width + zero_width(font) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    draw_text(context, font, text, false, place);
    if state.shows_focus {
        let around = RECT {
            left: place.x - 1,
            top: place.y,
            right: place.x + place.width + 1,
            bottom: place.y + place.height,
        };
        // SAFETY: the rectangle lives until the call returns.
        let _ = unsafe { DrawFocusRect(context, &around) };
    }
    true
}
