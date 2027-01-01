//! Layout with Taffy: section 5 of the architecture document.
//!
//! The engine keeps its own copy of what the backend's mirror holds, built
//! from the ops of each batch, so that frames fit the controls that `measure`
//! asks about. It recomputes only what a change marks as out of date.

mod boxes;
mod style;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::mem;

use taffy::prelude as tf;

use crate::application::Inner;
use crate::grid;
use crate::list::NATURAL_ROWS;
use crate::{
    Insets, LayoutMode, MeasureRequest, NodeId, Op, PropertyId, Rect, Size, TurnError, Value,
    WidgetKind,
};
use boxes::{Boxes, Way};
pub use style::MAX_LENGTH;

/// What the sink has been told and the engine has not yet seen. The engine is
/// borrowed while it calls `measure`, the rest never is.
#[derive(Default)]
pub(crate) struct LayoutState {
    engine: RefCell<Engine>,
    /// Sizes of roots that the backend reported, in order.
    resized: RefCell<Vec<(NodeId, Size)>>,
    /// Whether all measurements are out of date.
    remeasure: Cell<bool>,
    /// The nodes whose measurements alone are.
    changed: RefCell<Vec<NodeId>>,
}

/// What a root asks for that the platform puts among other things, see
/// [`InputSink::measure_root`](crate::InputSink::measure_root).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RootSizes {
    /// Less than this, and the content overflows. The height is for the width of the
    /// question.
    pub min: Size,
    /// What the content takes if there is room, or the `width` and `height` of a Window
    /// that has them. The height is for the width of the question.
    pub natural: Size,
}

struct Engine {
    boxes: Boxes,
    nodes: HashMap<NodeId, Node>,
    /// The Menus and their items, which have no box.
    menus: HashSet<NodeId>,
    /// The TableColumns, which have no box, with the Table that each is in: they
    /// count for its natural width.
    columns: HashMap<NodeId, Option<NodeId>>,
    /// The Lists, whose rows are laid out one by one: for the layout around it, a List
    /// is a leaf.
    lists: HashMap<NodeId, List>,
    /// The Grids whose children may have other cells than before.
    stale_grids: HashSet<NodeId>,
    /// The Lists whose rows have got a height since the last computation.
    row_heights: Vec<(NodeId, f64)>,
    /// The roots of the last computation.
    roots: Vec<NodeId>,
    is_stale: bool,
    /// How many nodes there are whose kind [`may_give_way`].
    with_views: usize,
    /// Whether the last layout had a node that gives way.
    has_way: bool,
    /// The first impossible measurement since the last computation.
    broken: Option<(NodeId, Size)>,
}

#[derive(Default)]
struct List {
    count: usize,
    /// How high each row is, once that is known.
    height: Option<f64>,
    /// The children, in their order, and the place of each.
    rows: Vec<NodeId>,
    places: Vec<usize>,
}

struct Node {
    kind: WidgetKind,
    parent: Option<NodeId>,
    /// What the control keeps for itself at its edges, once the backend was
    /// asked. Only for a kind that [`has_insets`].
    insets: Option<Insets>,
    /// Whether it can get lower than its content, because a ScrollView that
    /// scrolls vertically and does not [fill](Engine::fills) its container is in
    /// it, or it is one.
    gives_way: bool,
    /// Whether this is a ScrollView that [fills](Engine::fills) its container.
    fills: bool,
    /// The `columns` of a Grid.
    columns: f64,
    /// The `grow` and `column_span`, and the cell, of a child of a Grid.
    grow: f64,
    column_span: f64,
    cell: Option<grid::Cell>,
    /// The style from the properties alone, see [`Engine::restyle`].
    style: tf::Style,
    /// The frame the backend has.
    frame: Option<Rect>,
    root: Root,
}

/// Only for a node without a parent.
#[derive(Clone, Copy, Default)]
struct Root {
    /// Whether it got its first frame, which every root does.
    is_open: bool,
    /// The size of the content area. Known once the root is open, or before
    /// for a root that is no Window, if the backend has reported one.
    size: Option<[f32; 2]>,
    /// The directions in which `width` or `height` changed since.
    requested: [bool; 2],
    /// The minimum size the backend has.
    min: Size,
}

impl LayoutState {
    pub fn apply(&self, ops: &[Op]) {
        self.engine.borrow_mut().apply(ops);
    }

    /// The user changed a property, which the backend's control shows already.
    pub fn edited(&self, node: NodeId, property: PropertyId) {
        if property.affects_size() {
            self.engine.borrow_mut().content_changed(node);
        }
    }

    /// The frame the backend has, or `None` while the layout is computed.
    pub fn frame(&self, node: NodeId) -> Option<Rect> {
        self.engine.try_borrow().ok()?.nodes.get(&node)?.frame
    }

