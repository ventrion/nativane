//! A Window in a window of another program (architecture, section 6, "The other direction").
//! The program gets the shell, a view that it puts into its own window. The content area of
//! the Window is in it.
//!
//! The backend does not hold the shell, so it ends with the window around it, and then the
//! Window closes. When the Window goes first, the shell stays, empty.
//!
//! What is around a shell is looked at whenever the loop is about to sleep: AppKit tells a
//! view that it comes into another window, but not that this window is shown or closed.

use std::cell::RefCell;

use nativane_core::{ActionError, Application, NodeId, RootSizes, UsageError, WidgetKind};
use objc2::MainThreadMarker;
use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2_app_kit::{NSAccessibility, NSApplication, NSColor, NSEvent, NSScreen, NSView, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use crate::backend::{Shared, all_backends};
use crate::focus::has_keys_itself;
use crate::host::find;
use crate::presence;
use crate::scale::Scale;
use crate::sys::{self, KeyWay, Monitor, ScrollingView, Shell};

/// A Window that is embedded.
pub(crate) struct Embedded {
    pub shell: Weak<Shell>,
    /// What was around it when it was looked at last.
    around: Option<Around>,
    /// What AppKit was told about the size, and for which width.
    told: (Option<f64>, RootSizes),
    /// What comes after it with Tab, for when the links to it are gone with a control.
    exit: Weak<NSView>,
}

/// What is around a shell.
#[derive(Clone, PartialEq)]
struct Around {
    window: Option<usize>,
    is_shown: bool,
    scale: Scale,
}

/// What Tab leaves to do once AppKit has moved the focus.
pub(crate) struct Tabbed {
    window: Weak<NSWindow>,
    lists: Vec<(Retained<ScrollingView>, f64)>,
}

thread_local! {
    /// One for all backends, as the links between the views of a window are for all.
    static MONITOR: RefCell<Option<Monitor>> = const { RefCell::new(None) };
}

/// See [`widget`](crate::widget).
pub(crate) fn widget(app: &Application, window: NodeId) -> Result<Retained<NSView>, UsageError> {
    let shared = find(app)?;
    if app.kind(window)? != WidgetKind::Window {
        return Err(UsageError::NotEmbeddable("it is no Window"));
    }
    if let Some(embedded) = shared.embedded.borrow().get(&window) {
        let shell = embedded.shell.load().map(Retained::into_super);
        return shell.ok_or(UsageError::NotEmbeddable("nobody has kept its view"));
    }
    if shared.nodes.borrow().contains_key(&window) {
        let reason = "it is in a window of its own already";
        return Err(UsageError::NotEmbeddable(reason));
    }
    // What AppKit makes of it on the way may hold it until the pool of the program is emptied.
    let shell = autoreleasepool(|_| Shell::new(shared.main, shared.own.clone(), window));
    let embedded = Embedded {
        shell: Weak::from_retained(&shell),
        around: None,
        told: (None, RootSizes::default()),
        exit: Weak::default(),
    };
    shared.embedded.borrow_mut().insert(window, embedded);
    presence::listen(shared.main);
    MONITOR.with_borrow_mut(|monitor| {
        monitor.get_or_insert_with(|| Monitor::new(is_taken));
    });
    Ok(shell.into_super())
}

/// See [`widget_to_place`](crate::widget_to_place).
pub(crate) fn widget_to_place(
    app: &Application,
    window: NodeId,
) -> Result<Retained<NSView>, UsageError> {
    let view = widget(app, window)?;
    if let Some(shell) = view.downcast_ref::<Shell>() {
        shell.keep_until_placed();
    }
    Ok(view)
}

/// No backend has an embedded Window any more, so nothing is to be seen of the events.
pub(crate) fn leave_events() {
    let is_used = |shared: &std::rc::Rc<Shared>| !shared.embedded.borrow().is_empty();
    if !all_backends().iter().any(is_used) {
        // Fails while the thread ends.
        let _ = MONITOR.try_with(|monitor| drop(monitor.take()));
    }
}

/// An event on its way to a window. Whether an embedded Window has taken it.
fn is_taken(event: &NSEvent) -> bool {
    let backends = all_backends();
    // One of a menu is not meant for what has the focus.
    let Some(shared) = backends.first().filter(|_| sys::open_menu().is_none()) else {
        return false;
    };
    let Some(window) = event.window(shared.main) else {
        return false;
    };
    let mut concerned: Vec<_> = backends
        .iter()
        .map(|shared| (shared, shared.embedded_in(&window)))
        .collect();
    concerned.retain(|(shared, roots)| {
        shared.finish_tab();
        !roots.is_empty()
    });
    // Nothing gets behind a sheet, or behind a modal window of the program.
    let is_covered = window.attachedSheet().is_some() || is_behind_modal(shared.main, &window);
    if concerned.is_empty() || is_covered {
        return false;
    }
    if sys::is_tab(event) {
        // AppKit does it as Tab moves the focus, which would undo the order of the tree.
        if window.autorecalculatesKeyViewLoop() {
            window.recalculateKeyViewLoop();
        }
    }
    let mut concerned = concerned.into_iter();
    concerned.any(|(shared, roots)| shared.is_event_taken(&roots, &window, event))
}

/// Whether a modal window of the program keeps the user from this one, or from the window
/// that it is a sheet of.
pub(crate) fn is_behind_modal(main: MainThreadMarker, window: &NSWindow) -> bool {
    let Some(modal) = NSApplication::sharedApplication(main).modalWindow() else {
        return false;
    };
    let mut over = std::iter::successors(Some(sys::retain_window(window)), |w| w.sheetParent());
    !window.worksWhenModal() && !over.any(|over| std::ptr::eq(&*over, &*modal))
}

impl Shared {
    pub fn is_embedded(&self, window: NodeId) -> bool {
        self.embedded.borrow().contains_key(&window)
    }

    pub fn shell(&self, window: NodeId) -> Option<Retained<Shell>> {
        self.embedded.borrow().get(&window)?.shell.load()
    }

    fn embedded_nodes(&self) -> Vec<NodeId> {
        let mut nodes: Vec<NodeId> = self.embedded.borrow().keys().copied().collect();
        nodes.sort_unstable();
        nodes
    }

    /// The embedded Windows in a window of the program.
    fn embedded_in(&self, window: &NSWindow) -> Vec<NodeId> {
        let is_in = |node: &NodeId| {
            let around = self.shell(*node).and_then(|shell| shell.window());
            around.is_some_and(|around| std::ptr::eq(&*around, window))
        };
        self.embedded_nodes().into_iter().filter(is_in).collect()
    }

    /// The view that gets the focus with Tab after the last control of an embedded Window.
    pub fn exit_of(&self, window: NodeId) -> Option<Retained<NSView>> {
        self.embedded.borrow_mut().get_mut(&window)?.exit()
    }

    // ---------------------------------------------------- the events -----

    fn is_event_taken(&self, roots: &[NodeId], window: &NSWindow, event: &NSEvent) -> bool {
        self.note_click(window, event);
        if sys::is_tab(event) {
            for root in roots {
                self.order_tab(*root);
            }
            let lists = roots.iter().flat_map(|root| self.list_positions(*root));
            let tabbed = Tabbed {
                window: Weak::from_retained(&sys::retain_window(window)),
                lists: lists.collect(),
            };
            self.tabbed.replace(Some(tabbed));
            let own = self.own.clone();
            sys::later(move || {
                if let Some(shared) = own.upgrade() {
                    shared.finish_tab();
                }
            });
            if !has_keys_itself(window) {
                // In the tree, or in the program, where it may go without the core.
                roots.iter().for_each(|root| self.sink.focus_gained(*root));
                return false;
            }
            let mut asked = roots.iter();
            return asked.any(|root| self.tab_from_place(*root, window, event));
        }
        let mut asked = roots.iter();
        if asked.any(|root| self.menu_asked(*root, window, event, false)) {
            return true;
        }
        let focus = self.focus_in(window);
        let root = focus.and_then(|focus| Self::top(&self.nodes.borrow(), focus));
        root.is_some_and(|root| self.is_key_taken(root, window, event))
    }

    /// Whether a button in this window is one of the backend: that of a node, or one in a
    /// Message.
    pub fn has_button(&self, button: &NSView, window: &NSWindow) -> bool {
        self.node_of(button).is_some() || self.node_of(window).is_some()
    }

    /// Tab has moved the focus in a window with embedded Windows.
    pub fn finish_tab(&self) {
        let Some(tabbed) = self.tabbed.take() else {
            return;
        };
        for (view, position) in &tabbed.lists {
            view.scroll_to(*position);
        }
        if let Some(window) = tabbed.window.load() {
            self.show_focus(&window);
        }
    }

    /// Gives the focus to the first control, once AppKit is done with giving it to the shell.
    pub fn enter_later(&self, node: NodeId) {
        let own = self.own.clone();
        sys::later(move || {
            if let Some(shared) = own.upgrade()
                && let Some(window) = shared.window(node)
                && let Some(shell) = shared.shell(node)
                && window
                    .firstResponder()
                    .is_some_and(|focus| sys::number(&focus) == sys::number(&shell))
            {
                shared.give_first_focus(node, &window);
            }
        });
    }

    // ------------------------------------------------------- the size -----

    /// What a shell asks for: its natural size, with the height for the width that it has. See
    /// `follow_size`, which has AppKit ask.
    pub fn size_wanted(&self, node: NodeId) -> NSSize {
        let embedded = self.embedded.borrow();
        let sizes = embedded.get(&node).map(|embedded| embedded.told.1);
        let natural = sizes.unwrap_or_default().natural;
        NSSize::new(natural.width.ceil(), natural.height.ceil())
    }

    /// Notes what the content needs now, unless the core cannot say so at the moment.
    /// Returns whether that is something else than before.
    fn measure_embedded(&self, node: NodeId) -> bool {
        let Some(shell) = self.shell(node) else {
            return false;
        };
        // One in no other view has no width that means anything.
        let width = sys::around(&shell).map(|_| shell.frame().size.width);
        let width = width.filter(|width| *width > 0.0);
        let Some(sizes) = self.sink.measure_root(node, width) else {
            return false;
        };
        let mut embedded = self.embedded.borrow_mut();
        let told = embedded.get_mut(&node).map(|embedded| &mut embedded.told);
        told.is_some_and(|told| std::mem::replace(told, (width, sizes)).1 != sizes)
    }

    /// Has AppKit ask again if the content needs something else than it was told.
    fn follow_size(&self, node: NodeId) {
        if !self.measure_embedded(node) {
            return;
        }
        let sizes = self.embedded.borrow().get(&node).map(|e| e.told.1);
        if let Some((shell, sizes)) = self.shell(node).zip(sizes) {
            let least = NSSize::new(sizes.min.width.ceil(), sizes.min.height.ceil());
            shell.ask_again(least);
            if sys::around(&shell).is_none() {
                shell.setFrameSize(self.size_wanted(node));
            }
        }
    }

    /// The program or Auto Layout has given a shell a size.
    pub fn shell_sized(&self, node: NodeId) {
        let content = self.with_window(node, |window| window.content.clone());
        if let Some((shell, content)) = self.shell(node).zip(content) {
            content.setFrame(shell.bounds());
            self.sized(node);
            // The height goes by the width.
            self.follow_size(node);
        }
    }

    /// Puts the content into the shell, as the node is created.
    pub fn fill_shell(&self, node: NodeId, content: &NSView) {
        if let Some(shell) = self.shell(node) {
            content.setFrame(shell.bounds());
            shell.addSubview(content);
        }
    }

    // ----------------------------------------------- what is around it -----

    /// Nobody has the shell any more. This comes out of the end of a view.
    pub fn lose(&self, node: NodeId) {
        if self.embedded.borrow().contains_key(&node) {
            self.lost.borrow_mut().push(node);
            sys::wake();
        }
    }

    /// Closes the Windows that have lost their shells, whether a turn is asked for or not.
    pub fn close_lost(&self) {
        for node in self.lost.take() {
            self.sink.close(node);
        }
    }

    /// Whether what is over a Window can be shown: an embedded one has to be seen itself.
    pub fn is_place_shown(&self, node: NodeId) -> bool {
        if !self.is_embedded(node) {
            return true;
        }
        let shell = self.shell(node);
        let window = shell.as_ref().and_then(|shell| shell.window());
        shell.zip(window).is_some_and(|(shell, window)| {
            let is_out = !window.isVisible() && !window.isMiniaturized();
            !shell.isHiddenOrHasHiddenAncestor() && !(is_out && !sys::is_hidden(self.main))
        })
    }

    /// The scale at the place of an embedded Window.
    fn scale_around(&self, shell: &Shell) -> Scale {
        let scale = shell.window().map(|window| window.backingScaleFactor());
        let screen = || NSScreen::mainScreen(self.main).map(|s| s.backingScaleFactor());
        Scale(scale.or_else(screen).unwrap_or(1.0))
    }

    /// Looks at the embedded Windows after a turn, or when something around them may have
    /// changed. Not within a method of the backend.
    pub fn follow_embedded(&self) {
        if self.busy.get() > 0 || self.is_following.get() {
            return;
        }
        for node in self.embedded_nodes() {
            let is_created = self.with_window(node, |_| ()).is_some();
            let Some(shell) = self.shell(node).filter(|_| is_created) else {
                continue;
            };
            self.sized(node);
            self.follow_size(node);
            let now = Around {
                window: shell.window().map(|window| sys::number(&window)),
                is_shown: self.is_place_shown(node),
                scale: self.scale_around(&shell),
            };
            let before = {
                let mut embedded = self.embedded.borrow_mut();
                let embedded = embedded.get_mut(&node);
                embedded.and_then(|embedded| embedded.around.replace(now.clone()))
            };
            if before.as_ref().map(|before| before.scale) != Some(now.scale) {
                self.rescale_to(node, now.scale);
            }
            let is_same = before.is_some_and(|before| {
                (before.window, before.is_shown) == (now.window, now.is_shown)
            });
            if !is_same || self.has_sheet_that_waits(node) {
                self.follow_ground(node);
            }
        }
    }

    /// The window around an embedded Window is another one, or is shown or hidden, or another
    /// sheet of it has gone: the Dialogs follow.
    fn follow_ground(&self, node: NodeId) {
        // A sheet that slides lets the loop run, and tells its size.
        self.is_following.set(true);
        if !self.is_place_shown(node) {
            self.close_menus_in(node);
        }
        self.take_sheets_down();
        self.put_sheets_up();
        self.is_following.set(false);
        self.windows()
            .iter()
            .for_each(|(node, _)| self.sized(*node));
        self.color_sheets(node);
        self.animate();
    }

    /// Why the user cannot do anything in a window with this root, as far as the core does
    /// not know it.
    pub fn check_place(&self, root: NodeId, is_scrolling: bool) -> Result<(), ActionError> {
        let below = self.ground_of(root);
        if !self.is_embedded(below) {
            return Ok(());
        }
        let is_up = root == below || self.is_shown(&self.nodes.borrow(), root);
        if !self.is_place_shown(below) || !is_up {
            return Err(ActionError::Hidden);
        }
        let around = self.shell(below).and_then(|shell| shell.window());
        if around.is_some_and(|around| is_behind_modal(self.main, &around)) {
            return Err(ActionError::Disabled);
        }
        // What is behind its own Dialogs the core knows.
        let window = self.window(below).and_then(|window| window.attachedSheet());
        if let Some(sheet) = window.filter(|_| root == below && !is_scrolling)
            && !self.has_sheets(below)
        {
            return Err(match self.node_of(&sheet) {
                Some(dialog) => ActionError::Covered(dialog),
                None => ActionError::Disabled,
            });
        }
        Ok(())
    }

    // -------------------------------------------------------- the end -----

    /// An embedded Window is gone: the shell is empty and asks for no room.
    pub fn leave_shell(&self, node: NodeId) {
        let embedded = self.embedded.borrow_mut().remove(&node);
        if let Some(embedded) = embedded {
            embedded.empty();
            leave_events();
        }
    }

    /// Embedded Windows that were destroyed before a turn has created them. The core never
    /// mentions those.
    pub fn drop_unused_embedded(&self) {
        let unused: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let all = self.embedded_nodes().into_iter();
            all.filter(|node| !nodes.contains_key(node)).collect()
        };
        unused.into_iter().for_each(|node| self.leave_shell(node));
    }
}

