//! The table of a Table: that of macOS, which asks here for the text of each cell that
//! it shows, and in a view that scrolls it.
//!
//! What the user does with the headers is done here. AppKit would follow the mouse in a
//! loop of its own, and go on with the place of a column that a turn has taken away
//! meanwhile.

use std::cell::{Cell, OnceCell, RefCell};
use std::ops::Range;
use std::ptr::NonNull;
use std::rc::Weak;
use std::sync::Arc;

use block2::RcBlock;
use nativane_core::{NodeId, SortOrder, TableRows, TextAlign};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilitySortDirection, NSBezierPath, NSBorderType, NSColor,
    NSControlTextEditingDelegate, NSEvent, NSEventModifierFlags, NSEventPhase, NSGraphicsContext,
    NSImage, NSLineBreakMode, NSScrollView, NSScroller, NSTableCellView, NSTableColumn,
    NSTableHeaderView, NSTableRowView, NSTableView, NSTableViewColumnAutoresizingStyle,
    NSTableViewDataSource, NSTableViewDelegate, NSTableViewStyle, NSTextAlignment, NSTextField,
    NSUserInterfaceItemIdentification, NSView, NSViewBoundsDidChangeNotification,
};
use objc2_foundation::{
    NSEdgeInsets, NSIndexSet, NSInteger, NSMutableIndexSet, NSNotification, NSNotificationCenter,
    NSPoint, NSRange, NSRect, NSSize, NSString,
};

use super::classes::{Listener, guard};
use crate::backend::{Shared, Signal};

/// What AppKit leaves between the cells of two columns, half of it on each side, also in
/// the headers. It is a part of the width of a column here, and comes on top of it there.
const SPACING: f64 = 8.0;

/// How far from the edge of a column the user can take hold of it.
const REACH: f64 = 4.0;

/// The least width that the user can give a column, that of AppKit.
const LEAST: f64 = 10.0;

/// A column that is visible.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Heading {
    pub node: NodeId,
    /// Which of the texts of a row it shows: its place among all columns.
    pub cell: usize,
    pub text: String,
    pub align: TextAlign,
    pub sort: SortOrder,
    pub is_clickable: bool,
    pub label: String,
    pub description: String,
}

/// A text in one line.
fn line(text: &str) -> Retained<NSString> {
    if text.contains(['\r', '\n']) {
        return NSString::from_str(&text.replace("\r\n", " ").replace(['\r', '\n'], " "));
    }
    NSString::from_str(text)
}

fn alignment(align: TextAlign) -> NSTextAlignment {
    match align {
        TextAlign::Center => NSTextAlignment::Center,
        TextAlign::End => NSTextAlignment::Right,
        _ => NSTextAlignment::Left,
    }
}

fn place(row: NSInteger) -> usize {
    usize::try_from(row).unwrap_or(usize::MAX)
}

fn number(place: usize) -> NSInteger {
    NSInteger::try_from(place).unwrap_or(NSInteger::MAX)
}

// ------------------------------------------------------------ the cells -----

define_class!(
    /// A cell of the table: a text in the middle of the height.
    // SAFETY: `NSTableCellView` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSTableCellView)]
    #[thread_kind = MainThreadOnly]
    struct CellView;

    impl CellView {
        #[unsafe(method(resizeSubviewsWithOldSize:))]
        fn resize_subviews(&self, _: NSSize) {
            guard(|| self.arrange());
        }
    }
);

/// What the cells of a table are kept by, to be used again.
fn cell_name() -> Retained<NSString> {
    NSString::from_str("nativane")
}

impl CellView {
    fn new(main: MainThreadMarker) -> Retained<CellView> {
        let this = CellView::alloc(main).set_ivars(());
        // SAFETY: the initializer of `NSView`.
        let this: Retained<CellView> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setIdentifier(Some(&cell_name()));
        let label = NSTextField::labelWithString(&NSString::new(), main);
        label.setUsesSingleLineMode(true);
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        this.addSubview(&label);
        // AppKit gives it the colour of a row that is selected.
        // SAFETY: the view around the label holds it.
        unsafe { this.setTextField(Some(&label)) };
        this
    }

    fn label(&self) -> Option<Retained<NSTextField>> {
        // SAFETY: the label is there as long as this.
        unsafe { self.textField() }
    }

    fn arrange(&self) {
        let Some(label) = self.label() else {
            return;
        };
        let size = self.bounds().size;
        let height = label.intrinsicContentSize().height;
        let corner = NSPoint::new(0.0, ((size.height - height) / 2.0).floor());
        label.setFrame(NSRect::new(corner, NSSize::new(size.width, height)));
    }

