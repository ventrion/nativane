//! Dialogs and Messages, which are windows with an owner, in the order in which they were
//! opened, and the keys Enter and Escape of a window.
//!
//! Windows keeps a window with an owner above it, and leaves it out of the task bar.
//! All else that makes a window modal is done here, as its own dialogs do it: the
//! windows behind the front one are disabled, so that they get no input, and a click
//! on them leads to the one in front. The next one is enabled and gets the keyboard
//! *before* a Dialog goes, or Windows would take one of another application.

use nativane_core::{NodeId, WidgetKind};
use windows::Win32::Foundation::HWND;

use crate::backend::{Node, Shared, Signal};
use crate::sys::{self, Key, Taken};

/// A Dialog that is open.
#[derive(Clone, Copy)]
pub(crate) struct Opened {
    node: NodeId,
    owner: NodeId,
}

/// A Window with the Dialogs over it, in the order in which they were opened.
struct Group {
    window: NodeId,
    /// Those that are to be on the screen, and whether they are.
    shown: Vec<(NodeId, bool)>,
    /// Those that are there and are not to be.
    gone: Vec<NodeId>,
}

impl Shared {
    /// Has the window of a Dialog belong to that of its owner. It is shown by
    /// [`show_dialogs`](Self::show_dialogs).
    pub fn open(&self, node: NodeId, owner: NodeId) {
        let (Some(dialog), Some(below)) = (self.window(node), self.window(owner)) else {
            return;
        };
        sys::set_owner(dialog, below);
        // On the screen of its owner, with whose scale it is laid out.
        let place = sys::place_over(below, (0, 0));
        sys::size_window(dialog, Some(place), (0, 0));
        self.opened.borrow_mut().push(Opened { node, owner });
    }

    /// A Dialog is destroyed.
    pub fn forget_dialog(&self, node: NodeId) {
        let mut opened = self.opened.borrow_mut();
        opened.retain(|opened| opened.node != node);
    }

    /// The window of a Window or a Dialog.
    fn window(&self, node: NodeId) -> Option<HWND> {
        self.with_window(node, |window| window.handle)
    }

    /// What a Dialog or a Message is open over.
    pub fn owner_of(&self, node: NodeId) -> Option<NodeId> {
        let opened = self.opened.borrow();
        let opened = opened.iter().find(|opened| opened.node == node);
        opened.map(|opened| opened.owner)
    }

    /// Where a Dialog belongs that comes up with this size. `None` for a Window.
    pub fn place_over_owner(&self, node: NodeId, size: (i32, i32)) -> Option<(i32, i32)> {
        let owner = self.owner_of(node)?;
        Some(sys::place_over(self.window(owner)?, size))
    }

    /// The Windows that have Dialogs over them, with these.
    fn groups(&self) -> Vec<Group> {
        let (nodes, opened) = (self.nodes.borrow(), self.opened.borrow());
        let is_wanted = |node: &NodeId| nodes.get(node).is_some_and(Node::is_wanted);
        let owner = |node: &NodeId| opened.iter().find(|o| o.node == *node).map(|o| o.owner);
        let mut groups: Vec<Group> = Vec::new();
        // Each comes after its owner.
        for Opened { node, owner: below } in opened.iter() {
            let window = std::iter::successors(Some(*below), owner).last();
            let window = window.unwrap_or(*below);
            let known = groups.iter().position(|group| group.window == window);
            let index = known.unwrap_or_else(|| {
                groups.push(Group {
                    window,
                    shown: Vec::new(),
                    gone: Vec::new(),
                });
                groups.len() - 1
            });
            let group = &mut groups[index];
            let is_over_shown = match *below == window {
                true => is_wanted(below),
                false => group.shown.iter().any(|(shown, _)| shown == below),
            };
            let entry = nodes.get(node).and_then(|entry| entry.window.as_ref());
            let is_up = entry.is_some_and(|window| window.is_up);
            if is_over_shown && is_wanted(node) {
                group.shown.push((*node, is_up));
            } else if is_up {
                group.gone.push(*node);
            }
        }
        groups
    }

    /// Has the user operate a window or not. One that the application has disabled
    /// itself, as a message box does, is left alone.
    fn cover(&self, node: NodeId, is_covered: bool) {
        let state = self.with_window(node, |window| (window.handle, window.is_covered));
        let Some((handle, was_covered)) = state else {
            return;
        };
        if was_covered == is_covered || is_covered && !sys::is_enabled(handle) {
            return;
        }
        if is_covered {
            // Windows takes the focus from what is in a window that is disabled.
            self.save_focus(node, self.focus_in(node));
        }
        self.with_window(node, |window| window.is_covered = is_covered);
        sys::enable(handle, !is_covered);
        // Windows has given it the keyboard meanwhile, and does not do so again.
        if !is_covered && sys::active_window() == handle {
            self.restore_focus(node);
        }
    }