impl Embedded {
    fn exit(&mut self) -> Option<Retained<NSView>> {
        let shell = self.shell.load()?;
        let exit = match sys::way_from(&shell) {
            KeyWay::Out(view) => Some(view),
            KeyWay::Nowhere => None,
            KeyWay::Broken => {
                let known = self.exit.load();
                known.filter(|view| view.window() == shell.window())
            }
        };
        self.exit = exit
            .as_ref()
            .map_or_else(Weak::default, Weak::from_retained);
        exit
    }

    pub fn empty(mut self) {
        let exit = self.exit();
        let Some(shell) = self.shell.load() else {
            return;
        };
        if let Some(window) = shell.window() {
            let focus = window.firstResponder();
            let focus = focus.and_then(|focus| focus.downcast::<NSView>().ok());
            if focus.is_some_and(|focus| focus.isDescendantOf(&shell)) {
                window.makeFirstResponder(None);
            }
        }
        for view in shell.subviews().to_vec() {
            view.removeFromSuperview();
        }
        sys::chain(&shell, exit.as_deref());
        shell.setAccessibilityLabel(None);
        shell.ask_again(NSSize::ZERO);
        if sys::around(&shell).is_none() {
            shell.setFrame(NSRect::new(NSPoint::ZERO, NSSize::ZERO));
        }
        shell.let_go();
    }
}

/// The colour of a primary Button in a window of the program. With a key equivalent, as in a
/// window of the backend, AppKit would take it for the default button of that window.
pub(crate) fn primary_color() -> Retained<NSColor> {
    NSColor::controlAccentColor()
}
