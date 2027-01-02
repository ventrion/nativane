//! A backend with a defect, to find out whether a test would notice it.
//!
//! It ignores one property of one kind, as if nobody had written the line that
//! passes it to the control, or only the one for a later change. The core of
//! such an application still has the right value, and would still compute the
//! right layout. So this backend does the layout itself, like that of the web,
//! and only what it observes tells of the defect.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, Application, Backend, BackendError, BackendInfo, CaptureError,
    CopyRequest, EnumValue, Image, ImageFileError, InputRequest, Insets, LayoutMode, Length,
    ListRows, MeasureRequest, NodeId, Observed, Op, PasteRequest, PropertyId, Rect, RowSource,
    SignalId, Size, UsageError, Value, WidgetKind,
};

use crate::{Headless, HeadlessBackend};

thread_local! {
    static NEXT: Cell<Option<Fault>> = const { Cell::new(None) };
}

/// What the backend ignores.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fault {
    /// Nothing, for comparison: the backend does the layout itself, and does it
    /// right.
    #[default]
    Nothing,
    /// The property: the control keeps the default.
    Without(WidgetKind, PropertyId),
    /// Every change of the property after the control was made: it is applied
    /// only in the batch that creates the control.
    OnlyAtFirst(WidgetKind, PropertyId),
    /// One value of an enum property, for every kind: the control keeps what
    /// it had.
    WithoutValue(PropertyId, EnumValue),
}

/// Gives the next [`application`](crate::application) of this thread a backend with this defect.
pub fn break_next(fault: Fault) {
    NEXT.set(Some(fault));
}

pub(crate) fn take() -> Option<Fault> {
    NEXT.take()
}

pub(crate) fn application(fault: Fault) -> Result<(Application, Headless), BackendError> {
    let (layout, runner) = crate::application()?;
    let mut handle = None;
    let app = Application::new(|sink| {
        let (controls, headless) = HeadlessBackend::new(sink);
        handle = Some(headless);
        Ok(FaultyBackend {
            controls,
            fault,
            layout,
            runner,
            copies: HashMap::new(),
            lists: HashMap::new(),
            sized: HashMap::new(),
        })
    })?;
    let handle = handle.ok_or_else(|| BackendError::new("no backend was built"))?;
    Ok((app, handle))
}

struct FaultyBackend {
    controls: HeadlessBackend,
    fault: Fault,
    /// Copies of the nodes, with the properties that the controls have. Its
    /// frames are the layout.
    layout: Application,
    runner: Headless,
    copies: HashMap<NodeId, NodeId>,
    /// What the Lists show. The copy of a row is a root, as only the core puts one into a
    /// List, and is laid out in an area of its own like there.
    lists: HashMap<NodeId, ListRows>,
    /// The rows that have their size, as resizing them all each time is slow.
    sized: HashMap<NodeId, Size>,
}

/// Rows of which only the number and the height count.
struct EmptyRows;

impl RowSource for EmptyRows {
    fn build(&mut self, _: &Application, _: NodeId, _: usize, _: SignalId) -> bool {
        true
    }

    fn keys(&mut self, _: &Application, rows: Range<usize>) -> Vec<String> {
        rows.map(|place| place.to_string()).collect()
    }

    fn find(&mut self, _: &Application, _: &[String]) -> Option<Vec<Option<usize>>> {
        None
    }

    fn refused(&mut self, _: &Application, _: UsageError) {}
}

impl FaultyBackend {
    fn copy(&self, node: NodeId) -> Result<NodeId, UsageError> {
        let copy = self.copies.get(&node);
        copy.copied().ok_or(UsageError::StaleNode(node))
    }

