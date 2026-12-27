//! The control of a Label and of a Button: how it is made, how its properties are
//! written and what it measures.

use nativane_core::{BackendError, MeasureRequest, Size, WidgetKind};
use windows::Win32::Foundation::HWND;

use crate::scale::Scale;
use crate::sys::{self, Area, Font, FontKey, Names, Styles, Theme};

/// What a control is to show, apart from its place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub text: String,
    pub wraps: bool,
    pub is_enabled: bool,
    pub label: String,
    pub description: String,
}

/// A control as it is.
#[derive(Clone, Debug)]
pub(crate) struct Control {
    pub handle: HWND,
    /// The window it is in.
    pub inside: HWND,
    /// The scale of its font.
    pub dpi: u32,
    pub place: Area,
    pub is_visible: bool,
    pub look: Look,
}

/// The space beside the text of a Button, in logical pixels. The control itself
/// leaves next to none.
const BUTTON_MARGIN: f64 = 8.0;

/// The least natural size of a Button, in logical pixels, from the guidelines for
/// the layout of dialogs.
const BUTTON_SIZE: (f64, f64) = (75.0, 23.0);

/// The font of a scale.
pub(crate) struct FontSet {
    pub key: FontKey,
    pub font: Font,
    pub line_height: i32,
}

impl FontSet {
    pub fn new(key: FontKey) -> FontSet {
        let font = Font::new(&key);
        FontSet {
            key,
            line_height: sys::line_height(&font),
            font,
        }
    }
}

/// Whether the backend has a control for this kind, or needs none.
pub(crate) fn check(kind: WidgetKind) -> Result<(), BackendError> {
    match kind {
        WidgetKind::Window
        | WidgetKind::Column
        | WidgetKind::Row
        | WidgetKind::Label
        | WidgetKind::Button => Ok(()),
        // The conformance suite looks for this text (`UNFINISHED`).
        WidgetKind::TextInput | WidgetKind::Checkbox | WidgetKind::NativeHost => {
            let name = kind.name();
            let message = format!("the Win32 backend has no {name} yet");
            Err(BackendError::new(message))
        }
    }
}

/// The text of a control as Windows takes it.
fn window_text(kind: WidgetKind, text: &str) -> String {
    match kind {
        // An `&` marks the letter after it as a shortcut.
        WidgetKind::Button => text.replace('&', "&&"),
        _ => text.to_owned(),
    }
}

/// The name for a screen reader if it is not the text of the control. UI Automation
/// leaves out an `&`, also that of a `STATIC` that shows it.
fn name(look: &Look) -> &str {
    if look.label.is_empty() && look.text.contains('&') {
        &look.text
    } else {
        &look.label
    }
}

fn has_lines(look: &Look) -> bool {
    look.text.contains(['\n', '\r'])
}

/// Makes a control. It is not shown yet, and has no size.
pub(crate) fn create(
    kind: WidgetKind,
    look: &Look,
    inside: HWND,
    styles: &Styles,
    theme: &Theme,
    names: &Names,
    font: (&Font, u32),
) -> Result<HWND, BackendError> {
    let label = (kind == WidgetKind::Label).then_some(look.wraps);
    let text = window_text(kind, &look.text);
    let handle = sys::create_control(styles, inside, label, &text, look.is_enabled);
    let handle = handle.map_err(|error| {
        let name = kind.name();
        BackendError::new(format!(
            "Windows cannot make the control of a {name}: {error}"
        ))
    })?;
    if theme.is_dark {
        sys::add_styles(handle, true);
    }
    rescale(kind, handle, font.0, font.1);
    sys::copy_cues(handle, inside);
    if kind == WidgetKind::Label && !look.is_enabled {
        sys::draw_when_disabled(handle);
    }
    if kind == WidgetKind::Button && has_lines(look) {
        sys::show_lines(handle, true);
    }
    if !name(look).is_empty() || !look.description.is_empty() {
        names.set(handle, name(look), &look.description);
    }
    Ok(handle)
}