    fn is_pending(&self) -> bool {
        self.remeasure.get()
            || !self.changed.borrow().is_empty()
            || !self.resized.borrow().is_empty()
            || self.engine.try_borrow().is_ok_and(|engine| engine.is_stale)
    }
}

impl Inner {
    /// Whether a turn still has to compute frames.
    pub fn has_stale_layout(&self) -> bool {
        self.info.layout == LayoutMode::Core && self.layout.is_pending()
    }

    /// Computes stale frames and sends those that changed, and the minimum
    /// sizes that changed, as one batch.
    pub fn update_layout(&self) -> Result<(), TurnError> {
        if self.info.layout != LayoutMode::Core {
            return Ok(());
        }
        let (ops, heights, broken) = {
            let mut engine = self.layout.engine.borrow_mut();
            self.catch_up(&mut engine);
            let ops = engine.compute(&mut |node, request| self.measure(node, request));
            let heights = mem::take(&mut engine.row_heights);
            (ops, heights, engine.broken.take())
        };
        self.set_row_heights(heights);
        if !ops.is_empty() {
            self.call_backend(|backend| backend.apply(&ops))
                .unwrap_or(Ok(()))
                .map_err(TurnError::Apply)?;
        }
        match broken {
            Some((node, size)) => Err(TurnError::InvalidSize { node, size }),
            None => Ok(()),
        }
    }

    /// Takes over what has changed outside of the ops. What that makes stale stays so.
    fn catch_up(&self, engine: &mut Engine) {
        // The platform lays out what is only answered.
        let mut roots = self.tree.borrow().roots().to_vec();
        roots.retain(|root| self.tree.borrow().is_laid_out(*root));
        engine.set_roots(&roots);
        self.layout.resized.borrow_mut().retain(|&(node, size)| {
            engine.resized(node, size);
            // The batch that creates a new node has yet to come.
            !engine.nodes.contains_key(&node) && self.tree.borrow().node(node).is_ok()
        });
        if self.layout.remeasure.take() {
            engine.remeasure();
        }
        for node in self.layout.changed.take() {
            engine.content_changed(node);
        }
        engine.settle_containers(&mut |node| {
            let insets = self.call_backend(|backend| backend.insets(node));
            insets.unwrap_or_default()
        });
    }

    fn measure(&self, node: NodeId, request: MeasureRequest) -> Size {
        let size = self.call_backend(|backend| backend.measure(node, request));
        size.unwrap_or_default()
    }

    /// See [`InputSink::measure_root`](crate::InputSink::measure_root).
    pub fn measure_root(&self, root: NodeId, width: Option<f64>) -> Option<RootSizes> {
        if self.info.layout != LayoutMode::Core || self.is_backend_busy() {
            return None;
        }
        let mut engine = self.layout.engine.try_borrow_mut().ok()?;
        self.catch_up(&mut engine);
        Some(engine.measure_root(root, width, &mut |node, request| {
            self.measure(node, request)
        }))
    }

    /// See [`InputSink::resize`](crate::InputSink::resize).
    pub fn resize(&self, node: NodeId, size: Size) -> Result<(), TurnError> {
        if self.info.layout != LayoutMode::Core {
            return Ok(());
        }
        if !is_valid(size) {
            return Err(TurnError::InvalidSize { node, size });
        }
        self.layout.resized.borrow_mut().push((node, size));
        if self.in_turn.get() || self.is_backend_busy() {
            self.request_turn();
            Ok(())
        } else {
            self.update_layout()
        }
    }

    /// See [`InputSink::invalidate_measurements`](crate::InputSink::invalidate_measurements).
    pub fn invalidate_measurements(&self) {
        if self.info.layout == LayoutMode::Core {
            self.layout.remeasure.set(true);
            self.request_turn();
        }
    }

    /// See [`InputSink::invalidate_measurement`](crate::InputSink::invalidate_measurement).
    pub fn invalidate_measurement(&self, node: NodeId) {
        if self.info.layout == LayoutMode::Core {
            self.layout.changed.borrow_mut().push(node);
            self.request_turn();
        }
    }
}

impl Default for Engine {
    fn default() -> Self {
        Engine {
            boxes: Boxes::new(style::base(WidgetKind::Window)),
            nodes: HashMap::new(),
            columns: HashMap::new(),
            menus: HashSet::new(),
            lists: HashMap::new(),
            stale_grids: HashSet::new(),
            row_heights: Vec::new(),
            roots: Vec::new(),
            is_stale: false,
            with_views: 0,
            has_way: false,
            broken: None,
        }
    }
}

impl Engine {
    /// Whether an op is about a Menu or a MenuItem, or puts something into a Menu.
    /// These have no frame, and neither has a Separator there, whose box is in no other.
    fn is_of_menus(&mut self, op: &Op) -> bool {
        match *op {
            Op::Create {
                node,
                kind: WidgetKind::Menu | WidgetKind::MenuItem,
            } => self.menus.insert(node),
            Op::Destroy { node } => self.menus.remove(&node),
            Op::Set { node, .. } => self.menus.contains(&node),
            Op::Insert { parent, child, .. } | Op::Remove { parent, child } => {
                self.menus.contains(&parent) || self.menus.contains(&child)
            }
            _ => false,
        }
    }

