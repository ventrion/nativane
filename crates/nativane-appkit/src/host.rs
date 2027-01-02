//! The views of the application in NativeHosts.
//!
//! The control of a NativeHost is a view of the backend, and what the application
//! gives is in that. As long as there is no such view, the content stays where it was,
//! in none. Moving it calls code of the application, which may attach something else
//! meanwhile. So the state is changed first, what is moved is looked at again
//! afterwards, and nothing is borrowed.

use std::collections::HashSet;
use std::rc::Rc;

use nativane_core::{
    ActionError, Application, Capability, MeasureRequest, NodeId, Size, UsageError,
};
use objc2::rc::{Retained, Weak};
use objc2_app_kit::{NSClipView, NSScrollView, NSTextField, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use crate::backend::{NAME, Shared, all_backends, retain};
use crate::controls::{Native, logical};
use crate::sys::{self, HostView};

/// A view of the application.
pub(crate) struct Content {
    view: Retained<NSView>,
    /// What it is in: the view of the host, or nothing yet. If that is no longer so,
    /// the application has taken it away.
    inside: Option<Retained<HostView>>,
    /// The size that it had when it came.
    came_with: NSSize,
    /// Its natural size as the core knows it. `None` until it has asked.
    told: Option<Size>,
    /// What the application had for the order of Tab, where the backend has put
    /// something else.
    order: Vec<Link>,
}

/// A view of which the backend has changed where Tab goes from there.
struct Link {
    view: Weak<NSView>,
    /// Where it went before.
    had: Option<Weak<NSView>>,
    /// Where the backend has it go. If that is no longer so, the application has made
    /// another order.
    given: Option<Weak<NSView>>,
}

/// See [`attach`](crate::attach).
pub(crate) fn attach(app: &Application, node: NodeId, view: &NSView) -> Result<(), UsageError> {
    find(app)?.attach(node, view)
}

/// See [`detach`](crate::detach).
pub(crate) fn detach(
    app: &Application,
    node: NodeId,
) -> Result<Option<Retained<NSView>>, UsageError> {
    find(app)?.detach(node)
}

/// The backend of an application, if it is this one and not another.
pub(crate) fn find(app: &Application) -> Result<Rc<Shared>, UsageError> {
    let mut all = all_backends().into_iter();
    all.find(|shared| shared.sink.belongs_to(app))
        .ok_or_else(|| {
            if app.backend_info().name == NAME {
                UsageError::ApplicationGone
            } else {
                UsageError::MissingCapability(Capability::NativeHost)
            }
        })
}

fn is_same(one: &NSView, other: &NSView) -> bool {
    std::ptr::eq(one, other)
}

impl Shared {
    fn attach(&self, node: NodeId, view: &NSView) -> Result<(), UsageError> {
        self.sink.check_host(node)?;
        self.release_destroyed();
        if self.content(node).is_some_and(|own| is_same(&own, view)) {
            return Ok(());
        }
        check(view).map_err(UsageError::InvalidContent)?;
        self.release(node);
        if self.content(node).is_some() {
            // Code that ran as the last one went has attached another.
            return Ok(());
        }
        let content = Content {
            view: retain(view),
            inside: None,
            came_with: view.alignmentRectForFrame(view.frame()).size,
            told: None,
            order: Vec::new(),
        };
        self.contents.borrow_mut().insert(node, content);
        self.settle(node);
        self.content_changed(node);
        Ok(())
    }

    /// Lets the content of the hosts go that are destroyed, also before the turn that
    /// tells of it. One that was destroyed before its first turn the core never
    /// mentions.
    pub fn release_destroyed(&self) {
        let destroyed = self.hosts().into_iter();
        destroyed
            .filter(|host| self.sink.check_host(*host).is_err())
            .for_each(|host| self.release(host));
    }

    fn detach(&self, node: NodeId) -> Result<Option<Retained<NSView>>, UsageError> {
        self.sink.check_host(node)?;
        let content = self.content(node);
        self.release(node);
        self.content_changed(node);
        Ok(content)
    }

    /// The NativeHosts with something in them.
    fn hosts(&self) -> Vec<NodeId> {
        self.contents.borrow().keys().copied().collect()
    }

    /// What the application wants in a NativeHost. AppKit is asked every time where it
    /// is, as the application can take it away itself.
    pub fn content(&self, node: NodeId) -> Option<Retained<NSView>> {
        let (view, inside) = {
            let contents = self.contents.borrow();
            let content = contents.get(&node)?;
            (content.view.clone(), content.inside.clone())
        };
        let is_there = self.is_placing.get()
            || match (sys::around(&view), inside) {
                (Some(around), Some(inside)) => is_same(&around, &inside),
                (None, None) => true,
                _ => false,
            };
        if is_there {
            return Some(view);
        }
        let content = self.contents.borrow_mut().remove(&node);
        if let Some(content) = content {
            restore_order(content.order);
            self.dead
                .borrow_mut()
                .push(content.view.into_super().into_super());
        }
        self.content_changed(node);
        None
    }

    fn host_of(&self, view: &NSView) -> Option<NodeId> {
        let contents = self.contents.borrow();
        let mut contents = contents.iter();
        let found = contents.find(|(_, content)| is_same(&content.view, view));
        found.map(|(node, _)| *node)
    }

    /// The view of the backend for a NativeHost, if it has been made.
    fn host_view(&self, node: NodeId) -> Option<Retained<HostView>> {
        match &self.nodes.borrow().get(&node)?.control.as_ref()?.native {
            Native::Host(host) => Some(host.clone()),
            _ => None,
        }
    }

    /// Puts the content of a NativeHost into its view, if there is one, and gives it the
    /// size that belongs there.
    pub fn settle(&self, node: NodeId) {
        let (Some(host), Some(view)) = (self.host_view(node), self.content(node)) else {
            return;
        };
        let is_new = self.change_content(node, |content| {
            content.inside.replace(host.clone()).is_none()
        });
        self.placing(|| {
            if is_new == Some(true) {
                host.addSubview(&view);
                if !view.translatesAutoresizingMaskIntoConstraints() {
                    sys::pin(&view, &host);
                }
            }
            let bounds: NSRect = host.bounds();
            let frame = view.frameForAlignmentRect(bounds);
            if view.frame() != frame {
                view.setFrame(frame);
            }
        });
        // Code that ran meanwhile may have detached it, or given it to another host.
        let is_free = self.host_of(&view).is_none();
        if is_free && sys::around(&view).is_some_and(|around| is_same(&around, &host)) {
            self.take_out(view, Vec::new());
        }
    }

    /// Lets the content of a NativeHost go, if there is any.
    pub fn release(&self, node: NodeId) {
        let view = self.content(node);
        let content = self.contents.borrow_mut().remove(&node);
        if let (Some(view), Some(content)) = (view, content) {
            // AppKit takes the focus from it before anything hears that it goes.
            let window = Self::top(&self.nodes.borrow(), node);
            let focused = window.and_then(|window| self.focused_in(window));
            self.take_out(view, content.order);
            if focused == Some(node) {
                self.sink.focus_lost(node);
            }
        }
    }

    /// The same for all, as the application ends.
    pub fn release_all(&self) {
        self.hosts().into_iter().for_each(|host| self.release(host));
    }

    /// Takes a view out of the one that it is in, so that it is as it came. The focus
    /// goes to nobody, which the view of the host sees to.
    fn take_out(&self, view: Retained<NSView>, order: Vec<Link>) {
        restore_order(order);
        self.placing(|| view.removeFromSuperview());
        // AppKit may be in the middle of one of its methods.
        self.dead.borrow_mut().push(view.into_super().into_super());
    }

    fn placing(&self, work: impl FnOnce()) {
        let before = self.is_placing.replace(true);
        work();
        self.is_placing.set(before);
    }

    fn change_content<T>(&self, node: NodeId, change: impl FnOnce(&mut Content) -> T) -> Option<T> {
        self.contents.borrow_mut().get_mut(&node).map(change)
    }

    // ------------------------------------------------------ the size -----

    /// The answer to the core's question about a NativeHost.
    pub fn measure_host(&self, node: NodeId, request: MeasureRequest) -> Size {
        let Some(size) = self.natural_size(node) else {
            return Size::default();
        };
        self.change_content(node, |content| content.told = Some(size));
        match request {
            MeasureRequest::Width(width) if width != size.width => {
                let height = self.content(node).and_then(|view| height_at(&view, width));
                Size {
                    width,
                    height: height.unwrap_or(size.height),
                }
            }
            _ => size,
        }
    }

    fn natural_size(&self, node: NodeId) -> Option<Size> {
        let view = self.content(node)?;
        let came_with = self.contents.borrow().get(&node)?.came_with;
        Some(natural_size(&view, came_with))
    }

    /// Whether the content of a NativeHost wants another size than the core knows.
    /// Nothing in AppKit tells of that, so it is asked.
    fn wants_another_size(&self, node: NodeId) -> bool {
        let told = self.contents.borrow().get(&node).and_then(|c| c.told);
        told.is_some_and(|told| self.natural_size(node) != Some(told))
    }

    /// Has the layout follow the content that wants another size. Called whenever the
    /// loop is about to sleep, so after whatever has changed it.
    pub fn look_at_contents(&self) {
        for host in self.hosts() {
            if self.wants_another_size(host) {
                self.change_content(host, |content| content.told = None);
                self.content_changed(host);
            }
        }
    }

    /// Whether the content of a window has the size that it wants.
    pub fn has_calm_contents(&self, window: NodeId) -> bool {
        !self.hosts().into_iter().any(|host| {
            Shared::top(&self.nodes.borrow(), host) == Some(window) && self.wants_another_size(host)
        })
    }

    /// The layout has to follow the content of a NativeHost.
    fn content_changed(&self, node: NodeId) {
        if self.busy.get() == 0 {
            self.sink.invalidate_measurement(node);
        } else {
            // Not in the turn under way: content that asks for another size whenever it
            // gets one would keep the turn from ending.
            self.resized.borrow_mut().insert(node);
            sys::wake();
        }
    }

    // ------------------------------------------------ the focus, etc. -----

    /// Gives the focus to the content of a NativeHost, or, if that takes none, to the
    /// first view in it that does. If it is in there already, it stays.
    pub fn focus_host(&self, node: NodeId) -> Result<(), ActionError> {
        let failed = |reason: &str| ActionError::Failed(reason.into());
        let content = self.content(node);
        let content = content.ok_or_else(|| failed("the NativeHost is empty"))?;
        let window = Self::top(&self.nodes.borrow(), node);
        let window = window.and_then(|window| self.window(window));
        let window = window.ok_or(ActionError::Hidden)?;
        if self.focus_in(&window) == Some(node) {
            return Ok(());
        }
        let mut views = in_order(&content).into_iter();
        let is_given = views.any(|view| {
            sys::takes_focus(&view)
                && window.makeFirstResponder(Some(&view))
                && self.focus_in(&window) == Some(node)
        });
        let reason = "nothing in the NativeHost takes the focus";
        is_given.then_some(()).ok_or_else(|| failed(reason))
    }

    /// Whether something in the content of a NativeHost takes the focus.
    pub fn stops_in(&self, content: &NSView) -> bool {
        with_all_inside(content)
            .iter()
            .any(|view| sys::takes_focus(view))
    }

    /// The views that Tab goes through in a NativeHost, in their order. The links
    /// between them become those of the backend until the content goes.
    pub fn order_in(&self, node: NodeId) -> Vec<Retained<NSView>> {
        let Some(content) = self.content(node) else {
            return Vec::new();
        };
        let before = self.change_content(node, |content| std::mem::take(&mut content.order));
        restore_order(before.unwrap_or_default());
        let views = in_order(&content);
        let linked = views.iter().filter(|view| !leads_into_itself(view));
        let order = linked.map(|view| Link {
            view: Weak::new(view),
            had: next_of(view),
            given: None,
        });
        let order = order.collect();
        self.change_content(node, |content| content.order = order);
        views
    }

    /// Notes where Tab goes from the views of [`order_in`](Self::order_in), once the
    /// backend has chained them.
    pub fn note_order(&self, node: NodeId) {
        self.change_content(node, |content| {
            for link in &mut content.order {
                link.given = link.view.load().and_then(|view| next_of(&view));
            }
        });
    }
}

/// Says which view gets the focus after this one with Tab, unless this one is of
/// `NSScrollView` and leads into itself.
pub(crate) fn link(view: &NSView, next: &NSView) {
    if !leads_into_itself(view) {
        sys::chain(view, Some(next));
    }
}

/// The same for a view that others may have linked to `next` too. It goes back to who was
/// linked to it last.
pub(crate) fn link_anew(view: &NSView, next: &NSView) {
    if !leads_into_itself(view) {
        sys::chain(view, None);
        sys::chain(view, Some(next));
    }
}

/// Whether this is a view that scrolls, or the one around what is scrolled, with its
/// link to that. Such a link stays: given another one, AppKit makes a ring of these
/// views, out of which Shift and Tab do not come.
fn leads_into_itself(view: &NSView) -> bool {
    let scrolls = view.downcast_ref::<NSScrollView>().is_some()
        || view.downcast_ref::<NSClipView>().is_some();
    scrolls && sys::next_in_chain(view).is_some_and(|next| next.isDescendantOf(view))
}

fn next_of(view: &NSView) -> Option<Weak<NSView>> {
    sys::next_in_chain(view).as_deref().map(Weak::new)
}

/// Gives views back what the application had for the order of Tab, where it has not
/// made another one meanwhile.
fn restore_order(links: Vec<Link>) {
    for Link { view, had, given } in links {
        let Some(view) = view.load() else {
            continue;
        };
        let now = sys::next_in_chain(&view);
        let is_given = match (now, given.and_then(|given| given.load())) {
            (Some(now), Some(given)) => is_same(&now, &given),
            (now, given) => now.is_none() && given.is_none(),
        };
        if is_given {
            let had = had.and_then(|had| had.load());
            sys::chain(&view, had.as_deref());
        }
    }
}

/// A view and all in it, each before what is in it. What AppKit has in a text field, as while
/// the user edits it, comes and goes and is no place for Tab.
fn with_all_inside(view: &NSView) -> Vec<Retained<NSView>> {
    let mut all = Vec::new();
    let mut waiting = vec![retain(view)];
    while let Some(view) = waiting.pop() {
        if view.downcast_ref::<NSTextField>().is_none() {
            waiting.extend(view.subviews().to_vec().into_iter().rev());
        }
        all.push(view);
    }
    all
}

/// The order of Tab in a view of the application: that of the views, but what is
/// linked with `nextKeyView` stays together, in that order. The application does that,
/// and AppKit, as for a view that scrolls.
fn in_order(content: &NSView) -> Vec<Retained<NSView>> {
    let all = with_all_inside(content);
    let next_inside = |view: &NSView| {
        let next = sys::next_in_chain(view);
        next.filter(|next| !is_same(next, content) && next.isDescendantOf(content))
    };
    let led_to: HashSet<*const NSView> = all
        .iter()
        .filter_map(|view| next_inside(view))
        .map(|next| Retained::as_ptr(&next))
        .collect();
    let beginnings = all
        .iter()
        .filter(|view| !led_to.contains(&Retained::as_ptr(view)));
    let mut seen = HashSet::new();
    let mut order = Vec::with_capacity(all.len());
    // All again for the rings, which have no beginning.
    for first in beginnings.chain(&all) {
        let mut next = Some(first.clone());
        while let Some(view) = next.filter(|view| seen.insert(Retained::as_ptr(view))) {
            next = next_inside(&view);
            order.push(view);
        }
    }
    // A view that leads into itself cannot lead anywhere else, so it goes right before
    // what it leads to, also if the application has linked that from elsewhere.
    let (inward, mut order): (Vec<_>, Vec<_>) =
        order.into_iter().partition(|view| leads_into_itself(view));
    for view in inward.into_iter().rev() {
        let next = sys::next_in_chain(&view);
        let at = next.and_then(|next| order.iter().position(|other| is_same(other, &next)));
        if let Some(at) = at {
            order.insert(at, view);
        }
    }
    order
}

/// Whether a NativeHost can have a view, or why not.
fn check(view: &NSView) -> Result<(), &'static str> {
    let backends = all_backends();
    let is_content = |shared: &Rc<Shared>| {
        let host = shared.host_of(view);
        host.is_some_and(|host| shared.content(host).is_some())
    };
    if backends.iter().any(|shared| shared.node_of(view).is_some()) {
        Err("it is the control of a node")
    } else if sys::around(view).is_some()
        // The view that AppKit has around everything in a window.
        || view.window().is_some()
        || backends.iter().any(is_content)
    {
        Err("it has a parent already")
    } else {
        Ok(())
    }
}

