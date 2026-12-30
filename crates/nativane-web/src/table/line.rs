//! A row of a Table as an element.

use std::sync::Arc;

use nativane_core::{BackendError, Row, TableRows};
use web_sys::{Document, HtmlElement};

use super::set_style;
use crate::backend::{create_element, failed};

/// The most characters of a text that get into the page. Nobody sees more of one line,
/// and laying a very long one out takes long.
const MOST_CHARACTERS: usize = 2_000;

pub(super) struct Line {
    pub element: HtmlElement,
    cells: Vec<HtmlElement>,
    /// Which row it is for.
    pub place: usize,
    /// What it shows: the place, the row if that is known, whether it is selected and
    /// whether it is the active one.
    shown: Option<(usize, Option<Arc<Row>>, bool, bool)>,
}

impl Line {
    pub fn new(document: &Document, id: &str) -> Result<Line, BackendError> {
        let element = create_element(document, "div")?;
        element.set_class_name("nv-line");
        element.set_id(id);
        element.set_attribute("role", "row").map_err(failed)?;
        Ok(Line {
            element,
            cells: Vec::new(),
            place: 0,
            shown: None,
        })
    }

    /// Drops what it shows, and with it the texts that it has kept.
    pub fn forget(&mut self) {
        self.shown = None;
    }

    /// Shows the row of its place. All of this fails only for names that are none.
    pub fn show(
        &mut self,
        document: &Document,
        rows: &TableRows,
        columns: usize,
        active: Option<usize>,
    ) {
        let is_active = active == Some(self.place);
        let is_selected = rows.is_selected(self.place);
        let row = rows.get(self.place);
        let before = self.shown.take();
        let is_same_place = before
            .as_ref()
            .is_some_and(|(place, ..)| *place == self.place);
        // The core forgets the texts of a row that is far away. The active one keeps
        // them, for a screen reader that is on it.
        let row = match &before {
            Some((_, old, ..)) if is_same_place && is_active && row.is_none() => old.as_ref(),
            _ => row,
        };
        let old = before.as_ref().and_then(|(_, row, ..)| row.as_ref());
        let is_same_row = before.is_some()
            && match (row, old) {
                (Some(row), Some(old)) => Arc::ptr_eq(row, old),
                (row, old) => row.is_none() && old.is_none(),
            };
        if !is_same_place {
            // Counted from 1, and the header is the first.
            let index = (self.place + 2).to_string();
            let _ = self.element.set_attribute("aria-rowindex", &index);
        }
        if before.as_ref().map(|before| before.2) != Some(is_selected) {
            let value = if is_selected { "true" } else { "false" };
            let _ = self.element.set_attribute("aria-selected", value);
        }
        if before.as_ref().map(|before| before.3) != Some(is_active) {
            let _ = match is_active {
                true => self.element.set_attribute("data-active", ""),
                false => self.element.remove_attribute("data-active"),
            };
        }
        if !is_same_row || self.cells.len() != columns {
            self.make_cells(document, columns);
            for (place, cell) in self.cells.iter().enumerate() {
                let text = row.and_then(|row| row.cells.get(place));
                let text = text.map_or(String::new(), |text| as_line(text));
                cell.set_text_content(Some(&text));
            }
        }
        self.shown = Some((self.place, row.cloned(), is_selected, is_active));
    }

    fn make_cells(&mut self, document: &Document, columns: usize) {
        for cell in self.cells.drain(columns.min(self.cells.len())..) {
            cell.remove();
        }
        for place in self.cells.len()..columns {
            let Ok(cell) = create_element(document, "div") else {
                return;
            };
            cell.set_class_name("nv-cell");
            let _ = cell.set_attribute("role", "gridcell");
            let style = cell.style();
            for (name, of) in [
                ("flex", "flex"),
                ("text-align", "align"),
                ("display", "display"),
            ] {
                set_style(&style, name, &format!("var(--nv-{of}-{place})"));
            }
            let _ = self.element.append_child(&cell);
            self.cells.push(cell);
        }
    }
}

/// A text as one line, with a space for each line break.
pub(super) fn as_line(text: &str) -> String {
    let end = text.char_indices().nth(MOST_CHARACTERS);
    let text = &text[..end.map_or(text.len(), |(end, _)| end)];
    let is_break = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    text.replace("\r\n", " ").replace(is_break, " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_one_line_of_what_can_be_seen() {
        assert_eq!(as_line("a\r\nb\nc\rd\u{2028}e  f"), "a b c d e  f");
        assert_eq!(as_line(&"ä".repeat(3_000)), "ä".repeat(2_000));
    }
}