    fn apply(&mut self, ops: &[Op]) {
        for op in ops {
            // Else the layout would be computed for each step of scrolling.
            self.is_stale |= !matches!(
                op,
                Op::SetRows { .. }
                    | Op::SetClickable { .. }
                    | Op::SetContextMenu { .. }
                    | Op::SetNamedBy { .. }
                    | Op::ShowPage { .. }
            );
            if self.is_of_menus(op) {
                continue;
            }
            match *op {
                Op::Create {
                    node,
                    kind: WidgetKind::TableColumn,
                } => {
                    self.columns.insert(node, None);
                }
                Op::Create { node, kind } => self.create(node, kind),
                Op::Set { node, .. } if self.columns.contains_key(&node) => {
                    self.column_changed(node);
                }
                Op::Insert { parent, child, .. } if self.columns.contains_key(&child) => {
                    self.columns.insert(child, Some(parent));
                    self.column_changed(child);
                }
                Op::Remove { child, .. } if self.columns.contains_key(&child) => {
                    self.column_changed(child);
                    self.columns.insert(child, None);
                }
                Op::Destroy { node } if self.columns.contains_key(&node) => {
                    self.column_changed(node);
                    self.columns.remove(&node);
                }
                Op::Set {
                    node,
                    property,
                    ref value,
                } => {
                    let Some(entry) = self.nodes.get_mut(&node) else {
                        continue;
                    };
                    style::set(&mut entry.style, entry.kind, property, value);
                    let number = match *value {
                        Value::F64(number) => number,
                        _ => 0.0,
                    };
                    let parent = entry.parent;
                    match property {
                        PropertyId::Width => entry.root.requested[0] = true,
                        PropertyId::Height => entry.root.requested[1] = true,
                        PropertyId::Columns => entry.columns = number,
                        PropertyId::Grow => entry.grow = number,
                        PropertyId::ColumnSpan => entry.column_span = number,
                        _ => {}
                    }
                    match property {
                        PropertyId::Columns => self.children_changed(Some(node)),
                        PropertyId::Visible | PropertyId::Grow | PropertyId::ColumnSpan => {
                            self.children_changed(parent);
                        }
                        _ => {}
                    }
                    if property.affects_size() {
                        if self.nodes.get(&node).map(|e| e.kind) == Some(WidgetKind::Tab) {
                            self.children_changed(parent);
                        }
                        self.content_changed(node);
                    }
                    self.restyle(node);
                    if matches!(property, PropertyId::Axis | PropertyId::Align) {
                        // On which axis the content fills the view, and how the
                        // children of a Grid lie in their rows.
                        for child in self.boxes.children(node).collect::<Vec<_>>() {
                            self.restyle(child);
                        }
                    }
                }
                Op::Insert {
                    parent,
                    child,
                    index,
                } => {
                    if let Some(list) = self.lists.get_mut(&parent) {
                        list.rows.insert(index.min(list.rows.len()), child);
                        self.set_parent(child, Some(parent));
                        continue;
                    }
                    self.boxes.insert(parent, child, index);
                    self.set_parent(child, Some(parent));
                    self.children_changed(Some(parent));
                }
                Op::Remove { parent, child } => {
                    self.forget_row(child);
                    self.boxes.remove(parent, child);
                    self.set_parent(child, None);
                    self.children_changed(Some(parent));
                }
                Op::Destroy { node } => {
                    self.forget_row(node);
                    self.children_changed(self.nodes.get(&node).and_then(|entry| entry.parent));
                    self.stale_grids.remove(&node);
                    self.lists.remove(&node);
                    self.boxes.destroy(node);
                    if let Some(entry) = self.nodes.remove(&node) {
                        self.with_views -= usize::from(may_give_way(entry.kind));
                    }
                }
                // All pages are laid out, whichever is shown.
                Op::ShowPage { .. } => {}
                Op::SetListRows { node, ref rows } => {
                    if let Some(list) = self.lists.get_mut(&node) {
                        let was_known = list.height.is_some();
                        list.count = rows.count;
                        list.height = rows.height;
                        list.places.clone_from(&rows.places);
                        if was_known != rows.height.is_some() {
                            self.restyle_rows(node);
                        }
                        self.content_changed(node);
                    }
                }
                // The engine's own output, and what no size depends on.
                Op::Open { .. }
                | Op::SetFrame { .. }
                | Op::SetMinSize { .. }
                | Op::SetRows { .. }
                | Op::SetClickable { .. }
                | Op::SetContextMenu { .. }
                | Op::SetNamedBy { .. } => {}
            }
        }
        self.place_cells();
    }

