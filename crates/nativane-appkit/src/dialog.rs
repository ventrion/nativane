//! Dialogs and Messages, which are sheets, in the order in which they were opened, and
//! the keys Return and Escape of a window.
//!
//! AppKit shows one sheet of a window at a time, and has another one wait until that is
//! gone. One that is opened later is to be in front, whichever window it is over.
//! So each is the sheet of the one before it, and the first that of the Window; when one
//! goes or comes back, those over it are put up again after it. Each step of a sheet on
//! the screen blocks until it has slid into its place or away, and nothing says
//! otherwise, so there are as few of them as can be: a window that is ordered out keeps
//! its sheets, except panels, which take no change, and one that is over a sheet that is
//! gone is off the screen and goes at once.

use std::collections::HashMap;

use nativane_core::{NodeId, WidgetKind};
use objc2::rc::Retained;
use objc2_app_kit::{NSButton, NSEvent, NSWindow};

use crate::backend::{Node, Shared, Signal};
use crate::controls::Native;
use crate::presence;
use crate::sys::{self, Key};

/// A Dialog or a Message that is open.
#[derive(Clone, Copy)]
pub(crate) struct Opened {
    pub node: NodeId,
    pub owner: NodeId,
}

/// The sheets of a Window, each that of the one before it.
pub(crate) struct Sheets {
    window: NodeId,
    native: Retained<NSWindow>,
    up: Vec<(NodeId, Retained<NSWindow>)>,
    /// Whether the first one waits until another sheet of a window of a program is gone.
    waits: bool,
}

impl Shared {
    /// The Dialogs and Messages over a Window that are to be shown while that is, in their order.
    fn wanted_over(&self, window: NodeId) -> Vec<NodeId> {
        let (nodes, opened) = (self.nodes.borrow(), self.opened.borrow());
        let is_wanted = |node: &NodeId| nodes.get(node).is_some_and(Node::is_wanted);
        let mut shown = Vec::new();
        // Each comes after its owner.
        for Opened { node, owner } in opened.iter() {
            let is_over_shown = *owner == window || shown.contains(owner);
            if is_over_shown && is_wanted(node) {
                shown.push(*node);
            }
        }
        shown
    }

    /// Takes the sheets down that are not to be there, or that are to be over another
    /// one. Before their windows are destroyed.
    pub fn take_sheets_down(&self) {
        let mut all = self.sheets.take();
        for sheets in &mut all {
            let wanted = self.wanted_over(sheets.window);
            let same = sheets.up.iter().zip(&wanted);
            let mut kept = same.take_while(|((up, _), wanted)| up == *wanted).count();
            // Hidden means closed: a panel does not stay with a window that is not to be
            // seen, as it cannot take what changes meanwhile.
            let is_hidden = self.with_node(sheets.window, |entry| entry.is_wanted()) != Some(true);
            if self.is_embedded(sheets.window) {
                // Sheets are over all of the window around, so they go with the Window, also
                // where that is moved or on a page that is not shown.
                let ground = self.window(sheets.window);
                let is_there =
                    ground.as_ref() == Some(&sheets.native) && self.is_place_shown(sheets.window);
                if is_hidden || !is_there {
                    kept = 0;
                }
            } else if is_hidden {
                // Those of Dialogs and Messages have a window of their own.
                let mut up = sheets.up.iter().take(kept);
                let panel = up.position(|(node, _)| self.window(*node).is_none());
                kept = panel.unwrap_or(kept);
            }
            // The lowest first: those over it are off the screen with it, and then go
            // without a slide. AppKit does not say any more what such a one was over, so
            // ask before: else it would come back when that window is shown again.
            let gone = sheets.up.split_off(kept).into_iter();
            let gone = gone.map(|(node, sheet)| (node, sheet.sheetParent(), sheet));
            for (node, over, sheet) in gone.collect::<Vec<_>>() {
                self.close_menus_in(node);
                self.forget_panel(node);
                sys::end_sheet(&sheet, over.as_deref());
                if !wanted.contains(&node) {
                    self.with_window(node, |window| window.is_up = false);
                }
            }
            if sheets.up.is_empty() {
                presence::sheets_gone(&sheets.native);
            }
        }
        all.retain(|sheets| !sheets.up.is_empty());
        self.sheets.replace(all);
    }

