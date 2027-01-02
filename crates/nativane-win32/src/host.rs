//! The windows of the application in NativeHosts.
//!
//! The control of a NativeHost is a window of the backend, and what the application
//! gives is a child of that. As long as there is no such control, the content stays
//! where it was, in no window. Moving it calls code of the application, which may
//! attach something else meanwhile. So the state is changed first, what is moved is
//! looked at again afterwards, and nothing is borrowed.

use std::rc::Rc;

use nativane_core::{ActionError, Application, Capability, NodeId, Size, UsageError};
use windows::Win32::Foundation::HWND;

use crate::backend::{Shared, all_backends};
use crate::event_loop::FLUSH;
use crate::scale::{MAX_SIZE, Scale};
use crate::sys::{self, Area, Message};

/// A window of the application.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Content {
    window: HWND,
    /// What it is in: the control of the host, or nothing yet. If that is no longer
    /// so, the application has taken it away.
    inside: HWND,
    /// Its natural size, in logical pixels.
    size: Size,
    /// Whether it has the font of the backend, as it had none.
    has_our_font: bool,
}

/// What the content of a NativeHost is told by Windows.
pub(crate) fn handle(window: HWND, message: Message) -> Option<isize> {
    let backends = all_backends();
    let find = |shared: &Rc<Shared>| Some((Rc::clone(shared), shared.host_of(window)?));
    let (shared, node) = backends.iter().find_map(find)?;
    match message {
        // The backend gives it the frame of the node. If anybody else asks for a
        // size, that is the natural one from now on.
        Message::Placing(place) if !shared.is_placing.get() => {
            if shared.content(node) != Some(window) {
                shared.content_changed(node);
            } else if let Some(size) = sys::keep_place(place) {
                shared.set_natural_size(node, window, size);
            }
            None
        }
        Message::Gone => {
            shared.contents.borrow_mut().remove(&node);
            shared.content_changed(node);
            None
        }
        _ => None,
    }
}

/// See [`attach`](crate::attach).
pub(crate) fn attach(app: &Application, node: NodeId, window: HWND) -> Result<(), UsageError> {
    find(app)?.attach(node, window)
}

/// See [`detach`](crate::detach).
pub(crate) fn detach(app: &Application, node: NodeId) -> Result<Option<HWND>, UsageError> {
    find(app)?.detach(node)
}

/// The backend of an application, if it is this one and not another.
pub(crate) fn find(app: &Application) -> Result<Rc<Shared>, UsageError> {
    let mut all = all_backends().into_iter();
    all.find(|shared| shared.sink.belongs_to(app))
        .ok_or_else(|| {
            if app.backend_info().name == crate::backend::NAME {
                UsageError::ApplicationGone
            } else {
                UsageError::MissingCapability(Capability::NativeHost)
            }
        })
}

impl Shared {
    fn attach(&self, node: NodeId, window: HWND) -> Result<(), UsageError> {
        self.sink.check_host(node)?;
        self.release_destroyed();
        if self.content(node) == Some(window) {
            return Ok(());
        }
        check(window).map_err(UsageError::InvalidContent)?;
        self.release(node);
        if self.content(node).is_some() {
            // Code that ran as the last one went has attached another.
            return Ok(());
        }
        let place = sys::place_on_screen(window);
        let content = Content {
            window,
            inside: sys::parent(window),
            size: logical(window, (place.width, place.height)),
            has_our_font: false,
        };
        self.contents.borrow_mut().insert(node, content);
        sys::follow_content(window);
        self.settle(node);
        self.content_changed(node);
        Ok(())
    }

    /// Lets the content of the hosts go that are destroyed, also before the turn
    /// that tells of it. One that was destroyed before its first turn the core
    /// never mentions.
    pub fn release_destroyed(&self) {
        let hosts: Vec<NodeId> = self.contents.borrow().keys().copied().collect();
        let destroyed = hosts
            .into_iter()
            .filter(|host| self.sink.check_host(*host).is_err());
        destroyed.for_each(|host| self.release(host));
    }

    fn detach(&self, node: NodeId) -> Result<Option<HWND>, UsageError> {
        self.sink.check_host(node)?;
        let content = self.content(node);
        self.release(node);
        self.content_changed(node);
        Ok(content)
    }