    fn show(&self, text: &str, align: TextAlign, is_enabled: bool) {
        let Some(label) = self.label() else {
            return;
        };
        let text = line(text);
        if label.stringValue() != text {
            label.setStringValue(&text);
        }
        let align = alignment(align);
        if label.alignment() != align {
            label.setAlignment(align);
        }
        label.setTextColor(Some(&*match is_enabled {
            true => NSColor::labelColor(),
            false => NSColor::disabledControlTextColor(),
        }));
    }
}

// ---------------------------------------------------------- the headers -----

/// The edge of a column that the user holds.
#[derive(Clone, Copy)]
struct Grip {
    column: NodeId,
    /// From the mouse to the edge.
    offset: f64,
}

/// What the user does with the headers.
#[derive(Default)]
pub(crate) struct Hand {
    grip: Cell<Option<Grip>>,
    /// The header under the button of the mouse.
    pressed: Cell<Option<NodeId>>,
}

define_class!(
    /// The headers of the columns.
    // SAFETY: `NSTableHeaderView` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSTableHeaderView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Hand]
    struct HeaderView;

    impl HeaderView {
        /// On the screen the rows are blurred behind the headers, which a picture that the
        /// views draw does not have: there one would read both.
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, area: NSRect) {
            guard(|| {
                let context = NSGraphicsContext::currentContext();
                if context.is_some_and(|context| !context.isDrawingToScreen()) {
                    NSColor::controlBackgroundColor().setFill();
                    NSBezierPath::fillRect(area);
                }
            });
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), drawRect: area] }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            guard(|| self.pressed(event));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            guard(|| self.dragged(event));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            guard(|| self.released(event));
        }
    }
);

impl HeaderView {
    fn new(main: MainThreadMarker) -> Retained<HeaderView> {
        let this = HeaderView::alloc(main).set_ivars(Hand::default());
        // SAFETY: the initializer of `NSObject`, which gives it the height of macOS.
        unsafe { msg_send![super(this), init] }
    }

    fn table(&self) -> Option<Retained<TableView>> {
        self.tableView()?.downcast().ok()
    }

    fn mouse(&self, event: &NSEvent) -> NSPoint {
        self.convertPoint_fromView(event.locationInWindow(), None)
    }

    /// The column whose header is under the mouse.
    fn column_at(&self, table: &TableView, mouse: NSPoint) -> Option<NodeId> {
        let place = usize::try_from(self.columnAtPoint(mouse)).ok()?;
        Some(table.ivars().headings.borrow().get(place)?.node)
    }

    /// The column that ends under the mouse, the last one of several.
    fn edge_at(&self, table: &TableView, mouse: NSPoint) -> Option<(NodeId, f64)> {
        let headings = table.ivars().headings.borrow();
        let mut edges = headings.iter().enumerate().rev().map(|(place, heading)| {
            let area = self.headerRectOfColumn(number(place));
            (heading.node, area.origin.x + area.size.width)
        });
        edges.find(|(_, edge)| (edge - mouse.x).abs() <= REACH)
    }

    fn pressed(&self, event: &NSEvent) {
        self.let_go();
        let Some(table) = self.table().filter(|table| table.isEnabled()) else {
            return;
        };
        let mouse = self.mouse(event);
        if let Some((column, edge)) = self.edge_at(&table, mouse) {
            if event.clickCount() == 2 {
                table.tell(|shared, _| shared.free_column(column));
            } else {
                let offset = edge - mouse.x;
                self.ivars().grip.set(Some(Grip { column, offset }));
            }
        } else if let Some(column) = self.column_at(&table, mouse)
            && table.is_clickable(column)
        {
            self.ivars().pressed.set(Some(column));
            self.mark(Some(column));
        }
    }

    fn dragged(&self, event: &NSEvent) {
        let Some(table) = self.table() else {
            return;
        };
        let mouse = self.mouse(event);
        if let Some(grip) = self.ivars().grip.get() {
            let Some(place) = table.place_of(grip.column) else {
                return self.let_go();
            };
            let start = self.headerRectOfColumn(number(place)).origin.x;
            let width = (mouse.x + grip.offset - start).max(LEAST);
            table.tell(|shared, node| shared.widen_column(node, grip.column, width));
        } else if let Some(column) = self.ivars().pressed.get() {
            let is_over = self.column_at(&table, mouse) == Some(column);
            self.mark(is_over.then_some(column));
        }
    }

