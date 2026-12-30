//! What the tests of table.rs share between the two programs.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{
    Application, EventKind, NodeId, PropertyId, RecordSource, Strings, WidgetKind,
};
use nativane_win32::windows::Win32::Foundation::{HWND, POINT, RECT};
use nativane_win32::windows::Win32::Graphics::Gdi::ClientToScreen;
use nativane_win32::windows::Win32::UI::Controls::{
    HDM_GETITEMRECT, LVIF_TEXT, LVIR_BOUNDS, LVITEMW, LVM_GETHEADER, LVM_GETITEMTEXTW,
    LVM_GETNEXTITEM, LVM_GETSUBITEMRECT, LVNI_SELECTED,
};
use nativane_win32::windows::core::PWSTR;

use crate::common::scrolling::px;
use crate::support::{Ui, handled, outer, send};

/// A key and the texts of a record.
pub type Record = (String, Vec<String>);

/// The records of a Table, which a test changes as an application does.
#[derive(Clone, Default)]
pub struct Records(pub Rc<RefCell<Vec<Record>>>);

impl RecordSource for Records {
    fn cells(&mut self, _: &Application, rows: Range<usize>, columns: usize) -> Vec<String> {
        let records = self.0.borrow();
        let text = |record: &Record, n: usize| record.1.get(n).cloned().unwrap_or_default();
        let records = records[rows].iter();
        records
            .flat_map(|record| (0..columns).map(move |n| text(record, n)))
            .collect()
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        let records = self.0.borrow();
        records[rows]
            .iter()
            .map(|record| record.0.clone())
            .collect()
    }

    fn find(&mut self, _: &Application, keys: &[String]) -> Option<Vec<Option<usize>>> {
        let records = self.0.borrow();
        let places: std::collections::HashMap<&str, usize> = records
            .iter()
            .enumerate()
            .map(|(place, record)| (record.0.as_str(), place))
            .collect();
        let find = |key: &String| places.get(key.as_str()).copied();
        Some(keys.iter().map(find).collect())
    }
}

/// A Table with the columns "Name", which grows, and "Size", 90 wide with its texts at
/// the right. The record n has the key `kn` and the texts `File n` and `n kB`.
pub struct Files {
    pub node: NodeId,
    pub name: NodeId,
    pub size: NodeId,
    pub records: Records,
}

pub fn record(n: usize) -> Record {
    (
        format!("k{n}"),
        vec![format!("File {n}"), format!("{n} kB")],
    )
}

pub fn files(ui: &Ui, count: usize) -> Files {
    use nativane_core::TextAlign;
    let size = [
        (PropertyId::Width, px(300.0)),
        (PropertyId::Height, px(200.0)),
    ];
    let node = ui.node(WidgetKind::Table, &size);
    let name = ui.text(WidgetKind::TableColumn, "Name");
    ui.set(name, PropertyId::Grow, 1.0);
    let size = ui.text(WidgetKind::TableColumn, "Size");
    ui.set(size, PropertyId::Width, px(90.0));
    ui.set(size, PropertyId::TextAlign, TextAlign::End);
    for column in [name, size] {
        handled(ui.app.append(node, column));
    }
    let records = Records(Rc::new(RefCell::new((0..count).map(record).collect())));
    handled(ui.app.set_records(node, count, records.clone()));
    ui.listen(node, EventKind::Change);
    ui.listen(node, EventKind::Submit);
    Files {
        node,
        name,
        size,
        records,
    }
}

impl Files {
    /// Changes the records and says so.
    pub fn change(&self, ui: &Ui, work: impl FnOnce(&mut Vec<Record>)) {
        work(&mut self.records.0.borrow_mut());
        let count = self.records.0.borrow().len();
        handled(ui.app.reset_records(self.node, count));
    }

    pub fn select(&self, ui: &Ui, keys: &[&str]) {
        let keys: Strings = keys.iter().copied().collect();
        ui.set(self.node, PropertyId::Selection, keys);
    }
}

/// The text of a cell as the control has it.
pub fn cell(list: HWND, row: usize, column: i32) -> String {
    let mut text = [0_u16; 300];
    let mut item = LVITEMW {
        mask: LVIF_TEXT,
        iSubItem: column,
        pszText: PWSTR(text.as_mut_ptr()),
        cchTextMax: text.len() as i32,
        ..Default::default()
    };
    let length = send(list, LVM_GETITEMTEXTW, row, &raw mut item as isize);
    String::from_utf16_lossy(&text[..length as usize])
}

/// The rows that the control shows as selected.
pub fn selected(list: HWND) -> Vec<usize> {
    let next = |row: usize| {
        let next = send(list, LVM_GETNEXTITEM, row, LVNI_SELECTED as isize);
        usize::try_from(next).ok()
    };
    std::iter::successors(next(usize::MAX), |row| next(*row)).collect()
}

/// Where a cell is in the control.
pub fn cell_area(list: HWND, row: usize, column: i32) -> RECT {
    let mut area = RECT {
        left: LVIR_BOUNDS as i32,
        top: column,
        ..Default::default()
    };
    send(list, LVM_GETSUBITEMRECT, row, &raw mut area as isize);
    if column == 0 {
        // Windows gives the whole row.
        area.right = heading_area(list, 0).right - heading_area(list, 0).left + area.left;
    }
    area
}

pub fn header(list: HWND) -> HWND {
    HWND(send(list, LVM_GETHEADER, 0, 0) as *mut _)
}

/// Where a heading is in the header.
pub fn heading_area(list: HWND, column: usize) -> RECT {
    let mut area = RECT::default();
    send(
        header(list),
        HDM_GETITEMRECT,
        column,
        &raw mut area as isize,
    );
    area
}

/// The middle of a part of a window, on the screen.
pub fn middle_of(window: HWND, area: RECT) -> POINT {
    let mut place = POINT {
        x: (area.left + area.right) / 2,
        y: (area.top + area.bottom) / 2,
    };
    // SAFETY: the point is there for the call to change.
    assert!(unsafe { ClientToScreen(window, &mut place) }.as_bool());
    place
}

pub fn height(window: HWND) -> i32 {
    let place = outer(window);
    place.bottom - place.top
}