    /// Whether a window is disabled because a Dialog is in front of it.
    pub fn is_behind_dialog(&self, node: NodeId) -> bool {
        self.with_window(node, |window| window.is_covered) == Some(true)
    }

    /// Hides the Dialogs that are not to be shown any more, once the user can operate
    /// what is in front then. These windows are about to be destroyed.
    pub fn hide_dialogs(&self, destroyed: &[HWND]) {
        let groups = self.groups();
        // One that is still to come up has nobody's keyboard yet.
        let front = |group: &Group| {
            let up = group.shown.iter().rev().find(|(_, is_up)| *is_up);
            up.map_or(group.window, |(node, _)| *node)
        };
        // A Window whose last Dialog goes has none any more.
        let is_behind = |node| {
            let is_in = |group: &&Group| {
                group.window == node || group.shown.iter().any(|(shown, _)| *shown == node)
            };
            groups
                .iter()
                .find(is_in)
                .is_some_and(|group| front(group) != node)
        };
        for (node, _) in self.windows() {
            if !is_behind(node) {
                self.cover(node, false);
            }
        }
        let active = sys::active_window();
        let gone: Vec<HWND> = {
            let gone = groups.iter().flat_map(|group| group.gone.iter().rev());
            gone.filter_map(|node| self.window(*node)).collect()
        };
        if gone.contains(&active) || destroyed.contains(&active) {
            // The Window that it was over, directly or not. An active Window that
            // goes is its own.
            let window = sys::root_owner(active);
            let node = self
                .node_of(window)
                .filter(|_| !destroyed.contains(&window));
            let group = groups.iter().find(|group| Some(group.window) == node);
            // One that is off the screen with its minimized owner must not get the
            // keyboard: Enter would press a button that nobody sees.
            let next = group.map(front);
            let next = next.filter(|next| self.window(*next).is_some_and(sys::is_visible));
            let next = next.or(node);
            if let Some(next) = next.and_then(|next| self.window(next)) {
                sys::activate(next);
            }
        }
        for group in &groups {
            for node in group.gone.iter().rev() {
                self.with_window(*node, |window| window.is_up = false);
                if let Some(handle) = self.window(*node) {
                    self.close_lists_in(*node);
                    sys::show(handle, false, false);
                }
            }
        }
    }

    /// A window has got the keyboard. If a Dialog is in front of it, it is covered,
    /// and that one gets the keyboard: something else has enabled it meanwhile, as a
    /// message box does with its owner, or it is back with its minimized owner.
    pub fn cover_again(&self) {
        for group in self.groups() {
            let Some(&(front, true)) = group.shown.last() else {
                continue;
            };
            let front_window = self.window(front);
            let Some(front_window) = front_window.filter(|window| sys::is_visible(*window)) else {
                continue;
            };
            let shown = group.shown.iter().map(|(node, _)| *node);
            let behind = shown.chain([group.window]).filter(|node| *node != front);
            for node in behind {
                self.cover(node, true);
                if self.window(node) == Some(sys::active_window()) {
                    sys::activate(front_window);
                }
            }
        }
    }

    /// Shows the Dialogs that are to be, each behind the later ones, and has the user
    /// operate only the last.
    pub fn show_dialogs(&self) {
        for group in self.groups() {
            let Some(&(front, is_front_up)) = group.shown.last() else {
                continue;
            };
            if group.shown.iter().all(|(_, is_up)| *is_up) {
                continue;
            }
            let behind = || {
                let dialogs = group.shown.iter().rev().skip(1).map(|(node, _)| *node);
                dialogs.chain([group.window])
            };
            // What the user has begun there does not go on.
            for node in behind() {
                self.close_lists_in(node);
                if let Some(handle) = self.window(node) {
                    sys::end_drag_in(handle);
                    sys::close_menu_in(handle);
                }
            }
            for (node, _) in group.shown.iter().filter(|(_, is_up)| !is_up) {
                let first = self.first_focus(*node);
                self.save_focus(*node, first);
                self.place_message(*node);
                self.with_window(*node, |window| window.is_up = true);
                if *node != front
                    && let Some(handle) = self.window(*node)
                {
                    sys::show_behind(handle);
                }
            }
            self.cover(front, false);
            if !is_front_up && let Some(handle) = self.window(front) {
                sys::show(handle, true, false);
            }
            let mut above = self.window(front);
            for node in behind() {
                self.cover(node, true);
                let handle = self.window(node);
                if node != group.window
                    && let (Some(handle), Some(above)) = (handle, above)
                {
                    sys::place_behind(handle, above);
                }
                above = handle;
            }
        }
    }