    fn released(&self, event: &NSEvent) {
        let pressed = self.ivars().pressed.get();
        self.let_go();
        if let Some(table) = self.table()
            && let Some(column) = pressed
            && self.column_at(&table, self.mouse(event)) == Some(column)
        {
            table.press(column);
        }
    }

    /// Ends what the user is doing, if they are.
    fn let_go(&self) {
        self.ivars().grip.set(None);
        if self.ivars().pressed.take().is_some() {
            self.mark(None);
        }
    }

    /// Draws one header pressed, or none.
    fn mark(&self, column: Option<NodeId>) {
        let Some(table) = self.table() else {
            return;
        };
        let headings = table.ivars().headings.borrow();
        for (heading, native) in headings.iter().zip(table.natives()) {
            native
                .headerCell()
                .setHighlighted(column == Some(heading.node));
        }
        self.setNeedsDisplay(true);
    }
}

// ------------------------------------------------------------ the table -----

/// What a table shows, for when AppKit asks.
pub(crate) struct Shown {
    shared: Weak<Shared>,
    node: NodeId,
    source: Retained<Source>,
    header: OnceCell<Retained<HeaderView>>,
    /// What the core has sent. `selected` is what the core knows of.
    rows: RefCell<TableRows>,
    headings: RefCell<Vec<Heading>>,
    /// The rows in view that the core was told last.
    reported: RefCell<Range<usize>>,
    /// Whether AppKit follows the mouse over the rows, within `mouseDown:`.
    is_tracking: Cell<bool>,
    /// Whether that drag has ended, although the user still holds the mouse.
    has_ended: Cell<bool>,
}

define_class!(
    /// The rows of a Table. AppKit makes views for those in view alone, and uses them
    /// again.
    // SAFETY: `NSTableView` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSTableView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Shown]
    pub(crate) struct TableView;

    impl TableView {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let shown = self.ivars();
            shown.is_tracking.set(true);
            // SAFETY: with what this method was called with. It returns when the button
            // is let go.
            let () = unsafe { msg_send![super(self), mouseDown: event] };
            shown.is_tracking.set(false);
            shown.has_ended.set(false);
        }

        /// `NSTableView` keeps Tab for its cells, of which none can be edited.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let is_taken = guard(|| {
                let held = NSEventModifierFlags::Command
                    | NSEventModifierFlags::Control
                    | NSEventModifierFlags::Option;
                let keys = event.charactersIgnoringModifiers();
                let key = keys.and_then(|keys| keys.to_string().chars().next());
                let Some(window) = self.window() else {
                    return false;
                };
                match key {
                    _ if event.modifierFlags().intersects(held) => return false,
                    Some('\t') => window.selectKeyViewFollowingView(self),
                    // With Shift.
                    Some('\u{19}') => window.selectKeyViewPrecedingView(self),
                    _ => return false,
                }
                true
            });
            if !is_taken {
                // SAFETY: with what this method was called with.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }

        /// A double click, also on a header or below the last row.
        #[unsafe(method(opened:))]
        fn opened(&self, _: Option<&AnyObject>) {
            guard(|| {
                let Ok(row) = usize::try_from(self.clickedRow()) else {
                    return;
                };
                if row >= self.ivars().rows.borrow().count {
                    return;
                }
                // It is not selected if the click before it was one with Command.
                if !self.isRowSelected(number(row)) {
                    self.choose(std::slice::from_ref(&(row..row + 1)));
                }
                self.submit();
            });
        }
    }
);

impl TableView {
    fn new(main: MainThreadMarker, listener: &Listener, node: NodeId) -> Retained<TableView> {
        let source = Source::new(main);
        let this = TableView::alloc(main).set_ivars(Shown {
            shared: listener.ivars().clone(),
            node,
            source: source.clone(),
            header: OnceCell::new(),
            rows: RefCell::default(),
            headings: RefCell::default(),
            reported: RefCell::new(0..0),
            is_tracking: Cell::new(false),
            has_ended: Cell::new(false),
        });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<TableView> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        // The others have space beside the columns, which are to fill the width.
        this.setStyle(NSTableViewStyle::Plain);
        this.setIntercellSpacing(NSSize::new(SPACING, 0.0));
        this.setUsesAutomaticRowHeights(false);
        this.setColumnAutoresizingStyle(NSTableViewColumnAutoresizingStyle::NoColumnAutoresizing);
        this.setAllowsColumnReordering(false);
        this.setAllowsColumnSelection(false);
        this.setAllowsColumnResizing(true);
        this.setAllowsEmptySelection(true);
        this.setAllowsMultipleSelection(false);
        this.setAllowsTypeSelect(false);
        let header = HeaderView::new(main);
        this.setHeaderView(Some(&header));
        // It is set once.
        let _ = this.ivars().header.set(header);
        // SAFETY: the table does not hold its target, which is itself. It does not hold
        // the source either, and forgets it when that goes, which is with the table.
        unsafe {
            this.setTarget(Some(&this));
            this.setDoubleAction(Some(sel!(opened:)));
            this.setDelegate(Some(ProtocolObject::from_ref(&*source)));
            this.setDataSource(Some(ProtocolObject::from_ref(&*source)));
        }
        this
    }

