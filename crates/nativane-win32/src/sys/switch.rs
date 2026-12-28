//! The control of a Toggle, which Windows has none of: a check box that is drawn
//! here, whole, like the switch in the settings of Windows. Keyboard and screen
//! reader see the check box that it is. Also the line of a Separator, and the parts
//! of a Slider that Windows has no fitting colours for.

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BF_LEFT, BF_TOP, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawEdge, EDGE_ETCHED, GetStockObject, HALFTONE, HDC, NULL_PEN, RoundRect,
    SRCCOPY, STRETCH_BLT_MODE, SelectObject, SetBkMode, SetBrushOrgEx, SetStretchBltMode,
    SetTextColor, StretchBlt, TRANSPARENT,
};

use super::{Area, CheckState, Font, SliderPart, Theme, draw_text, is_checked, text_size};

/// The switch: its track, the space around it where the focus is shown, and the
/// space between a text and that, in logical pixels.
const TRACK: (i32, i32) = (40, 20);
const AROUND: i32 = 3;
const SPACE: i32 = 8;

/// Windows draws without smoothing edges. So the switch is drawn this many times
/// as large and made smaller.
const FINER: i32 = 4;

/// Physical pixels of a logical length at a number of dots per inch, rounded up.
fn pixels(length: i32, dpi: u32) -> i32 {
    (length * dpi as i32 + 95) / 96
}

/// What the switch of a Toggle takes, with the space around it.
fn box_size(dpi: u32) -> (i32, i32) {
    let around = 2 * AROUND;
    (pixels(TRACK.0 + around, dpi), pixels(TRACK.1 + around, dpi))
}

/// What a Toggle needs: its text at the left, and the switch.
pub(crate) fn toggle_size(font: &Font, text: &str, dpi: u32) -> (i32, i32) {
    let (width, height) = box_size(dpi);
    if text.is_empty() {
        return (width, height);
    }
    let (text_width, text_height) = text_size(font, text, None);
    (
        text_width + pixels(SPACE, dpi) + width,
        text_height.max(height),
    )
}

