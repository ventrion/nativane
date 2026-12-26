//! Layout with Taffy: section 5 of the architecture document.
//!
//! The engine keeps its own copy of what the backend's mirror holds, built
//! from the ops of each batch, so that frames fit the controls that `measure`
//! asks about. It recomputes only what a change marks as out of date.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::mem;

use taffy::prelude as tf;

use crate::application::Inner;
use crate::{
    Align, AlignSelf, AvailableSpace, Justify, LayoutMode, Length, MeasureRequest, NodeId, Op,
    PropertyId, Rect, Size, TurnError, Value, WidgetKind,
};

/// What the sink has been told and the engine has not yet seen. The engine is
/// borrowed while it calls `measure`, the rest never is.
#[derive(Default)]
pub(crate) struct LayoutState {
    engine: RefCell<Engine>,
    /// Sizes of roots that the backend reported, in order.
    resized: RefCell<Vec<(NodeId, Size)>>,
    /// Whether all measurements are out of date.
    remeasure: Cell<bool>,
}

struct Engine {
    taffy: tf::TaffyTree<NodeId>,
    nodes: HashMap<NodeId, Node>,
    /// The content area of a root that is not a Window.
    scratch: tf::NodeId,
    /// The roots of the last computation.
    roots: Vec<NodeId>,
    is_stale: bool,
    /// The first impossible measurement since the last computation.
    broken: Option<(NodeId, Size)>,
}

struct Node {
    taffy: tf::NodeId,
    kind: WidgetKind,
    parent: Option<NodeId>,
    /// The style from the properties alone, see [`Engine::restyle`].
    style: tf::Style,
    /// The properties `width` and `height`.
    asked: [Option<f32>; 2],
    /// Answers of the backend since the node's content last changed.
    measured: Vec<(MeasureRequest, Size)>,
    /// The frame the backend has.
    frame: Option<Rect>,
    root: Root,
}

/// Only for a root.
#[derive(Clone, Copy, Default)]
struct Root {
    /// The size of the content area, once it is known.
    size: Option<[f32; 2]>,
    /// The directions in which `width` or `height` changed since.
    requested: [bool; 2],
    /// The minimum size the backend has.
    min: Size,
}

/// How many answers a leaf keeps. One layout asks about a dozen different
/// questions, and a resized window some new ones.
const MEASURE_CACHE: usize = 32;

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

    fn is_pending(&self) -> bool {
        self.remeasure.get()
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
        let roots = self.tree.borrow().roots().to_vec();
        let (ops, broken) = {
            let mut engine = self.layout.engine.borrow_mut();
            let resized = mem::take(&mut *self.layout.resized.borrow_mut());
            for (node, size) in resized {
                engine.resized(node, size);
            }
            if self.layout.remeasure.take() {
                engine.remeasure();
            }
            let ops = engine.compute(&roots, &mut |node, request| {
                let size = self.call_backend(|backend| backend.measure(node, request));
                size.unwrap_or_default()
            });
            (ops, engine.broken.take())
        };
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
}

impl Default for Engine {
    fn default() -> Self {
        let mut taffy = tf::TaffyTree::new();
        taffy.disable_rounding();
        // Cannot fail, a `TaffyTree` has no limit of nodes.
        let scratch = taffy.new_leaf(container_style()).unwrap_or_else(never);
        Engine {
            taffy,
            nodes: HashMap::new(),
            scratch,
            roots: Vec::new(),
            is_stale: false,
            broken: None,
        }
    }
}

/// For the results of `TaffyTree` methods whose error type is never used by
/// this version of Taffy, or cannot occur with the arguments the ops give.
fn never<T>(_: taffy::TaffyError) -> T {
    unreachable!("the layout tree mirrors the ops, which are consistent")
}