    /// What the application wants in a NativeHost. Windows is asked every time
    /// where it is, as the application can take it away itself.
    pub fn content(&self, node: NodeId) -> Option<HWND> {
        let content = self.contents.borrow().get(&node).copied()?;
        let is_there = self.is_placing.get() || sys::parent(content.window) == content.inside;
        if is_there {
            return Some(content.window);
        }
        self.contents.borrow_mut().remove(&node);
        sys::leave_content(content.window);
        if content.has_our_font {
            sys::take_font(content.window);
        }
        None
    }

    fn host_of(&self, window: HWND) -> Option<NodeId> {
        let contents = self.contents.borrow();
        let mut contents = contents.iter();
        let found = contents.find(|(_, content)| content.window == window);
        found.map(|(node, _)| *node)
    }

    /// Whether anything of the application is in a window.
    pub fn has_content(&self, window: NodeId) -> bool {
        let hosts: Vec<NodeId> = self.contents.borrow().keys().copied().collect();
        hosts.into_iter().any(|host| {
            let top = Shared::top(&self.nodes.borrow(), host);
            top == Some(window) && self.content(host).is_some_and(sys::is_visible)
        })
    }

    /// Puts the content of a NativeHost into its control, if there is one, and
    /// gives it the size and the font that belong there.
    pub fn settle(&self, node: NodeId) {
        let (Some(host), Some(window)) = (self.control(node), self.content(node)) else {
            return;
        };
        let is_new = self.change_content(node, |content| {
            std::mem::replace(&mut content.inside, host.handle) != host.handle
        });
        let mut has_ours = false;
        self.placing(|| {
            if is_new == Some(true) {
                sys::move_into(window, host.handle);
            }
            let is_free = is_new == Some(true) && !sys::has_font(window);
            let state = self.change_content(node, |content| {
                content.has_our_font |= is_free;
                content.has_our_font
            });
            has_ours = state == Some(true);
            if has_ours {
                self.fonts(host.dpi).font.give_to(window);
            }
            let place = Area {
                x: 0,
                y: 0,
                ..host.place
            };
            sys::fill(window, place);
        });
        // Code that ran meanwhile may have detached it, or given it to another host.
        if self.host_of(window).is_none() && sys::parent(window) == host.handle {
            self.take_out(window, has_ours);
        }
    }

    /// The same for all, as the font has changed.
    pub fn settle_all(&self) {
        let hosts: Vec<NodeId> = self.contents.borrow().keys().copied().collect();
        hosts.into_iter().for_each(|host| self.settle(host));
    }

    /// Lets the content of a NativeHost go, if there is any.
    pub fn release(&self, node: NodeId) {
        let window = self.content(node);
        let content = self.contents.borrow_mut().remove(&node);
        if let (Some(window), Some(content)) = (window, content) {
            self.take_out(window, content.has_our_font);
        }
    }

    /// The same for all, as the application ends.
    pub fn release_all(&self) {
        let hosts: Vec<NodeId> = self.contents.borrow().keys().copied().collect();
        hosts.into_iter().for_each(|host| self.release(host));
    }

    /// The same for all in a window, which goes.
    pub fn release_in(&self, window: NodeId) {
        let hosts: Vec<NodeId> = self.contents.borrow().keys().copied().collect();
        let is_in = |host: &NodeId| Shared::top(&self.nodes.borrow(), *host) == Some(window);
        let hosts: Vec<NodeId> = hosts.into_iter().filter(is_in).collect();
        hosts.into_iter().for_each(|host| self.release(host));
    }

