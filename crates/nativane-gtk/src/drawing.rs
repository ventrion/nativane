//! Whether GTK has laid out and drawn what the backend has changed. It does
//! both with the next picture of a window, for which the frame clock of the
//! window gives the time.
//!
//! The signal `after-paint` of that clock ends a picture, and nothing here
//! waits for it. GTK draws at `paint`, and may change something before the end,
//! such as the focus, which needs one more picture. While the clock stands
//! still, because the window is minimized or a new size is on its way from the X
//! server, the signal does not come.

use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gdk, graphene, gsk};
use nativane_core::NodeId;

use crate::backend::{Shared, find, round};
use crate::container::Container;
use crate::host::Host;

/// How many pictures a window may take to get the size it was asked for. After
/// that the size it has is the one the platform wants.
const MAX_CONFIRMATIONS: u8 = 2;

/// How many pictures may end with nothing left of what GTK has drawn. After
/// that there is nothing to draw, or a widget changes with every picture.
const MAX_REPETITIONS: u8 = 2;

/// How long after a request the window can still get the size of an earlier one because
/// GTK has lost it. It takes some milliseconds; a user takes longer to drag a border.
const LOST_WITHIN: Duration = Duration::from_secs(1);

/// How many overtaken sizes are remembered. A window that is not shown has none of what
/// it is asked for, however often an application changes its size.
const MAX_OVERTAKEN: usize = 16;

/// A size of the content area that GTK was asked for.
#[derive(Clone, Copy, PartialEq)]
struct Asked {
    size: (i32, i32),
    /// The default size that the window was given with the request. GTK
    /// replaces it with the size that the window gets, also one from a user.
    default: (i32, i32),
}

/// What is known about the pictures of a window.
#[derive(Default)]
pub(crate) struct Drawing {
    /// Whether everything that has changed is drawn.
    is_current: bool,
    /// Whether somebody waits for that.
    is_wanted: bool,
    /// What GTK was asked for last, until a picture has it or gives it up.
    asked: Option<Asked>,
    /// How many pictures had another size than that.
    confirmations: u8,
    /// Sizes asked for before that one, which the window did not have yet as the next
    /// was asked for, and when that was. See [`Shared::ask_if_lost`].
    overtaken: Vec<(i32, i32)>,
    asked_at: Option<Instant>,
    /// How many calls of [`Shared::resize_later`] are still to be carried out.
    resizing: u32,
    /// How many pictures in a row have ended with nothing left.
    repetitions: u8,
    /// Whether GTK had nothing at all when it had drawn last.
    is_blank: bool,
    /// The last picture of the content area, and its size. GTK drops its own as
    /// soon as something changes.
    picture: Option<(gsk::RenderNode, (i32, i32))>,
}