    /// Puts the sheets up that are to be there and are not.
    pub fn put_sheets_up(&self) {
        for (window, native) in self.windows() {
            let kind = self.with_node(window, |entry| entry.kind);
            let is_wanted = self.with_node(window, |entry| entry.is_wanted());
            // What is over a window that is hidden comes up with it.
            let is_there = self.is_place_shown(window);
            if kind != Some(WidgetKind::Window) || is_wanted != Some(true) || !is_there {
                continue;
            }
            let wanted = self.wanted_over(window);
            let mut all = self.sheets.take();
            let index = all.iter().position(|sheets| sheets.window == window);
            let mut sheets = match index {
                Some(index) => all.swap_remove(index),
                None => Sheets {
                    window,
                    native,
                    up: Vec::new(),
                    waits: false,
                },
            };
            if let Some((_, first)) = sheets.up.first() {
                sheets.waits &= !first.isVisible();
            }
            self.sheets.replace(all);
            for node in wanted.into_iter().skip(sheets.up.len()) {
                if sheets.waits {
                    // One over that would bring it to the screen.
                    break;
                }
                // Another one there is of the program, or of another embedded Window.
                let has_other = sheets.up.is_empty() && sheets.native.attachedSheet().is_some();
                sheets.waits = has_other && self.is_embedded(window);
                let (below, over) = match sheets.up.last() {
                    Some((node, over)) => (*node, over.clone()),
                    None => (window, sheets.native.clone()),
                };
                self.close_menus_in(below);
                let Some(sheet) = self.window(node) else {
                    let panel = self.show_panel(node, &sheets.native, &over);
                    sheets.up.extend(panel.map(|panel| (node, panel)));
                    continue;
                };
                let is_new = self.with_window(node, |window| {
                    window.was_shown = true;
                    !std::mem::replace(&mut window.is_up, true)
                });
                if is_new == Some(true) {
                    self.give_first_focus(node, &sheet);
                }
                presence::show_sheet(&sheets.native, || {
                    over.beginSheet_completionHandler(&sheet, None);
                });
                self.color_buttons(node);
                sheets.up.push((node, sheet));
                // AppKit may not give it the size that was asked for.
                self.sized(node);
            }
            if !sheets.up.is_empty() {
                self.sheets.borrow_mut().push(sheets);
            }
        }
    }

    /// Gives the primary Buttons in the sheets of a Window that is shown again their
    /// colour.
    pub fn color_sheets(&self, window: NodeId) {
        let sheets = self.sheets.borrow();
        let found = sheets.iter().find(|sheets| sheets.window == window);
        let up: Vec<NodeId> = found.map_or_else(Vec::new, |sheets| {
            sheets.up.iter().map(|(node, _)| *node).collect()
        });
        drop(sheets);
        up.into_iter().for_each(|node| self.color_buttons(node));
    }

    /// Whether a Window or Dialog is there for the user, also behind something else.
    pub fn is_shown(&self, nodes: &HashMap<NodeId, Node>, root: NodeId) -> bool {
        let is_shown = nodes.get(&root).is_some_and(Node::is_shown);
        let sheets = self.sheets.borrow();
        let is_in = |sheets: &&Sheets| sheets.up.iter().any(|(up, _)| *up == root);
        let below = sheets.iter().find(is_in).map(|sheets| sheets.window);
        // One that has gone with the place of its Window comes back, but is not there.
        let is_away = below.is_none() && self.is_embedded(self.ground_of(root)) && {
            let kind = nodes.get(&root).map(|entry| entry.kind);
            kind.is_some_and(WidgetKind::is_owned)
        };
        let waits = sheets.iter().any(|s| s.waits && Some(s.window) == below);
        let ground = below.unwrap_or(root);
        is_shown
            && !waits
            && !is_away
            && self.is_place_shown(ground)
            && nodes.get(&ground).is_some_and(Node::is_wanted)
    }

    /// The Window that a Dialog was opened over, below all others, also while it is not on the
    /// screen.
    pub fn ground_of(&self, root: NodeId) -> NodeId {
        let opened = self.opened.borrow();
        let owner = |node: &NodeId| {
            let found = opened.iter().find(|opened| opened.node == *node);
            found.map(|opened| opened.owner)
        };
        std::iter::successors(Some(root), owner)
            .last()
            .unwrap_or(root)
    }

