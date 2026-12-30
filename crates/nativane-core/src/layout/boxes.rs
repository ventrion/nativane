//! The boxes of the layout, sized and placed by Taffy's flexbox and grid
//! algorithms.
//!
//! In CSS a box gets its width first and its height at that width. An
//! automatic width is `fit-content`: the available width, but no more than the
//! content's `max-content` and no less than its `min-content` width. Taffy 0.17
//! does not limit a container to the available width (its issues 1296 and
//! 1520), and leaves the rule for leaves to the measure function. So here
//! [`Solver`] decides every automatic width before it hands a container to
//! Taffy, which then only ever sees a known width or computes one of the two
//! content widths. Likewise an automatic height is always that of the content.

use std::collections::HashMap;
use std::mem;

use taffy::prelude as tf;
use taffy::{CacheTree, LayoutFlexboxContainer, LayoutInput, LayoutOutput, LayoutPartialTree};

use super::style;
use crate::{Insets, MeasureRequest, NodeId, Size};

/// Asks the backend about a leaf. The answer is finite and not negative.
pub(super) type Measure<'a> = dyn FnMut(NodeId, MeasureRequest) -> Size + 'a;

/// How many heights a leaf keeps, each for another width. One layout asks for
/// a few, and a resized window for new ones.
const HEIGHTS: usize = 32;

/// All boxes. Each one belongs to a node, except for one.
pub(super) struct Boxes(HashMap<tf::NodeId, FlexBox>);

struct FlexBox {
    /// As an item in its parent.
    style: tf::Style,
    /// As the container of its children, see [`as_container`].
    container_style: tf::Style,
    parent: Option<tf::NodeId>,
    children: Vec<tf::NodeId>,
    /// What was measured, if the box is a leaf.
    leaf: Option<Leaf>,
    /// Whether its children lie in cells.
    is_grid: bool,
    /// Whether its children are the pages of Tabs, which all lie in the same place.
    pages: Option<Pages>,
    /// The `min-content` and the `max-content` width. For a container they
    /// follow from the subtree and go with the cache.
    widths: [Option<f32>; 2],
    cache: taffy::Cache,
    /// The same for the least height, see [`Solver::min_height_at`].
    least_cache: Option<Box<taffy::Cache>>,
    way: Way,
    /// The position in the parent, and the size.
    frame: [f32; 4],
}

/// How a container differs from a Column and a Row.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Way {
    /// Whether it may get lower than its content needs.
    pub gives_way: bool,
    /// The axis on which it scrolls, if it does.
    pub scrolls: Option<tf::FlexDirection>,
    /// Its automatic size on that axis, if that is not the one of its content.
    pub natural: Option<f32>,
    /// What its control keeps for itself. It surrounds the children like a
    /// padding, but in its own container it does not count as one, just as what a
    /// leaf control has around its content.
    pub insets: Insets,
}

struct Leaf {
    node: NodeId,
    /// Heights by width.
    heights: Vec<(f32, f32)>,
}

struct Pages {
    tabs: NodeId,
    /// How wide the row of tabs is by nature, once that was measured.
    row: Option<f32>,
}

impl Way {
    /// The automatic size on one axis, if it is not the one of the content.
    fn natural_on(&self, axis: tf::FlexDirection) -> Option<f32> {
        let least = match axis {
            tf::FlexDirection::Column => self.insets.top() + self.insets.bottom(),
            _ => self.insets.left() + self.insets.right(),
        };
        let natural = self.natural.filter(|_| self.scrolls == Some(axis))?;
        Some(natural.max(least as f32))
    }
}

impl FlexBox {
    fn new(style: tf::Style, leaf: Option<Leaf>) -> Self {
        FlexBox {
            container_style: as_container(&style, &Way::default()),
            style,
            parent: None,
            children: Vec::new(),
            leaf,
            is_grid: false,
            pages: None,
            widths: [None; 2],
            cache: taffy::Cache::new(),
            least_cache: None,
            way: Way::default(),
            frame: [0.0; 4],
        }
    }

    /// An automatic width within the limits of the box.
    fn limited(&self, width: f32) -> f32 {
        let min = style::limit(self.style.min_size.width).unwrap_or(0.0);
        let max = style::limit(self.style.max_size.width).unwrap_or(f32::INFINITY);
        width.min(max).max(min)
    }
}