    /// Tells the backend something, if it is still there and knows the table.
    fn tell(&self, work: impl FnOnce(&Shared, NodeId)) {
        if let Some(shared) = self.ivars().shared.upgrade()
            && shared.node_of(self).is_some()
        {
            work(&shared, self.ivars().node);
        }
    }

    // --------------------------------------------------- the columns -----

    /// The columns of AppKit, in their order. It changes the array that it gives.
    fn natives(&self) -> Vec<Retained<NSTableColumn>> {
        self.tableColumns().to_vec()
    }

    fn place_of_native(&self, column: &NSTableColumn) -> Option<usize> {
        self.natives().iter().position(|native| **native == *column)
    }

    fn place_of(&self, column: NodeId) -> Option<usize> {
        let headings = self.ivars().headings.borrow();
        headings.iter().position(|heading| heading.node == column)
    }

    fn is_clickable(&self, column: NodeId) -> bool {
        let headings = self.ivars().headings.borrow();
        let heading = headings.iter().find(|heading| heading.node == column);
        heading.is_some_and(|heading| heading.is_clickable)
    }

    /// Has the header of a column do what it does after a click. Whether it reacts.
    pub fn press(&self, column: NodeId) -> bool {
        let is_ours = self.isEnabled() && self.is_clickable(column);
        if is_ours {
            self.tell(|shared, _| shared.signal(column, Signal::Click));
        }
        is_ours
    }

    /// The widths of the columns as they are.
    pub fn widths(&self) -> Vec<f64> {
        let natives = self.natives();
        let widths = natives.iter().map(|column| column.width() + SPACING);
        widths.collect()
    }

    pub fn set_widths(&self, widths: impl Iterator<Item = f64>) {
        for (column, width) in self.natives().iter().zip(widths) {
            let width = (width - SPACING).max(0.0);
            #[allow(clippy::float_cmp)]
            if column.width() != width {
                column.setWidth(width);
            }
        }
    }

    /// Shows these columns.
    pub fn show_columns(&self, new: Vec<Heading>) {
        let old = self.ivars().headings.borrow().clone();
        if old == new {
            return;
        }
        let nodes = |all: &[Heading]| all.iter().map(|one| one.node).collect::<Vec<_>>();
        let (mut now, wanted) = (nodes(&old), nodes(&new));
        if now != wanted {
            // What the user holds may be another one by now.
            self.end_drag();
        }
        // Before AppKit asks for a cell of a column that has just come.
        self.ivars().headings.replace(new.clone());
        let natives = self.natives();
        for (node, native) in now.iter().zip(&natives) {
            if !wanted.contains(node) {
                self.removeTableColumn(native);
            }
        }
        now.retain(|node| wanted.contains(node));
        for (place, node) in wanted.iter().enumerate() {
            match now.iter().position(|other| other == node) {
                Some(before) if before == place => {}
                Some(before) => {
                    self.moveColumn_toColumn(number(before), number(place));
                    let node = now.remove(before);
                    now.insert(place, node);
                }
                None => {
                    let column = NSTableColumn::new(self.mtm());
                    column.setMinWidth(0.0);
                    column.setMaxWidth(crate::scale::MAX_SIZE);
                    column.setEditable(false);
                    column
                        .headerCell()
                        .setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                    self.addTableColumn(&column);
                    let last = now.len();
                    if last != place {
                        self.moveColumn_toColumn(number(last), number(place));
                    }
                    now.insert(place, *node);
                }
            }
        }
        for (new, native) in new.iter().zip(self.natives()) {
            let old = old.iter().find(|old| old.node == new.node);
            if old != Some(new) {
                self.show_heading(new, &native);
            }
        }
        if let Some(header) = self.ivars().header.get() {
            header.setNeedsDisplay(true);
        }
        self.show_cells(None);
    }

