//! Whether GTK has laid out and drawn what the backend has changed. It does
//! both with the next picture of a window, for which the frame clock of the
//! window gives the time.
//!
//! The signal `after-paint` of that clock ends a picture, and nothing here
//! waits for it. While the clock stands still, because the window is minimized
//! or a new size is on its way from the X server, the signal does not come.

use gtk4::prelude::*;
use gtk4::{gdk, gsk};
use nativane_core::NodeId;

use crate::backend::{Shared, find};
use crate::container::Container;
use crate::host::Host;

/// How many pictures a window may take to get the size it was asked for. After
/// that the size it has is the one the platform wants.
const MAX_CONFIRMATIONS: u8 = 2;

/// What is known about the pictures of a window.
#[derive(Default)]
pub(crate) struct Drawing {
    /// Whether everything that has changed is drawn.
    is_current: bool,
    /// Whether somebody waits for that.
    is_wanted: bool,
    /// The size of the content area that GTK was asked for, until it has it.
    asked: Option<(i32, i32)>,
    /// How many pictures had another size than that.
    confirmations: u8,
    /// How many calls of [`Shared::resize_later`] are still to be carried out.
    resizing: u32,
    /// The last picture of the content area, and its size. GTK drops its own as
    /// soon as something changes.
    picture: Option<(gsk::RenderNode, (i32, i32))>,
}

impl Shared {
    /// The root that a node is in.
    pub fn top(&self, node: NodeId) -> Option<NodeId> {
        let nodes = self.nodes.borrow();
        nodes.get(&node)?;
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        std::iter::successors(Some(node), parent).last()
    }

    fn with_drawing<T>(&self, window: NodeId, work: impl FnOnce(&mut Drawing) -> T) -> Option<T> {
        let mut nodes = self.nodes.borrow_mut();
        nodes.get_mut(&window)?.drawing.as_mut().map(work)
    }

    /// Something in the window of a node has changed.
    pub fn outdate(&self, node: NodeId) {
        if let Some(window) = self.top(node) {
            self.with_drawing(window, |drawing| drawing.is_current = false);
        }
    }

    pub fn outdate_all(&self) {
        for node in self.nodes.borrow_mut().values_mut() {
            if let Some(drawing) = &mut node.drawing {
                drawing.is_current = false;
            }
        }
    }

    /// GTK is about to be asked for a size of the content area.
    pub fn set_asked(&self, window: NodeId, size: (i32, i32)) {
        self.with_drawing(window, |drawing| {
            drawing.asked = Some(size);
            drawing.confirmations = 0;
        });
    }

    /// Has GTK ask a window for its size again, but not now: GTK does not take
    /// a new size request during an allocation.
    pub fn resize_later(&self, window: NodeId, content: Container) {
        self.with_drawing(window, |drawing| drawing.resizing += 1);
        self.later(move |shared| {
            content.queue_resize();
            shared.with_drawing(window, |drawing| {
                drawing.resizing -= 1;
                drawing.is_current = false;
            });
            shared.draw_if_wanted(window);
        });
    }