/// Draws a Toggle on a context whose background is erased and which has the
/// colours of its text: the text at the left, the switch at the right end.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_toggle(
    control: HWND,
    context: HDC,
    area: Area,
    state: CheckState,
    text: &str,
    font: &Font,
    theme: &Theme,
    dpi: u32,
) {
    let (width, height) = box_size(dpi);
    let switch = Area {
        x: area.x + area.width - width,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    if !text.is_empty() {
        let (_, text_height) = text_size(font, text, None);
        let place = Area {
            x: area.x,
            y: area.y + (area.height - text_height) / 2,
            width: (area.width - width - pixels(SPACE, dpi)).max(0),
            height: text_height,
        };
        draw_text(context, font, text, false, place);
    }
    let shapes = shapes(is_checked(control), state, theme, dpi);
    draw_smooth(context, switch, theme.colors.background(), &shapes);
}

/// A rectangle with round corners, in physical pixels from the corner of the
/// switch's space, and its colour. A square one with corners as large as itself
/// is a circle.
struct Shape {
    area: Area,
    radius: i32,
    color: COLORREF,
}

impl Shape {
    /// The same, smaller on every side.
    fn inset(&self, by: i32, color: COLORREF) -> Shape {
        Shape {
            area: Area {
                x: self.area.x + by,
                y: self.area.y + by,
                width: self.area.width - 2 * by,
                height: self.area.height - 2 * by,
            },
            radius: (self.radius - by).max(0),
            color,
        }
    }
}

/// What a switch is made of, from the back to the front.
fn shapes(is_on: bool, state: CheckState, theme: &Theme, dpi: u32) -> Vec<Shape> {
    let colors = theme.colors.switch(is_on, state);
    let (width, height) = (pixels(TRACK.0, dpi), pixels(TRACK.1, dpi));
    let (space_width, space_height) = box_size(dpi);
    let line = pixels(1, dpi).max(1);
    let track = Shape {
        area: Area {
            x: (space_width - width) / 2,
            y: (space_height - height) / 2,
            width,
            height,
        },
        radius: height / 2,
        color: colors.border,
    };
    let mut shapes = Vec::new();
    if state.shows_focus {
        // A ring around the track, and a gap between them.
        let ring = track.inset(-3 * line, theme.colors.text());
        let gap = track.inset(-line, theme.colors.background());
        shapes.push(ring);
        shapes.push(gap);
    }
    let fill = track.inset(line, colors.track);
    // Larger below the pointer, and wider while it is pressed.
    let (knob_width, knob_height) = match state {
        CheckState {
            is_disabled: true, ..
        } => (12, 12),
        CheckState {
            is_pressed: true, ..
        } => (17, 14),
        CheckState { is_hot: true, .. } => (14, 14),
        _ => (12, 12),
    };
    let (knob_width, knob_height) = (pixels(knob_width, dpi), pixels(knob_height, dpi));
    let edge = (height - knob_height) / 2;
    let x = if is_on {
        track.area.x + width - edge - knob_width
    } else {
        track.area.x + edge
    };
    let knob = Shape {
        area: Area {
            x,
            y: track.area.y + edge,
            width: knob_width,
            height: knob_height,
        },
        radius: knob_height / 2,
        color: colors.knob,
    };
    shapes.extend([track, fill, knob]);
    shapes
}

/// How round the corners of a button are, in logical pixels.
const CORNER: i32 = 4;

/// Draws a primary Button: its text in the middle of a face with the accent colour.
pub(crate) fn draw_primary(
    context: HDC,
    area: Area,
    state: CheckState,
    text: &str,
    font: &Font,
    theme: &Theme,
    dpi: u32,
) {
    // As a switch that is on, whose knob is as light or dark as the text.
    let colors = theme.colors.switch(true, state);
    let line = pixels(1, dpi).max(1);
    let all = Shape {
        area: Area {
            width: area.width,
            height: area.height,
            ..Area::default()
        },
        radius: pixels(CORNER, dpi),
        color: theme.colors.text(),
    };
    // Windows leaves a line free around its buttons.
    let face = all.inset(line, colors.track);
    let shapes = if state.shows_focus {
        let gap = all.inset(line, theme.colors.background());
        vec![all, gap, face.inset(line, colors.track)]
    } else {
        vec![face]
    };
    draw_smooth(context, area, theme.colors.background(), &shapes);
    let height = text_size(font, text, None).1;
    let lines: Vec<&str> = text.lines().collect();
    let line_height = height / i32::try_from(lines.len()).unwrap_or(1).max(1);
    // SAFETY: Windows refuses a context that is none.
    unsafe {
        SetTextColor(context, colors.knob);
        SetBkMode(context, TRANSPARENT);
    }
    let mut y = area.y + (area.height - height) / 2;
    for line in lines {
        let width = text_size(font, line, None).0;
        let place = Area {
            x: area.x + ((area.width - width) / 2).max(0),
            y,
            width: width.min(area.width),
            height: line_height,
        };
        draw_text(context, font, line, false, place);
        y += line_height;
    }
}

/// Draws shapes into an area of one colour, with smooth edges.
fn draw_smooth(context: HDC, area: Area, background: COLORREF, shapes: &[Shape]) {
    let (width, height) = (area.width * FINER, area.height * FINER);
    // SAFETY: what is made here is deleted here, once, after it is taken out of
    // the context. Windows refuses a context that is none.
    unsafe {
        let finer = CreateCompatibleDC(Some(context));
        let bitmap = CreateCompatibleBitmap(context, width, height);
        let before = SelectObject(finer, bitmap.into());
        let pen = SelectObject(finer, GetStockObject(NULL_PEN));
        let all = Shape {
            area: Area {
                width: area.width,
                height: area.height,
                ..Area::default()
            },
            radius: 0,
            color: background,
        };
        for shape in std::iter::once(&all).chain(shapes) {
            let brush = CreateSolidBrush(shape.color);
            let old = SelectObject(finer, brush.into());
            let Area {
                x,
                y,
                width,
                height,
            } = shape.area;
            let corner = 2 * shape.radius * FINER;
            // Without a pen, the shape ends one pixel before these.
            let (right, bottom) = ((x + width) * FINER + 1, (y + height) * FINER + 1);
            let _ = RoundRect(finer, x * FINER, y * FINER, right, bottom, corner, corner);
            SelectObject(finer, old);
            let _ = DeleteObject(brush.into());
        }
        let mode = SetStretchBltMode(context, HALFTONE);
        let _ = SetBrushOrgEx(context, 0, 0, None);
        let _ = StretchBlt(
            context,
            area.x,
            area.y,
            area.width,
            area.height,
            Some(finer),
            0,
            0,
            width,
            height,
            SRCCOPY,
        );
        SetStretchBltMode(context, STRETCH_BLT_MODE(mode));
        SelectObject(finer, pen);
        SelectObject(finer, before);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(finer);
    }
}

/// Draws a part of a trackbar where Windows has no colours that fit. `false`
/// leaves it to Windows.
pub(crate) fn draw_slider_part(
    context: HDC,
    area: Area,
    part: SliderPart,
    state: CheckState,
    theme: &Theme,
) -> bool {
    let colors = theme.colors.slider(state);
    let color = colors.and_then(|colors| match part {
        SliderPart::Channel => Some(colors.channel),
        SliderPart::Thumb => colors.thumb,
    });
    let place = RECT {
        left: area.x,
        top: area.y,
        right: area.x + area.width,
        bottom: area.y + area.height,
    };
    if let Some(color) = color {
        theme.fill(context, place, color);
    }
    color.is_some()
}

/// The line of a Separator, in the middle of an area that may be thicker: as
/// Windows etches one, or a single dim one where it is dark, for which Windows
/// has no colours.
pub(crate) fn draw_separator(context: HDC, area: Area, is_upright: bool, theme: &Theme) {
    // Windows etches two lines of a pixel each, at every scale.
    let thickness = if theme.is_dark { 1 } else { 2 };
    let along = |start: i32, extent: i32| {
        let start = start + (extent - thickness).max(0) / 2;
        (start, start + extent.min(thickness))
    };
    let mut place = RECT {
        left: area.x,
        top: area.y,
        right: area.x + area.width,
        bottom: area.y + area.height,
    };
    if is_upright {
        (place.left, place.right) = along(area.x, area.width);
    } else {
        (place.top, place.bottom) = along(area.y, area.height);
    }
    if theme.is_dark {
        theme.fill_line(context, place);
        return;
    }
    let edge = if is_upright { BF_LEFT } else { BF_TOP };
    // SAFETY: the rectangle lives until the call returns, and Windows refuses a
    // context that is none.
    let _ = unsafe { DrawEdge(context, &mut place, EDGE_ETCHED, edge) };
}