    fn show_heading(&self, heading: &Heading, native: &NSTableColumn) {
        native.setTitle(&line(&heading.text));
        let cell = native.headerCell();
        cell.setAlignment(alignment(heading.align));
        let (image, direction) = match heading.sort {
            SortOrder::Ascending => (
                Some("NSAscendingSortIndicator"),
                NSAccessibilitySortDirection::Ascending,
            ),
            SortOrder::Descending => (
                Some("NSDescendingSortIndicator"),
                NSAccessibilitySortDirection::Descending,
            ),
            _ => (None, NSAccessibilitySortDirection::Unknown),
        };
        let image = image.and_then(|name| NSImage::imageNamed(&NSString::from_str(name)));
        self.setIndicatorImage_inTableColumn(image.as_deref(), native);
        cell.setAccessibilitySortDirection(direction);
        let text = |text: &str| (!text.is_empty()).then(|| NSString::from_str(text));
        cell.setAccessibilityLabel(text(&heading.label).as_deref());
        // AppKit tells nobody of this one so far.
        cell.setAccessibilityHelp(text(&heading.description).as_deref());
    }

    /// Ends what the user does with the mouse, if they are.
    pub fn end_drag(&self) {
        // What has not begun cannot end: AppKit asks the same about the rows for
        // "Select All" of a menu.
        if self.ivars().is_tracking.get() {
            self.ivars().has_ended.set(true);
        }
        if let Some(header) = self.ivars().header.get() {
            header.let_go();
        }
    }

    // ------------------------------------------------------ the rows -----

    pub fn count(&self) -> usize {
        self.ivars().rows.borrow().count
    }

    /// Shows these rows, and draws those again that have changed.
    pub fn show_rows(&self, new: TableRows) {
        let old = self.ivars().rows.replace(new.clone());
        if old.count != new.count {
            self.noteNumberOfRowsChanged();
        }
        // Rows that are gone are not selected any more.
        let may_differ = old.count != new.count || old.selected != new.selected;
        if may_differ && *self.selected() != *new.selected {
            self.selectRowIndexes_byExtendingSelection(&indexes(&new.selected), false);
        }
        self.show_cells(Some((&old, &new)));
    }

    /// Writes the texts into the cells that AppKit has: all, or those of rows that
    /// have changed.
    pub fn show_cells(&self, change: Option<(&TableRows, &TableRows)>) {
        let headings = self.ivars().headings.borrow().clone();
        let is_enabled = self.isEnabled();
        let update = RcBlock::new(|_: NonNull<NSTableRowView>, row: NSInteger| {
            let is_same =
                change.is_some_and(
                    |(old, new)| match (old.get(place(row)), new.get(place(row))) {
                        (Some(old), Some(new)) => Arc::ptr_eq(old, new),
                        (old, new) => old.is_none() && new.is_none(),
                    },
                );
            if is_same {
                return;
            }
            for (column, heading) in headings.iter().enumerate() {
                let view = self.viewAtColumn_row_makeIfNecessary(number(column), row, false);
                if let Some(cell) = view.and_then(|view| view.downcast::<CellView>().ok()) {
                    self.fill(&cell, heading, row, is_enabled);
                }
            }
        });
        self.enumerateAvailableRowViewsUsingBlock(&update);
    }

    fn fill(&self, cell: &CellView, heading: &Heading, row: NSInteger, is_enabled: bool) {
        let rows = self.ivars().rows.borrow();
        let text = rows
            .get(place(row))
            .and_then(|row| row.cells.get(heading.cell));
        cell.show(text.map_or("", String::as_str), heading.align, is_enabled);
    }

    /// The selected rows, in ascending order.
    pub fn selected(&self) -> Vec<Range<usize>> {
        let found = RefCell::new(Vec::new());
        let note = RcBlock::new(|range: NSRange, _: NonNull<Bool>| {
            let range = range.location..range.location + range.length;
            found.borrow_mut().push(range);
        });
        self.selectedRowIndexes().enumerateRangesUsingBlock(&note);
        drop(note);
        found.into_inner()
    }

    /// The selected rows, if the core does not know of them yet, which it then does.
    pub fn take_selected(&self) -> Option<Arc<[Range<usize>]>> {
        let selected = self.selected();
        let mut rows = self.ivars().rows.borrow_mut();
        if *rows.selected == *selected {
            return None;
        }
        rows.selected = selected.into();
        Some(Arc::clone(&rows.selected))
    }