impl Engine {
    fn apply(&mut self, ops: &[Op]) {
        for op in ops {
            self.is_stale = true;
            match *op {
                Op::Create { node, kind } => self.create(node, kind),
                Op::Set {
                    node,
                    property,
                    ref value,
                } => {
                    let Some(entry) = self.nodes.get_mut(&node) else {
                        continue;
                    };
                    set_property(entry, property, value);
                    if property.affects_size() {
                        self.content_changed(node);
                    }
                    self.restyle(node);
                }
                Op::Insert {
                    parent,
                    child,
                    index,
                } => {
                    let (Some(above), Some(below)) = (self.taffy_id(parent), self.taffy_id(child))
                    else {
                        continue;
                    };
                    let inserted = self.taffy.insert_child_at_index(above, index, below);
                    inserted.unwrap_or_else(never::<()>);
                    self.set_parent(child, Some(parent));
                    self.dirty(above);
                }
                Op::Remove { parent, child } => {
                    let (Some(above), Some(below)) = (self.taffy_id(parent), self.taffy_id(child))
                    else {
                        continue;
                    };
                    self.taffy
                        .remove_child(above, below)
                        .unwrap_or_else(never::<tf::NodeId>);
                    self.set_parent(child, None);
                    self.dirty(above);
                }
                Op::Destroy { node } => {
                    let Some(entry) = self.nodes.remove(&node) else {
                        continue;
                    };
                    let above = self.taffy.parent(entry.taffy);
                    self.taffy
                        .remove(entry.taffy)
                        .unwrap_or_else(never::<tf::NodeId>);
                    if let Some(above) = above {
                        self.dirty(above);
                    }
                }
                // The engine's own output.
                Op::SetFrame { .. } | Op::SetMinSize { .. } => {}
            }
        }
    }

    fn create(&mut self, node: NodeId, kind: WidgetKind) {
        let mut entry = Node {
            taffy: self.scratch,
            kind,
            parent: None,
            style: base_style(kind),
            asked: [None; 2],
            measured: Vec::new(),
            frame: None,
            root: Root::default(),
        };
        for &property in kind.properties() {
            set_property(&mut entry, property, &property.default_value());
        }
        let taffy = self.taffy.new_leaf_with_context(entry.style.clone(), node);
        entry.taffy = taffy.unwrap_or_else(never);
        self.nodes.insert(node, entry);
        self.restyle(node);
    }

    fn taffy_id(&self, node: NodeId) -> Option<tf::NodeId> {
        self.nodes.get(&node).map(|entry| entry.taffy)
    }

    fn set_parent(&mut self, node: NodeId, parent: Option<NodeId>) {
        if let Some(entry) = self.nodes.get_mut(&node) {
            entry.parent = parent;
        }
        self.restyle(node);
    }

    /// Gives Taffy the style of a node. The content of a root, which is the
    /// child of a Window or a root of another kind, fills the content area:
    /// its `grow`, `shrink` and `align_self` have no effect.
    fn restyle(&mut self, node: NodeId) {
        let Some(entry) = self.nodes.get(&node) else {
            return;
        };
        let mut style = entry.style.clone();
        let is_content = entry.kind != WidgetKind::Window
            && entry.parent.is_none_or(|parent| {
                let parent = self.nodes.get(&parent);
                parent.is_some_and(|parent| parent.kind == WidgetKind::Window)
            });
        if is_content {
            // The content area is a column that stretches its child.
            let fills = if entry.asked[1].is_none() { 1.0 } else { 0.0 };
            style.flex_grow = fills;
            style.flex_shrink = fills;
            style.align_self = None;
        }
        let taffy = entry.taffy;
        if self.taffy.style(taffy).is_ok_and(|old| *old != style) {
            self.taffy
                .set_style(taffy, style)
                .unwrap_or_else(never::<()>);
            self.dirty(taffy);
        }
    }

    /// Marks a node and all its ancestors. Taffy's own marking stops at a
    /// node without a cache, which a node that was invisible has not, although
    /// its ancestors do.
    fn dirty(&mut self, node: tf::NodeId) {
        let mut next = Some(node);
        while let Some(node) = next {
            self.taffy.mark_dirty(node).unwrap_or_else(never::<()>);
            next = self.taffy.parent(node);
        }
    }