/// The parent applies the limits of a box. Taffy would do so in the box too,
/// and then `shrink` counted from a size that is already limited.
fn as_container(style: &tf::Style, way: &Way) -> tf::Style {
    let auto = tf::LengthPercentageAuto::auto();
    let no_limit = tf::Size {
        width: auto,
        height: auto,
    };
    let mut container = tf::Style {
        size: tf::Size::auto(),
        min_size: no_limit,
        max_size: no_limit,
        ..style.clone()
    };
    if way.insets != Insets::default() {
        style::set_padding(&mut container, way.insets);
    }
    container
}

/// The number of a handle is never zero, so this is no node.
const AREA: tf::NodeId = tf::NodeId::new(0);

fn id(node: NodeId) -> tf::NodeId {
    tf::NodeId::from(node.to_u64().get())
}

/// A child of a Grid lies in a box of its own, its cell, which is no node. It
/// has the number of the node with the highest bit, which no handle has: see
/// [`NodeId::PART_BITS`].
const CELL: u64 = 1 << 63;

fn cell_of(node: tf::NodeId) -> tf::NodeId {
    tf::NodeId::from(u64::from(node) | CELL)
}

fn is_cell(node: tf::NodeId) -> bool {
    u64::from(node) & CELL != 0
}

/// Nodes that have no box are ignored by every method.
impl Boxes {
    /// `area` is the style of the box that [`put_into_area`](Self::put_into_area)
    /// fills.
    pub fn new(area: tf::Style) -> Self {
        Boxes(HashMap::from([(AREA, FlexBox::new(area, None))]))
    }

    pub fn create(&mut self, node: NodeId, style: tf::Style, is_leaf: bool, is_grid: bool) {
        let leaf = is_leaf.then(|| Leaf {
            node,
            heights: Vec::new(),
        });
        let entry = FlexBox {
            is_grid,
            ..FlexBox::new(style, leaf)
        };
        self.0.insert(id(node), entry);
    }

    /// Only for a node whose children are gone.
    pub fn destroy(&mut self, node: NodeId) {
        if let Some(parent) = self.0.get(&id(node)).and_then(|entry| entry.parent) {
            self.unlink(parent, id(node));
        }
        self.0.remove(&id(node));
    }

    /// Makes the children of a box lie in the same place, as the pages of Tabs do.
    pub fn stack_pages(&mut self, tabs: NodeId) {
        if let Some(entry) = self.0.get_mut(&id(tabs)) {
            entry.pages = Some(Pages { tabs, row: None });
        }
    }

    /// Gives the cell of a child of a Grid its style.
    pub fn set_cell(&mut self, child: NodeId, style: tf::Style) {
        self.restyle(cell_of(id(child)), style, Way::default());
    }

    pub fn insert(&mut self, parent: NodeId, child: NodeId, index: usize) {
        let Some(is_grid) = self.0.get(&id(parent)).map(|above| above.is_grid) else {
            return;
        };
        let linked = if is_grid {
            cell_of(id(child))
        } else {
            id(child)
        };
        if let Some(below) = self.0.get_mut(&id(child)) {
            if is_grid {
                below.parent = Some(linked);
                let style = style::cell(None, tf::JustifyContent::FLEX_START);
                let mut cell = FlexBox::new(style, None);
                cell.parent = Some(id(parent));
                cell.children.push(id(child));
                self.0.insert(linked, cell);
            } else {
                below.parent = Some(id(parent));
            }
            if let Some(above) = self.0.get_mut(&id(parent)) {
                let index = index.min(above.children.len());
                above.children.insert(index, linked);
            }
            self.outdate(id(parent));
        }
    }

    pub fn remove(&mut self, parent: NodeId, child: NodeId) {
        self.unlink(id(parent), id(child));
    }

