//! A platform that draws in its own time, as GTK does.

use std::collections::{HashMap, HashSet};

use nativane_core::{NodeId, Observed, Rect, Size};

use crate::{Control, Headless, is_shown};

/// What has been drawn, where that is not what the controls hold.
#[derive(Default)]
pub(crate) struct Drawing {
    /// The roots that have changed since they were drawn.
    outdated: HashSet<NodeId>,
    /// Those of them that somebody waits for.
    wanted: HashSet<NodeId>,
    /// The roots that have been drawn at all.
    drawn: HashSet<NodeId>,
    /// The last drawing of the nodes in those of `outdated`.
    shown: HashMap<NodeId, Observed>,
}

impl Headless {
    /// From now on, a change is shown only when [`draw`](Self::draw) is called,
    /// as on a platform that lays out with its next picture. Until then the
    /// inspection sees the frames of the last one, which are empty before the
    /// first. A root that is never drawn is like a window that is minimized.
    pub fn draw_later(&self) {
        let controls = self.0.controls.borrow();
        let roots = controls.iter().filter(|(_, c)| c.parent.is_none());
        self.0.drawing.borrow_mut().get_or_insert_with(|| Drawing {
            drawn: roots.map(|(root, _)| *root).collect(),
            ..Drawing::default()
        });
    }

    /// Draws a root, and says so if somebody waits for it. Does nothing without
    /// [`draw_later`](Self::draw_later).
    pub fn draw(&self, root: NodeId) {
        let is_wanted = {
            let mut drawing = self.0.drawing.borrow_mut();
            let Some(drawing) = drawing.as_mut() else {
                return;
            };
            drawing.drawn.insert(root);
            drawing.outdated.remove(&root);
            drawing.wanted.remove(&root)
        };
        if is_wanted {
            self.0.sink.drawn();
        }
    }

    /// Whether somebody waits for a root to be drawn.
    pub fn is_drawing_wanted(&self, root: NodeId) -> bool {
        let drawing = self.0.drawing.borrow();
        drawing.as_ref().is_some_and(|d| d.wanted.contains(&root))
    }

    /// The root of a node is about to change, or has.
    pub(crate) fn outdate(&self, node: NodeId) {
        let changed = {
            let controls = self.0.controls.borrow();
            let mut drawing = self.0.drawing.borrow_mut();
            let (Some(drawing), Some(root)) = (drawing.as_mut(), top(&controls, node)) else {
                return;
            };
            let is_new = !drawing.outdated.contains(&root);
            is_new.then(|| (root, drawing.drawn.contains(&root)))
        };
        let Some((root, is_drawn)) = changed else {
            return;
        };
        // Before the first drawing there is nothing to keep.
        let nodes: Vec<NodeId> = {
            let controls = self.0.controls.borrow();
            let nodes = controls.keys().copied();
            nodes.filter(|n| top(&controls, *n) == Some(root)).collect()
        };
        let shown: Vec<_> = nodes
            .into_iter()
            .map(|node| (node, self.observe(node).filter(|_| is_drawn)))
            .collect();
        if let Some(drawing) = self.0.drawing.borrow_mut().as_mut() {
            drawing.outdated.insert(root);
            for (node, observed) in shown {
                match observed {
                    Some(observed) => drawing.shown.insert(node, observed),
                    None => drawing.shown.remove(&node),
                };
            }
        }
    }

    pub(crate) fn is_drawn(&self, root: NodeId) -> bool {
        let drawing = self.0.drawing.borrow();
        let is_outdated = drawing.as_ref().is_some_and(|d| d.outdated.contains(&root));
        !is_outdated || !is_shown(&self.0.controls.borrow(), root)
    }

    pub(crate) fn want(&self, root: NodeId) {
        if !self.is_drawn(root)
            && let Some(drawing) = self.0.drawing.borrow_mut().as_mut()
        {
            drawing.wanted.insert(root);
        }
    }

    /// How a node was drawn, if its root has changed since.
    pub(crate) fn drawn_before(
        &self,
        controls: &HashMap<NodeId, Control>,
        node: NodeId,
    ) -> Option<Observed> {
        let drawing = self.0.drawing.borrow();
        let drawing = drawing.as_ref()?;
        if !drawing.outdated.contains(&top(controls, node)?) {
            return None;
        }
        let nothing = Observed {
            frame: Rect::default(),
            window_frame: Rect::default(),
            content_size: Size::default(),
            focused: false,
        };
        Some(drawing.shown.get(&node).copied().unwrap_or(nothing))
    }
}

/// The root that a node is in.
fn top(controls: &HashMap<NodeId, Control>, node: NodeId) -> Option<NodeId> {
    let parent = |node: &NodeId| controls.get(node).and_then(|control| control.parent);
    controls.get(&node)?;
    std::iter::successors(Some(node), parent).last()
}
