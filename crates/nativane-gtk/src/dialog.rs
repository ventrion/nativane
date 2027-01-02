//! Dialogs and Messages, which are modal windows over their owners, in the order
//! in which they were opened, and the keys Enter and Escape of a window.
//!
//! GTK has no order of its own for this: the modal window that was mapped last
//! gets the input of its window group. So each Window has a group with its
//! Dialogs, which leaves other Windows alone, and a Dialog that is shown again
//! behind later ones has these raised after it. The window around an embedded
//! Window is the application's own and usually has none, so it is [lent
//! one](group_of) while something is over it.
//!
//! A dialog for files that a portal shows is no window of GTK, and what GTK does
//! instead reaches only the windows without a group, which are none of ours. So
//! the backend itself keeps the pointer and the keys from what is covered,
//! whatever is in front of it.

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;

use gtk4::prelude::*;
use gtk4::{gdk, glib};
use nativane_core::{ActionError, Answer, NodeId, WidgetKind};

use crate::backend::{self, Shared, Signal};
use crate::host::Host;
use crate::list;
use crate::radio::RadioGroup;
use crate::select::Select;
use crate::text_area::TextArea;
use crate::toggle::Toggle;

/// A window with the group that it was lent.
type Lent = (glib::WeakRef<gtk4::Window>, gtk4::WindowGroup);

thread_local! {
    /// The windows that have a group from [`group_of`], with it. Of all applications of
    /// the thread, as two may have something over one window. Never torn down, see
    /// `BACKENDS`.
    static LENT: ManuallyDrop<RefCell<Vec<Lent>>> = ManuallyDrop::new(RefCell::default());
}

/// The group of a window that something is over. Without one, GTK would keep the user from
/// all windows without a group, and so it gets one until [`release_groups`].
pub(crate) fn group_of(window: &gtk4::Window) -> gtk4::WindowGroup {
    if !window.has_group() {
        let group = gtk4::WindowGroup::new();
        keeping_grab(window, || group.add_window(window));
        LENT.with(|lent| lent.borrow_mut().push((window.downgrade(), group)));
    }
    window.group()
}

/// Changes the group or the transient parent of a window. A window that is modal and shown
/// has the grab of its group, which GTK takes away then, or leaves in the old group.
pub(crate) fn keeping_grab(window: &gtk4::Window, change: impl FnOnce()) {
    let holds_grab = window.is_modal() && window.is_visible();
    if holds_grab {
        window.set_modal(false);
    }
    change();
    if holds_grab {
        window.set_modal(true);
    }
}

/// Takes the windows out of the groups that they were lent and need no more. One that the
/// application has given another group meanwhile stays in that.
pub(crate) fn release_groups() {
    let mut lent = LENT.with(|lent| lent.take());
    if lent.is_empty() {
        return;
    }
    let applications = backend::all();
    lent.retain(|(window, group)| {
        let Some(window) = window.upgrade().filter(|window| window.group() == *group) else {
            return false;
        };
        let is_needed = applications.iter().any(|shared| shared.is_over(&window));
        if !is_needed {
            keeping_grab(&window, || group.remove_window(&window));
        }
        is_needed
    });
    LENT.with(|all| all.borrow_mut().extend(lent));
}

thread_local! {
    /// The number of the last window that has got the grab, of all applications of the
    /// thread.
    static RAISED: Cell<u64> = const { Cell::new(0) };
}

/// A Dialog that is open.
#[derive(Clone)]
pub(crate) struct Opened {
    node: NodeId,
    owner: NodeId,
    /// Whether it is on the screen.
    is_up: bool,
    /// Which of two has got the grab last, the larger one.
    raised: u64,
    /// The modal windows of the program that it has come in front of.
    older: Vec<glib::WeakRef<gtk4::Window>>,
}

/// The longest that a key waits before it repeats, or between two repeats, in
/// milliseconds.
const REPEAT_GAP: u32 = 2500;

