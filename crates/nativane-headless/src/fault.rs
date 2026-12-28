//! A backend with a defect, to find out whether a test would notice it.
//!
//! It ignores one property of one kind, as if nobody had written the line that
//! passes it to the control, or only the one for a later change. The core of
//! such an application still has the right value, and would still compute the
//! right layout. So this backend does the layout itself, like that of the web,
//! and only what it observes tells of the defect.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use nativane_core::{
    Action, ActionError, Application, Backend, BackendError, BackendInfo, CaptureError, EnumValue,
    Image, Insets, LayoutMode, MeasureRequest, NodeId, Observed, Op, PropertyId, Size, UsageError,
    Value, WidgetKind,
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
}

impl FaultyBackend {
    fn copy(&self, node: NodeId) -> Result<NodeId, UsageError> {
        let copy = self.copies.get(&node);
        copy.copied().ok_or(UsageError::StaleNode(node))
    }

    /// Lays out the copies and gives the controls their frames.
    fn show_layout(&mut self) -> Result<(), BackendError> {
        let run = self.runner.run();
        run.map_err(|error| BackendError::new(error.to_string()))?;
        let copies = self.copies.iter();
        let frames = copies.filter_map(|(node, copy)| {
            let frame = self.layout.observe(*copy).ok()??.frame;
            Some(Op::SetFrame { node: *node, frame })
        });
        self.controls.apply(&frames.collect::<Vec<_>>())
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
                self.layout.set(copy, property, value.clone())?;
            }
            Op::Insert {
                parent,
                child,
                index,
            } => {
                let (parent, child) = (self.copy(parent)?, self.copy(child)?);
                self.layout.insert(parent, child, index)?;
            }
            Op::Open { node, owner } => {
                self.layout.open(self.copy(node)?, self.copy(owner)?)?;
            }
            Op::Remove { child, .. } => self.layout.detach(self.copy(child)?)?,
            Op::Destroy { node } => {
                self.layout.destroy(self.copy(node)?)?;
                self.copies.remove(&node);
            }
            // Come only from a core that does the layout.
            Op::SetFrame { .. }
            | Op::SetMinSize { .. }
            | Op::SetRows { .. }
            | Op::SetListRows { .. }
            | Op::SetClickable { .. } => {}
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
            if self
                .follow(op, &mut created)
                .map_err(|error| fail(&error))?
            {
                kept.push(op.clone());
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

    fn capture(&mut self, node: NodeId) -> Result<Image, CaptureError> {
        self.controls.capture(node)
    }
}