    /// A node that is a Grid has to place its children anew, and the row of tabs of Tabs
    /// is another one.
    fn children_changed(&mut self, node: Option<NodeId>) {
        let kind = |node| self.nodes.get(&node).map(|entry| entry.kind);
        match node.map(|node| (node, kind(node))) {
            Some((node, Some(WidgetKind::Grid))) => {
                self.stale_grids.insert(node);
            }
            Some((node, Some(WidgetKind::Tabs))) => self.content_changed(node),
            _ => {}
        }
    }

    /// Gives the Grids of a batch their columns, and the children their cells.
    fn place_cells(&mut self) {
        for node in mem::take(&mut self.stale_grids) {
            let Some(count) = self.nodes.get(&node).map(|entry| entry.columns) else {
                continue;
            };
            let children: Vec<_> = self.boxes.children(node).collect();
            let grid = grid::place(
                count,
                children.iter().map(|child| {
                    let entry = self.nodes.get(child);
                    grid::Child {
                        is_visible: entry.is_some_and(|e| e.style.display != tf::Display::None),
                        grow: entry.map_or(0.0, |entry| entry.grow),
                        column_span: entry.map_or(1.0, |entry| entry.column_span),
                    }
                }),
            );
            if let Some(entry) = self.nodes.get_mut(&node) {
                entry.style.grid_template_columns = style::columns(&grid.columns);
            }
            self.restyle(node);
            for (child, cell) in children.into_iter().zip(grid.cells) {
                if let Some(entry) = self.nodes.get_mut(&child) {
                    entry.cell = cell;
                }
                self.restyle(child);
            }
        }
    }

    fn create(&mut self, node: NodeId, kind: WidgetKind) {
        let mut style = style::base(kind);
        for &property in kind.properties() {
            style::set(&mut style, kind, property, &property.default_value());
        }
        // Only containers have no content of their own. A Table has, as its columns
        // are parts of its control.
        let is_leaf = kind.children() == crate::Children::None || kind == WidgetKind::Table;
        let is_grid = kind == WidgetKind::Grid;
        self.boxes.create(node, style.clone(), is_leaf, is_grid);
        if kind == WidgetKind::Tabs {
            self.boxes.stack_pages(node);
        }
        self.with_views += usize::from(may_give_way(kind));
        let entry = Node {
            kind,
            parent: None,
            insets: None,
            gives_way: false,
            fills: false,
            columns: 1.0,
            grow: 0.0,
            column_span: 1.0,
            cell: None,
            style,
            frame: None,
            root: Root::default(),
        };
        self.nodes.insert(node, entry);
        if kind == WidgetKind::List {
            self.lists.insert(node, List::default());
        }
        self.restyle(node);
    }

    fn forget_row(&mut self, node: NodeId) {
        let parent = self.nodes.get(&node).and_then(|entry| entry.parent);
        if let Some(list) = parent.and_then(|parent| self.lists.get_mut(&parent)) {
            list.rows.retain(|row| *row != node);
        }
    }

    fn column_changed(&mut self, column: NodeId) {
        if let Some(&Some(table)) = self.columns.get(&column) {
            self.content_changed(table);
        }
    }

    fn set_parent(&mut self, node: NodeId, parent: Option<NodeId>) {
        if let Some(entry) = self.nodes.get_mut(&node) {
            entry.parent = parent;
            entry.root.close();
            entry.cell = None;
        }
        self.restyle(node);
    }

