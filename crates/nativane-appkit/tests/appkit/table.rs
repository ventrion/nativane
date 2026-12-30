//! The rows and headers of a Table. What it shows is read from the control itself.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use nativane_appkit::objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSEventModifierFlags, NSEventType, NSScrollView, NSScrollerStyle, NSTableCellView,
    NSTableHeaderView, NSTableRowView, NSTableView, NSView,
};
use nativane_core::{
    Action, ActionError, Application, EventKind, NodeId, PropertyId, RecordSource, SortOrder,
    Strings, TextAlign, Value, WidgetKind,
};
use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2::runtime::{AnyObject, Sel};
use objc2::{msg_send, sel};
use objc2_foundation::{NSArray, NSPoint, NSString};

use crate::scrolling::Bars;
use crate::slider::Around;
use crate::support::{
    BACK_TAB, Front, Key, RETURN, Seen, TAB, Ui, click_event, handled, is_tracking, key_events,
    release_the_button, wheel,
};

crate::tests![
    the_control_knows_the_number_of_the_rows_and_has_views_for_a_few,
    a_user_selects_rows_with_the_mouse,
    a_double_click_submits_the_row,
    a_user_selects_rows_with_the_keyboard,
    the_menu_selects_all_rows_of_a_table_that_was_never_clicked,
    tab_leaves_a_table_and_comes_back,
    return_submits_once_and_only_a_selection,
    what_the_application_selects_is_no_change,
    the_selection_and_the_position_stay_when_the_records_change,
    only_the_row_that_has_changed_is_written_again,
    rows_that_scroll_into_view_have_their_texts,
    a_heading_reacts_where_the_application_hears_it,
    the_columns_share_the_width_and_scroll_sideways,
    a_heading_is_scrolled_to_in_its_table_and_around_it,
    a_table_has_the_height_of_ten_rows_by_nature,
    a_user_drags_the_width_of_a_column,
    a_drag_of_a_width_ends_when_the_columns_change,
    a_drag_over_the_rows_ends_when_the_table_is_disabled_hidden_or_gone,
    the_wheel_is_for_what_is_around_a_table_with_nothing_to_scroll,
    a_long_text_and_a_line_break_stay_in_their_row,
    the_headers_of_a_picture_hide_the_rows_below_them,
    a_picture_has_the_rows_light_and_dark,
    a_table_that_is_gone_is_released,
    a_table_tells_a_screen_reader_of_its_names,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();

/// A key and the texts of a record.
type Record = (String, Vec<String>);

/// The records of a Table, which a test changes as an application does.
#[derive(Clone, Default)]
struct Records(Rc<RefCell<Vec<Record>>>);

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
        let keys = records[rows].iter().map(|record| record.0.clone());
        keys.collect()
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

/// A Table in a window, with the columns "Name", which grows, and "Size", 90 wide with
/// its texts at the right. The record n has the key `kn` and the texts `File n` and
/// `n kB`.
pub struct Files {
    pub node: NodeId,
    pub window: NodeId,
    name: NodeId,
    size: NodeId,
    records: Records,
}

fn record(n: usize) -> Record {
    (
        format!("k{n}"),
        vec![format!("File {n}"), format!("{n} kB")],
    )
}

pub fn files(ui: &Ui, count: usize, width: f64, height: f64) -> Files {
    let node = ui.node(WidgetKind::Table, &[]);
    ui.length(node, PropertyId::Width, width);
    ui.length(node, PropertyId::Height, height);
    let name = ui.text(WidgetKind::TableColumn, "Name");
    ui.set(name, PropertyId::Grow, 1.0);
    let size = ui.text(WidgetKind::TableColumn, "Size");
    ui.length(size, PropertyId::Width, 90.0);
    ui.set(size, PropertyId::TextAlign, TextAlign::End);
    for column in [name, size] {
        handled(ui.app.append(node, column));
    }
    let records = Records(Rc::new(RefCell::new((0..count).map(record).collect())));
    handled(ui.app.set_records(node, count, records.clone()));
    ui.listen(node, EventKind::Change);
    ui.listen(node, EventKind::Submit);
    let (window, _) = ui.window(&[node]);
    ui.settle();
    Files {
        node,
        window,
        name,
        size,
        records,
    }
}

impl Files {
    fn frame(&self, ui: &Ui) -> Retained<NSScrollView> {
        ui.view(self.node).downcast().unwrap()
    }

    fn table(&self, ui: &Ui) -> Retained<NSTableView> {
        self.frame(ui).documentView().unwrap().downcast().unwrap()
    }

    /// Changes the records and says so.
    fn change(&self, ui: &Ui, work: impl FnOnce(&mut Vec<Record>)) {
        work(&mut self.records.0.borrow_mut());
        let count = self.records.0.borrow().len();
        handled(ui.app.reset_records(self.node, count));
    }
}

fn keys(all: &[&str]) -> Strings {
    all.iter().copied().collect()
}

pub fn changed(node: NodeId, all: &[&str]) -> Seen {
    (node, EventKind::Change, Some(keys(all).into()))
}

fn submitted(node: NodeId) -> Seen {
    (node, EventKind::Submit, None)
}

/// The selected rows, as the control has them.
pub fn selected(table: &NSTableView) -> Vec<usize> {
    let rows = table.numberOfRows();
    let all = (0..rows).filter(|row| table.isRowSelected(*row));
    all.map(|row| row as usize).collect()
}

/// The text of a cell, if the control has a view for it.
fn text(table: &NSTableView, row: isize, column: isize) -> Option<String> {
    let cell = table.viewAtColumn_row_makeIfNecessary(column, row, false)?;
    Some(label(&cell).stringValue().to_string())
}

fn label(cell: &NSView) -> Retained<nativane_appkit::objc2_app_kit::NSTextField> {
    let cell = cell.downcast_ref::<NSTableCellView>().unwrap();
    // SAFETY: the cell holds it.
    unsafe { cell.textField() }.unwrap()
}

/// How many rows the control has views for.
fn views(table: &NSTableView) -> usize {
    let count = Cell::new(0);
    let note = RcBlock::new(|_: NonNull<NSTableRowView>, _: isize| count.set(count.get() + 1));
    table.enumerateAvailableRowViewsUsingBlock(&note);
    drop(note);
    count.get()
}

/// The middle of a row, near its beginning, as a place in the window.
fn at_row(table: &NSTableView, row: isize) -> NSPoint {
    let area = table.rectOfRow(row);
    let middle = area.origin.y + area.size.height / 2.0;
    table.convertPoint_toView(NSPoint::new(area.origin.x + 30.0, middle), None)
}

fn header(table: &NSTableView) -> Retained<NSTableHeaderView> {
    table.headerView().unwrap()
}

/// A place so far from the end of a column in its header, as one in the window.
fn from_end(table: &NSTableView, column: isize, way: f64) -> NSPoint {
    let area = header(table).headerRectOfColumn(column);
    let end = NSPoint::new(area.origin.x + area.size.width + way, 10.0);
    header(table).convertPoint_toView(end, None)
}

/// Has a header get an event of the mouse. The window would not give it one while it is
/// behind others.
fn over(table: &NSTableView, kind: NSEventType, place: NSPoint, count: isize) {
    let header = header(table);
    let window = header.window().map_or(0, |window| window.windowNumber());
    let event = click_event(window, kind, place, NONE, count);
    match kind {
        NSEventType::LeftMouseDown => header.mouseDown(&event),
        NSEventType::LeftMouseUp => header.mouseUp(&event),
        _ => header.mouseDragged(&event),
    }
}

fn click_header(table: &NSTableView, place: NSPoint) {
    over(table, NSEventType::LeftMouseDown, place, 1);
    over(table, NSEventType::LeftMouseUp, place, 1);
}

fn widths(table: &NSTableView) -> Vec<f64> {
    let columns = 0..table.numberOfColumns();
    let all = columns.map(|column| header(table).headerRectOfColumn(column).size.width);
    all.collect()
}

/// The rows in view, as the core knows them.
fn in_view(ui: &Ui, node: NodeId) -> Range<usize> {
    ui.app.table_rows(node).unwrap().1
}

/// Does this with bars that take no room, and with those that do.
fn with_each_bar(test: impl Fn()) {
    let bars = Bars::new();
    for style in [NSScrollerStyle::Overlay, NSScrollerStyle::Legacy] {
        bars.choose(style);
        test();
    }
}

/// A bar that takes room, if the user wants such.
fn bar(files: &Files, ui: &Ui) -> f64 {
    let frame = files.frame(ui);
    let clip = frame.contentView();
    // AppKit makes the view with the rows smaller, or lays the bar over it.
    let beside = frame.frame().size.width - clip.frame().size.width;
    beside + clip.contentInsets().right
}

const SHIFT: NSEventModifierFlags = NSEventModifierFlags::Shift;
const COMMAND: NSEventModifierFlags = NSEventModifierFlags::Command;
const UP: Key = Key("\u{f700}", 126);
const DOWN: Key = Key("\u{f701}", 125);

fn the_control_knows_the_number_of_the_rows_and_has_views_for_a_few() {
    let ui = Ui::new();
    let files = files(&ui, 100_000, 300.0, 200.0);
    let table = files.table(&ui);
    assert_eq!(table.numberOfRows(), 100_000);
    assert_eq!(text(&table, 0, 0).unwrap(), "File 0");
    assert_eq!(text(&table, 3, 1).unwrap(), "3 kB");
    handled(ui.app.scroll_to_record(files.node, "k50000"));
    ui.settle();
    assert_eq!(in_view(&ui, files.node).end, 50_001);
    assert_eq!(text(&table, 50_000, 0).unwrap(), "File 50000");
    ui.picture(files.node);
    assert!(views(&table) < 100, "{}", views(&table));
    // Up to the first row below the headers, which lie over the view.
    handled(ui.app.scroll_to_record(files.node, "k0"));
    ui.settle();
    assert_eq!(in_view(&ui, files.node).start, 0);
    let row = table.convertRect_toView(table.rectOfRow(0), None);
    let heads = header(&table).convertRect_toView(header(&table).bounds(), None);
    assert_eq!(row.origin.y + row.size.height, heads.origin.y);
}

fn a_user_selects_rows_with_the_mouse() {
    let ui = Ui::new();
    let files = files(&ui, 5, 300.0, 250.0);
    let table = files.table(&ui);
    let _front = Front::new(&ui, files.window);
    ui.wait_for_mouse(files.window);
    let node = files.node;
    let click = |row: isize, held| {
        ui.click(files.window, at_row(&table, row), held, 1);
        ui.events(1)
    };
    assert_eq!(click(1, NONE), [changed(node, &["k1"])]);
    // Without `multiple`, there is only one.
    assert_eq!(click(3, SHIFT), [changed(node, &["k3"])]);
    assert_eq!(selected(&table), [3]);
    ui.set(node, PropertyId::Multiple, true);
    ui.settle();
    assert_eq!(click(1, SHIFT), [changed(node, &["k1", "k2", "k3"])]);
    assert_eq!(click(2, COMMAND), [changed(node, &["k1", "k3"])]);
    assert_eq!(click(4, COMMAND), [changed(node, &["k1", "k3", "k4"])]);
    assert_eq!(selected(&table), [1, 3, 4]);
    // Below the last row there is nothing to select.
    let area = table.rectOfRow(4);
    let below = NSPoint::new(30.0, area.origin.y + area.size.height + 20.0);
    let below = table.convertPoint_toView(below, None);
    ui.click(files.window, below, NONE, 1);
    assert_eq!(ui.events(1), [changed(node, &[])]);
    // A choice that the application does not take over is undone.
    let app = ui.app.clone();
    let undo = move |_: &nativane_core::Event| {
        handled(app.set(node, PropertyId::Selection, keys(&["k0"])));
    };
    handled(ui.app.set_handler(node, EventKind::Change, undo));
    ui.click(files.window, at_row(&table, 2), NONE, 1);
    ui.wait_for("the choice is undone", || selected(&table) == [0]);
}

fn a_double_click_submits_the_row() {
    let ui = Ui::new();
    let files = files(&ui, 5, 300.0, 250.0);
    let table = files.table(&ui);
    let _front = Front::new(&ui, files.window);
    ui.wait_for_mouse(files.window);
    let node = files.node;
    ui.click(files.window, at_row(&table, 2), NONE, 2);
    assert_eq!(ui.events(2), [changed(node, &["k2"]), submitted(node)]);
    // The second click with Command would leave the row without a selection.
    ui.set(node, PropertyId::Multiple, true);
    ui.settle();
    ui.click(files.window, at_row(&table, 4), COMMAND, 2);
    ui.wait_for("the row is submitted", || {
        !selected(&table).is_empty() && ui.has_event(EventKind::Submit)
    });
    ui.settle();
    assert_eq!(ui.take_events().last(), Some(&submitted(node)));
    assert_eq!(selected(&table), [4]);
    assert_eq!(ui.value(node, PropertyId::Selection), keys(&["k4"]).into());
    // Not on a header, and not below the rows.
    let area = table.rectOfRow(4);
    let below = NSPoint::new(30.0, area.origin.y + area.size.height + 20.0);
    ui.click(files.window, from_end(&table, 0, -50.0), NONE, 2);
    ui.click(
        files.window,
        table.convertPoint_toView(below, None),
        NONE,
        2,
    );
    assert_eq!(ui.events(1), [changed(node, &[])]);
}

fn a_user_selects_rows_with_the_keyboard() {
    let ui = Ui::new();
    let files = files(&ui, 100_000, 300.0, 200.0);
    let (node, table) = (files.node, files.table(&ui));
    ui.app.perform(node, &Action::Focus).unwrap();
    assert!(ui.is_focused(node));
    let press = |held, key| {
        ui.press(files.window, held, key);
        ui.events(1)
    };
    assert_eq!(press(NONE, DOWN), [changed(node, &["k0"])]);
    assert_eq!(press(NONE, DOWN), [changed(node, &["k1"])]);
    ui.set(node, PropertyId::Multiple, true);
    ui.settle();
    assert_eq!(press(SHIFT, DOWN), [changed(node, &["k1", "k2"])]);
    assert_eq!(press(NONE, UP), [changed(node, &["k1"])]);
    // What Command and A does in the menu.
    // SAFETY: the sender may be nil.
    unsafe { table.selectAll(None) };
    let all = ui.events(1);
    let [(_, EventKind::Change, Some(Value::Strings(all)))] = all.as_slice() else {
        panic!("one change");
    };
    assert_eq!(all.len(), 100_000);
    assert_eq!(all.last().unwrap(), "k99999");
    // Letters look for nothing.
    ui.press(files.window, NONE, Key("f", 3));
    ui.pass();
    assert_eq!(ui.take_events(), []);
}

/// The Edit menu sends `selectAll:` while the event of AppKit is the button that chose
/// the item being let go, as at the end of a drag.
fn the_menu_selects_all_rows_of_a_table_that_was_never_clicked() {
    let ui = Ui::new();
    release_the_button();
    let files = files(&ui, 4, 300.0, 200.0);
    let (node, table) = (files.node, files.table(&ui));
    ui.set(node, PropertyId::Multiple, true);
    ui.settle();
    ui.app.focus(node).unwrap();
    ui.settle();
    release_the_button();
    // SAFETY: the sender may be nil.
    unsafe { table.selectAll(None) };
    assert_eq!(ui.events(1), [changed(node, &["k0", "k1", "k2", "k3"])]);
}

fn tab_leaves_a_table_and_comes_back() {
    let ui = Ui::new();
    let files = files(&ui, 1000, 300.0, 200.0);
    let column = ui.app.parent(files.node).unwrap().unwrap();
    let after = ui.node(WidgetKind::TextInput, &[]);
    handled(ui.app.append(column, after));
    ui.app.focus(files.node).unwrap();
    ui.settle();
    ui.press(files.window, NONE, TAB);
    ui.wait_for("the focus goes on", || ui.is_focused(after));
    ui.press(files.window, SHIFT, BACK_TAB);
    ui.wait_for("the focus comes back", || ui.is_focused(files.node));
    assert_eq!(ui.take_events(), []);
}

fn return_submits_once_and_only_a_selection() {
    let ui = Ui::new();
    let files = files(&ui, 5, 300.0, 200.0);
    let node = files.node;
    ui.press(files.window, NONE, RETURN);
    ui.pass();
    assert_eq!(ui.take_events(), []);
    ui.set(node, PropertyId::Selection, keys(&["k3"]));
    ui.settle();
    ui.press(files.window, NONE, RETURN);
    assert_eq!(ui.events(1), [submitted(node)]);
    ui.press(files.window, NONE, Key("\u{3}", 76));
    assert_eq!(ui.events(1), [submitted(node)]);
    // A key that is held, also since before the Table had the focus.
    let native = ui.native(files.window);
    for event in key_events(native.windowNumber(), NONE, RETURN, true) {
        native.sendEvent(&event);
    }
    ui.pass();
    assert_eq!(ui.take_events(), []);
    ui.set(node, PropertyId::Enabled, false);
    ui.settle();
    ui.press(files.window, NONE, RETURN);
    ui.pass();
    assert_eq!(ui.take_events(), []);
}

fn what_the_application_selects_is_no_change() {
    let ui = Ui::new();
    let files = files(&ui, 50_000, 300.0, 200.0);
    let (node, table) = (files.node, files.table(&ui));
    ui.set(node, PropertyId::Selection, keys(&["k3", "k1"]));
    ui.settle();
    assert_eq!(selected(&table), [1]);
    ui.set(node, PropertyId::Multiple, true);
    ui.settle();
    assert_eq!(selected(&table), [1, 3]);
    let odd: Vec<String> = (0..50_000)
        .skip(1)
        .step_by(2)
        .map(|n| format!("k{n}"))
        .collect();
    ui.set(
        node,
        PropertyId::Selection,
        odd.into_iter().collect::<Strings>(),
    );
    ui.settle();
    assert_eq!(table.numberOfSelectedRows(), 25_000);
    // Fewer than are selected.
    files.change(&ui, |records| records.truncate(4));
    ui.settle();
    assert_eq!(selected(&table), [1, 3]);
    ui.set(node, PropertyId::Selection, Strings::default());
    ui.settle();
    assert_eq!(selected(&table), [0_usize; 0]);
    ui.pass();
    assert_eq!(ui.take_events(), []);
}

fn the_selection_and_the_position_stay_when_the_records_change() {
    let ui = Ui::new();
    let files = files(&ui, 1000, 300.0, 200.0);
    let (node, table) = (files.node, files.table(&ui));
    ui.set(node, PropertyId::Selection, keys(&["k503"]));
    handled(ui.app.scroll_to_record(node, "k505"));
    ui.settle();
    let before = in_view(&ui, node);
    assert!(before.contains(&503) && before.end == 506, "{before:?}");
    files.change(&ui, |records| records.insert(0, record(5000)));
    ui.settle();
    assert_eq!(
        (in_view(&ui, node), selected(&table)),
        (before.clone(), vec![504])
    );
    assert_eq!(text(&table, 505, 0).unwrap(), "File 504");
    files.change(&ui, |records| records.reverse());
    ui.settle();
    assert_eq!((in_view(&ui, node), selected(&table)), (before, vec![496]));
    // Fewer than there were above the view.
    files.change(&ui, |records| records.truncate(100));
    ui.settle();
    assert_eq!(in_view(&ui, node).end, 100);
    assert_eq!(text(&table, 99, 0).unwrap(), "File 900");
    files.change(&ui, Vec::clear);
    ui.settle();
    assert_eq!((in_view(&ui, node), table.numberOfRows()), (0..0, 0));
    files.change(&ui, |records| records.extend((0..3).map(record)));
    ui.settle();
    assert_eq!(
        (in_view(&ui, node), text(&table, 0, 0).unwrap()),
        (0..3, "File 0".into())
    );
    assert_eq!(ui.take_events(), []);
}

fn only_the_row_that_has_changed_is_written_again() {
    let ui = Ui::new();
    let files = files(&ui, 1000, 300.0, 200.0);
    let table = files.table(&ui);
    let mark = |row: isize| {
        let cell = table
            .viewAtColumn_row_makeIfNecessary(0, row, false)
            .unwrap();
        label(&cell).setStringValue(&NSString::from_str("mark"));
    };
    (0..5).for_each(mark);
    files.records.0.borrow_mut()[2].1[0] = "Other".into();
    handled(ui.app.update_record(files.node, 2));
    ui.settle();
    let texts: Vec<_> = (0..5).map(|row| text(&table, row, 0).unwrap()).collect();
    assert_eq!(texts, ["mark", "mark", "Other", "mark", "mark"]);
}

fn rows_that_scroll_into_view_have_their_texts() {
    let ui = Ui::new();
    let files = files(&ui, 10_000, 300.0, 200.0);
    let (frame, table) = (files.frame(&ui), files.table(&ui));
    let clip = frame.contentView();
    let height = table.rowHeight();
    let mut first = 0;
    // Far away, and then by a few rows at a time.
    for step in [4000.0, 3.0, 3.0, 9.0, -20.0, 5000.0] {
        let place = clip.bounds().origin;
        clip.scrollToPoint(NSPoint::new(0.0, place.y + step * height));
        frame.reflectScrolledClipView(&clip);
        ui.settle();
        first += step as isize;
        let rows = in_view(&ui, files.node);
        assert_eq!(rows.start as isize, first);
        ui.picture(files.node);
        for row in rows {
            let shown = text(&table, row as isize, 0);
            assert_eq!(shown, Some(format!("File {row}")));
        }
    }
}

fn a_heading_reacts_where_the_application_hears_it() {
    let ui = Ui::new();
    let files = files(&ui, 5, 300.0, 200.0);
    let table = files.table(&ui);
    ui.listen(files.name, EventKind::Click);
    ui.set(files.name, PropertyId::Sort, SortOrder::Descending);
    ui.settle();
    let columns = table.tableColumns().to_vec();
    assert!(table.indicatorImageInTableColumn(&columns[0]).is_some());
    assert!(table.indicatorImageInTableColumn(&columns[1]).is_none());
    let click = (files.name, EventKind::Click, None);
    let (name, size) = (from_end(&table, 0, -50.0), from_end(&table, 1, -40.0));
    click_header(&table, size);
    click_header(&table, name);
    assert_eq!(ui.events(1), std::slice::from_ref(&click));
    // Let go somewhere else.
    over(&table, NSEventType::LeftMouseDown, name, 1);
    over(&table, NSEventType::LeftMouseDragged, size, 1);
    over(&table, NSEventType::LeftMouseUp, size, 1);
    click_header(&table, name);
    assert_eq!(ui.events(1), std::slice::from_ref(&click));
    ui.app.perform(files.name, &Action::Click).unwrap();
    assert_eq!(ui.events(1), [click]);
    let refused = ui.app.perform(files.size, &Action::Click);
    assert!(
        matches!(refused, Err(ActionError::Failed(_))),
        "{refused:?}"
    );
    ui.set(files.node, PropertyId::Enabled, false);
    ui.settle();
    click_header(&table, name);
    ui.pass();
    assert_eq!(ui.take_events(), []);
}

fn the_columns_share_the_width_and_scroll_sideways() {
    with_each_bar(|| {
        let ui = Ui::new();
        let files = files(&ui, 1000, 300.0, 200.0);
        let (frame, table) = (files.frame(&ui), files.table(&ui));
        let bar = bar(&files, &ui);
        let has_bar = frame.scrollerStyle() == NSScrollerStyle::Legacy;
        assert_eq!(bar > 0.0, has_bar);
        assert_eq!(widths(&table), [210.0 - bar, 90.0]);
        let place = ui.observe(files.size).frame;
        assert_eq!((place.x, place.y, place.width), (210.0 - bar, 0.0, 90.0));
        ui.length(files.node, PropertyId::Width, 100.0);
        ui.settle();
        assert_eq!(widths(&table), [120.0, 90.0]);
        assert_eq!(ui.observe(files.node).frame.width, 100.0);
        let clip = frame.contentView();
        frame.scrollClipView_toPoint(&clip, NSPoint::new(110.0 + bar, clip.bounds().origin.y));
        ui.settle();
        assert_eq!(ui.observe(files.size).frame.x, 10.0 - bar);
        assert_eq!(in_view(&ui, files.node).start, 0);
        // A row that comes into view leaves the columns where they are.
        handled(ui.app.scroll_to_record(files.node, "k500"));
        ui.settle();
        assert_eq!(frame.contentView().bounds().origin.x, 110.0 + bar);
        // No room for a row.
        ui.length(files.node, PropertyId::Height, 20.0);
        ui.settle();
        assert_eq!(in_view(&ui, files.node), 0..0);
        // More than all of them need.
        ui.length(files.node, PropertyId::Width, 600.0);
        ui.length(files.node, PropertyId::Height, 200.0);
        ui.set(files.name, PropertyId::Grow, 0.0);
        ui.settle();
        assert_eq!(widths(&table), [120.0, 90.0]);
        assert_eq!(frame.contentView().bounds().origin.x, 0.0);
        // In another order, and without one.
        handled(ui.app.insert(files.node, files.size, 0));
        ui.settle();
        assert_eq!(widths(&table), [90.0, 120.0]);
        let row = in_view(&ui, files.node).start as isize;
        // Each shows the text of its place.
        assert_eq!(text(&table, row, 0).unwrap(), format!("File {row}"));
        ui.set(files.size, PropertyId::Visible, false);
        ui.settle();
        assert_eq!(widths(&table), [120.0]);
        assert_eq!(text(&table, row, 0).unwrap(), format!("{row} kB"));
    });
}

fn a_heading_is_scrolled_to_in_its_table_and_around_it() {
    with_each_bar(|| {
        let ui = Ui::new();
        let files = files(&ui, 1000, 150.0, 200.0);
        let column = ui.app.parent(files.node).unwrap().unwrap();
        let above = ui.text(WidgetKind::Label, "Above");
        ui.length(above, PropertyId::Height, 500.0);
        handled(ui.app.insert(column, above, 0));
        let view = ui.app.create(WidgetKind::ScrollView).unwrap();
        handled(ui.app.append(view, column));
        handled(ui.app.append(files.window, view));
        ui.length(files.window, PropertyId::Height, 100.0);
        ui.settle();
        ui.listen(files.size, EventKind::Click);
        ui.settle();
        assert_eq!(ui.app.is_out_of_view(files.size), Ok(true));
        // It scrolls there first.
        ui.app.perform(files.size, &Action::Click).unwrap();
        assert_eq!(ui.events(1), [(files.size, EventKind::Click, None)]);
        assert_eq!(ui.app.is_out_of_view(files.size), Ok(false));
        let table = ui.observe(files.node).window_frame;
        let heading = ui.observe(files.size).window_frame;
        let end = table.x + table.width - bar(&files, &ui);
        assert_eq!((heading.x + heading.width, heading.y), (end, table.y));
        assert!(table.y >= 0.0 && table.y < 100.0, "{table:?}");
    });
}

fn a_table_has_the_height_of_ten_rows_by_nature() {
    with_each_bar(|| {
        let ui = Ui::new();
        let files = files(&ui, 100, 300.0, 200.0);
        let table = files.table(&ui);
        ui.set(files.node, PropertyId::Width, nativane_core::Length::AUTO);
        ui.set(files.node, PropertyId::Height, nativane_core::Length::AUTO);
        let column = ui.app.parent(files.node).unwrap().unwrap();
        ui.set(column, PropertyId::Align, nativane_core::Align::Start);
        ui.length(files.window, PropertyId::Height, 400.0);
        ui.settle();
        assert_eq!(in_view(&ui, files.node), 0..10);
        let frame = ui.observe(files.node).frame;
        let height = header(&table).frame().size.height + 10.0 * table.rowHeight();
        assert_eq!(
            (frame.width, frame.height),
            (210.0 + bar(&files, &ui), height)
        );
    });
}

fn a_user_drags_the_width_of_a_column() {
    let ui = Ui::new();
    let files = files(&ui, 5, 500.0, 200.0);
    let table = files.table(&ui);
    // Between two others, one of which grows.
    let last = ui.text(WidgetKind::TableColumn, "Last");
    ui.set(last, PropertyId::Grow, 1.0);
    handled(ui.app.append(files.node, last));
    ui.listen(files.size, EventKind::Click);
    ui.settle();
    assert_eq!(widths(&table), [205.0, 90.0, 205.0]);
    let drag = |column: isize, way: f64| {
        let start = from_end(&table, column, -2.0);
        over(&table, NSEventType::LeftMouseDown, start, 1);
        let end = NSPoint::new(start.x + way, start.y);
        over(&table, NSEventType::LeftMouseDragged, end, 1);
        over(&table, NSEventType::LeftMouseUp, end, 1);
        ui.settle();
    };
    // Those before it stay, and the one after it takes what is left.
    drag(1, 40.0);
    assert_eq!(widths(&table), [205.0, 130.0, 165.0]);
    drag(1, -400.0);
    assert_eq!(widths(&table), [205.0, 10.0, 285.0]);
    assert_eq!(ui.take_events(), []);
    // It stays whatever else changes, until the application says something about it.
    files.change(&ui, |records| records.reverse());
    ui.set(files.size, PropertyId::Text, "Other");
    ui.length(files.node, PropertyId::Width, 520.0);
    ui.settle();
    assert_eq!(widths(&table), [205.0, 10.0, 305.0]);
    ui.length(files.size, PropertyId::Width, 80.0);
    ui.settle();
    assert_eq!(widths(&table), [205.0, 80.0, 235.0]);
    // A double click takes it back.
    over(
        &table,
        NSEventType::LeftMouseDown,
        from_end(&table, 0, 2.0),
        2,
    );
    assert_eq!(widths(&table), [220.0, 80.0, 220.0]);
    ui.set(files.node, PropertyId::Enabled, false);
    ui.settle();
    drag(0, 50.0);
    assert_eq!(widths(&table), [220.0, 80.0, 220.0]);
}

fn a_drag_of_a_width_ends_when_the_columns_change() {
    for how in ["added", "gone", "hidden", "disabled", "destroyed"] {
        let ui = Ui::new();
        let files = files(&ui, 5, 500.0, 200.0);
        let table = files.table(&ui);
        let start = from_end(&table, 0, 0.0);
        let end = NSPoint::new(start.x - 100.0, start.y);
        over(&table, NSEventType::LeftMouseDown, start, 1);
        over(&table, NSEventType::LeftMouseDragged, end, 1);
        assert_eq!(widths(&table), [310.0, 90.0]);
        match how {
            "added" => {
                let first = ui.text(WidgetKind::TableColumn, "First");
                handled(ui.app.insert(files.node, first, 0));
            }
            "gone" => handled(ui.app.destroy(files.name)),
            "hidden" => ui.set(files.node, PropertyId::Visible, false),
            "disabled" => ui.set(files.node, PropertyId::Enabled, false),
            _ => handled(ui.app.destroy(files.node)),
        }
        ui.settle();
        let before = widths(&table);
        over(&table, NSEventType::LeftMouseDragged, start, 1);
        over(&table, NSEventType::LeftMouseUp, start, 1);
        ui.settle();
        assert_eq!(widths(&table), before, "{how}");
    }
}

fn a_drag_over_the_rows_ends_when_the_table_is_disabled_hidden_or_gone() {
    // With nothing done to the Table, the drag reaches the last row: so it is seen
    // to go on in the other cases, if they do not stop it.
    for how in ["kept", "disabled", "hidden", "destroyed", "shorter"] {
        let ui = Ui::new();
        let files = files(&ui, 6, 300.0, 200.0);
        let (node, table) = (files.node, files.table(&ui));
        ui.set(node, PropertyId::Multiple, true);
        ui.settle();
        let _front = Front::new(&ui, files.window);
        ui.wait_for_mouse(files.window);
        let (first, second, last) = (at_row(&table, 0), at_row(&table, 2), at_row(&table, 5));
        ui.mouse(files.window, NSEventType::LeftMouseDown, first);
        ui.drag(files.window, second);
        let (mut step, mut calls) = (0, 0);
        ui.wait_for("the end of the drag", || {
            let is_done = !ui.app.is_turn_requested();
            if step == 0 && is_done && selected(&table) == [0, 1, 2] {
                step = 1;
                match how {
                    "kept" => {}
                    "disabled" => ui.set(node, PropertyId::Enabled, false),
                    "hidden" => ui.set(node, PropertyId::Visible, false),
                    "destroyed" => handled(ui.app.destroy(node)),
                    _ => files.change(&ui, |records| records.truncate(2)),
                }
            } else if step == 1 && is_done {
                step = 2;
                ui.drag(files.window, last);
            } else if step == 2 {
                calls += 1;
                if calls == 30 {
                    step = 3;
                    ui.mouse(files.window, NSEventType::LeftMouseUp, last);
                }
            }
            step == 3 && !is_tracking()
        });
        ui.settle();
        let seen = ui.take_events();
        if how == "shorter" {
            // The drag goes on over what is left.
            assert_eq!(table.numberOfRows(), 2);
            assert_eq!(selected(&table), [0, 1]);
            // The application keeps the key of the record that is gone.
            assert_eq!(
                ui.value(node, PropertyId::Selection),
                keys(&["k0", "k1", "k2"]).into()
            );
            assert_eq!(seen.last(), Some(&changed(node, &["k0", "k1", "k2"])));
            continue;
        }
        let (expected, rows) = match how {
            "kept" => (
                changed(node, &["k0", "k1", "k2", "k3", "k4", "k5"]),
                vec![0, 1, 2, 3, 4, 5],
            ),
            _ => (changed(node, &["k0", "k1", "k2"]), vec![0, 1, 2]),
        };
        assert_eq!(seen.last(), Some(&expected), "{how}");
        if how != "destroyed" {
            assert_eq!(selected(&table), rows, "{how}");
        }
    }
}

fn the_wheel_is_for_what_is_around_a_table_with_nothing_to_scroll() {
    let ui = Ui::new();
    let files = files(&ui, 100, 300.0, 200.0);
    let frame = files.frame(&ui);
    let around = Around::new();
    let reached = |down: i32| {
        let before = around.count();
        // SAFETY: the returned pointer holds the responder.
        let next = unsafe { frame.nextResponder() };
        // SAFETY: both live until it is put back.
        unsafe { frame.setNextResponder(Some(&around)) };
        frame.scrollWheel(&wheel(0, down));
        // SAFETY: as above.
        unsafe { frame.setNextResponder(next.as_deref()) };
        around.count() > before
    };
    // At its end too.
    assert!(!reached(3) && !reached(-3));
    files.change(&ui, |records| records.truncate(3));
    ui.settle();
    assert!(reached(3) && reached(-3));
}

fn a_long_text_and_a_line_break_stay_in_their_row() {
    let ui = Ui::new();
    let files = files(&ui, 5, 300.0, 200.0);
    let table = files.table(&ui);
    let height = table.rectOfRow(4).origin.y;
    let long = "long text ".repeat(100);
    files.change(&ui, |records| {
        records[0].1[0] = "one\ntwo\r\nthree".into();
        records[1].1[0] = long.clone();
        records[1].1[1] = long.clone();
    });
    ui.settle();
    assert_eq!(text(&table, 0, 0).unwrap(), "one two three");
    assert_eq!(table.rectOfRow(4).origin.y, height);
    // The end of the first cell of the row is an ellipsis, and nothing is drawn between
    // the cells.
    let picture = ui.picture(files.node);
    let row = table.convertRect_toView(table.rectOfRow(1), Some(&files.frame(&ui)));
    let scale = picture[0].len() / 300;
    let lines = row.origin.y as usize * scale..(row.origin.y + row.size.height) as usize * scale;
    let ink = |place: usize| {
        let ground = picture[lines.start][place];
        let mut pixels = lines.clone().map(|line| picture[line][place]);
        pixels.any(|pixel| crate::support::is_ink(pixel, ground))
    };
    let edge = widths(&table)[0] as usize * scale;
    assert!(!(edge - 2..edge + 2).any(ink));
    assert!((edge - 20 * scale..edge).any(ink));
}

fn the_headers_of_a_picture_hide_the_rows_below_them() {
    let ui = Ui::new();
    let files = files(&ui, 100, 300.0, 200.0);
    let heads = || {
        let picture = ui.picture(files.node);
        let height = header(&files.table(&ui)).frame().size.height as usize;
        // Without the line at their end.
        picture[..(height - 3) * picture[0].len() / 300].to_vec()
    };
    let before = heads();
    handled(ui.app.scroll_to_record(files.node, "k50"));
    ui.settle();
    assert_eq!(heads(), before);
}

fn a_picture_has_the_rows_light_and_dark() {
    let ui = Ui::new();
    let files = files(&ui, 3, 300.0, 200.0);
    let table = files.table(&ui);
    // SAFETY: constants of the system.
    let names = unsafe { [NSAppearanceNameAqua, NSAppearanceNameDarkAqua] };
    for (name, is_dark) in names.into_iter().zip([false, true]) {
        let appearance = NSAppearance::appearanceNamed(name);
        ui.native(files.window).setAppearance(appearance.as_deref());
        ui.settle();
        let picture = ui.picture(files.node);
        let scale = picture[0].len() / 300;
        for index in 0..3 {
            let row = table.rectOfRow(index);
            let row = table.convertRect_toView(row, Some(&files.frame(&ui)));
            let [top, bottom] =
                [row.origin.y, row.origin.y + row.size.height].map(|line| line as usize * scale);
            // Inside of the cell of the name.
            let lines = &picture[top + 2 * scale..bottom - 2 * scale];
            let ground = lines[0][150 * scale];
            let ink = lines
                .iter()
                .flat_map(|line| &line[..150 * scale])
                .any(|pixel| crate::support::is_ink(*pixel, ground));
            assert!(ink, "row {index}, dark: {is_dark}");
            let brightness: u32 = ground.iter().map(|part| u32::from(*part)).sum();
            assert_eq!(brightness < 300, is_dark, "row {index}: {ground:?}");
        }
    }
}

fn a_table_that_is_gone_is_released() {
    let ui = Ui::new();
    let (table, frame) = autoreleasepool(|_| {
        let files = files(&ui, 100, 300.0, 200.0);
        ui.picture(files.node);
        let table = Weak::from_retained(&files.table(&ui));
        let frame = Weak::from_retained(&files.frame(&ui));
        handled(ui.app.destroy(files.node));
        (table, frame)
    });
    let is_gone = || autoreleasepool(|_| table.load().is_none() && frame.load().is_none());
    ui.wait_for("the table is gone", is_gone);
}

fn a_table_tells_a_screen_reader_of_its_names() {
    let ui = Ui::new();
    let files = files(&ui, 2, 300.0, 200.0);
    ui.set(files.node, PropertyId::AccessibleLabel, "Files");
    ui.set(
        files.node,
        PropertyId::AccessibleDescription,
        "Newest first",
    );
    ui.set(files.size, PropertyId::AccessibleLabel, "Size in kB");
    ui.set(files.name, PropertyId::Sort, SortOrder::Ascending);
    ui.listen(files.name, EventKind::Click);
    ui.settle();
    let table = files.table(&ui);
    let row = |n: usize| {
        let cell = |text: &str| format!("AXCell<|||>(AXStaticText<||{text}|>())");
        let cells = [format!("File {n}"), format!("{n} kB")].map(|text| cell(&text));
        format!("AXRow<|||>({})", cells.join(" "))
    };
    let seen = told(&table);
    let start = format!("AXTable<Files|||Newest first>({} {}", row(0), row(1));
    assert!(seen.starts_with(&start), "{seen}");
    let heads = "AXGroup<|||>(AXButton<|Name||>() AXButton<Size in kB|Size||>())";
    assert!(seen.contains(heads), "{seen}");
    let buttons = inside(&header(&table));
    let sorted = buttons.iter().map(|button| ask(button, "SortDirection"));
    let sorted: Vec<_> = sorted
        .map(|sorted| sorted.and_then(|sorted| sorted.downcast::<NSString>().ok()))
        .map(|sorted| sorted.map(|sorted| sorted.to_string()))
        .collect();
    let [first, second] = ["AXAscendingSortDirection", "AXUnknownSortDirection"];
    assert_eq!(sorted, [Some(first.to_owned()), Some(second.to_owned())]);
    // A screen reader presses them.
    for button in &buttons {
        // SAFETY: the method takes a text, the name of an action.
        unsafe {
            let press = NSString::from_str("AXPress");
            let () = msg_send![&**button, accessibilityPerformAction: &*press];
        }
    }
    assert_eq!(ui.events(1), [(files.name, EventKind::Click, None)]);
}

/// What a screen reader is told of an object and of what is in it: its role and its
/// texts, which are its name, title, value and description.
fn told(object: &AnyObject) -> String {
    let texts = ["Label", "Title", "Value", "Help"].map(|name| {
        let found = ask(object, name).and_then(|found| found.downcast::<NSString>().ok());
        found.map_or_else(String::new, |found| found.to_string())
    });
    let role = ask(object, "Role").and_then(|role| role.downcast::<NSString>().ok());
    let role = role.map_or_else(String::new, |role| role.to_string());
    let inside: Vec<_> = inside(object).iter().map(|child| told(child)).collect();
    format!("{role}<{}>({})", texts.join("|"), inside.join(" "))
}

fn inside(object: &AnyObject) -> Vec<Retained<AnyObject>> {
    let children = ask(object, "Children").and_then(|found| found.downcast::<NSArray>().ok());
    children.map_or_else(Vec::new, |children| children.to_vec())
}

/// What an object says for the accessibility: in the way of today, or like the rows of a
/// table in that from before.
fn ask(object: &AnyObject, name: &str) -> Option<Retained<AnyObject>> {
    let method = std::ffi::CString::new(format!("accessibility{name}")).unwrap();
    let method = Sel::register(&method);
    let before = match name {
        "Label" => "AXDescription".to_owned(),
        _ => format!("AX{name}"),
    };
    let before = NSString::from_str(&before);
    let responds = |method: Sel| -> bool {
        // SAFETY: every object has this method.
        unsafe { msg_send![object, respondsToSelector: method] }
    };
    if responds(method) {
        // SAFETY: a method without an argument that returns an object.
        let found: Option<Retained<AnyObject>> =
            unsafe { msg_send![object, performSelector: method] };
        if found.is_some() {
            return found;
        }
    }
    if !responds(sel!(accessibilityAttributeValue:)) {
        return None;
    }
    // SAFETY: the method takes a text and returns an object.
    unsafe { msg_send![object, accessibilityAttributeValue: &*before] }
}