    fn content_changed(&mut self, node: NodeId) {
        if let Some(entry) = self.nodes.get_mut(&node) {
            entry.measured.clear();
            let taffy = entry.taffy;
            self.dirty(taffy);
            self.is_stale = true;
        }
    }

    fn remeasure(&mut self) {
        let leaves: Vec<NodeId> = self
            .nodes
            .iter()
            .filter(|(_, entry)| is_leaf(entry.kind))
            .map(|(node, _)| *node)
            .collect();
        for node in leaves {
            self.content_changed(node);
        }
    }

    /// The backend reports the size of a root. It counts as the frame the
    /// backend has, so that it is not sent back.
    fn resized(&mut self, node: NodeId, size: Size) {
        let Some(entry) = self.nodes.get_mut(&node) else {
            return;
        };
        if entry.parent.is_some() {
            return;
        }
        // Taffy computes in `f32`; comparing needs the same precision.
        let size = [size.width as f32, size.height as f32];
        if entry.root.size != Some(size) {
            self.is_stale = true;
        }
        entry.root.size = Some(size);
        entry.frame = Some(rect([0.0; 2], size));
    }

    /// The `SetMinSize` and `SetFrame` ops that bring the backend up to date.
    fn compute(
        &mut self,
        roots: &[NodeId],
        measure: &mut dyn FnMut(NodeId, MeasureRequest) -> Size,
    ) -> Vec<Op> {
        if !self.is_stale && self.roots == roots {
            return Vec::new();
        }
        self.is_stale = false;
        for gone in mem::replace(&mut self.roots, roots.to_vec()) {
            if !roots.contains(&gone)
                && let Some(entry) = self.nodes.get_mut(&gone)
            {
                entry.root = Root {
                    min: entry.root.min,
                    ..Root::default()
                };
                entry.frame = None;
            }
        }
        let mut ops = Vec::new();
        for &root in roots {
            self.compute_root(root, measure, &mut ops);
        }
        ops
    }

    fn compute_root(
        &mut self,
        node: NodeId,
        measure: &mut dyn FnMut(NodeId, MeasureRequest) -> Size,
        ops: &mut Vec<Op>,
    ) {
        // A root that no batch has sent yet is not laid out.
        let Some(entry) = self.nodes.get(&node).filter(|e| e.parent.is_none()) else {
            return;
        };
        let (kind, taffy, asked, mut root) = (entry.kind, entry.taffy, entry.asked, entry.root);
        let container = if kind == WidgetKind::Window {
            taffy
        } else {
            let scratch = self.scratch;
            self.taffy
                .add_child(scratch, taffy)
                .unwrap_or_else(never::<()>);
            self.dirty(scratch);
            scratch
        };
        // The properties of a root of another kind are those of its content.
        let asked = if kind == WidgetKind::Window {
            asked
        } else {
            [None; 2]
        };

        // The size: what is known, replaced by what was asked for, and the
        // natural size of the content where neither says anything.
        let size = {
            let fixed = |axis: usize| match root.size {
                Some(size) if !root.requested[axis] => Some(size[axis]),
                _ => asked[axis],
            };
            let fixed = [fixed(0), fixed(1)];
            match fixed {
                [Some(width), Some(height)] => [width, height],
                _ => {
                    let natural =
                        self.run(container, fixed, tf::AvailableSpace::MaxContent, measure);
                    [
                        fixed[0].unwrap_or(natural[0]),
                        fixed[1].unwrap_or(natural[1]),
                    ]
                }
            }
        };

        let least = tf::AvailableSpace::MinContent;
        let min_width = self.run(container, [None; 2], least, measure)[0];
        let width = size[0].max(min_width);
        let min_height = self.run(container, [Some(width), None], least, measure)[1];
        let min = Size {
            width: f64::from(min_width),
            height: f64::from(min_height),
        };

        // Last, so that the frames are the ones of this size.
        self.run(container, size.map(Some), least, measure);

        root = Root {
            size: Some(size),
            requested: [false; 2],
            min,
        };
        let old_min = self.nodes.get(&node).map(|entry| entry.root.min);
        if old_min != Some(min) {
            ops.push(Op::SetMinSize { node, size: min });
        }
        if let Some(entry) = self.nodes.get_mut(&node) {
            entry.root = root;
        }
        self.collect_frames(node, (kind == WidgetKind::Window).then_some(size), ops);

        if container == self.scratch {
            self.taffy
                .remove_child(container, taffy)
                .unwrap_or_else(never::<tf::NodeId>);
        }
    }