    /// `parent` is the box that the child is in, or the Grid around that.
    fn unlink(&mut self, parent: tf::NodeId, child: tf::NodeId) {
        if let Some(below) = self.0.get_mut(&child) {
            below.parent = None;
        }
        // The cell goes with its child.
        let (parent, child) = if is_cell(parent) {
            match self.0.remove(&parent).and_then(|cell| cell.parent) {
                Some(grid) => (grid, parent),
                None => return,
            }
        } else if self.0.get(&parent).is_some_and(|above| above.is_grid) {
            self.0.remove(&cell_of(child));
            (parent, cell_of(child))
        } else {
            (parent, child)
        };
        if let Some(above) = self.0.get_mut(&parent) {
            above.children.retain(|other| *other != child);
        }
        self.outdate(parent);
    }

    pub fn set_style(&mut self, node: NodeId, style: tf::Style, way: Way) {
        self.restyle(id(node), style, way);
    }

    fn restyle(&mut self, node: tf::NodeId, style: tf::Style, way: Way) {
        if let Some(entry) = self.0.get_mut(&node)
            && (entry.way != way || entry.style != style)
        {
            entry.container_style = as_container(&style, &way);
            entry.style = style;
            entry.way = way;
            self.outdate(node);
        }
    }

    /// A leaf, or the row of tabs of Tabs, has to be measured again.
    pub fn content_changed(&mut self, node: NodeId) {
        let entry = self.0.get_mut(&id(node));
        if let Some(pages) = entry.and_then(|entry| entry.pages.as_mut()) {
            pages.row = None;
            self.outdate(id(node));
        }
        if let Some(entry) = self.0.get_mut(&id(node))
            && let Some(leaf) = &mut entry.leaf
        {
            leaf.heights.clear();
            entry.widths = [None; 2];
            self.outdate(id(node));
        }
    }

    /// All that is measured.
    pub fn measured(&self) -> Vec<NodeId> {
        let measured = self.0.values().filter_map(|entry| {
            let leaf = entry.leaf.as_ref().map(|leaf| leaf.node);
            leaf.or(entry.pages.as_ref().map(|pages| pages.tabs))
        });
        measured.collect()
    }

    pub fn children(&self, node: NodeId) -> impl DoubleEndedIterator<Item = NodeId> {
        let children = self.0.get(&id(node)).map(|entry| entry.children.iter());
        let children = children.into_iter().flatten();
        children.filter_map(|child| NodeId::from_u64(u64::from(*child) & !CELL))
    }

    /// Makes a root the only child of a content area, which stands in for the
    /// one that a Window has.
    fn put_into_area(&mut self, root: NodeId) {
        if let Some(area) = self.0.get_mut(&AREA) {
            area.children = vec![id(root)];
        }
        self.outdate(AREA);
    }

    /// What was computed for the box and all it is in no longer holds.
    fn outdate(&mut self, node: tf::NodeId) {
        let mut next = Some(node);
        while let Some(entry) = next.and_then(|node| self.0.get_mut(&node)) {
            entry.cache.clear();
            entry.least_cache = None;
            if entry.leaf.is_none() {
                entry.widths = [None; 2];
            }
            next = entry.parent;
        }
    }

    /// The position in the parent, and the size, of the last
    /// [`place`](Solver::place).
    pub fn frame(&self, node: NodeId) -> [f32; 4] {
        let Some(entry) = self.0.get(&id(node)) else {
            return [0.0; 4];
        };
        let mut frame = entry.frame;
        // Frames are relative to the parent, and a cell is none.
        let cell = entry.parent.filter(|parent| is_cell(*parent));
        if let Some(cell) = cell.and_then(|cell| self.0.get(&cell)) {
            frame[0] += cell.frame[0];
            frame[1] += cell.frame[1];
        }
        frame
    }

    /// The content area of a root: the box of a Window, or for another root
    /// one around its own.
    pub fn solver<'a>(
        &'a mut self,
        root: NodeId,
        is_window: bool,
        measure: &'a mut Measure<'a>,
    ) -> Solver<'a> {
        if !is_window {
            self.put_into_area(root);
        }
        Solver {
            area: if is_window { id(root) } else { AREA },
            boxes: self,
            measure,
            only_widths: false,
            is_least: false,
        }
    }
}

/// Computes the layout of one content area.
pub(super) struct Solver<'a> {
    boxes: &'a mut Boxes,
    area: tf::NodeId,
    measure: &'a mut Measure<'a>,
    /// Set while a content width is computed. No width depends on a height,
    /// so none is computed then, although Taffy asks for them.
    only_widths: bool,
    /// Set while the least height is computed.
    is_least: bool,
}