    /// Gives a box its style. The content of a root, which is the child of a
    /// Window or a root of another kind, fills the content area: its `grow`,
    /// `shrink` and `align_self` have no effect. That of a ScrollView does so
    /// too, but does not shrink.
    fn restyle(&mut self, node: NodeId) {
        let Some(entry) = self.nodes.get(&node) else {
            return;
        };
        let mut style = entry.style.clone();
        let parent = entry.parent.map(|parent| self.nodes.get(&parent));
        let is_content = parent.is_none_or(|parent| {
            parent.is_some_and(|parent| {
                // Each row of a List has an area of its own, and so has a page of Tabs.
                parent.kind.is_window() || matches!(parent.kind, WidgetKind::List | WidgetKind::Tab)
            })
        });
        let view = parent
            .flatten()
            .filter(|parent| parent.kind == WidgetKind::ScrollView);
        let grid = parent
            .flatten()
            .filter(|parent| parent.kind == WidgetKind::Grid);
        // Where the child of a Grid lies in the height of its cell.
        let mut justify = tf::JustifyContent::FLEX_START;
        if entry.kind.is_window() {
            // Requests for a size, which `compute_root` handles.
            style.size = tf::Size::auto();
        } else if self.is_row_of_known_height(entry) {
            // As wide as the List and as high as every row, whatever it needs or says.
            style.size = tf::Size::auto();
            style.min_size = tf::Size::zero();
            style.max_size = tf::Size::auto();
            style.flex_grow = 1.0;
            style.flex_shrink = 1.0;
            style.align_self = None;
        } else if is_content {
            // The content area is a column that stretches its child.
            let fills = if style.size.height.is_auto() {
                1.0
            } else {
                0.0
            };
            style.flex_grow = fills;
            style.flex_shrink = fills;
            style.align_self = None;
        } else if let Some(view) = view {
            let is_auto = match view.style.flex_direction {
                tf::FlexDirection::Row => style.size.width.is_auto(),
                _ => style.size.height.is_auto(),
            };
            style.flex_grow = if is_auto { 1.0 } else { 0.0 };
            style.flex_shrink = 0.0;
            style.align_self = None;
        } else if let Some(grid) = grid {
            // In its cell it is as in a Column: the width follows from `grow`,
            // and the place in the height from `align`. `shrink` has no say.
            let align = style.align_self.unwrap_or(grid.style.align_items);
            let fills = align == tf::AlignItems::STRETCH && style.size.height.is_auto();
            justify = match align {
                tf::AlignItems::CENTER => tf::JustifyContent::CENTER,
                tf::AlignItems::FLEX_END => tf::JustifyContent::FLEX_END,
                _ => tf::JustifyContent::FLEX_START,
            };
            style.flex_grow = if fills { 1.0 } else { 0.0 };
            style.flex_shrink = style.flex_grow;
            style.align_self = Some(if entry.grow > 0.0 {
                tf::AlignSelf::STRETCH
            } else {
                tf::AlignSelf::FLEX_START
            });
        }
        // As the minimum size `auto` of a container that scrolls is in CSS.
        let scrolls = scrolls(entry);
        let is_vertical = scrolls == Some(tf::FlexDirection::Column);
        let is_horizontal = scrolls == Some(tf::FlexDirection::Row);
        if (entry.gives_way || is_vertical) && style.min_size.height.is_auto() {
            style.min_size.height = tf::LengthPercentageAuto::length(0.0);
        }
        // A Table scrolls in both directions.
        let is_horizontal =
            is_horizontal || matches!(entry.kind, WidgetKind::Table | WidgetKind::List);
        if is_horizontal && style.min_size.width.is_auto() {
            style.min_size.width = tf::LengthPercentageAuto::length(0.0);
        }
        style::floor_at_padding(&mut style);
        let way = Way {
            gives_way: entry.gives_way,
            scrolls,
            // No size of the style, as `stretch` has no effect on that.
            natural: entry.fills.then_some(FILLING_VIEW),
            // The size of a List says all, as it is a leaf.
            insets: entry
                .insets
                .filter(|_| entry.kind != WidgetKind::List)
                .unwrap_or_default(),
        };
        if grid.is_some() {
            self.boxes.set_cell(node, style::cell(entry.cell, justify));
        }
        self.boxes.set_style(node, style, way);
    }

    /// Whether this is a row of a List that knows how high its rows are. Before that, the
    /// row is asked for the height that it needs.
    fn is_row_of_known_height(&self, entry: &Node) -> bool {
        let list = entry.parent.and_then(|parent| self.lists.get(&parent));
        list.is_some_and(|list| list.height.is_some())
    }

    fn restyle_rows(&mut self, list: NodeId) {
        let rows = self.lists.get(&list).map(|list| list.rows.clone());
        for row in rows.unwrap_or_default() {
            self.restyle(row);
        }
    }

    /// Whether this is a ScrollView that fills its container along its own axis, so
    /// that its content does not count for its size there. Along the main axis of
    /// the container `grow` decides, across it `stretch`.
    fn fills(&self, entry: &Node) -> bool {
        let parent = entry.parent.and_then(|parent| self.nodes.get(&parent));
        let (Some(axis), Some(parent)) = (scrolls(entry), parent) else {
            return false;
        };
        let main = match parent.kind {
            WidgetKind::Column => tf::FlexDirection::Column,
            WidgetKind::Row => tf::FlexDirection::Row,
            _ => return false,
        };
        if axis == main {
            return entry.style.flex_grow > 0.0;
        }
        let align = entry.style.align_self.unwrap_or(parent.style.align_items);
        align == tf::AlignItems::STRETCH
    }

    fn content_changed(&mut self, node: NodeId) {
        self.boxes.content_changed(node);
        if let Some(entry) = self.nodes.get_mut(&node) {
            entry.insets = None;
        }
        self.is_stale = true;
    }

    fn remeasure(&mut self) {
        for entry in self.nodes.values_mut() {
            entry.insets = None;
        }
        self.is_stale = true;
        for node in self.boxes.measured() {
            self.content_changed(node);
        }
    }