    /// See [`Backend::is_current`](nativane_core::Backend::is_current).
    pub fn is_drawn(&self, root: NodeId) -> bool {
        let state = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&root);
            entry.and_then(|entry| {
                let drawing = entry.drawing.as_ref()?;
                let is_drawn = drawing.is_current && drawing.resizing == 0;
                Some((entry.widget.clone(), is_drawn))
            })
        };
        match state {
            Some((window, is_drawn)) if window.is_visible() => {
                is_drawn && !self.has_unsettled(root)
            }
            // Nothing of it is shown.
            _ => true,
        }
    }

    /// Whether GTK's widgets do not follow the content of a NativeHost yet.
    fn has_unsettled(&self, window: NodeId) -> bool {
        let unsettled = self.unsettled.borrow();
        let mut hosts = unsettled.iter().map(|(node, _)| *node);
        hosts.any(|node| self.top(node) == Some(window))
    }

    /// Whether widgets of the application are in the window. They change
    /// without the backend.
    fn has_content(&self, window: NodeId) -> bool {
        let hosts: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let hosts = nodes.iter().filter(|(_, entry)| {
                let host = entry.widget.downcast_ref::<Host>();
                host.is_some_and(|host| host.content().is_some())
            });
            hosts.map(|(node, _)| *node).collect()
        };
        hosts.iter().any(|node| self.top(*node) == Some(window))
    }

    /// See [`Backend::request_drawing`](nativane_core::Backend::request_drawing).
    pub fn want(&self, root: NodeId) {
        if self.has_content(root) {
            self.outdate(root);
        }
        if self.is_drawn(root) {
            return;
        }
        self.with_drawing(root, |drawing| drawing.is_wanted = true);
        self.draw_if_wanted(root);
    }

    /// Asks GTK for a picture of the window of a node if somebody waits for it.
    pub fn draw_if_wanted(&self, node: NodeId) {
        let Some(window) = self.top(node) else {
            return;
        };
        if self.with_drawing(window, |drawing| drawing.is_wanted) != Some(true) {
            return;
        }
        let widget = {
            let nodes = self.nodes.borrow();
            nodes.get(&window).map(|entry| entry.widget.clone())
        };
        // Without one, the window is not shown yet, or not any more.
        if let Some(clock) = widget.and_then(|widget| widget.frame_clock()) {
            // Comes to `after-paint`, also if there is nothing new to draw.
            clock.request_phase(gdk::FrameClockPhase::PAINT);
        }
    }

    /// Listens to the clock of a window that has just been realized, which has
    /// given it a new one.
    pub fn follow(&self, window: NodeId, widget: &gtk4::Window) {
        let Some(clock) = widget.frame_clock() else {
            return;
        };
        let id = self.id;
        // After GTK's own handlers, which may still move the focus. GDK removes
        // the handler with the surface of the window.
        clock.connect_local("after-paint", true, move |_| {
            if let Some(shared) = find(id) {
                shared.painted(window);
            }
            None
        });
    }

    /// The last picture of the content area of a window, and its size.
    pub fn last_picture(&self, window: NodeId) -> Option<(gsk::RenderNode, (i32, i32))> {
        self.with_drawing(window, |drawing| drawing.picture.clone())?
    }

    /// GTK has ended a picture of a window.
    fn painted(&self, window: NodeId) {
        let (widget, content) = {
            let nodes = self.nodes.borrow();
            let Some(entry) = nodes.get(&window) else {
                return;
            };
            (entry.widget.clone(), entry.host.clone())
        };
        // Without a surface on the screen, GTK has skipped the layout.
        let surface = widget.native().and_then(|native| native.surface());
        let (Some(content), true) = (content, surface.is_some_and(|s| s.is_mapped())) else {
            return;
        };
        let size = (content.width(), content.height());
        let snapshot = gtk4::Snapshot::new();
        let last = gtk4::WidgetPaintable::new(Some(&content));
        last.snapshot(&snapshot, size.0.into(), size.1.into());
        // It has a background, so there is something unless GTK has not drawn.
        if let Some(picture) = snapshot.to_node() {
            self.with_drawing(window, |drawing| drawing.picture = Some((picture, size)));
        }
        if self.has_unsettled(window) {
            // `settle` asks for another one.
            return;
        }
        let is_off =
            |asked: (i32, i32)| (asked.0 - size.0).abs() > 1 || (asked.1 - size.1).abs() > 1;
        let is_awaited = self.with_drawing(window, |drawing| {
            if drawing.resizing > 0 {
                return None;
            }
            if drawing.asked.is_some_and(is_off) && drawing.confirmations < MAX_CONFIRMATIONS {
                // The X server may have been asked for several sizes, and has
                // given an earlier one so far.
                drawing.confirmations += u8::from(drawing.is_wanted);
                return Some(false);
            }
            drawing.asked = None;
            drawing.is_current = true;
            std::mem::take(&mut drawing.is_wanted).then_some(true)
        });
        match is_awaited.flatten() {
            Some(true) => self.sink.drawn(),
            Some(false) => self.draw_if_wanted(window),
            None => {}
        }
    }
}