/// The last key that has gone down, to tell one that repeats, which GTK does
/// not. A key can come up where the application does not hear of it, so no
/// more than that is relied on.
#[derive(Default)]
pub(crate) struct Keys {
    /// Its code and the time of its event, until it comes up.
    last: Option<(u32, u32)>,
    /// Whether it was down already.
    is_repeat: bool,
    /// Whether it has chosen an item of a menu, so that it does nothing else as long as
    /// it is down.
    is_taken: bool,
}

impl Keys {
    /// A key that has gone down at `time`. Returns whether it is one that is
    /// held down and repeats.
    fn press(&mut self, code: u32, time: u32) -> bool {
        // An input method may hand on the same event once more.
        if self.last != Some((code, time)) {
            self.is_repeat = self
                .last
                .is_some_and(|(last, then)| last == code && time.wrapping_sub(then) < REPEAT_GAP);
            self.is_taken &= self.is_repeat;
            self.last = Some((code, time));
        }
        self.is_repeat
    }

    /// The key is a shortcut. Returns whether it counts: once for a key that is held
    /// down.
    pub fn take(&mut self) -> bool {
        let counts = !self.is_repeat && !self.is_taken;
        self.is_taken = true;
        counts
    }

    fn release(&mut self, code: u32) {
        self.last.take_if(|(last, _)| *last == code);
    }
}

/// What has changed in a Window since its Dialogs were last looked at.
#[derive(Clone, Copy)]
pub(crate) struct Change {
    window: NodeId,
    /// The position in the order of the first Dialog that has come up.
    came: Option<usize>,
    /// Whether one that had the keyboard has gone.
    took_keyboard: bool,
}

impl Shared {
    /// Makes the window of a node modal over that of `owner`. It is shown by
    /// [`follow_dialogs`](Self::follow_dialogs).
    pub fn open(&self, node: NodeId, owner: NodeId) {
        self.lay_over(node, owner);
        self.opened.borrow_mut().push(Opened {
            node,
            owner,
            is_up: false,
            raised: 0,
            older: Vec::new(),
        });
    }

    /// Puts the window of a Dialog over that of its owner. An embedded Window may be in
    /// none yet, or in another one than before.
    fn lay_over(&self, node: NodeId, owner: NodeId) {
        // GTK makes that of an OpenDialog or a SaveDialog when it is shown.
        if let (Some(below), Some(dialog)) = (self.gtk_window(owner), self.gtk_window(node)) {
            // Not for one that waits to be shown.
            let group = match self.is_up(node) {
                true => group_of(&below),
                false => below.group(),
            };
            // As when the shell comes into the window that it was in.
            if dialog.group() == group && dialog.transient_for().as_ref() == Some(&below) {
                return;
            }
            keeping_grab(&dialog, || {
                group.add_window(&dialog);
                dialog.set_transient_for(Some(&below));
            });
            dialog.set_modal(true);
            if dialog.is_mapped() {
                self.note_raised(node);
            }
        }
    }

    /// The window of a Dialog has got the grab of its group: it is in front of all modal
    /// windows that are on the screen now.
    fn note_raised(&self, node: NodeId) {
        let raised = RAISED.with(|last| {
            last.set(last.get() + 1);
            last.get()
        });
        let shown = modal_windows_of_the_program();
        let older = shown.map(|window| window.downgrade()).collect();
        let mut opened = self.opened.borrow_mut();
        if let Some(dialog) = opened.iter_mut().find(|o| o.node == node) {
            dialog.raised = raised;
            dialog.older = older;
        }
    }

    /// The same for all that is over a root.
    pub fn lay_dialogs_over(&self, owner: NodeId) {
        let over = self.opened.borrow().clone();
        // In the order of the list, those over a Dialog after it.
        for dialog in over
            .into_iter()
            .filter(|dialog| self.window_of(dialog.owner) == owner)
        {
            self.lay_over(dialog.node, dialog.owner);
        }
        // The window that the root was in before.
        release_groups();
    }

    /// Whether something that is on the screen is over a window of GTK.
    fn is_over(&self, window: &gtk4::Window) -> bool {
        let opened = self.opened.borrow().clone();
        let mut up = opened.iter().filter(|opened| opened.is_up);
        up.any(|opened| self.gtk_window(opened.owner).as_ref() == Some(window))
    }