/// Whether GTK has given a window and its content area a size.
pub(crate) fn is_laid_out(window: &gtk4::Window, content: &Container) -> bool {
    // A window that has been hidden has no size until GTK has laid it out
    // again, while its content still has the old one.
    window.width() > 0 && content.width() > 0 && content.height() > 0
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

    /// Asks GTK for a size of the content area of a window by giving the
    /// window the default size `default`. With -1 for both, GTK takes the
    /// natural size of the window.
    pub fn ask(
        &self,
        window: NodeId,
        widget: &gtk4::Window,
        size: (i32, i32),
        default: (i32, i32),
    ) {
        let has = self.host(window).map(|c| (c.width(), c.height()));
        self.with_drawing(window, |drawing| {
            match drawing.asked {
                Some(last) if Some(last.size) != has => drawing.overtaken.push(last.size),
                _ => drawing.overtaken.clear(),
            }
            drawing.overtaken.retain(|&old| old != size);
            if drawing.overtaken.len() > MAX_OVERTAKEN {
                drawing.overtaken.remove(0);
            }
            drawing.asked_at = Some(Instant::now());
            drawing.asked = Some(Asked { size, default });
            drawing.confirmations = 0;
        });
        widget.set_default_size(default.0, default.1);
    }

    /// GTK loses a size that it is asked for while the window is about to get the one it
    /// was asked for before (GTK 4.18 on X11): the window gets that one and keeps it. So
    /// a window that gets an overtaken size is asked once more for the last. Any other
    /// size is the one the user or the window manager wants, and stays.
    pub fn ask_if_lost(&self, window: NodeId, size: (i32, i32)) {
        let lost = self.with_drawing(window, |drawing| {
            let is_lost = drawing.overtaken.contains(&size)
                && drawing
                    .asked_at
                    .is_some_and(|at| at.elapsed() < LOST_WITHIN);
            let asked = drawing.asked.filter(|_| is_lost)?;
            drawing.overtaken.clear();
            drawing.resizing += 1;
            Some(asked)
        });
        let Some(asked) = lost.flatten() else {
            return;
        };
        // GTK takes no size request during an allocation.
        self.later(move |shared| {
            let widget = shared.widget(window);
            let widget = widget.and_then(|widget| widget.downcast::<gtk4::Window>().ok());
            let is_last = shared.with_drawing(window, |drawing| {
                drawing.resizing -= 1;
                drawing.confirmations = 0;
                drawing.is_current = false;
                drawing.asked == Some(asked)
            });
            if let Some(widget) = widget
                && is_last == Some(true)
                && !widget.is_maximized()
                && !widget.is_fullscreen()
            {
                widget.set_default_size(asked.default.0, asked.default.1);
            }
            shared.draw_if_wanted(window);
        });
    }

    /// The size of the content area that a window has or is about to get: what
    /// GTK was asked for last as long as the window does not have it, and else
    /// what GTK has given it.
    pub fn coming_size(&self, window: NodeId) -> Option<(i32, i32)> {
        let nodes = self.nodes.borrow();
        let entry = nodes.get(&window)?;
        let widget = entry.widget.downcast_ref::<gtk4::Window>()?;
        let content = entry.host.as_ref()?;
        let asked = entry.drawing.as_ref()?.asked;
        if !is_laid_out(widget, content) {
            let frame = (round(entry.frame.width), round(entry.frame.height));
            return Some(asked.map_or(frame, |asked| asked.size));
        }
        // With another default size, GTK has given the window a size since.
        let asked = asked.filter(|asked| asked.default == widget.default_size());
        let has = (content.width(), content.height());
        Some(asked.map_or(has, |asked| asked.size))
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
            Some((window, is_drawn)) if is_on_screen(&window) => {
                is_drawn && !self.has_unsettled(root)
            }
            // Nothing of it is shown.
            _ => true,
        }
    }

    /// Whether GTK's widgets do not follow the content of a NativeHost yet, or an
    /// Image still waits for its picture.
    fn has_unsettled(&self, window: NodeId) -> bool {
        let decoding = self.decoding.borrow();
        if decoding.iter().any(|node| self.top(*node) == Some(window)) {
            return true;
        }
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
    pub fn follow(
        &self,
        window: NodeId,
        widget: &impl IsA<gtk4::Widget>,
    ) -> Option<(gdk::FrameClock, Vec<gtk4::glib::SignalHandlerId>)> {
        let clock = widget.frame_clock()?;
        let id = self.id;
        // Each after GTK's own handlers, which draw at `paint` and may still
        // move the focus at `after-paint`. GDK removes them with the surface of
        // the window.
        let paint = clock.connect_local("paint", true, move |_| {
            if let Some(shared) = find(id) {
                shared.keep_picture(window);
            }
            None
        });
        let after = clock.connect_local("after-paint", true, move |_| {
            if let Some(shared) = find(id) {
                shared.painted(window);
            }
            None
        });
        Some((clock, vec![paint, after]))
    }

    /// The last picture of the content area of a window, and its size.
    pub fn last_picture(&self, window: NodeId) -> Option<(gsk::RenderNode, (i32, i32))> {
        self.with_drawing(window, |drawing| drawing.picture.clone())?
    }

    /// What GTK has drawn of the content area of a window, unless something has
    /// changed since, and its size. `None` if the window is not on the screen.
    fn drawn_content(&self, window: NodeId) -> Option<(Option<gsk::RenderNode>, (i32, i32))> {
        let widget = self.widget(window)?;
        let content = self.content_area(window)?;
        // Without a surface on the screen, GTK has skipped the layout.
        let surface = widget.native()?.surface()?;
        if !surface.is_mapped() || !is_on_screen(&widget) {
            return None;
        }
        let size = (content.width(), content.height());
        let snapshot = gtk4::Snapshot::new();
        let last = gtk4::WidgetPaintable::new(Some(&content));
        last.snapshot(&snapshot, size.0.into(), size.1.into());
        Some((snapshot.to_node(), size))
    }

    /// GTK has drawn a window.
    fn keep_picture(&self, window: NodeId) {
        let Some((node, size)) = self.drawn_content(window) else {
            return;
        };
        self.with_drawing(window, |drawing| {
            drawing.is_blank = node.is_none();
            if let Some(node) = node {
                drawing.picture = Some((node, size));
            }
        });
    }

    /// GTK has ended a picture of a window.
    fn painted(&self, window: NodeId) {
        let Some((node, size)) = self.drawn_content(window) else {
            return;
        };
        if self.has_unsettled(window) {
            // `settle` asks for another one.
            return;
        }
        let is_off = |Asked { size: asked, .. }: Asked| {
            (asked.0 - size.0).abs() > 1 || (asked.1 - size.1).abs() > 1
        };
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
            if node.is_some() {
                drawing.repetitions = 0;
            } else if drawing.repetitions < MAX_REPETITIONS {
                // Something has changed since GTK has drawn.
                drawing.repetitions += u8::from(drawing.is_wanted);
                return Some(false);
            } else if drawing.is_blank {
                drawing.picture = Some((transparent(size), size));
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

/// Whether a window is shown, or that which an embedded Window is in, with this part of it.
fn is_on_screen(widget: &gtk4::Widget) -> bool {
    match widget.is::<gtk4::Window>() {
        true => widget.is_visible(),
        false => widget.is_mapped(),
    }
}

/// The picture of what has neither a background nor anything in it.
fn transparent((width, height): (i32, i32)) -> gsk::RenderNode {
    let area = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
    gsk::ColorNode::new(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0), &area).upcast()
}