impl Solver<'_> {
    /// The smallest width of the area.
    pub fn min_width(&mut self) -> f32 {
        self.width(self.area, tf::AvailableSpace::MinContent)
    }

    /// The width of the area if nothing limits it.
    pub fn natural_width(&mut self) -> f32 {
        self.width(self.area, tf::AvailableSpace::MaxContent)
    }

    /// The height the content needs in an area of this width.
    pub fn height_at(&mut self, width: f32) -> f32 {
        self.height(self.area, width)
    }

    /// The least height at which nothing sticks out of an area of this width:
    /// what scrolls vertically needs none for its content, wherever it can give
    /// way. CSS has no name for it.
    pub fn min_height_at(&mut self, width: f32) -> f32 {
        self.is_least = true;
        let height = self.height(self.area, width);
        self.is_least = false;
        height
    }

    /// Whether a box in its place gets lower than its content if there is less
    /// room. Then the size of its content does not count for the least height.
    fn can_give_way(&self, node: tf::NodeId) -> bool {
        let entry = self.entry(node);
        // The content area has the height that is asked for.
        let Some(parent) = entry.parent.filter(|_| node != self.area) else {
            return true;
        };
        let above = &self.entry(parent).style;
        let is_flexible = match above.flex_direction {
            tf::FlexDirection::Row => {
                let align = entry.style.align_self.unwrap_or(above.align_items);
                align == tf::AlignItems::STRETCH
            }
            _ => entry.style.flex_shrink > 0.0,
        };
        entry.way.gives_way && entry.style.size.height.is_auto() && is_flexible
    }

    /// Lays the area out in this size.
    pub fn place(&mut self, [width, height]: [f32; 2]) {
        let known = tf::Size {
            width: Some(width),
            height: Some(height),
        };
        let inputs = LayoutInput {
            run_mode: taffy::RunMode::PerformLayout,
            axis: taffy::RequestedAxis::Both,
            ..size_question(known, tf::AvailableSpace::MaxContent)
        };
        self.compute_child_layout(self.area, inputs);
    }

    /// Taffy only asks about the area and, from there, children of boxes that
    /// exist, and those exist too.
    fn entry(&self, node: tf::NodeId) -> &FlexBox {
        &self.boxes.0[&node]
    }

    /// The width of a box whose own is automatic.
    fn width(&mut self, node: tf::NodeId, available: tf::AvailableSpace) -> f32 {
        let tf::AvailableSpace::Definite(available) = available else {
            return self.content_width(node, available);
        };
        let widest = self.content_width(node, tf::AvailableSpace::MaxContent);
        if widest <= available {
            widest
        } else {
            let narrowest = self.content_width(node, tf::AvailableSpace::MinContent);
            narrowest.max(available)
        }
    }

    /// The `min-content` or `max-content` width.
    fn content_width(&mut self, node: tf::NodeId, which: tf::AvailableSpace) -> f32 {
        let is_max = which == tf::AvailableSpace::MaxContent;
        let entry = self.entry(node);
        if let Some(width) = entry.widths[usize::from(is_max)] {
            return width;
        }
        let leaf = entry.leaf.as_ref().map(|leaf| leaf.node);
        let width = if let Some(natural) = entry.way.natural_on(tf::FlexDirection::Row) {
            natural
        } else if !is_max && entry.way.scrolls == Some(tf::FlexDirection::Row) {
            // Of what scrolls horizontally any part can be shown.
            style::padding(&entry.container_style)[0]
        } else if let Some(leaf) = leaf {
            let request = if is_max {
                MeasureRequest::MaxContent
            } else {
                MeasureRequest::MinContent
            };
            (self.measure)(leaf, request).width as f32
        } else if entry.pages.is_some() {
            self.pages_width(node, which)
        } else {
            let is_grid = entry.is_grid;
            let was_set = mem::replace(&mut self.only_widths, true);
            let inputs = size_question(tf::Size::NONE, which);
            let width = if is_grid {
                taffy::compute_grid_layout(self, node, inputs).size.width
            } else {
                taffy::compute_flexbox_layout(self, node, inputs).size.width
            };
            self.only_widths = was_set;
            width
        };
        if let Some(entry) = self.boxes.0.get_mut(&node) {
            entry.widths[usize::from(is_max)] = Some(width);
        }
        width
    }

    /// The pages of a box that are visible, and what its control keeps at the left and
    /// the top, and in both directions.
    fn pages(&self, node: tf::NodeId) -> (Vec<tf::NodeId>, [f32; 2], [f32; 2]) {
        let entry = self.entry(node);
        let pages = entry.children.iter().copied();
        let is_visible = |page: &tf::NodeId| self.entry(*page).style.display != tf::Display::None;
        let insets = entry.way.insets;
        let corner = [insets.left(), insets.top()].map(|px| px.max(0.0) as f32);
        let kept = style::padding(&entry.container_style);
        (pages.filter(is_visible).collect(), corner, kept)
    }

    /// Tabs are as wide as the widest page, and by nature no narrower than their row of
    /// tabs. Where there is less room, the user can reach all tabs all the same, so the
    /// row does not count for the smallest width.
    fn pages_width(&mut self, node: tf::NodeId, which: tf::AvailableSpace) -> f32 {
        let (pages, _, [kept, _]) = self.pages(node);
        let widths = pages
            .into_iter()
            .map(|page| self.content_width(page, which));
        let widest = widths.fold(0.0, f32::max) + kept;
        if which != tf::AvailableSpace::MaxContent {
            return widest;
        }
        let Some((tabs, row)) = self.entry(node).pages.as_ref().map(|p| (p.tabs, p.row)) else {
            return widest;
        };
        let row =
            row.unwrap_or_else(|| (self.measure)(tabs, MeasureRequest::MaxContent).width as f32);
        if let Some(entry) = self.boxes.0.get_mut(&node) {
            entry.pages = Some(Pages {
                tabs,
                row: Some(row),
            });
        }
        widest.max(row)
    }

    /// All pages of Tabs get the whole room that the control leaves, also those that are
    /// not shown, and the highest one decides how much that is.
    fn compute_pages(&mut self, node: tf::NodeId, inputs: LayoutInput) -> LayoutOutput {
        let (pages, [left, top], [kept_width, kept_height]) = self.pages(node);
        let width = inputs.known_dimensions.width.unwrap_or_default();
        let inner_width = (width - kept_width).max(0.0);
        let height = inputs.known_dimensions.height.unwrap_or_else(|| {
            let heights = pages.iter().map(|page| self.height(*page, inner_width));
            heights.fold(0.0, f32::max) + kept_height
        });
        if inputs.run_mode == taffy::RunMode::PerformLayout {
            let inner_height = (height - kept_height).max(0.0);
            let known = tf::Size {
                width: Some(inner_width),
                height: Some(inner_height),
            };
            for page in pages {
                self.compute_child_layout(
                    page,
                    LayoutInput {
                        known_dimensions: known,
                        ..inputs
                    },
                );
                if let Some(entry) = self.boxes.0.get_mut(&page) {
                    entry.frame = [left, top, inner_width, inner_height];
                }
            }
        }
        LayoutOutput::from_outer_size(tf::Size { width, height })
    }

    /// CSS takes an item out of the distribution of free space, with the size
    /// its limits give it, if its factor for that direction is zero. Taffy 0.17
    /// does so only if both factors are zero. That shows where a limit moves the
    /// item off its flex base size: a `min_*` above it for an item that cannot
    /// grow, a `max_*` below it for one that cannot shrink, unless a `min_*`,
    /// which wins, holds the item at or above the base size. CSS keeps such an
    /// item out in the other direction too, so both factors can be zero for
    /// Taffy. Returns the factors they had, for [`thaw`](Self::thaw).
    ///
    /// `known` is the size of the container. Without a size on its main axis
    /// Taffy sizes it by its content instead.
    fn freeze(
        &mut self,
        node: tf::NodeId,
        known: tf::Size<Option<f32>>,
    ) -> Vec<(tf::NodeId, [f32; 2])> {
        let container = &self.entry(node).container_style;
        let is_row = container.flex_direction == tf::FlexDirection::Row;
        let (align, [padding_width, _]) = (container.align_items, style::padding(container));
        let inner_width = known.width.map(|width| (width - padding_width).max(0.0));
        if (is_row && known.width.is_none()) || (!is_row && known.height.is_none()) {
            return Vec::new();
        }
        let mut frozen = Vec::new();
        for index in 0..self.entry(node).children.len() {
            let child = self.entry(node).children[index];
            let item = &self.entry(child).style;
            let factors = [item.flex_grow, item.flex_shrink];
            if item.display == tf::Display::None || factors == [0.0; 2] {
                continue;
            }
            let (size, min, max) = if is_row {
                (item.size.width, item.min_size.width, item.max_size.width)
            } else {
                (item.size.height, item.min_size.height, item.max_size.height)
            };
            let min = style::limit(min);
            let max = style::limit(max);
            // No limit can take the item out.
            if !(min.is_some() && factors[0] == 0.0 || max.is_some() && factors[1] == 0.0) {
                continue;
            }
            let base = match (size.is_auto(), is_row) {
                (false, _) => size.value(),
                (true, true) => self.width(child, tf::AvailableSpace::MaxContent),
                (true, false) => {
                    let width = self.width_in_column(child, align, inner_width.unwrap_or(0.0));
                    self.height(child, width)
                }
            };
            let [least_width, least_height] = style::padding(&self.entry(child).style);
            let base = base.max(if is_row { least_width } else { least_height });
            let raised = factors[0] == 0.0 && min.is_some_and(|min| base < min);
            let lowered = factors[1] == 0.0
                && max.is_some_and(|max| base > max)
                && min.is_none_or(|min| base > min);
            if raised || lowered {
                self.set_factors(child, [0.0; 2]);
                frozen.push((child, factors));
            }
        }
        frozen
    }

    /// Taffy 0.17 adds up in `f32` by how much the limits move the items of a
    /// Row, and settles the items of one direction first unless the sum is
    /// exactly zero. At the smallest width of a Row the limits fill it exactly,
    /// so the sum is zero but for rounding, and with a `shrink` below 1 the
    /// direction that rounding picks shows. A Row a hair narrower settles the
    /// minimum sizes first, which gives every item the size CSS gives it.
    fn off_the_tie(&mut self, node: tf::NodeId, mut inputs: LayoutInput) -> LayoutInput {
        const HAIR: f32 = 1.0 / 1024.0;
        let entry = self.entry(node);
        let Some(width) = inputs.known_dimensions.width else {
            return inputs;
        };
        let is_partial = |child: &tf::NodeId| {
            let item = &self.entry(*child).style;
            item.display != tf::Display::None && item.flex_shrink > 0.0 && item.flex_shrink < 1.0
        };
        if entry.style.flex_direction == tf::FlexDirection::Row
            && entry.children.iter().any(is_partial)
            && (width - self.content_width(node, tf::AvailableSpace::MinContent)).abs() <= HAIR
        {
            inputs.known_dimensions.width = Some((width - HAIR).max(0.0));
        }
        inputs
    }

    fn thaw(&mut self, frozen: Vec<(tf::NodeId, [f32; 2])>) {
        for (node, factors) in frozen {
            self.set_factors(node, factors);
        }
    }

    fn set_factors(&mut self, node: tf::NodeId, [grow, shrink]: [f32; 2]) {
        if let Some(entry) = self.boxes.0.get_mut(&node) {
            entry.style.flex_grow = grow;
            entry.style.flex_shrink = shrink;
        }
    }

    /// The width that an item of a Column gets.
    fn width_in_column(&mut self, node: tf::NodeId, align: tf::AlignItems, available: f32) -> f32 {
        let item = &self.entry(node).style;
        let width = if !item.size.width.is_auto() {
            item.size.width.value()
        } else if item.align_self.unwrap_or(align) == tf::AlignItems::STRETCH {
            available
        } else {
            self.width(node, tf::AvailableSpace::Definite(available))
        };
        let entry = self.entry(node);
        let [least_width, _] = style::padding(&entry.style);
        entry.limited(width).max(least_width)
    }

    /// The height of a box at a width, without its own height and limits.
    fn height(&mut self, node: tf::NodeId, width: f32) -> f32 {
        let known = tf::Size {
            width: Some(width),
            height: None,
        };
        let inputs = LayoutInput {
            axis: taffy::RequestedAxis::Vertical,
            ..size_question(known, tf::AvailableSpace::MaxContent)
        };
        self.compute_child_layout(node, inputs).size.height
    }

    /// The height of a leaf at a width.
    fn leaf_height(&mut self, node: tf::NodeId, width: f32) -> f32 {
        let Some(leaf) = self.boxes.0.get_mut(&node).and_then(|e| e.leaf.as_mut()) else {
            return 0.0;
        };
        if let Some((_, height)) = leaf.heights.iter().find(|(known, _)| *known == width) {
            return *height;
        }
        let request = MeasureRequest::Width(f64::from(width));
        let height = (self.measure)(leaf.node, request).height as f32;
        if leaf.heights.len() == HEIGHTS {
            leaf.heights.remove(0);
        }
        leaf.heights.push((width, height));
        height
    }
}