    /// A Dialog is about to be destroyed.
    pub fn forget_dialog(&self, node: NodeId) {
        self.hide_files(node);
        let gone = {
            let mut opened = self.opened.borrow_mut();
            let index = opened.iter().position(|opened| opened.node == node);
            index.map(|index| opened.remove(index))
        };
        let Some(gone) = gone.filter(|gone| gone.is_up) else {
            return;
        };
        let took_keyboard = self.gtk_window(node).is_some_and(|w| w.is_active());
        let window = self.window_of(gone.owner);
        self.note(Change {
            window,
            came: None,
            took_keyboard,
        });
    }

    fn note(&self, change: Change) {
        let mut changes = self.changes.borrow_mut();
        let known = changes.iter_mut().find(|c| c.window == change.window);
        match known {
            Some(known) => {
                known.came = known.came.into_iter().chain(change.came).min();
                known.took_keyboard |= change.took_keyboard;
            }
            None => changes.push(change),
        }
    }

    /// Shows the Dialogs that are to be shown and hides the others, after a
    /// batch.
    pub fn follow_dialogs(&self) {
        let count = self.opened.borrow().len();
        for index in 0..count {
            let Some(dialog) = self.opened.borrow().get(index).cloned() else {
                break;
            };
            let is_wanted = self.is_wanted(dialog.node) && self.is_up(dialog.owner);
            if is_wanted == dialog.is_up {
                continue;
            }
            let kind = self.kind(dialog.node).filter(|kind| kind.is_file_dialog());
            let widget = self.gtk_window(dialog.node);
            if kind.is_none() && widget.is_none() {
                continue;
            }
            if let Some(entry) = self.opened.borrow_mut().get_mut(index) {
                entry.is_up = is_wanted;
            }
            let window = self.window_of(dialog.owner);
            if is_wanted {
                self.lay_over(dialog.node, dialog.owner);
                self.close_menus(window);
            }
            if let Some(kind) = kind {
                if is_wanted {
                    self.show_files(dialog.node, kind, dialog.owner);
                    self.note_raised(dialog.node);
                } else {
                    self.hide_files(dialog.node);
                }
            }
            // GTK gives the keyboard to its own dialog and back.
            let took_keyboard = !is_wanted && widget.as_ref().is_some_and(|w| w.is_active());
            if let Some(widget) = widget {
                widget.set_visible(is_wanted);
                if is_wanted {
                    self.note_raised(dialog.node);
                    self.give_first_focus(dialog.node);
                }
                self.outdate(dialog.node);
            }
            self.note(Change {
                window,
                came: is_wanted.then_some(index),
                took_keyboard,
            });
        }
        for change in self.changes.take() {
            self.order(change);
        }
        release_groups();
    }

    /// Puts the Dialogs of a Window into their order again.
    fn order(&self, change: Change) {
        let up: Vec<(usize, NodeId)> = {
            let opened = self.opened.borrow();
            let opened = opened.iter().enumerate();
            let up = opened.filter(|(_, o)| o.is_up && self.window_of(o.owner) == change.window);
            up.map(|(index, o)| (index, o.node)).collect()
        };
        for node in up.iter().map(|(_, node)| *node).chain([change.window]) {
            // Not the window around an embedded Window.
            let content = match self.embedded_content(node) {
                Some(content) => Some(content.upcast()),
                None => self.gtk_window(node).and_then(|window| window.child()),
            };
            if let Some(content) = content {
                content.set_can_target(!self.is_covered(node));
            }
        }
        match change.came {
            // Each after those that it is in front of.
            Some(first) => {
                for (index, node) in up.into_iter().filter(|(index, _)| *index >= first) {
                    let window = self.gtk_window(node).or_else(|| self.files_window(node));
                    let Some(window) = window else {
                        continue;
                    };
                    // The one that was mapped last has the grab.
                    if index > first {
                        window.set_modal(false);
                        window.set_modal(true);
                        self.note_raised(node);
                    }
                    window.present();
                }
            }
            // Back to what is in front now. Not if the user was elsewhere.
            None if change.took_keyboard => {
                let front = up.last().map_or(change.window, |(_, node)| *node);
                let window = self.gtk_window(front).or_else(|| self.files_window(front));
                if let Some(window) = window.filter(|w| w.is_visible()) {
                    window.present();
                }
            }
            None => {}
        }
    }