    /// Selects these rows and no other, as the user does.
    pub fn choose(&self, rows: &[Range<usize>]) {
        self.selectRowIndexes_byExtendingSelection(&indexes(rows), false);
        self.tell(|shared, node| shared.signal(node, Signal::Change));
    }

    /// A double click. Return goes to `Shared::is_key_taken`, before the table sees it.
    fn submit(&self) {
        if self.isEnabled() && self.numberOfSelectedRows() > 0 {
            self.tell(|shared, node| shared.signal(node, Signal::Submit));
        }
    }

    /// Whether the user can select something now.
    fn is_operable(&self) -> bool {
        // AppKit goes on with a drag whatever happens to the table meanwhile.
        !self.ivars().has_ended.get()
            && self.isEnabled()
            && !self.isHiddenOrHasHiddenAncestor()
            && self.window().is_some()
    }

    /// Tells the core which rows are in view, if others are.
    fn report(&self, rows: Range<usize>) {
        if *self.ivars().reported.borrow() != rows {
            self.ivars().reported.replace(rows.clone());
            self.tell(|shared, node| shared.sink.rows_in_view(node, rows));
        }
    }
}

fn indexes(rows: &[Range<usize>]) -> Retained<NSMutableIndexSet> {
    let set = NSMutableIndexSet::new();
    for rows in rows {
        set.addIndexesInRange(NSRange::new(rows.start, rows.len()));
    }
    set
}

define_class!(
    /// What a table asks and tells.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    struct Source;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for Source {}

    impl Source {
        /// The part of the table in view is another one.
        #[unsafe(method(scrolled:))]
        fn scrolled(&self, notification: &NSNotification) {
            guard(|| {
                let clip = notification.object();
                let clip = clip.and_then(|clip| clip.downcast::<NSView>().ok());
                // SAFETY: the returned pointer holds the view.
                let frame = clip.and_then(|clip| unsafe { clip.superview() });
                if let Some(frame) = frame.and_then(|frame| frame.downcast::<TableFrame>().ok()) {
                    frame.report();
                }
            });
        }
    }

    // SAFETY: the method has the signature of the protocol.
    unsafe impl NSTableViewDataSource for Source {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, table: &NSTableView) -> NSInteger {
            let table = table.downcast_ref::<TableView>();
            guard(|| table.map_or(0, |table| number(table.count())))
        }
    }

    // SAFETY: the protocol has no requirements.
    unsafe impl NSControlTextEditingDelegate for Source {}

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSTableViewDelegate for Source {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for(
            &self,
            table: &NSTableView,
            column: Option<&NSTableColumn>,
            row: NSInteger,
        ) -> Option<Retained<NSView>> {
            guard(|| {
                let table = table.downcast_ref::<TableView>()?;
                let place = table.place_of_native(column?)?;
                let heading = table.ivars().headings.borrow().get(place)?.clone();
                // SAFETY: there is no owner, and nothing is loaded from a file.
                let used = unsafe { table.makeViewWithIdentifier_owner(&cell_name(), None) };
                let used = used.and_then(|view| view.downcast::<CellView>().ok());
                let cell = used.unwrap_or_else(|| CellView::new(self.mtm()));
                table.fill(&cell, &heading, row, table.isEnabled());
                Some(cell.into_super().into_super())
            })
        }

        /// Asked before the user selects anything, with the mouse or a key.
        #[unsafe(method_id(tableView:selectionIndexesForProposedSelection:))]
        fn indexes_for(&self, table: &NSTableView, wanted: &NSIndexSet) -> Retained<NSIndexSet> {
            let own = table.downcast_ref::<TableView>();
            match guard(|| own.is_some_and(TableView::is_operable)) {
                true => objc2::Message::retain(wanted),
                false => table.selectedRowIndexes(),
            }
        }

        #[unsafe(method(tableViewSelectionIsChanging:))]
        fn selection_is_changing(&self, notification: &NSNotification) {
            self.selected(notification);
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selection_did_change(&self, notification: &NSNotification) {
            self.selected(notification);
        }

        /// Of a screen reader. What the mouse does the header itself sees to.
        #[unsafe(method(tableView:didClickTableColumn:))]
        fn clicked(&self, table: &NSTableView, column: &NSTableColumn) {
            guard(|| {
                if let Some(table) = table.downcast_ref::<TableView>()
                    && let Some(place) = table.place_of_native(column)
                {
                    let headings = table.ivars().headings.borrow();
                    let column = headings.get(place).map(|heading| heading.node);
                    drop(headings);
                    column.map(|column| table.press(column));
                }
            });
        }
    }
);