/// A question about the width of a box, unless changed.
fn size_question(known: tf::Size<Option<f32>>, width: tf::AvailableSpace) -> LayoutInput {
    LayoutInput {
        run_mode: taffy::RunMode::ComputeSize,
        // The parent applies the `width`, `height` and limits of a box.
        sizing_mode: taffy::SizingMode::ContentSize,
        axis: taffy::RequestedAxis::Horizontal,
        known_dimensions: known,
        known_dimensions_are_definite: tf::Size {
            width: true,
            height: true,
        },
        // Only percentages need it, and there are none.
        parent_size: tf::Size::NONE,
        available_space: tf::Size {
            width,
            height: tf::AvailableSpace::MaxContent,
        },
        vertical_margins_are_collapsible: taffy::Line::FALSE,
    }
}

impl LayoutPartialTree for Solver<'_> {
    type CoreContainerStyle<'a>
        = &'a tf::Style
    where
        Self: 'a;
    type CustomIdent = String;

    fn get_core_container_style(&self, node: tf::NodeId) -> &tf::Style {
        &self.entry(node).container_style
    }

    fn set_unrounded_layout(&mut self, node: tf::NodeId, layout: &taffy::Layout) {
        if let Some(entry) = self.boxes.0.get_mut(&node) {
            let (at, size) = (layout.location, layout.size);
            entry.frame = [at.x, at.y, size.width, size.height];
        }
    }

    fn compute_child_layout(&mut self, node: tf::NodeId, inputs: LayoutInput) -> LayoutOutput {
        // Taffy asks for a hidden layout of most invisible nodes, but lays out
        // those that are children of a container like any other.
        if inputs.run_mode == taffy::RunMode::PerformHiddenLayout
            || self.entry(node).style.display == tf::Display::None
        {
            // An invisible node gets no frame, nor does what is below it, and
            // nothing of it is measured.
            return LayoutOutput::HIDDEN;
        }
        if self.is_least && !self.can_give_way(node) {
            self.is_least = false;
            let output = self.compute_child_layout(node, inputs);
            self.is_least = true;
            return output;
        }
        let known = inputs.known_dimensions;
        let width = match known.width {
            Some(width) => width,
            None => self.width(node, inputs.available_space.width),
        };
        let is_answered = inputs.run_mode == taffy::RunMode::ComputeSize
            && inputs.axis == taffy::RequestedAxis::Horizontal;
        if is_answered || self.only_widths {
            // Taffy applies the limits. It also needs the width without them,
            // because that is what `shrink` counts from.
            return LayoutOutput::from_outer_size(tf::Size { width, height: 0.0 });
        }
        let entry = self.entry(node);
        // The height is that at the width the box really gets.
        let width = known.width.unwrap_or_else(|| entry.limited(width));
        // Taffy forgets that a stretched box contains its padding.
        let [least_width, least_height] = style::padding(&entry.style);
        let width = width.max(least_width);
        let known_height = known.height.map(|height| height.max(least_height));
        let natural_height = || entry.way.natural_on(tf::FlexDirection::Column);
        let known_height = known_height.or_else(natural_height);
        let inputs = LayoutInput {
            known_dimensions: tf::Size {
                width: Some(width),
                height: known_height,
            },
            parent_size: tf::Size::NONE,
            available_space: tf::Size {
                width: tf::AvailableSpace::Definite(width),
                height: tf::AvailableSpace::MaxContent,
            },
            ..inputs
        };
        // A leaf gives way only if it scrolls itself, as a Table does.
        let is_view = entry.way.scrolls == Some(tf::FlexDirection::Column)
            || entry.leaf.is_some() && entry.way.gives_way;
        if self.is_least && is_view && known_height.is_none() {
            let [_, height] = style::padding(&entry.container_style);
            return LayoutOutput::from_outer_size(tf::Size { width, height });
        }
        taffy::compute_cached_layout(self, node, inputs, |solver, node, inputs| {
            if solver.entry(node).is_grid {
                let mut output = taffy::compute_grid_layout(solver, node, inputs);
                output.size.width = width;
                output.size.height = known_height.unwrap_or(output.size.height);
                return output;
            }
            if solver.entry(node).pages.is_some() {
                return solver.compute_pages(node, inputs);
            }
            if solver.entry(node).leaf.is_none() {
                // First, as it asks for a content width, which depends on the
                // factors that `freeze` sets aside.
                let nudged = solver.off_the_tie(node, inputs);
                let frozen = solver.freeze(node, inputs.known_dimensions);
                let mut output = taffy::compute_flexbox_layout(solver, node, nudged);
                solver.thaw(frozen);
                output.size.width = width;
                output.size.height = known_height.unwrap_or(output.size.height);
                return output;
            }
            let height = known_height.unwrap_or_else(|| solver.leaf_height(node, width));
            LayoutOutput::from_outer_size(tf::Size { width, height })
        })
    }
}