    /// Lays out a content area with the given size, `None` for natural, and
    /// returns its size.
    fn run(
        &mut self,
        container: tf::NodeId,
        size: [Option<f32>; 2],
        available: tf::AvailableSpace,
        measure: &mut dyn FnMut(NodeId, MeasureRequest) -> Size,
    ) -> [f32; 2] {
        let dimension =
            |size: Option<f32>| size.map_or(tf::Dimension::auto(), tf::Dimension::length);
        let mut style = container_style();
        style.size = tf::Size {
            width: dimension(size[0]),
            height: dimension(size[1]),
        };
        if self.taffy.style(container).is_ok_and(|old| *old != style) {
            self.taffy
                .set_style(container, style)
                .unwrap_or_else(never::<()>);
            self.dirty(container);
        }
        let space = |size: Option<f32>| size.map_or(available, tf::AvailableSpace::Definite);
        let space = tf::Size {
            width: space(size[0]),
            height: space(size[1]),
        };

        let Engine {
            taffy,
            nodes,
            broken,
            ..
        } = self;
        let computed =
            taffy.compute_layout_with_measure(container, space, |inputs, _, node, style| {
                let exact = |axis: Option<f32>, asked: tf::Dimension| {
                    let has_style = inputs.sizing_mode == taffy::SizingMode::InherentSize;
                    axis.is_some() || (has_style && !asked.is_auto())
                };
                let exact_width = exact(inputs.known_dimensions.width, style.size.width);
                let exact_height = exact(inputs.known_dimensions.height, style.size.height);
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |_, available| {
                        let entry = node.and_then(|node| {
                            let id = *node;
                            Some((id, nodes.get_mut(&id)?))
                        });
                        let Some((id, entry)) = entry.filter(|(_, e)| is_leaf(e.kind)) else {
                            return tf::Size::ZERO;
                        };
                        let request = MeasureRequest {
                            width: constraint(available.width, exact_width),
                            height: constraint(available.height, exact_height),
                        };
                        let size = measured(id, entry, request, measure, broken);
                        tf::Size {
                            width: size.width as f32,
                            height: size.height as f32,
                        }
                    },
                )
            });
        computed.unwrap_or_else(never::<()>);
        let size = self.taffy.unrounded_layout(container).size;
        [size.width, size.height]
    }

    /// Adds `SetFrame` for every shown node below a root whose frame changed.
    fn collect_frames(&mut self, root: NodeId, window: Option<[f32; 2]>, ops: &mut Vec<Op>) {
        let mut waiting = vec![root];
        while let Some(node) = waiting.pop() {
            let Some(entry) = self.nodes.get_mut(&node) else {
                continue;
            };
            if entry.style.display == tf::Display::None {
                continue;
            }
            let layout = self.taffy.unrounded_layout(entry.taffy);
            let frame = match window.filter(|_| node == root) {
                Some(size) => rect([0.0; 2], size),
                None => rect(
                    [layout.location.x, layout.location.y],
                    [layout.size.width, layout.size.height],
                ),
            };
            if entry.frame != Some(frame) {
                entry.frame = Some(frame);
                ops.push(Op::SetFrame { node, frame });
            }
            let children = self.taffy.children(entry.taffy).unwrap_or_else(never);
            let children = children.into_iter().rev();
            waiting.extend(children.filter_map(|child| self.taffy.get_node_context(child)));
        }
    }
}