impl Source {
    fn new(main: MainThreadMarker) -> Retained<Source> {
        let this = Source::alloc(main).set_ivars(());
        // SAFETY: the initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }

    fn selected(&self, notification: &NSNotification) {
        guard(|| {
            let table = notification.object();
            if let Some(table) = table.and_then(|table| table.downcast::<TableView>().ok()) {
                table.tell(|shared, node| shared.signal(node, Signal::Change));
            }
        });
    }
}

// ------------------------------------------------ the view around them -----

/// What the view that scrolls the table has.
pub(crate) struct Around {
    table: Retained<TableView>,
    /// Whether what the user scrolls now is for the view around this one, once that is
    /// decided.
    passes_on: Cell<Option<bool>>,
}

define_class!(
    /// The view of a Table.
    // SAFETY: `NSScrollView` has no requirements for these methods, and there is no
    // `Drop`.
    #[unsafe(super = NSScrollView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Around]
    pub(crate) struct TableFrame;

    impl TableFrame {
        /// AppKit scrolls beside the main thread's work also with the method below.
        #[unsafe(method(isCompatibleWithResponsiveScrolling))]
        fn is_compatible() -> bool {
            true
        }

        /// `NSScrollView` keeps every event, also with nothing to scroll.
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            if guard(|| self.passes_on(event)) {
                // SAFETY: the view around this one lives longer than the call.
                if let Some(next) = unsafe { self.nextResponder() } {
                    next.scrollWheel(event);
                }
                return;
            }
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), scrollWheel: event] }
        }
    }
);