    /// Takes a window out of the control that it is in, so that it is as it came:
    /// in no window. The focus goes to nobody.
    fn take_out(&self, window: HWND, has_our_font: bool) {
        let host = sys::find_above(window, |handle| self.node_of(handle));
        sys::leave_content(window);
        for (node, handle) in self.windows() {
            if self
                .focus_in(node)
                .is_some_and(|focus| sys::contains(window, focus))
            {
                self.save_focus(node, None);
                if sys::has_keyboard(handle) {
                    sys::set_focus(handle);
                }
                host.into_iter().for_each(|host| self.sink.focus_lost(host));
            }
        }
        self.placing(|| {
            sys::take_out(window);
            if has_our_font {
                sys::take_font(window);
            }
        });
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

    /// The natural size of a NativeHost, in logical pixels.
    pub fn natural_size(&self, node: NodeId) -> Size {
        let content = self.content(node);
        let size = content.and_then(|_| Some(self.contents.borrow().get(&node)?.size));
        size.unwrap_or_default()
    }

    fn set_natural_size(&self, node: NodeId, window: HWND, size: (i32, i32)) {
        let size = logical(window, size);
        let old = self.change_content(node, |content| std::mem::replace(&mut content.size, size));
        if old != Some(size) {
            self.content_changed(node);
        }
    }

    /// The layout has to follow the content of a NativeHost.
    fn content_changed(&self, node: NodeId) {
        if self.busy.get() == 0 {
            self.sink.invalidate_measurement(node);
        } else {
            // Not in the turn under way: content that asks for another size
            // whenever it gets one would keep the turn from ending.
            self.resized.borrow_mut().insert(node);
            sys::post(self.hub, FLUSH);
        }
    }

    // ------------------------------------------------ the focus, etc. -----

    /// Gives the focus to the content of a NativeHost, or, if that takes none, to
    /// the first window in it that does. If it is in there already, it stays.
    pub fn focus_host(&self, node: NodeId, host: HWND) -> Result<(), ActionError> {
        let failed = |reason: &str| ActionError::Failed(reason.into());
        let content = self.content(node);
        let content = content.ok_or_else(|| failed("the NativeHost is empty"))?;
        let window = Shared::top(&self.nodes.borrow(), node).ok_or(ActionError::Hidden)?;
        let focus = self.focus_in(window);
        if focus.is_some_and(|focus| sys::contains(host, focus)) {
            return Ok(());
        }
        let target = sys::first_tab_stop(content);
        let target = target.ok_or_else(|| failed("nothing in the NativeHost takes the focus"))?;
        self.give_focus(node, target)
    }

    /// What the control of a NativeHost is told by Windows.
    pub fn handle_in_host(&self, host: HWND, message: Message) -> Option<isize> {
        match message {
            Message::Erase(context) => {
                let (width, height) = sys::client_size(host);
                let all = Area {
                    width,
                    height,
                    ..Area::default()
                };
                self.theme_at(host).erase(context, all);
                Some(1)
            }
            Message::Colors(context, control) => {
                let theme = self.theme_at(host);
                match sys::class_name(control).as_str() {
                    "Edit" => theme.color_input(context, sys::is_enabled(control)),
                    _ => Some(theme.color(context)),
                }
            }
            // Windows gives it the focus of a content that is hidden. It belongs to
            // nobody then.
            Message::Focused => {
                sys::set_focus(self.window_of(host));
                Some(0)
            }
            // Else Windows destroys it, and what is in it with it. A text field
            // with more lines asks for this on Escape.
            Message::CloseRequested => Some(0),
            _ => None,
        }
    }
}

fn logical(window: HWND, (width, height): (i32, i32)) -> Size {
    let scale = Scale::of(sys::dpi(window));
    let length = |pixels: i32| scale.logical(pixels.clamp(0, MAX_SIZE));
    Size {
        width: length(width),
        height: length(height),
    }
}

/// Whether a NativeHost can have a window, or why not.
fn check(window: HWND) -> Result<(), &'static str> {
    let backends = all_backends();
    let is_control = |shared: &Rc<Shared>| shared.node_of(window).is_some();
    let is_content = |shared: &Rc<Shared>| {
        let host = shared.host_of(window);
        host.is_some_and(|host| shared.content(host).is_some())
    };
    if !sys::is_own_window(window) {
        Err("it is no window of this thread, or none any more")
    } else if backends.iter().any(is_control) {
        Err("it is the control of a node")
    } else if !sys::is_child(window) {
        Err("it is a window of its own, without the style WS_CHILD")
    } else if !sys::is_in_no_window(window) || backends.iter().any(is_content) {
        Err("it has a parent already")
    } else {
        Ok(())
    }
}