    /// Lays out the copies and gives the controls their frames.
    fn show_layout(&mut self) -> Result<(), BackendError> {
        let fail = |error: &dyn std::error::Error| BackendError::new(error.to_string());
        self.runner.run().map_err(|error| fail(&error))?;
        // The place, the copy and the width of each row, and the height that all have.
        let mut rows_shown = Vec::new();
        for (list, rows) in &self.lists {
            let copy = self.copy(*list).map_err(|error| fail(&error))?;
            // Also on a page of Tabs that is not shown, which the copy does not know.
            let Ok(Some(frame)) = self.layout.computed_frame(copy) else {
                continue;
            };
            let children = self.controls.0.control(*list).map(|list| list.children);
            let insets = self.controls.insets(*list);
            let width = frame.width - insets.left() - insets.right();
            for (row, place) in children.iter().flatten().zip(&rows.places) {
                let copy = self.copy(*row).map_err(|error| fail(&error))?;
                rows_shown.push((*row, *place, copy, width, rows.height));
            }
        }
        // The least height of a row that is laid out by itself is what it needs.
        let unknown = rows_shown.iter().filter(|(.., height)| height.is_none());
        let sizes = unknown.map(|&(_, _, copy, width, _)| (copy, Size { width, height: 0.0 }));
        self.resize(sizes.collect())?;
        let mut tops = HashMap::new();
        let mut sizes = Vec::new();
        for (row, place, copy, width, height) in rows_shown {
            let is_known = height.is_some();
            let height = height.unwrap_or_else(|| {
                let row = self.runner.control(copy);
                row.map_or(0.0, |row| row.min_size.height)
            });
            tops.insert(row, place as f64 * height);
            let size = Size { width, height };
            if is_known && self.sized.insert(row, size) == Some(size) {
                continue;
            }
            if is_known {
                // All that it has, whatever it needs or says.
                let nothing = Length::px(0.0).map_err(|error| fail(&error))?;
                for (property, length) in [
                    (PropertyId::Width, Length::AUTO),
                    (PropertyId::Height, Length::AUTO),
                    (PropertyId::MinWidth, nothing),
                    (PropertyId::MinHeight, nothing),
                    (PropertyId::MaxWidth, Length::AUTO),
                    (PropertyId::MaxHeight, Length::AUTO),
                ] {
                    let set = self.layout.set(copy, property, length);
                    set.map_err(|error| fail(&error))?;
                }
            }
            sizes.push((copy, size));
        }
        self.resize(sizes)?;
        let copies = self.copies.iter();
        let frames = copies.filter_map(|(node, copy)| {
            let mut frame: Rect = self.layout.computed_frame(*copy).ok()??;
            frame.y += tops.get(node).copied().unwrap_or_default();
            Some(Op::SetFrame { node: *node, frame })
        });
        self.controls.apply(&frames.collect::<Vec<_>>())
    }

    /// Gives copies that are roots their sizes, all in one turn: outside of one, each size
    /// would lay out all roots.
    fn resize(&self, sizes: Vec<(NodeId, Size)>) -> Result<(), BackendError> {
        let fail = |error: &dyn std::error::Error| BackendError::new(error.to_string());
        let Some(&(first, _)) = sizes.first() else {
            return self.runner.run().map_err(|error| fail(&error));
        };
        let (runner, result) = (self.runner.clone(), Rc::new(RefCell::new(Ok(()))));
        let of_all = Rc::clone(&result);
        let effect = self.layout.create_effect(first, &[], move |_| {
            let resize = |&(copy, size): &(NodeId, Size)| runner.resize(copy, size);
            *of_all.borrow_mut() = sizes.iter().try_for_each(resize);
        });
        let effect = effect.map_err(|error| fail(&error))?;
        self.runner.run().map_err(|error| fail(&error))?;
        let released = self.layout.release_effect(effect);
        released.map_err(|error| fail(&error))?;
        result.replace(Ok(())).map_err(|error| fail(&error))
    }

    /// The backend gets the `row_height` of a List with its rows and not as a property, so
    /// that is where it is ignored.
    fn spoil_height(&self, op: &mut Op) {
        let Op::SetListRows { node, rows } = op else {
            return;
        };
        let of = (WidgetKind::List, PropertyId::RowHeight);
        match self.fault {
            Fault::Without(kind, property) if (kind, property) == of => rows.height = None,
            Fault::OnlyAtFirst(kind, property) if (kind, property) == of => {
                let first = self.lists.get(node).and_then(|rows| rows.height);
                rows.height = first.or(rows.height);
            }
            _ => {}
        }
    }