    pub fn has_sheets(&self, window: NodeId) -> bool {
        let sheets = self.sheets.borrow();
        sheets.iter().any(|s| s.window == window && !s.waits)
    }

    /// Whether what a Dialog has waited for is gone.
    pub fn has_sheet_that_waits(&self, window: NodeId) -> bool {
        let sheets = self.sheets.borrow();
        let found = sheets.iter().find(|s| s.window == window && s.waits);
        found.is_some_and(|s| s.up.first().is_some_and(|(_, first)| first.isVisible()))
    }

    /// The Window whose Menus the bar shows while this one, or a Dialog over it, has the
    /// keyboard.
    pub fn window_below(&self, root: NodeId) -> NodeId {
        let sheets = self.sheets.borrow();
        let mut all = sheets.iter();
        let found = all.find(|sheets| sheets.up.iter().any(|(up, _)| *up == root));
        found.map_or(root, |sheets| sheets.window)
    }

    /// Whether a Dialog is in front of a window.
    pub fn is_covered(&self, root: NodeId) -> bool {
        if self.is_embedded(root) {
            // Every sheet is over all of the window around.
            let window = self.window(root);
            return window.is_some_and(|window| window.attachedSheet().is_some());
        }
        self.sheets.borrow().iter().any(|sheets| {
            let is_in = sheets.window == root || sheets.up.iter().any(|(up, _)| *up == root);
            is_in && sheets.up.last().is_some_and(|(front, _)| *front != root)
        })
    }

    /// Gives the focus in a Dialog that comes up to what Tab reaches first, which is no
    /// Button without the setting for it.
    pub fn give_first_focus(&self, dialog: NodeId, native: &NSWindow) {
        native.makeFirstResponder(None);
        if let Some(question) = self.question(dialog) {
            native.makeFirstResponder(question.first().as_ref().map(|view| &***view));
            return;
        }
        let Some(first) = self.first_in_order(dialog) else {
            return;
        };
        let target = self.sink.initial_focus(first);
        // A NativeHost has it already.
        if target == first && self.focus_in(native) == Some(first) {
            return;
        }
        if let Some(control) = self.native(target) {
            native.makeFirstResponder(Some(&control.keyed()));
        }
    }