impl TableFrame {
    pub fn new(main: MainThreadMarker, listener: &Listener, node: NodeId) -> Retained<TableFrame> {
        let table = TableView::new(main, listener, node);
        let this = TableFrame::alloc(main).set_ivars(Around {
            table: table.clone(),
            passes_on: Cell::new(None),
        });
        // SAFETY: the initializer of `NSView`.
        let this: Retained<TableFrame> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setBorderType(NSBorderType::NoBorder);
        this.setHasVerticalScroller(true);
        this.setHasHorizontalScroller(true);
        this.setAutohidesScrollers(true);
        this.setDocumentView(Some(&table));
        this.follow_style();
        let clip = this.contentView();
        clip.setPostsBoundsChangedNotifications(true);
        let source: &AnyObject = &table.ivars().source;
        // SAFETY: the method takes a notification. The center forgets an observer that
        // is gone.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                source,
                sel!(scrolled:),
                Some(NSViewBoundsDidChangeNotification),
                Some(&clip),
            );
        }
        this
    }

    pub fn table(&self) -> &TableView {
        &self.ivars().table
    }

    /// Takes over whether the user wants bars that take room.
    pub fn follow_style(&self) {
        self.setScrollerStyle(NSScroller::preferredScrollerStyle(self.mtm()));
        self.tile();
    }

    /// The height of the headers and that of a row.
    pub fn heights(&self) -> (f64, f64) {
        let header = self.table().headerView();
        let header = header.map_or(0.0, |header| header.frame().size.height);
        (header, self.table().rowHeight())
    }

    /// What lies over the edges of the view with the rows: the headers, and bars that take
    /// room, for which AppKit makes the view smaller in other cases.
    fn covered(&self) -> NSEdgeInsets {
        self.contentView().contentInsets()
    }

    /// The part of the rows that is in view.
    pub fn page(&self) -> NSSize {
        let (page, covered) = (self.contentView().bounds().size, self.covered());
        NSSize::new(
            (page.width - covered.left - covered.right).max(0.0),
            (page.height - covered.top - covered.bottom).max(0.0),
        )
    }

    /// How far it can be scrolled.
    fn last(&self) -> NSPoint {
        let table = self.table();
        let page = self.page();
        let width: f64 = table.widths().iter().sum();
        let height = table.count() as f64 * self.heights().1;
        NSPoint::new(
            (width - page.width).max(0.0),
            (height - page.height).max(0.0),
        )
    }

    /// How far it is scrolled. While it springs back from beyond an end, it is there
    /// already.
    fn position(&self) -> NSPoint {
        let (at, last) = (self.contentView().bounds().origin, self.last());
        let covered = self.covered();
        NSPoint::new(
            (at.x + covered.left).clamp(0.0, last.x),
            (at.y + covered.top).clamp(0.0, last.y),
        )
    }

    fn scroll_to(&self, position: NSPoint) {
        let (last, covered) = (self.last(), self.covered());
        let place = NSPoint::new(
            position.x.clamp(0.0, last.x) - covered.left,
            position.y.clamp(0.0, last.y) - covered.top,
        );
        let clip = self.contentView();
        if clip.bounds().origin != place {
            // Unlike `scrollToPoint`, this takes the headers along.
            self.scrollClipView_toPoint(&clip, place);
            self.reflectScrolledClipView(&clip);
        }
    }

    /// Has AppKit lay out the rows and columns that it has been told of, and go back
    /// from beyond their end.
    pub fn settle(&self) {
        self.table().tile();
        self.tile();
        // Shows or hides the bars.
        self.reflectScrolledClipView(&self.contentView());
        self.scroll_to(self.position());
    }

    /// The row that an event of the mouse is on, which may be behind its last cell.
    pub fn row_under(&self, event: &NSEvent) -> Option<usize> {
        let table = self.table();
        let place = table.convertPoint_fromView(event.locationInWindow(), None);
        let page = self.page();
        let at = self.position();
        // Not under the header or a bar.
        let is_in = (at.x..at.x + page.width).contains(&place.x)
            && (at.y..at.y + page.height).contains(&place.y);
        let row = table.rowAtPoint(NSPoint::new(at.x, place.y));
        usize::try_from(row).ok().filter(|_| is_in)
    }

    /// Scrolls no further than needed to show a row whole.
    pub fn show_row(&self, row: usize) {
        let height = self.heights().1;
        let top = row as f64 * height;
        let now = self.position();
        let y = now.y.max(top + height - self.page().height).min(top);
        self.scroll_to(NSPoint::new(now.x, y));
        self.report();
    }

    /// The same for a column.
    pub fn show_column(&self, column: NodeId) {
        if let Some(place) = self.table().place_of(column) {
            let widths = self.table().widths();
            let left: f64 = widths.iter().take(place).sum();
            let right = left + widths.get(place).copied().unwrap_or(0.0);
            let now = self.position();
            let x = now.x.max(right - self.page().width).min(left);
            self.scroll_to(NSPoint::new(x, now.y));
        }
    }

    /// Where the header of a column is in this view.
    pub fn heading(&self, column: NodeId) -> Option<NSRect> {
        let header = self.table().headerView()?;
        let area = header.headerRectOfColumn(number(self.table().place_of(column)?));
        Some(header.convertRect_toView(area, Some(self)))
    }

    /// What the header of a column needs to show its text.
    pub fn heading_size(&self, column: NodeId) -> Option<NSSize> {
        let place = self.table().place_of(column)?;
        let column = self.table().natives().into_iter().nth(place)?;
        Some(column.headerCell().cellSize())
    }

    /// Tells the core which rows are in view, if others are.
    pub fn report(&self) {
        if self.isHiddenOrHasHiddenAncestor() {
            return;
        }
        let (height, page) = (self.heights().1, self.page().height);
        let count = self.table().count();
        let rows = if page > 0.0 && height > 0.0 {
            let top = self.position().y;
            let end = (((top + page) / height).ceil() as usize).min(count);
            ((top / height) as usize).min(end)..end
        } else {
            0..0
        };
        self.table().report(rows);
    }

    /// Whether an event of the wheel or a touchpad is for the view around this one. A
    /// movement of the fingers stays with the view that its first step is for. A table
    /// that can scroll keeps it, also at its end.
    fn passes_on(&self, event: &NSEvent) -> bool {
        // Each turn of a wheel is a movement of its own.
        let is_new = event.momentumPhase() == NSEventPhase::None
            && (event.phase() == NSEventPhase::None
                || event
                    .phase()
                    .intersects(NSEventPhase::Began | NSEventPhase::MayBegin));
        let passes_on = &self.ivars().passes_on;
        if is_new {
            passes_on.set(None);
        }
        let (x, y) = (event.scrollingDeltaX(), event.scrollingDeltaY());
        // Fingers that rest on the touchpad do not say yet where they go.
        if passes_on.get().is_none() && (x != 0.0 || y != 0.0) {
            let last = self.last();
            let end = if y.abs() >= x.abs() { last.y } else { last.x };
            passes_on.set(Some(end == 0.0));
        }
        passes_on.get().unwrap_or(false)
    }
}