    /// Whether the application would have a Dialog shown.
    fn is_wanted(&self, node: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        // What is only answered gets no frame: its size is GTK's.
        nodes
            .get(&node)
            .is_some_and(|entry| entry.is_visible && (entry.has_frame || entry.kind.is_answered()))
    }

    /// Whether a Window or Dialog is on the screen, so that Dialogs over it are.
    pub fn is_up(&self, node: NodeId) -> bool {
        let opened = self.opened.borrow();
        match opened.iter().find(|opened| opened.node == node) {
            Some(dialog) => dialog.is_up,
            // A Window, which is shown with its first frame.
            None => match self.embedded_content(node) {
                Some(content) => content.is_mapped(),
                None => self.gtk_window(node).is_some_and(|w| w.is_visible()),
            },
        }
    }

    /// The Window that a root is over, or is.
    fn window_of(&self, root: NodeId) -> NodeId {
        let opened = self.opened.borrow();
        let owner = |node: &NodeId| opened.iter().find(|o| o.node == *node).map(|o| o.owner);
        std::iter::successors(Some(root), owner)
            .last()
            .unwrap_or(root)
    }

    /// Whether a Dialog is in front of a root.
    pub fn is_covered(&self, root: NodeId) -> bool {
        self.front_of(root).is_some()
    }

    /// The Dialog of this application in front of a root.
    pub fn front_of(&self, root: NodeId) -> Option<NodeId> {
        let window = self.window_of(root);
        let opened = self.opened.borrow();
        let mut over = opened.iter().rev();
        let front = over.find(|o| o.is_up && self.window_of(o.owner) == window);
        front.map(|front| front.node).filter(|front| *front != root)
    }

    /// The Dialog over another embedded Window in the same window around that keeps the
    /// user out of this root, with its application.
    pub fn front_elsewhere(&self, root: NodeId) -> Option<(u64, NodeId)> {
        let own = self.window_of(root);
        let around = self.embedded_content(own)?.root()?;
        let applications = backend::all();
        let in_front = applications.iter().flat_map(|shared| {
            let opened = shared.opened.borrow().clone();
            let up = opened.into_iter().filter(|o| o.is_up);
            let around = &around;
            up.filter_map(move |o| {
                let below = shared.window_of(o.owner);
                let content = shared.embedded_content(below)?;
                (content.root().as_ref() == Some(around))
                    .then_some((o.raised, shared.id, below, o.node))
            })
        });
        let (_, id, below, dialog) = in_front.max_by_key(|(raised, ..)| *raised)?;
        // Of its own Dialogs the core knows.
        (id != self.id || below != own).then_some((id, dialog))
    }

    /// Why the user cannot do anything in an embedded Window or in what is over it, as far
    /// as the core does not know it: the application around decides.
    pub fn check_place(&self, root: NodeId, is_scrolling: bool) -> Result<(), ActionError> {
        let below = self.window_of(root);
        let Some(content) = self.embedded_content(below) else {
            return Ok(());
        };
        // A Dialog is not on the screen either while its embedded Window is not.
        if !self.is_up(root) {
            return Err(ActionError::Hidden);
        }
        if root == below && !content.is_sensitive() && !is_scrolling {
            return Err(ActionError::Disabled);
        }
        if is_scrolling {
            return Ok(());
        }
        match self.front_elsewhere(root) {
            Some((id, dialog)) if id == self.id => return Err(ActionError::Covered(dialog)),
            // Of another application there is no node to name.
            Some(_) => return Err(ActionError::Disabled),
            None => {}
        }
        let is_behind = if root == below {
            let around = content.root().and_downcast::<gtk4::Window>();
            around.is_some_and(|around| is_behind_modal(&around, None))
        } else {
            // The core answers a dialog for files without asking here.
            let window = self.gtk_window(root);
            let older = {
                let opened = self.opened.borrow();
                let found = opened.iter().find(|o| o.node == root);
                found.map(|o| o.older.clone())
            };
            window.is_some_and(|window| is_behind_modal(&window, older.as_deref()))
        };
        match is_behind {
            true => Err(ActionError::Disabled),
            false => Ok(()),
        }
    }

