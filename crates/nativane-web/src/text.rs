//! What a TextInput and a TextArea have in common: rule 5 of section 3 of the
//! architecture document.

use nativane_core::BackendError;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, HtmlElement, HtmlInputElement, HtmlTextAreaElement, KeyboardEvent, WheelEvent,
};

use crate::backend::{create_element, create_input, failed};
use crate::input::Listener;

/// The `input` of a TextInput or the `textarea` of a TextArea.
#[derive(Clone)]
pub(crate) enum TextField {
    Line(HtmlInputElement),
    Area(HtmlTextAreaElement),
}

impl TextField {
    /// The control of a node that has a text to edit. It is not asked for of another
    /// node with an `input`.
    pub fn of(control: &HtmlElement) -> Option<TextField> {
        if let Some(area) = control.dyn_ref::<HtmlTextAreaElement>() {
            return Some(TextField::Area(area.clone()));
        }
        let input = control.dyn_ref::<HtmlInputElement>()?;
        Some(TextField::Line(input.clone()))
    }

    pub fn element(&self) -> &HtmlElement {
        match self {
            TextField::Line(input) => input,
            TextField::Area(area) => area,
        }
    }

    pub fn value(&self) -> String {
        match self {
            TextField::Line(input) => input.value(),
            TextField::Area(area) => area.value(),
        }
    }

    pub fn set_value(&self, value: &str) {
        match self {
            TextField::Line(input) => input.set_value(value),
            TextField::Area(area) => area.set_value(value),
        }
    }

    /// Where the caret is, in UTF-16 units: the end of the selection that moves.
    fn caret(&self) -> Result<Option<u32>, BackendError> {
        let (direction, start, end) = match self {
            TextField::Line(input) => (
                input.selection_direction(),
                input.selection_start(),
                input.selection_end(),
            ),
            TextField::Area(area) => (
                area.selection_direction(),
                area.selection_start(),
                area.selection_end(),
            ),
        };
        let is_backward = direction.map_err(failed)?.as_deref() == Some("backward");
        if is_backward { start } else { end }.map_err(failed)
    }

    fn put_caret(&self, at: u32) -> Result<(), BackendError> {
        match self {
            TextField::Line(input) => input.set_selection_range(at, at),
            TextField::Area(area) => area.set_selection_range(at, at),
        }
        .map_err(failed)
    }

    /// Puts another value into the control. A caret at the end of the old content
    /// goes to the end of the new one; any other keeps its distance from the start,
    /// counted in characters and limited to the new length; a selection collapses
    /// to the caret. The control stays scrolled as it was.
    pub fn rewrite(&self, old: &str, new: &str, focused: bool) -> Result<(), BackendError> {
        let caret = self.caret()?;
        let place = position(self.element());
        self.set_value(new);
        // In some browsers a selection takes the focus, so a control without it
        // keeps what the browser does.
        if let Some(caret) = caret.filter(|_| focused) {
            let content = self.value();
            // The browser counts UTF-16 units.
            let units = match characters_before(old, caret) {
                Some(characters) => content.chars().take(characters).map(char::len_utf16).sum(),
                None => content.encode_utf16().count(),
            };
            self.put_caret(u32::try_from(units).unwrap_or(u32::MAX))?;
        }
        if matches!(self, TextField::Area(_)) {
            set_position(self.element(), place);
        }
        Ok(())
    }
}

/// How far a control is scrolled, to the left and down.
pub(crate) fn position(control: &HtmlElement) -> [i32; 2] {
    [control.scroll_left(), control.scroll_top()]
}

pub(crate) fn set_position(control: &HtmlElement, place: [i32; 2]) {
    if position(control) != place {
        control.set_scroll_left(place[0]);
        control.set_scroll_top(place[1]);
    }
}

/// The element of a TextArea for the layout, and the control in it. The `input` with
/// it is never seen or operated: it makes the TextArea as wide as a TextInput is by
/// nature, which depends on the browser and the font.
pub(crate) fn area(
    document: &Document,
) -> Result<(HtmlElement, HtmlTextAreaElement), BackendError> {
    let element = create_element(document, "div")?;
    let width = create_input(document, "text")?;
    width.set_disabled(true);
    width.set_attribute("aria-hidden", "true").map_err(failed)?;
    element.append_child(&width).map_err(failed)?;
    let area: HtmlTextAreaElement = create_element(document, "textarea")?.unchecked_into();
    area.set_rows(4);
    // The browser must not fill in what an earlier visit of the page held.
    area.set_attribute("autocomplete", "off").map_err(failed)?;
    element.append_child(&area).map_err(failed)?;
    Ok((element, area))
}

/// At the end of the text the wheel is not for what is around the TextArea, but where
/// there is nothing to scroll at all. `overscroll-behavior` would keep it then too.
pub(crate) fn keep_wheel(area: &HtmlTextAreaElement) -> Option<Listener> {
    let scrolled = area.clone();
    Listener::new(area, "wheel", move |event| {
        let Some(wheel) = event.dyn_ref::<WheelEvent>() else {
            return;
        };
        // That one enlarges the page.
        if wheel.ctrl_key() {
            return;
        }
        let axes = [
            (
                wheel.delta_x(),
                scrolled.scroll_left(),
                scrolled.scroll_width() - scrolled.client_width(),
            ),
            (
                wheel.delta_y(),
                scrolled.scroll_top(),
                scrolled.scroll_height() - scrolled.client_height(),
            ),
        ];
        let moved = axes.iter().filter(|(delta, ..)| *delta != 0.0);
        // The browser rounds the position.
        let is_at_end = |&(delta, at, most): &(f64, i32, i32)| {
            if delta < 0.0 { at <= 0 } else { at >= most - 1 }
        };
        let mut scrolling = moved.filter(|(.., most)| *most > 0).peekable();
        if scrolling.peek().is_some() && scrolling.all(is_at_end) {
            event.prevent_default();
        }
    })
}

/// A browser scrolls what is around the text for a Page Up or Page Down that can neither
/// move the caret nor scroll the text any more. With Shift it does not.
pub(crate) fn keep_paging(area: &HtmlTextAreaElement) -> Option<Listener> {
    let paged = area.clone();
    Listener::new(area, "keydown", move |event| {
        let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
            return;
        };
        if key.shift_key() || key.ctrl_key() || key.alt_key() || key.meta_key() {
            return;
        }
        let selection = [paged.selection_start(), paged.selection_end()];
        let [Ok(Some(start)), Ok(Some(end))] = selection else {
            return;
        };
        let most = paged.scroll_height() - paged.client_height();
        let edge = match key.key().as_str() {
            "PageUp" if start == 0 && paged.scroll_top() <= 0 => 0,
            // The browser rounds the position.
            "PageDown" if end == paged.text_length() && paged.scroll_top() >= most - 1 => end,
            _ => return,
        };
        event.prevent_default();
        // What was selected is no longer, as with any key that moves the caret.
        if start != end {
            let _ = paged.set_selection_range(edge, edge);
        }
    })
}

/// The number of characters before a position given in UTF-16 units, or `None`
/// if it is the end of the text.
fn characters_before(text: &str, position: u32) -> Option<usize> {
    let mut units = 0;
    for (characters, character) in text.chars().enumerate() {
        if units >= position as usize {
            return Some(characters);
        }
        units += character.len_utf16();
    }
    None
}