    /// The backend reports the size of a root, or of a node that may become
    /// one. For an open root it counts as the frame the backend has, so that
    /// it is not sent back. A Window that is not open yet ignores it: its
    /// first frame follows from what the application asked for.
    fn resized(&mut self, node: NodeId, size: Size) {
        let Some(entry) = self.nodes.get_mut(&node) else {
            return;
        };
        if entry.parent.is_some() || (entry.kind.is_window() && !entry.root.is_open) {
            return;
        }
        let size = [size.width, size.height].map(style::pixels);
        if entry.root.size != Some(size) {
            self.is_stale = true;
        }
        entry.root.size = Some(size);
        if entry.root.is_open {
            // The frame of a root that is no Window is its own size, which may
            // differ from the area. It then has to be sent again, also if the
            // area is as large as before.
            let reported = Some(rect([0.0; 2], size));
            self.is_stale |= entry.frame != reported;
            entry.frame = reported;
        } else {
            // The `width` and `height` of a root that is no Window are not
            // about the content area, unless they change later.
            entry.root.requested = [false; 2];
        }
    }

    /// Takes over the roots of the tree. A node that is none any more starts
    /// anew when it becomes one again.
    fn set_roots(&mut self, roots: &[NodeId]) {
        if self.roots == roots {
            return;
        }
        self.is_stale = true;
        for gone in mem::replace(&mut self.roots, roots.to_vec()) {
            if !roots.contains(&gone)
                && let Some(entry) = self.nodes.get_mut(&gone)
            {
                entry.root.close();
            }
        }
    }

    /// Asks for the insets of the containers that are shown, and finds those
    /// that give way because something in them scrolls, and the ScrollViews that
    /// fill theirs.
    fn settle_containers(&mut self, ask: &mut dyn FnMut(NodeId) -> Insets) {
        if !self.is_stale || self.with_views == 0 && !self.has_way {
            return;
        }
        self.has_way = false;
        for root in self.roots.clone() {
            self.settle_container(root, false, ask);
        }
    }

    /// Returns whether the node gives way. The tree is not deep. In a ScrollView
    /// that fills its container, no container does because of what is in it.
    fn settle_container(
        &mut self,
        node: NodeId,
        in_filling: bool,
        ask: &mut dyn FnMut(NodeId) -> Insets,
    ) -> bool {
        let Some(entry) = self.nodes.get(&node) else {
            return false;
        };
        let is_vertical = scrolls(entry) == Some(tf::FlexDirection::Column);
        let (kind, fills) = (entry.kind, self.fills(entry));
        let Some(entry) = self.nodes.get_mut(&node) else {
            return false;
        };
        if entry.style.display == tf::Display::None {
            return false;
        }
        let mut has_changed = mem::replace(&mut entry.fills, fills) != fills;
        if has_insets(entry.kind) && entry.insets.is_none() {
            entry.insets = Some(ask(node));
            has_changed = true;
        }
        let in_filling = in_filling || is_vertical && fills;
        let mut gives_way = is_vertical || kind == WidgetKind::Table;
        for child in self.boxes.children(node).collect::<Vec<_>>() {
            gives_way |= self.settle_container(child, in_filling, ask);
        }
        gives_way &= !in_filling;
        // What is in a row has no say in the size of the List.
        let rows = self.lists.get(&node).map(|list| list.rows.clone());
        for row in rows.unwrap_or_default() {
            self.settle_container(row, false, ask);
        }
        if let Some(entry) = self.nodes.get_mut(&node) {
            // A Grid itself never gets lower than its rows, which do not.
            let own = gives_way && kind != WidgetKind::Grid;
            has_changed |= mem::replace(&mut entry.gives_way, own) != own;
        }
        if has_changed {
            self.restyle(node);
        }
        self.has_way |= gives_way;
        gives_way
    }

    /// The `SetMinSize` and `SetFrame` ops that bring the backend up to date.
    fn compute(&mut self, measure: &mut boxes::Measure) -> Vec<Op> {
        if !mem::take(&mut self.is_stale) {
            return Vec::new();
        }
        let mut ops = Vec::new();
        for root in self.roots.clone() {
            self.compute_root(root, measure, &mut ops);
        }
        ops
    }

    /// Lets the solver work on the tree below a root.
    fn solve<T>(
        &mut self,
        root: NodeId,
        is_window: bool,
        measure: &mut boxes::Measure,
        work: impl FnOnce(&mut boxes::Solver) -> T,
    ) -> T {
        // What a List needs, as the solver cannot look into it.
        let lists = self.lists.iter().map(|(node, list)| (*node, list.size()));
        let lists: HashMap<NodeId, Size> = lists.collect();
        let broken = &mut self.broken;
        let mut checked = |node, request| {
            if let Some(size) = lists.get(&node) {
                return *size;
            }
            let size = measure(node, request);
            if is_valid(size) {
                Size {
                    width: size.width.min(style::MAX_LENGTH),
                    height: size.height.min(style::MAX_LENGTH),
                }
            } else {
                broken.get_or_insert((node, size));
                Size::default()
            }
        };
        work(&mut self.boxes.solver(root, is_window, &mut checked))
    }