    /// Gives the focus in a Dialog that has come up to the first control that takes it, or to
    /// the primary button. A widget of the application that GTK does not have yet may refuse
    /// it later: then this runs again, see `Shared::give_awaited_focus`.
    pub fn give_first_focus(&self, dialog: NodeId) {
        self.forget_awaited_focus(dialog);
        let message = {
            let nodes = self.nodes.borrow();
            nodes.get(&dialog).and_then(|entry| entry.message.clone())
        };
        if let Some(message) = message {
            // The screen is that of its owner, known only now.
            message.arrange();
            message.button(Answer::Confirm).grab_focus();
            return;
        }
        let Some(first) = self.first_in_order(dialog) else {
            return;
        };
        let target = self.sink.initial_focus(first);
        let widget = self.widget(target);
        // A NativeHost has it already.
        if let Some(widget) = widget.filter(|widget| !widget.is::<Host>()) {
            let switch = widget.downcast_ref::<Toggle>().map(Toggle::switch);
            let select = widget.downcast_ref::<Select>();
            let rows = list::rows_of(&widget);
            let inner = switch.map(|switch| switch.upcast_ref());
            let inner = inner.or(select.map(|select| select.drop_down().upcast_ref()));
            // Those of a List have the focus, not its view.
            let inner = inner.or(rows.as_ref().map(|rows| rows.upcast_ref()));
            match widget.downcast_ref::<RadioGroup>() {
                Some(group) => group.take_focus(),
                None => inner.unwrap_or(&widget).grab_focus(),
            };
        }
    }