impl taffy::LayoutGridContainer for Solver<'_> {
    type GridContainerStyle<'a>
        = &'a tf::Style
    where
        Self: 'a;
    type GridItemStyle<'a>
        = &'a tf::Style
    where
        Self: 'a;

    fn get_grid_container_style(&self, node: tf::NodeId) -> &tf::Style {
        &self.entry(node).container_style
    }

    fn get_grid_child_style(&self, node: tf::NodeId) -> &tf::Style {
        &self.entry(node).style
    }
}

impl LayoutFlexboxContainer for Solver<'_> {
    type FlexboxContainerStyle<'a>
        = &'a tf::Style
    where
        Self: 'a;
    type FlexboxItemStyle<'a>
        = &'a tf::Style
    where
        Self: 'a;

    fn get_flexbox_container_style(&self, node: tf::NodeId) -> &tf::Style {
        &self.entry(node).container_style
    }

    fn get_flexbox_child_style(&self, node: tf::NodeId) -> &tf::Style {
        &self.entry(node).style
    }
}

impl taffy::TraversePartialTree for Solver<'_> {
    type ChildIter<'a>
        = std::iter::Copied<std::slice::Iter<'a, tf::NodeId>>
    where
        Self: 'a;

    fn child_ids(&self, node: tf::NodeId) -> Self::ChildIter<'_> {
        self.entry(node).children.iter().copied()
    }

    fn child_count(&self, node: tf::NodeId) -> usize {
        self.entry(node).children.len()
    }

    fn get_child_id(&self, node: tf::NodeId, index: usize) -> tf::NodeId {
        self.entry(node).children[index]
    }
}

impl CacheTree for Solver<'_> {
    fn cache_get(&self, node: tf::NodeId, inputs: &LayoutInput) -> Option<LayoutOutput> {
        let entry = self.entry(node);
        if self.is_least {
            return entry.least_cache.as_ref()?.get(inputs);
        }
        entry.cache.get(inputs)
    }

    fn cache_store(&mut self, node: tf::NodeId, inputs: &LayoutInput, output: LayoutOutput) {
        if let Some(entry) = self.boxes.0.get_mut(&node) {
            let cache = match self.is_least {
                true => entry.least_cache.get_or_insert_with(Box::default),
                false => &mut entry.cache,
            };
            cache.store(inputs, output);
        }
    }

    fn cache_clear(&mut self, node: tf::NodeId) {
        if let Some(entry) = self.boxes.0.get_mut(&node) {
            entry.cache.clear();
            entry.least_cache = None;
        }
    }
}