    /// The sizes that a root asks for, whatever size it has.
    fn measure_root(
        &mut self,
        node: NodeId,
        width: Option<f64>,
        measure: &mut boxes::Measure,
    ) -> RootSizes {
        let entry = self.nodes.get(&node).filter(|e| e.parent.is_none());
        let Some(entry) = entry.filter(|e| e.style.display != tf::Display::None) else {
            return RootSizes::default();
        };
        let (is_window, asked) = (entry.kind.is_window(), asked_size(entry));
        let size = |[width, height]: [f32; 2]| Size {
            width: width.into(),
            height: height.into(),
        };
        self.solve(node, is_window, measure, |solver| {
            let min_width = solver.min_width();
            let natural_width = asked[0].unwrap_or_else(|| solver.natural_width());
            let natural_width = natural_width.max(min_width);
            let width = width.map_or(natural_width, style::pixels).max(min_width);
            let min_height = solver.min_height_at(width);
            let natural_height = asked[1].unwrap_or_else(|| solver.height_at(width));
            RootSizes {
                min: size([min_width, min_height]),
                natural: size([natural_width, natural_height.max(min_height)]),
            }
        })
    }

    fn compute_root(&mut self, node: NodeId, measure: &mut boxes::Measure, ops: &mut Vec<Op>) {
        // A root that no batch has sent yet is not laid out.
        let Some(entry) = self.nodes.get(&node).filter(|e| e.parent.is_none()) else {
            return;
        };
        // An invisible root is not laid out, so its size stays undecided.
        if entry.style.display == tf::Display::None {
            return;
        }
        let root = entry.root;
        let is_window = entry.kind.is_window();
        let asked = asked_size(entry);
        // The size: what is known, replaced by what was asked for, and the
        // natural size of the content where neither says anything.
        let fixed = |axis: usize| match root.size {
            Some(size) if !root.requested[axis] => Some(size[axis]),
            _ => asked[axis],
        };
        let (width, height, min) = self.solve(node, is_window, measure, |solver| {
            let width = fixed(0).unwrap_or_else(|| solver.natural_width());
            let height = fixed(1).unwrap_or_else(|| solver.height_at(width));

            let min_width = solver.min_width();
            let min = Size {
                width: f64::from(min_width),
                height: f64::from(solver.min_height_at(width.max(min_width))),
            };
            solver.place([width, height]);
            (width, height, min)
        });

        if self.settle_row_heights(node, measure) {
            // The Lists have their natural heights only now. Each has got the height of
            // its rows for good, so this comes to an end.
            return self.compute_root(node, measure, ops);
        }

        let Some(entry) = self.nodes.get_mut(&node) else {
            return;
        };
        if mem::replace(&mut entry.root.min, min) != min {
            ops.push(Op::SetMinSize { node, size: min });
        }
        if !entry.root.is_open {
            entry.frame = None;
        }
        entry.root = Root {
            is_open: true,
            size: Some([width, height]),
            requested: [false; 2],
            min,
        };
        self.collect_frames(node, is_window.then_some([width, height]), ops);
        for (list, width) in self.lists_below(node) {
            self.compute_rows(list, width, measure, ops);
        }
    }

    /// The Lists that are shown in a root, each with the width that it has for its rows.
    fn lists_below(&self, root: NodeId) -> Vec<(NodeId, f32)> {
        if self.lists.is_empty() {
            return Vec::new();
        }
        let (mut found, mut waiting) = (Vec::new(), vec![root]);
        while let Some(node) = waiting.pop() {
            let Some(entry) = self.nodes.get(&node) else {
                continue;
            };
            if entry.style.display == tf::Display::None {
                continue;
            }
            if self.lists.contains_key(&node) {
                let insets = entry.insets.unwrap_or_default();
                let bars = (insets.left() + insets.right()) as f32;
                found.push((node, (self.boxes.frame(node)[2] - bars).max(0.0)));
            }
            waiting.extend(self.boxes.children(node));
        }
        found
    }

    /// Gives the Lists in a root that do not have it the height of their rows: that of the
    /// first one that is shown and has one, at the width that it has now. Returns whether
    /// there was one.
    fn settle_row_heights(&mut self, root: NodeId, measure: &mut boxes::Measure) -> bool {
        let mut has_settled = false;
        for (node, width) in self.lists_below(root) {
            let Some(list) = self.lists.get(&node).filter(|list| list.height.is_none()) else {
                continue;
            };
            let is_shown = |row: &NodeId| {
                let entry = self.nodes.get(row);
                entry.is_some_and(|entry| entry.style.display != tf::Display::None)
            };
            let rows = list.rows.iter().copied().filter(is_shown);
            let rows: Vec<NodeId> = rows.collect();
            let mut sizes = |node, request| {
                let size = measure(node, request);
                if is_valid(size) {
                    size
                } else {
                    Size::default()
                }
            };
            let mut heights = rows.into_iter().map(|row| {
                let mut solver = self.boxes.solver(row, false, &mut sizes);
                f64::from(solver.height_at(width))
            });
            let Some(height) = heights.find(|height| *height > 0.0) else {
                continue;
            };
            if let Some(list) = self.lists.get_mut(&node) {
                list.height = Some(height);
            }
            self.restyle_rows(node);
            self.row_heights.push((node, height));
            self.content_changed(node);
            has_settled = true;
        }
        has_settled
    }