    /// What gets the focus when a Dialog comes up.
    fn first_focus(&self, dialog: NodeId) -> Option<HWND> {
        if let Some(button) = self.confirm_button(dialog) {
            return Some(button);
        }
        let (first, control) = self.first_in_order(dialog)?;
        let target = self.sink.initial_focus(first);
        if target == first {
            self.settle_caret(first, control);
            return Some(control);
        }
        let control = self.control(target)?.handle;
        match self.kind_of(control) {
            Some(WidgetKind::RadioGroup) => sys::radio_target(control),
            _ => Some(control),
        }
    }

    /// The first node below one that takes the focus, in the order of Tab, and which
    /// window of it.
    fn first_in_order(&self, node: NodeId) -> Option<(NodeId, HWND)> {
        let (kind, control, children) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node)?;
            let is_reachable = entry.visible && entry.is_enabled();
            if !is_reachable && !entry.kind.is_window() {
                return None;
            }
            let control = entry.control.as_ref().map(|control| control.handle);
            (entry.kind, control, entry.children.clone())
        };
        if kind == WidgetKind::NativeHost {
            let content = self.content(node)?;
            return sys::first_tab_stop(content).map(|target| (node, target));
        }
        if kind == WidgetKind::RadioGroup {
            // Not one without options.
            return sys::radio_target(control?).map(|target| (node, target));
        }
        if kind == WidgetKind::Tabs {
            // Not those without a page.
            let nodes = self.nodes.borrow();
            nodes.get(&node)?.pages.shown?;
        }
        if kind.is_focusable() {
            return Some((node, control?));
        }
        let mut children = children.into_iter();
        children.find_map(|child| self.first_in_order(child))
    }

    // -------------------------------------------------------- the keys -----

    /// Enter and Escape, where the control with the focus does not take them. Returns
    /// whether that was all.
    pub fn is_key_handled(&self, message: &Taken, target: HWND, window: HWND) -> bool {
        let Some((key, is_first)) = message.key() else {
            return false;
        };
        let Some(root) = self.node_of(window) else {
            return false;
        };
        let holder = sys::find_above(target, |handle| {
            Some((self.node_of(handle)?, self.kind_of(handle)?))
        });
        let (node, holder) = holder.unzip();
        // As a Button does, and the core decides about the others.
        if holder == Some(WidgetKind::Message) && key == Key::Enter {
            let is_button = self.answer_of(root, target).is_some();
            if is_first && is_button {
                sys::click(target);
            } else if is_first && !sys::is_modified() {
                self.signal(root, Signal::Enter);
            }
            return true;
        }
        // A Button with the focus presses itself, but not with a key that is still
        // held from before: that may have been meant for another window.
        if key == Key::Enter && holder == Some(WidgetKind::Button) {
            if is_first {
                sys::click(target);
            }
            return true;
        }
        if sys::is_modified() {
            return false;
        }
        // The core knows whether the Table has a use for it.
        if let Some(table) = node.filter(|_| holder == Some(WidgetKind::Table))
            && key == Key::Enter
        {
            if is_first {
                self.signal(table, Signal::Enter);
            }
            return true;
        }
        if holder != Some(WidgetKind::Message) && message.is_wanted_by(target) {
            return false;
        }
        let signal = match (key, self.kind_of(window)) {
            // Whatever is in a NativeHost keeps it.
            (Key::Enter, _) if holder == Some(WidgetKind::NativeHost) => return false,
            (Key::Enter, _) => Signal::Enter,
            (Key::Escape, Some(WidgetKind::Dialog | WidgetKind::Message)) => Signal::Close,
            (Key::Escape, _) => return false,
        };
        if is_first {
            self.signal(root, signal);
        }
        true
    }

    /// Whether a Button is marked as the one that Enter presses: the primary ones, and
    /// the one with the focus.
    pub fn mark_button(&self, node: NodeId, button: HWND, has_focus: bool) {
        let look = self.control(node).map(|control| control.look);
        let is_primary = look.is_some_and(|look| look.is_primary);
        sys::mark_as_default(button, has_focus || is_primary);
    }
}