    /// The first control below a node that takes the focus, in the order of
    /// Tab.
    fn first_in_order(&self, node: NodeId) -> Option<NodeId> {
        let (kind, widget, children) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node)?;
            (entry.kind, entry.widget.clone(), entry.children.clone())
        };
        // A Dialog is not on the screen yet.
        if !widget.is::<gtk4::Window>() && !(widget.get_visible() && widget.is_sensitive()) {
            return None;
        }
        if let Some(host) = widget.downcast_ref::<Host>() {
            let takes_it = host.content().is_some() && self.focus_host(node, host, true).is_ok();
            return takes_it.then_some(node);
        }
        // There is nothing to go to in a group without options.
        let group = widget.downcast_ref::<RadioGroup>();
        if kind.is_focusable() && group.is_none_or(RadioGroup::has_options) {
            return Some(node);
        }
        let mut children = children.into_iter();
        children.find_map(|child| self.first_in_order(child))
    }

    /// The node whose control a widget is or is in, unless a list or another
    /// popover is open around it.
    pub fn holder(&self, focus: gtk4::Widget) -> Option<(NodeId, WidgetKind)> {
        let nodes = self.nodes.borrow();
        for widget in std::iter::successors(Some(focus), WidgetExt::parent) {
            if widget.is::<gtk4::Popover>() {
                return None;
            }
            let found = nodes.iter().find(|(_, entry)| entry.widget == widget);
            if let Some((node, entry)) = found {
                return Some((*node, entry.kind));
            }
        }
        None
    }

    /// A key on its way to the control with the focus in the window of `root`.
    pub fn key_pressed(
        &self,
        root: NodeId,
        window: &gtk4::Window,
        event: &gdk::KeyEvent,
        key: gdk::Key,
        code: u32,
        modifiers: gdk::ModifierType,
    ) -> glib::Propagation {
        self.clicks.end();
        // Where GTK does not see to it, see above.
        if self.is_covered(root) {
            return glib::Propagation::Stop;
        }
        let (is_repeat, is_taken) = {
            let mut keys = self.keys.borrow_mut();
            (keys.press(code, event.time()), keys.is_taken)
        };
        if is_repeat && is_taken
            || self.shortcut_pressed(root, window, event, None)
            || self.menu_key_pressed(window, event, None)
        {
            return glib::Propagation::Stop;
        }
        if self.tab_pressed(root, window, key, modifiers) {
            return glib::Propagation::Stop;
        }
        if self.comes_before_text(window, key)
            && self.shortcut_pressed(root, window, event, Some(WidgetKind::TextArea))
        {
            return glib::Propagation::Stop;
        }
        let is_space = matches!(key, gdk::Key::space | gdk::Key::KP_Space);
        // A Space matters only where it repeats.
        if !(is_enter(key) || is_space && is_repeat) {
            return glib::Propagation::Proceed;
        }
        let focus = gtk4::prelude::GtkWindowExt::focus(window);
        if let Some(focus) = &focus
            && focus.ancestor(gtk4::Popover::static_type()).is_some()
        {
            // The entries of GTK's menus act on each press of a key, repeats included.
            let is_menu = self.is_in_bar(root, focus) || self.is_in_context_menu(focus);
            return if is_repeat && is_menu {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            };
        }
        let holder = focus.and_then(|focus| {
            let is_button = focus.is::<gtk4::Button>();
            let (node, kind) = self.holder(focus)?;
            // The buttons of a Message are no nodes, but take keys like Buttons.
            let is_answer = kind == WidgetKind::Message && is_button;
            Some((node, if is_answer { WidgetKind::Button } else { kind }))
        });
        match holder {
            // A key that repeats presses no Button, which GTK would.
            Some((_, WidgetKind::Button)) if is_repeat => glib::Propagation::Stop,
            _ if is_space || has_modifier(modifiers) => glib::Propagation::Proceed,
            // It presses itself, and the widget of the application does what it
            // does.
            Some((_, WidgetKind::Button | WidgetKind::NativeHost)) => glib::Propagation::Proceed,
            // Each one is a new line, also of a key that is held down.
            Some((_, WidgetKind::TextArea)) => glib::Propagation::Proceed,
            // It reports `submit`, once for a key that is held down.
            Some((_, WidgetKind::TextInput)) if !is_repeat => glib::Propagation::Proceed,
            Some((_, WidgetKind::TextInput)) => glib::Propagation::Stop,
            // Before GTK, which would toggle a CheckButton and open the list of
            // a Select. For a Table the core knows whether it has a use for it.
            holder => {
                if !is_repeat {
                    let table = holder.filter(|(_, kind)| *kind == WidgetKind::Table);
                    let node = table.map_or(root, |(table, _)| table);
                    self.signal(node, Signal::Enter);
                }
                glib::Propagation::Stop
            }
        }
    }

    /// Whether the focus is in a TextArea that would take a key which is an item's first:
    /// a `GtkTextView` makes a line of Enter whatever is held with it, and hides its caret
    /// with F7. It leaves all others that are not its own.
    fn comes_before_text(&self, window: &gtk4::Window, key: gdk::Key) -> bool {
        (is_enter(key) || key == gdk::Key::F7)
            && gtk4::prelude::GtkWindowExt::focus(window)
                .and_then(|focus| focus.ancestor(TextArea::static_type()))
                .and_downcast::<TextArea>()
                .is_some_and(|area| !area.is_composing())
    }

    /// Has a control get its keys before the Menus of its window do, and these before what
    /// is around it, such as a ScrollView, which has keys of its own.
    pub fn listen_before_menus(&self, node: NodeId, kind: WidgetKind, widget: &gtk4::Widget) {
        let id = self.id;
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |keys, _, _, _| {
            let event = keys.current_event();
            let event = event.and_then(|event| event.downcast::<gdk::KeyEvent>().ok());
            let is_taken = event
                .zip(crate::backend::find(id))
                .is_some_and(|(event, shared)| {
                    let root = shared.top(node);
                    let root = root.and_then(|root| Some((root, shared.gtk_window(root)?)));
                    root.is_some_and(|(root, window)| {
                        shared.shortcut_pressed(root, &window, &event, Some(kind))
                            || shared.menu_key_pressed(&window, &event, Some(node))
                    })
                });
            if is_taken {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        widget.add_controller(keys);
    }

    pub fn key_released(&self, code: u32) {
        self.keys.borrow_mut().release(code);
    }

    /// A key that no control of a Dialog or a Message has taken.
    pub fn key_left_over(
        &self,
        dialog: NodeId,
        key: gdk::Key,
        modifiers: gdk::ModifierType,
    ) -> glib::Propagation {
        if key != gdk::Key::Escape || has_modifier(modifiers) {
            return glib::Propagation::Proceed;
        }
        if !self.keys.borrow().is_repeat {
            self.signal(dialog, Signal::Close);
        }
        glib::Propagation::Stop
    }
}

/// The modal windows on the screen that are not Dialogs or Messages of ours.
fn modal_windows_of_the_program() -> impl Iterator<Item = gtk4::Window> {
    let applications = backend::all();
    let ours: Vec<gtk4::Window> = applications
        .iter()
        .flat_map(|shared| {
            let opened = shared.opened.borrow().clone();
            let windows = opened.into_iter().filter_map(|o| {
                let window = shared.gtk_window(o.node);
                window.or_else(|| shared.files_window(o.node))
            });
            windows.collect::<Vec<_>>()
        })
        .collect();
    let all = gtk4::Window::list_toplevels().into_iter();
    let all = all.filter_map(|widget| widget.downcast::<gtk4::Window>().ok());
    all.filter(move |w| w.is_modal() && w.is_mapped() && !ours.contains(w))
}

/// Whether a modal window of the program keeps the user from a window: one of its group
/// that lies over it, or that has the grab. GTK lets the user into a window that is
/// transient for that one, directly or not. `older` are those that a Dialog has come in
/// front of. Of the window around an embedded Window that is modal itself, nobody knows
/// which of two has the grab, so only one over it counts.
pub fn is_behind_modal(
    window: &gtk4::Window,
    older: Option<&[glib::WeakRef<gtk4::Window>]>,
) -> bool {
    let group = window.group();
    let below = |window: &gtk4::Window| {
        std::iter::successors(window.transient_for(), |w| w.transient_for())
    };
    let lets_in: Vec<_> = below(window).collect();
    modal_windows_of_the_program().any(|modal| {
        let has_grab = match older {
            Some(older) => !older.iter().any(|w| w.upgrade().as_ref() == Some(&modal)),
            None => !window.is_modal(),
        };
        modal != *window
            && !lets_in.contains(&modal)
            && modal.group() == group
            && (has_grab || below(&modal).any(|w| w == *window))
    })
}

/// Has Enter that nobody in an embedded Window takes end there. GTK would give it to the
/// default button of the window around. With a modifier it presses none, and may be a
/// shortcut of that window.
pub(crate) fn keep_enter(content: &impl IsA<gtk4::Widget>) {
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(|_, key, _, modifiers| {
        if is_enter(key) && !has_modifier(modifiers) {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    content.add_controller(keys);
}

fn is_enter(key: gdk::Key) -> bool {
    matches!(
        key,
        gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter
    )
}

/// Whether a key is pressed with another one that changes what it means.
fn has_modifier(modifiers: gdk::ModifierType) -> bool {
    use gdk::ModifierType as M;
    modifiers
        .intersects(M::SHIFT_MASK | M::CONTROL_MASK | M::ALT_MASK | M::SUPER_MASK | M::META_MASK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_repeats_only_while_its_events_go_on() {
        let mut keys = Keys::default();
        assert!(!keys.press(36, 100));
        // The same event, which an input method has handed on.
        assert!(!keys.press(36, 100));
        assert!(keys.press(36, 700));
        assert!(keys.press(36, 700));
        assert!(keys.press(36, 730));
        // It has come up, unheard of, and goes down again much later.
        assert!(!keys.press(36, 730 + REPEAT_GAP));
        // Only the last key repeats.
        assert!(!keys.press(65, 4000));
        assert!(!keys.press(36, 4010));
        keys.release(36);
        assert!(!keys.press(36, 4020));
        // The time of the server starts over after some weeks.
        assert!(!keys.press(9, u32::MAX - 10));
        assert!(keys.press(9, 20));
    }
}