    /// Lays out each row of a List by itself, at its place.
    fn compute_rows(
        &mut self,
        list: NodeId,
        width: f32,
        measure: &mut boxes::Measure,
        ops: &mut Vec<Op>,
    ) {
        let Some(entry) = self.lists.get(&list) else {
            return;
        };
        let height = entry.height.unwrap_or_default();
        let rows: Vec<_> = entry
            .rows
            .iter()
            .copied()
            .zip(entry.places.clone())
            .collect();
        for (row, place) in rows {
            let broken = &mut self.broken;
            let mut checked = |node, request| {
                let size = measure(node, request);
                if is_valid(size) {
                    return size;
                }
                broken.get_or_insert((node, size));
                Size::default()
            };
            let size = [width, height as f32];
            self.boxes.solver(row, false, &mut checked).place(size);
            // Exact also where `f32` is not.
            self.collect_frames_at(row, None, place as f64 * height, ops);
        }
    }

    fn collect_frames(&mut self, root: NodeId, window: Option<[f32; 2]>, ops: &mut Vec<Op>) {
        self.collect_frames_at(root, window, 0.0, ops);
    }

    /// Adds `SetFrame` for every shown node below a root, or a row that begins at `top`,
    /// whose frame changed.
    fn collect_frames_at(
        &mut self,
        root: NodeId,
        window: Option<[f32; 2]>,
        top: f64,
        ops: &mut Vec<Op>,
    ) {
        let mut waiting = vec![root];
        while let Some(node) = waiting.pop() {
            let Some(entry) = self.nodes.get_mut(&node) else {
                continue;
            };
            if entry.style.display == tf::Display::None {
                continue;
            }
            let mut frame = match window.filter(|_| node == root) {
                Some(size) => rect([0.0; 2], size),
                None => {
                    let [x, y, width, height] = self.boxes.frame(node);
                    rect([x, y], [width, height])
                }
            };
            if node == root {
                frame.y += top;
            }
            if entry.frame != Some(frame) {
                entry.frame = Some(frame);
                ops.push(Op::SetFrame { node, frame });
            }
            waiting.extend(self.boxes.children(node).rev());
        }
    }
}

/// The natural size, on its axis, of a ScrollView that
/// [fills](Engine::fills) its container. So one in a window without a size, or in
/// the smallest one, can be seen.
const FILLING_VIEW: f32 = 100.0;

/// Whether it scrolls what is in it, so that it may get lower than that.
fn may_give_way(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::ScrollView | WidgetKind::Table | WidgetKind::List | WidgetKind::Tabs
    )
}

/// Whether the control of a container may keep something for itself at its
/// edges, see [`Backend::insets`](crate::Backend::insets).
fn has_insets(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::ScrollView | WidgetKind::List | WidgetKind::Tabs
    )
}

/// The axis on which a ScrollView or a List scrolls.
fn scrolls(entry: &Node) -> Option<tf::FlexDirection> {
    if entry.kind == WidgetKind::List {
        return Some(tf::FlexDirection::Column);
    }
    (entry.kind == WidgetKind::ScrollView).then_some(entry.style.flex_direction)
}

impl List {
    /// The natural size. It depends neither on the number of rows, beyond a few, nor on
    /// what is in them, or it would change as the user scrolls.
    fn size(&self) -> Size {
        let rows = self.count.min(NATURAL_ROWS) as f64;
        Size {
            width: LIST_WIDTH,
            height: rows * self.height.unwrap_or_default(),
        }
    }
}

/// How wide a List is that nothing else gives a width.
const LIST_WIDTH: f64 = 240.0;

impl Root {
    /// Forgets all but what the backend has.
    fn close(&mut self) {
        *self = Root {
            min: self.min,
            ..Root::default()
        };
    }
}

/// The size that a Window or Dialog asks for. The properties of a root of another kind are
/// those of its content.
fn asked_size(root: &Node) -> [Option<f32>; 2] {
    let size = root.style.size;
    let asked = |length: tf::Dimension| {
        (root.kind.is_window() && !length.is_auto()).then(|| length.value())
    };
    [asked(size.width), asked(size.height)]
}

/// Whether a size is finite and not negative.
fn is_valid(size: Size) -> bool {
    let is_valid = |number: f64| number >= 0.0 && number.is_finite();
    is_valid(size.width) && is_valid(size.height)
}

fn rect(origin: [f32; 2], size: [f32; 2]) -> Rect {
    Rect {
        x: f64::from(origin[0]),
        y: f64::from(origin[1]),
        width: f64::from(size[0]),
        height: f64::from(size[1]),
    }
}