/// Gives a control the font of a scale, and what else depends on it.
pub(crate) fn rescale(kind: WidgetKind, handle: HWND, font: &Font, dpi: u32) {
    font.give_to(handle);
    if kind == WidgetKind::Button {
        sys::set_margins(handle, Scale::of(dpi).edge(BUTTON_MARGIN));
    }
}

/// Writes what has changed into a control.
pub(crate) fn update(kind: WidgetKind, handle: HWND, old: &Look, new: &Look, names: &Names) {
    if old == new {
        return;
    }
    if old.text != new.text {
        if kind == WidgetKind::Button && has_lines(old) != has_lines(new) {
            sys::show_lines(handle, has_lines(new));
        }
        sys::set_text(handle, &window_text(kind, &new.text));
    }
    if old.is_enabled != new.is_enabled {
        if kind == WidgetKind::Label && !new.is_enabled {
            sys::draw_when_disabled(handle);
        }
        sys::enable(handle, new.is_enabled);
    }
    if kind == WidgetKind::Label && old.wraps != new.wraps {
        sys::style_label(handle, new.wraps);
    }
    if name(old) != name(new) || old.description != new.description {
        names.set(handle, name(new), &new.description);
    }
}

/// The size of the text of a Label in physical pixels, broken at a width or not
/// at all.
fn label_size(look: &Look, fonts: &FontSet, width: Option<i32>) -> (i32, i32) {
    let (width, height) = sys::text_size(&fonts.font, &look.text, width);
    // Windows does not count the line after a last line break, nor the one of an
    // empty text.
    let is_open = look.text.is_empty() || look.text.ends_with(['\n', '\r']);
    let more = if is_open { fonts.line_height } else { 0 };
    (width, height + more)
}

/// The width of the longest word, and that of the longest line.
fn label_widths(look: &Look, fonts: &FontSet) -> (i32, i32) {
    let natural = label_size(look, fonts, None).0;
    if look.wraps {
        // No word fits, so each is on a line of its own.
        (label_size(look, fonts, Some(1)).0.min(natural), natural)
    } else {
        (natural, natural)
    }
}

/// The answer to the core's question about a leaf.
pub(crate) fn measure(
    kind: WidgetKind,
    control: &Control,
    fonts: &FontSet,
    request: MeasureRequest,
) -> Size {
    let scale = Scale::of(control.dpi);
    let look = &control.look;
    let (width, height) = match (kind, request) {
        (WidgetKind::Label, MeasureRequest::MinContent) => (label_widths(look, fonts).0, 0),
        (WidgetKind::Label, MeasureRequest::MaxContent) => (label_widths(look, fonts).1, 0),
        (WidgetKind::Label, MeasureRequest::Width(width)) => {
            let width = look.wraps.then(|| scale.down(width).max(1));
            (0, label_size(look, fonts, width).1)
        }
        _ => {
            let (width, height) = button_size(control, fonts);
            let least = (scale.up(BUTTON_SIZE.0), scale.up(BUTTON_SIZE.1));
            (width.max(least.0), height.max(least.1))
        }
    };
    Size {
        width: scale.logical(width),
        height: scale.logical(height),
    }
}

/// What the text of a Button needs.
fn button_size(control: &Control, fonts: &FontSet) -> (i32, i32) {
    // Version 6 of the Common Controls always knows it.
    sys::ideal_size(control.handle)
        .unwrap_or_else(|| sys::text_size(&fonts.font, &control.look.text, None))
}

/// The size a leaf needs to be shown completely at its current width.
pub(crate) fn content_size(kind: WidgetKind, control: &Control, fonts: &FontSet) -> Size {
    let (width, height) = if kind == WidgetKind::Label {
        let look = &control.look;
        let width = look.wraps.then_some(control.place.width.max(1));
        (
            label_widths(look, fonts).0,
            label_size(look, fonts, width).1,
        )
    } else {
        button_size(control, fonts)
    };
    let scale = Scale::of(control.dpi);
    Size {
        width: scale.logical(width),
        height: scale.logical(height),
    }
}