/// The part of a frame of a view that is seen. Up to macOS 15 that of a button is
/// larger.
fn seen(view: &NSView, frame: NSSize) -> NSSize {
    let frame = NSRect::new(NSPoint::ZERO, frame);
    view.alignmentRectForFrame(frame).size
}

/// What AppKit knows of the size that a view needs, and otherwise the size that it came
/// with, in each direction.
fn natural_size(view: &NSView, came_with: NSSize) -> Size {
    let own = view.intrinsicContentSize();
    // That is the frame of the view, with what lies around the part that is seen.
    let fitting = seen(view, view.fittingSize());
    let length = |fitting: f64, own: f64, came_with: f64| {
        let known = if fitting > 0.0 { fitting } else { own };
        let length = if known > 0.0 { known } else { came_with };
        length.ceil().clamp(0.0, crate::scale::MAX_SIZE)
    };
    logical(NSSize::new(
        length(fitting.width, own.width, came_with.width),
        length(fitting.height, own.height, came_with.height),
    ))
}

/// The height that the constraints of a view give it at a width.
fn height_at(view: &NSView, width: f64) -> Option<f64> {
    let fitting = NSSize::new(width, sys::fitting_height(view, width));
    let height = seen(view, fitting).height;
    (height > 0.0).then_some(height.ceil())
}