    fn first_in_order(&self, node: NodeId) -> Option<NodeId> {
        let (kind, is_reachable, children, view) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node)?;
            let view = entry.control.as_ref();
            let view = view.map(|control| control.native.keyed());
            let is_reachable = entry.kind.is_window() || entry.visible && entry.is_enabled();
            (entry.kind, is_reachable, entry.children.clone(), view)
        };
        if !is_reachable {
            return None;
        }
        if kind == WidgetKind::NativeHost {
            return self.focus_host(node).is_ok().then_some(node);
        }
        if kind == WidgetKind::Tabs {
            // Else to what is on the page.
            if self.page_shown(node).is_some() && view.is_some_and(|view| view.canBecomeKeyView()) {
                return Some(node);
            }
        } else if kind.is_focusable() {
            return view?.canBecomeKeyView().then_some(node);
        }
        let hidden = |child: &NodeId| self.is_hidden_page(*child);
        let mut children = children.into_iter().filter(|child| !hidden(child));
        children.find_map(|child| self.first_in_order(child))
    }

    // ----------------------------------------------- fast clicks -----

    /// Remembers the window in which a row of clicks begins. After a key the next click
    /// is a first one, whatever macOS counts.
    pub fn note_click(&self, window: &NSWindow, event: &NSEvent) {
        if sys::repeats(event).is_some() {
            self.first_click.set(None);
        }
        let Some(count) = sys::clicks(event) else {
            return;
        };
        if count < 2 || self.first_click.get().is_none() {
            self.first_click.set(Some(sys::number(window)));
        }
    }

    /// Whether a click is the second or a later one of a row that has begun in another
    /// window. That on a Button there is not meant for it: the user may not have seen
    /// it yet.
    pub fn is_astray(&self, window: &NSWindow, event: &NSEvent) -> bool {
        let is_later = sys::clicks(event).is_some_and(|count| count > 1);
        let first = self.first_click.get();
        is_later && first.is_some_and(|first| first != sys::number(window))
    }

    // -------------------------------------------------------- the keys -----

    /// A key on its way to what has the focus in the window of a root. Returns whether that is
    /// not to get it.
    pub fn is_key_taken(&self, root: NodeId, window: &NSWindow, event: &NSEvent) -> bool {
        if let Some(repeats) = sys::repeats(event) {
            self.is_key_held.set(repeats);
        }
        let Some(key) = Key::of(event) else {
            return false;
        };
        let focus = self.focus_in(window);
        let kind = focus.and_then(|focus| self.with_node(focus, |entry| entry.kind));
        let is_first = !self.is_key_held.get();
        // One in a Message is no node.
        let button = match focus.and_then(|focus| self.native(focus)) {
            Some(Native::Button(button)) => Some(button),
            Some(_) => None,
            None => self.button_in_message(root, window),
        };
        match (key, kind) {
            // A text field and an input method see them first, see `is_command_taken`.
            // What is in a NativeHost keeps them.
            (_, Some(WidgetKind::TextInput | WidgetKind::TextArea | WidgetKind::NativeHost)) => {
                false
            }
            // It presses itself, once for a key that is held down.
            (Key::Return, _) if button.is_some() => {
                if is_first && let Some(button) = button {
                    sys::click(&button);
                }
                true
            }
            (Key::Space, _) if button.is_some() => !is_first,
            // The button of an option chooses it, once for a key that is held down.
            (Key::Space, Some(WidgetKind::RadioGroup)) => !is_first,
            // The page of the tab with the focus is shown already.
            (Key::Space, Some(WidgetKind::Tabs)) => true,
            (Key::Space, _) => false,
            (Key::Upright(forward) | Key::Sideways(forward), Some(WidgetKind::RadioGroup)) => {
                focus.is_some_and(|focus| self.step_radio(window, focus, forward))
            }
            // The segments would only pass on which one of them Space chooses.
            (Key::Sideways(_) | Key::Edge(_), Some(WidgetKind::Tabs)) => {
                focus.is_some_and(|focus| self.step_page(focus, key))
            }
            (Key::Upright(_) | Key::Sideways(_) | Key::Edge(_), _) => false,
            // For a Table the core knows whether it has a use for it.
            (Key::Return, _) => {
                if is_first {
                    let table = focus.filter(|_| kind == Some(WidgetKind::Table));
                    self.signal(table.unwrap_or(root), Signal::Enter);
                }
                true
            }
            (Key::Escape, _) => self.is_cancelled(root),
        }
    }

    /// The button of a Message that has the focus.
    fn button_in_message(&self, root: NodeId, window: &NSWindow) -> Option<Retained<NSButton>> {
        let question = self.question(root)?;
        let button = window.firstResponder()?.downcast::<NSButton>().ok()?;
        question.answer_of(&button).map(|_| button)
    }

    /// Escape in a window, which nothing in it has taken. Only a Dialog and a Message
    /// have a use for it.
    fn is_cancelled(&self, root: NodeId) -> bool {
        let is_sheet = self.with_node(root, |entry| entry.kind.is_owned()) == Some(true);
        if is_sheet && !self.is_key_held.get() {
            self.signal(root, Signal::Close);
        }
        is_sheet
    }

    /// The same for a window.
    pub fn is_escape_taken(&self, window: &NSWindow) -> bool {
        let root = self.node_of(window);
        root.is_some_and(|root| self.is_cancelled(root))
    }

    /// What a text field makes of a key that is no text. Returns whether AppKit is to
    /// do nothing for it.
    pub fn is_command_taken(&self, node: NodeId, command: sys::Command) -> bool {
        match command {
            // AppKit would end the edit, and select the text.
            sys::Command::Return => {
                if !self.is_key_held.get() {
                    self.signal(node, Signal::Submit);
                }
                true
            }
            sys::Command::Escape => {
                let root = Self::top(&self.nodes.borrow(), node);
                root.is_some_and(|root| self.is_cancelled(root))
            }
        }
    }
}