/// The backend's answer for a leaf, or the one it gave before.
fn measured(
    node: NodeId,
    entry: &mut Node,
    request: MeasureRequest,
    measure: &mut dyn FnMut(NodeId, MeasureRequest) -> Size,
    broken: &mut Option<(NodeId, Size)>,
) -> Size {
    // The answer is the question, see `MeasureRequest`.
    if let (AvailableSpace::Exact(width), AvailableSpace::Exact(height)) =
        (request.width, request.height)
    {
        return Size { width, height };
    }
    if let Some((_, size)) = entry.measured.iter().find(|(asked, _)| *asked == request) {
        return *size;
    }
    let mut size = measure(node, request);
    if !is_valid(size) {
        broken.get_or_insert((node, size));
        size = Size::default();
    }
    if entry.measured.len() == MEASURE_CACHE {
        entry.measured.remove(0);
    }
    entry.measured.push((request, size));
    size
}

/// Whether a size is finite and not negative, also as `f32`.
fn is_valid(size: Size) -> bool {
    let is_valid = |number: f64| number >= 0.0 && (number as f32).is_finite();
    is_valid(size.width) && is_valid(size.height)
}

fn constraint(space: tf::AvailableSpace, exact: bool) -> AvailableSpace {
    match space {
        tf::AvailableSpace::Definite(size) => {
            let size = f64::from(size.max(0.0));
            if exact {
                AvailableSpace::Exact(size)
            } else {
                AvailableSpace::AtMost(size)
            }
        }
        tf::AvailableSpace::MinContent => AvailableSpace::MinContent,
        tf::AvailableSpace::MaxContent => AvailableSpace::MaxContent,
    }
}

fn rect(origin: [f32; 2], size: [f32; 2]) -> Rect {
    Rect {
        x: f64::from(origin[0]),
        y: f64::from(origin[1]),
        width: f64::from(size[0]),
        height: f64::from(size[1]),
    }
}

/// Only containers have no content of their own.
fn is_leaf(kind: WidgetKind) -> bool {
    kind.children() == crate::Children::None
}

/// The style of a node before its properties: every default of Veyra, and of
/// CSS where Veyra has no property, written out.
fn base_style(kind: WidgetKind) -> tf::Style {
    let direction = match kind {
        WidgetKind::Row => tf::FlexDirection::Row,
        WidgetKind::Window
        | WidgetKind::Column
        | WidgetKind::Label
        | WidgetKind::Button
        | WidgetKind::TextInput
        | WidgetKind::Checkbox
        | WidgetKind::NativeHost => tf::FlexDirection::Column,
    };
    let auto = tf::Size {
        width: tf::LengthPercentageAuto::auto(),
        height: tf::LengthPercentageAuto::auto(),
    };
    tf::Style {
        display: tf::Display::Flex,
        box_sizing: tf::BoxSizing::BorderBox,
        overflow: taffy::Point {
            x: taffy::Overflow::Visible,
            y: taffy::Overflow::Visible,
        },
        size: tf::Size::auto(),
        min_size: auto,
        max_size: auto,
        margin: tf::Rect::zero(),
        padding: tf::Rect::zero(),
        border: tf::Rect::zero(),
        gap: tf::Size::zero(),
        flex_direction: direction,
        flex_wrap: tf::FlexWrap::NoWrap,
        flex_basis: tf::Dimension::auto(),
        flex_grow: 0.0,
        flex_shrink: 1.0,
        align_items: tf::AlignItems::FLEX_START,
        align_self: None,
        justify_content: tf::JustifyContent::FLEX_START,
        ..tf::Style::default()
    }
}

/// The style of a content area, apart from its size.
fn container_style() -> tf::Style {
    let mut style = base_style(WidgetKind::Window);
    style.align_items = tf::AlignItems::STRETCH;
    style
}