    /// Does the same to the copies. Returns `false` for what the backend
    /// ignores.
    fn follow(&mut self, op: &Op, created: &mut HashSet<NodeId>) -> Result<bool, UsageError> {
        match *op {
            Op::Create { node, kind } => {
                let copy = self.layout.create(kind)?;
                self.copies.insert(node, copy);
                created.insert(node);
            }
            Op::Set {
                node,
                property,
                ref value,
            } => {
                let copy = self.copy(node)?;
                let kind = self.layout.kind(copy)?;
                let is_ignored = match self.fault {
                    Fault::Nothing => false,
                    Fault::Without(k, p) => (k, p) == (kind, property),
                    Fault::OnlyAtFirst(k, p) => {
                        (k, p) == (kind, property) && !created.contains(&node)
                    }
                    Fault::WithoutValue(p, ignored) => {
                        p == property && *value == Value::Enum(ignored)
                    }
                };
                if is_ignored {
                    return Ok(false);
                }
                self.sized.remove(&node);
                self.layout.set(copy, property, value.clone())?;
            }
            Op::Insert {
                parent,
                child,
                index,
            } => {
                let (above, child) = (self.copy(parent)?, self.copy(child)?);
                match self.layout.kind(above)? {
                    WidgetKind::List => self.layout.add_root(child)?,
                    _ => self.layout.insert(above, child, index)?,
                }
            }
            Op::Open { node, owner } => {
                self.layout.open(self.copy(node)?, self.copy(owner)?)?;
            }
            Op::Remove { child, .. } => self.layout.detach(self.copy(child)?)?,
            Op::Destroy { node } => {
                self.layout.destroy(self.copy(node)?)?;
                self.copies.remove(&node);
                self.lists.remove(&node);
                self.sized.remove(&node);
            }
            Op::SetListRows { node, ref rows } => {
                let copy = self.copy(node)?;
                let height = match rows.height {
                    Some(height) => Length::px(height)?,
                    None => Length::AUTO,
                };
                self.layout
                    .set(copy, PropertyId::RowHeight, Value::Length(height))?;
                self.layout.set_list_records(copy, rows.count, EmptyRows)?;
                self.lists.insert(node, rows.clone());
            }
            // Come only from a core that does the layout.
            Op::SetFrame { .. }
            | Op::SetMinSize { .. }
            | Op::SetRows { .. }
            | Op::SetClickable { .. }
            | Op::SetContextMenu { .. }
            | Op::SetNamedBy { .. } => {}
            // The frames are those of all pages, whichever is shown. The backend gets the
            // `value` of Tabs as the page, so that is where it is ignored.
            Op::ShowPage { node, .. } => {
                let of = (WidgetKind::Tabs, PropertyId::Value);
                match self.fault {
                    Fault::Without(k, p) if (k, p) == of => return Ok(false),
                    Fault::OnlyAtFirst(k, p) if (k, p) == of => return Ok(created.contains(&node)),
                    _ => {}
                }
            }
        }
        Ok(true)
    }
}

impl Backend for FaultyBackend {
    fn info(&self) -> BackendInfo {
        BackendInfo {
            layout: LayoutMode::Platform,
            ..self.controls.info()
        }
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        self.controls.turn_requester()
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        let fail = |error: &dyn std::error::Error| BackendError::new(error.to_string());
        let mut kept = Vec::new();
        let mut created = HashSet::new();
        for op in ops {
            let mut op = op.clone();
            self.spoil_height(&mut op);
            let is_done = self.follow(&op, &mut created);
            if is_done.map_err(|error| fail(&error))? {
                kept.push(op);
            }
        }
        self.controls.apply(&kept)?;
        self.show_layout()
    }

    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        self.controls.measure(node, request)
    }

    fn insets(&self, node: NodeId) -> Insets {
        self.controls.insets(node)
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        self.controls.observe(node)
    }

    fn focused(&self, root: NodeId) -> Option<NodeId> {
        self.controls.focused(root)
    }

    fn decode_error(&self, node: NodeId) -> Option<ImageFileError> {
        self.controls.decode_error(node)
    }

    fn is_current(&self, root: NodeId) -> bool {
        self.controls.is_current(root)
    }

    fn request_drawing(&mut self, root: NodeId) {
        self.controls.request_drawing(root);
    }

    fn content_type(&self, node: NodeId) -> Option<String> {
        self.controls.content_type(node)
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        self.controls.perform(node, action)?;
        // No op follows a new size of a window, and the layout is here.
        if matches!(action, Action::Resize { .. }) {
            let fail = |error: &dyn std::error::Error| ActionError::Failed(error.to_string());
            let copy = self.copy(node).map_err(|error| fail(&error))?;
            self.layout.perform(copy, action)?;
            self.show_layout().map_err(|error| fail(&error))?;
        }
        Ok(())
    }

    fn copy_text(&mut self, request: CopyRequest) {
        self.controls.copy_text(request);
    }

    fn input(&mut self, node: NodeId, request: InputRequest) {
        self.controls.input(node, request);
    }

    fn paste_text(&mut self, request: PasteRequest) {
        self.controls.paste_text(request);
    }

    fn capture(&mut self, node: NodeId) -> Result<Image, CaptureError> {
        self.controls.capture(node)
    }
}