/// Writes one property into the style.
fn set_property(node: &mut Node, property: PropertyId, value: &Value) {
    let style = &mut node.style;
    let px = |value: &Value| match value {
        Value::Length(length) => Length::as_px(*length).map(|px| px as f32),
        _ => None,
    };
    let number = |value: &Value| match value {
        Value::F64(number) => *number as f32,
        _ => 0.0,
    };
    let bound = |value: &Value| {
        px(value).map_or(
            tf::LengthPercentageAuto::auto(),
            tf::LengthPercentageAuto::length,
        )
    };
    match property {
        PropertyId::Visible => {
            style.display = if *value == Value::Bool(false) {
                tf::Display::None
            } else {
                tf::Display::Flex
            };
        }
        PropertyId::Width | PropertyId::Height => {
            let axis = usize::from(property == PropertyId::Height);
            node.asked[axis] = px(value);
            node.root.requested[axis] = true;
            // A Window's are requests for its size, not part of its style.
            if node.kind != WidgetKind::Window {
                let size = px(value).map_or(tf::Dimension::auto(), tf::Dimension::length);
                if axis == 0 {
                    style.size.width = size;
                } else {
                    style.size.height = size;
                }
            }
        }
        PropertyId::MinWidth => style.min_size.width = bound(value),
        PropertyId::MinHeight => style.min_size.height = bound(value),
        PropertyId::MaxWidth => style.max_size.width = bound(value),
        PropertyId::MaxHeight => style.max_size.height = bound(value),
        PropertyId::Grow => style.flex_grow = number(value),
        PropertyId::Shrink => style.flex_shrink = number(value),
        PropertyId::AlignSelf => {
            style.align_self = match value {
                Value::Enum(crate::EnumValue::AlignSelf(align)) => match align {
                    AlignSelf::Auto => None,
                    AlignSelf::Start => Some(tf::AlignSelf::FLEX_START),
                    AlignSelf::Center => Some(tf::AlignSelf::CENTER),
                    AlignSelf::End => Some(tf::AlignSelf::FLEX_END),
                    AlignSelf::Stretch => Some(tf::AlignSelf::STRETCH),
                },
                _ => None,
            };
        }
        PropertyId::Align => {
            if let Value::Enum(crate::EnumValue::Align(align)) = value {
                style.align_items = match align {
                    Align::Start => tf::AlignItems::FLEX_START,
                    Align::Center => tf::AlignItems::CENTER,
                    Align::End => tf::AlignItems::FLEX_END,
                    Align::Stretch => tf::AlignItems::STRETCH,
                };
            }
        }
        PropertyId::Justify => {
            if let Value::Enum(crate::EnumValue::Justify(justify)) = value {
                style.justify_content = match justify {
                    Justify::Start => tf::JustifyContent::FLEX_START,
                    Justify::Center => tf::JustifyContent::CENTER,
                    Justify::End => tf::JustifyContent::FLEX_END,
                    Justify::SpaceBetween => tf::JustifyContent::SPACE_BETWEEN,
                };
            }
        }
        PropertyId::Gap => {
            let gap = tf::LengthPercentage::length(number(value));
            style.gap = tf::Size {
                width: gap,
                height: gap,
            };
        }
        PropertyId::Padding => {
            if let Value::Insets(insets) = value {
                let side = |px: f64| tf::LengthPercentage::length(px as f32);
                style.padding = tf::Rect {
                    left: side(insets.left()),
                    right: side(insets.right()),
                    top: side(insets.top()),
                    bottom: side(insets.bottom()),
                };
            }
        }
        // Without influence on the style. Those that change the natural size
        // of a leaf say so in the API spec.
        PropertyId::Id
        | PropertyId::AccessibleLabel
        | PropertyId::AccessibleDescription
        | PropertyId::Enabled
        | PropertyId::Title
        | PropertyId::Text
        | PropertyId::Wrap
        | PropertyId::Value
        | PropertyId::Placeholder
        | PropertyId::Checked => {}
    }
}
