//! The application's handle to the core.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ops::ControlFlow;
use std::rc::Rc;
use std::sync::Arc;

use crate::clipboard::Clipboard;
use crate::event::Handler;
use crate::focus::TabPlace;
use crate::layout::LayoutState;
use crate::post::{Callback, Shared};
use crate::signals::Graph;
use crate::tree::{Node, Obstacle, Tree};
use crate::turn::Work;
use crate::{
    Action, ActionError, Answer, Backend, BackendError, BackendInfo, Capability, CaptureError,
    Event, EventKind, Files, Image, ImageFile, ImageFileError, InputEvent, InputSink, NodeId,
    Observed, Poster, PropertyId, Rect, Size, UsageError, Value, WidgetKind,
};

/// A running application: its tree, its handlers and its backend.
///
/// This is a handle; clones refer to the same application. It belongs to the
/// thread that created it, the UI thread. Other threads use a
/// [`poster`](Self::poster).
///
/// ```compile_fail
/// fn needs_send<T: Send>() {}
/// needs_send::<nativane_core::Application>();
/// ```
///
/// Changes take effect in the tree at once, and on the screen in the next
/// turn, which any change requests by itself. Every method may be called from
/// a handler, whatever it does to the node the handler belongs to.
///
/// A handler that holds a clone of this handle keeps the application alive
/// until its node is destroyed or the handler is removed. When the last
/// window has closed, only nodes without a root can still do that.
#[derive(Clone)]
pub struct Application {
    pub(crate) inner: Rc<Inner>,
}

/// Nothing in here stays borrowed while application code runs. That includes
/// dropping handlers and callbacks, whose captured values may have a `Drop`
/// that calls the application.
pub(crate) struct Inner {
    pub tree: RefCell<Tree>,
    pub signals: RefCell<Graph>,
    pub queue: RefCell<VecDeque<Work>>,
    /// The posted callbacks that a turn has taken from `shared` and not run yet.
    pub posted: RefCell<VecDeque<Callback>>,
    /// How many posted callbacks have run.
    pub posted_run: Cell<u64>,
    backend: RefCell<Box<dyn Backend>>,
    pub info: BackendInfo,
    pub layout: LayoutState,
    pub shared: Arc<Shared>,
    pub in_turn: Cell<bool>,
    /// Whether the changes of the last round wait for the next one, or for the next
    /// turn if a panic comes before that.
    pub is_put_off: Cell<bool>,
    /// How many recomputations of derived signals are under way, nested.
    pub recomputing: Cell<usize>,
    in_backend: Cell<Option<Caller>>,
    /// The node that gets the keyboard focus at the end of the turn.
    pub focus: Cell<Option<NodeId>>,
    /// Where the focus was in the roots in which it is nowhere since.
    pub places: RefCell<HashMap<NodeId, TabPlace>>,
    /// The nodes that are scrolled into view after that, in the order of the calls.
    pub scroll: RefCell<Vec<NodeId>>,
    /// The records that Tables are scrolled to before that, by their keys.
    pub scroll_rows: RefCell<Vec<(NodeId, String)>>,
    /// From [`Application::copy_text`] and [`Application::paste_text`].
    pub clipboard: Clipboard,
    /// Whether the places of the rows of a List have to be looked up again.
    pub has_outdated_list: Cell<bool>,
    /// The Lists that the next turn builds more rows for, as this one has no time.
    pub lists_behind: RefCell<Vec<NodeId>>,
    /// How many nodes were built for rows in this turn.
    pub nodes_built: Cell<usize>,
    /// Raised with each piece of work of a turn, such as an input or a posted
    /// callback.
    pub work: Cell<u64>,
    /// Whether a turn was refused, so that its request has to be repeated.
    pub refused: Cell<bool>,
    /// Whether [`Application::quit`] has closed the windows, so that nothing may
    /// be shown any more. That it was called is in `shared`.
    pub has_quit: Cell<bool>,
    /// From [`Application::watch`].
    watchers: RefCell<Vec<Watcher>>,
}

type Watcher = Box<dyn FnMut(&Application, Moment) -> ControlFlow<()>>;

/// When a callback of [`Application::watch`] is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// A turn has ended, also with an error. The tree is what the backend has
    /// been given, and the platform may not show it yet.
    Turn,
    /// A root has become [current](Application::is_current). The platform shows
    /// what the last turn has sent, but the tree may have changed since: an
    /// application that changes something for every picture is always one
    /// ahead.
    Drawn,
}

/// On whose behalf the backend is being called.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Caller {
    /// `perform`, which causes input.
    User,
    /// Anything else, which must not.
    Core,
}

impl Application {
    /// Creates an application with the backend that `build` returns. The sink
    /// is the backend's connection to the application.
    pub fn new<B: Backend + 'static>(
        build: impl FnOnce(InputSink) -> Result<B, BackendError>,
    ) -> Result<Application, BackendError> {
        let sink = InputSink::new();
        let backend = build(sink.clone())?;
        let info = backend.info();
        let requester = backend.turn_requester();
        let inner = Rc::new(Inner {
            tree: RefCell::new(Tree::new()),
            signals: RefCell::new(Graph::new()),
            queue: RefCell::default(),
            posted: RefCell::default(),
            posted_run: Cell::new(0),
            backend: RefCell::new(Box::new(backend)),
            info,
            layout: LayoutState::default(),
            shared: Arc::new(Shared::new(requester)),
            in_turn: Cell::new(false),
            is_put_off: Cell::new(false),
            recomputing: Cell::new(0),
            in_backend: Cell::new(None),
            focus: Cell::new(None),
            places: RefCell::default(),
            scroll: RefCell::default(),
            scroll_rows: RefCell::default(),
            clipboard: Clipboard::default(),
            has_outdated_list: Cell::new(false),
            lists_behind: RefCell::default(),
            nodes_built: Cell::new(0),
            work: Cell::new(0),
            refused: Cell::new(false),
            has_quit: Cell::new(false),
            watchers: RefCell::default(),
        });
        sink.connect(&inner);
        Ok(Application { inner })
    }

    /// Creates a node with the defaults of the API spec. A Window is a root at
    /// once; any other node is not shown until it is inserted into a parent or
    /// becomes a root.
    pub fn create(&self, kind: WidgetKind) -> Result<NodeId, UsageError> {
        let one_window = !self
            .inner
            .info
            .capabilities
            .contains(&Capability::MultipleWindows);
        self.change(|tree| {
            if one_window && kind == WidgetKind::Window && tree.has_window() {
                return Err(UsageError::MissingCapability(Capability::MultipleWindows));
            }
            tree.create(kind)
        })
    }

    /// Sets a property. This never emits an event. A [bound](Self::bind)
    /// property no longer follows its signals.
    ///
    /// If the user has edited the same property and the turn has not handled
    /// that input yet, the edit replaces the value set here, and `change` is
    /// emitted as usual.
    pub fn set(
        &self,
        node: NodeId,
        property: PropertyId,
        value: impl Into<Value>,
    ) -> Result<(), UsageError> {
        let value = value.into();
        let effect = self.change(|tree| {
            tree.set(node, property, value)?;
            Ok(tree.bind(node, property, None))
        })?;
        self.unbind(effect);
        Ok(())
    }

    /// Makes `child` a child of `parent`, so that it is at `index` afterwards.
    /// A child that has a parent, the same or another one, is moved and keeps
    /// its platform control.
    pub fn insert(&self, parent: NodeId, child: NodeId, index: usize) -> Result<(), UsageError> {
        self.change(|tree| tree.insert(parent, child, Some(index)))
    }

    /// The same as [`insert`](Self::insert) after all other children.
    pub fn append(&self, parent: NodeId, child: NodeId) -> Result<(), UsageError> {
        self.change(|tree| tree.insert(parent, child, None))
    }

    /// Gives a node a context menu: a [`Menu`](WidgetKind::Menu) that opens at the pointer,
    /// or at the node, when the user asks for it there, as with the right button. Any node
    /// can have one that takes part in the layout, so all but a Window, a Dialog, a Message,
    /// a TableColumn, a Menu and a MenuItem.
    ///
    /// The Menu is no child of the node, but belongs to it and is destroyed with it. The
    /// one that the node has had is destroyed, also if `None` puts nothing in its place;
    /// [`detach`](Self::detach) takes a Menu away and keeps it. One that has a parent or
    /// belongs to another node is an error.
    ///
    /// Without the capability `menus` nothing shows it.
    pub fn set_context_menu(&self, node: NodeId, menu: Option<NodeId>) -> Result<(), UsageError> {
        match self.change(|tree| tree.set_context_menu(node, menu))? {
            Some(old) => self.destroy(old),
            None => Ok(()),
        }
    }

    /// The [context menu](Self::set_context_menu) of a node.
    pub fn context_menu(&self, node: NodeId) -> Result<Option<NodeId>, UsageError> {
        let tree = self.inner.tree.borrow();
        tree.node(node)?;
        Ok(tree.context_menu(node))
    }

    /// What names a node for assistive technology, apart from its own `text`: its
    /// `accessible_label`, or else the text of the Label whose `names` it is, or the
    /// `accessible_label` of that. Empty if there is neither.
    pub fn name(&self, node: NodeId) -> Result<String, UsageError> {
        let tree = self.inner.tree.borrow();
        tree.node(node)?;
        Ok(tree.name(node))
    }

    /// Takes a node with its subtree away from its parent, or from the roots, and a Menu
    /// from the node whose context menu it is.
    /// It stays alive, is not shown, and can be inserted again. Does nothing
    /// if the node has no parent and is no root. A Window or Dialog cannot be detached.
    pub fn detach(&self, node: NodeId) -> Result<(), UsageError> {
        self.change(|tree| tree.detach(node))
    }

    /// Makes a node without a parent a root, for a backend that shows it
    /// inside a foreign application. A Window always is one, and a Dialog becomes
    /// one when it is [opened](Self::open).
    pub fn add_root(&self, node: NodeId) -> Result<(), UsageError> {
        self.change(|tree| tree.add_root(node))
    }

    /// Shows a Dialog, a Message, an OpenDialog or a SaveDialog over a Window or a Dialog,
    /// its owner. It is a root at once, and on the screen after the current or next turn; nothing waits for it.
    ///
    /// While it is shown, the user can operate neither the owner nor any other window
    /// in front of which it is: of a Window and all that was opened over it, only the
    /// last one that is shown. Everything else goes on.
    ///
    /// It is open until it is destroyed, by [`close`](Self::close) for example, or
    /// together with its owner, and all but a Dialog by the first answer, after the
    /// handler for that. Opening it again before that is an error.
    ///
    /// Where the backend lacks the capability `file_dialogs`, an OpenDialog or a SaveDialog
    /// is cancelled in the current or next turn. That is no error.
    pub fn open(&self, node: NodeId, owner: NodeId) -> Result<(), UsageError> {
        self.change(|tree| tree.open(node, owner))?;
        let capabilities = self.inner.info.capabilities;
        if self.kind(node)?.is_file_dialog() && !capabilities.contains(&Capability::FileDialogs) {
            self.inner.answer_files(node, Files::Cancelled);
        }
        Ok(())
    }

    /// The buttons that a Message has: always the one that confirms, and those of the
    /// others that have a text. None for any other kind.
    pub fn answers(&self, node: NodeId) -> Result<Vec<Answer>, UsageError> {
        let tree = self.inner.tree.borrow();
        tree.node(node)?;
        Ok(tree.answers(node))
    }

    /// The root that a root was [opened](Self::open) over.
    pub fn owner(&self, node: NodeId) -> Result<Option<NodeId>, UsageError> {
        Ok(self.inner.tree.borrow().node(node)?.owner())
    }

    /// Destroys a node with its subtree, and what was opened over it. Their handles go stale, their
    /// handlers and effects are dropped, and no event is emitted, not even `closed` for a
    /// Window; see [`close`](Self::close) for that.
    pub fn destroy(&self, node: NodeId) -> Result<(), UsageError> {
        let removed = self.change(|tree| tree.destroy(node))?;
        self.drop_removed(node, removed);
        Ok(())
    }

    /// The same for what belongs to a row of a List, whose controls go later.
    pub(crate) fn destroy_of_row(&self, list: NodeId, node: NodeId) -> Result<(), UsageError> {
        let removed = self.change(|tree| tree.destroy_of_row(list, node))?;
        self.drop_removed(node, removed);
        Ok(())
    }

    /// Drops what the application has given these nodes, after the tree has been released.
    fn drop_removed(&self, node: NodeId, mut removed: Vec<Node>) {
        // What belongs to the rows of a List and is in no node goes too.
        for list in removed.iter_mut().filter_map(|node| node.list.take()) {
            self.drop_list(node, *list);
        }
        let effects = removed.iter().flat_map(|node| node.effects.iter().copied());
        let _effects = self.inner.signals.borrow_mut().remove_effects(effects);
    }

    /// Destroys the children of a node.
    pub fn clear(&self, node: NodeId) -> Result<(), UsageError> {
        for child in self.children(node)? {
            // What the handlers of one drop may have destroyed another, or moved
            // it to a place of its own.
            if self.parent(child) == Ok(Some(node)) {
                self.destroy(child)?;
            }
        }
        Ok(())
    }

    /// Closes a Window or Dialog: its `closed` handler runs in the current or next
    /// turn, and then the window is destroyed with its subtree. Until then
    /// everything in it can still be used, and closing it again does nothing.
    /// The Dialogs over it are closed with it, each before the window that it is over.
    pub fn close(&self, window: NodeId) -> Result<(), UsageError> {
        if self.change(|tree| tree.start_closing(window))? {
            self.inner.enqueue(Work::Closed(window));
        }
        Ok(())
    }

    /// Ends the application: closes every Window in the current or next turn, one
    /// after the other in the order of their creation, the Dialogs over each before
    /// it, and runs their `closed` handlers, but not those for `close_requested`. Then the application is
    /// finished. Calling it again does nothing.
    ///
    /// It takes effect after the handler or callback that is running and after the
    /// input that waits then, whose handlers run, so that the handlers for `closed`
    /// find what the user has typed. It does not wait for posted callbacks: those
    /// that have not run do not run any more, and are dropped with the application.
    /// Who wants something done before the end [posts](Poster::post) a callback that
    /// does it and then quits.
    ///
    /// A handler finds its own window and those whose turn is still to come.
    /// What it opens is not shown and does not keep the application: it is
    /// destroyed with the other roots, without a `closed`, in the same turn. So
    /// a handler that opens the next window when the user has closed one need
    /// not know why its window closes.
    ///
    /// Another thread calls [`Poster::quit`].
    pub fn quit(&self) {
        if self.inner.shared.start_quitting() {
            self.inner.request_turn();
        }
    }

    /// Gives a node the keyboard focus at the end of the current or next turn,
    /// when its control shows all changes. So a node that was just created can
    /// be focused at once. The last call before that counts.
    ///
    /// Without effect if the user could not focus the node either by then,
    /// because it is gone, not shown or not enabled, or if the platform refuses.
    /// A NativeHost passes the focus on to its widget, and refuses it if it is
    /// empty or nothing in it takes the focus.
    pub fn focus(&self, node: NodeId) -> Result<(), UsageError> {
        let kind = self.kind(node)?;
        if !kind.is_focusable() {
            return Err(UsageError::NotFocusable(kind));
        }
        self.inner.focus.set(Some(node));
        self.inner.request_turn();
        Ok(())
    }

    /// Scrolls every ScrollView that a node is in, no further than needed to show
    /// it, at the end of the current or next turn, when its control shows all
    /// changes. So the last line of a log can be shown as soon as it is added. In
    /// each ScrollView the last call before that counts. It comes after a
    /// [`focus`](Self::focus) in the same turn, which shows its node too.
    ///
    /// Without effect if the node is gone, not shown or in no ScrollView by then.
    /// The position is not kept: what changes later may move the node out of view.
    pub fn scroll_into_view(&self, node: NodeId) -> Result<(), UsageError> {
        let kind = self.kind(node)?;
        if !kind.is_item() && kind.only_in().is_empty() {
            return Err(UsageError::AlwaysRoot(kind));
        }
        let mut waiting = self.inner.scroll.borrow_mut();
        if waiting.last() != Some(&node) {
            waiting.push(node);
        }
        drop(waiting);
        self.inner.request_turn();
        Ok(())
    }

    /// Sets the handler for an event of a node, in place of the previous one.
    /// A node has at most one handler per event.
    ///
    /// Handlers run in a turn, one after the other and never inside another.
    /// A handler may replace or remove itself: it is dropped after it returns.
    pub fn set_handler(
        &self,
        node: NodeId,
        event: EventKind,
        handler: impl FnMut(&Event) + 'static,
    ) -> Result<(), UsageError> {
        // Lives until the tree has been released, also if it is refused.
        let handler: Handler = Rc::new(RefCell::new(handler));
        let _old = self.change(|tree| tree.set_handler(node, event, Some(&handler)))?;
        Ok(())
    }

    /// Removes the handler for an event of a node, if there is one.
    pub fn remove_handler(&self, node: NodeId, event: EventKind) -> Result<(), UsageError> {
        let _old = self.change(|tree| tree.set_handler(node, event, None))?;
        Ok(())
    }

    /// The nodes without a parent that are shown, in the order in which they
    /// became roots.
    pub fn roots(&self) -> Vec<NodeId> {
        self.inner.tree.borrow().roots().to_vec()
    }

    /// The kind of a node.
    pub fn kind(&self, node: NodeId) -> Result<WidgetKind, UsageError> {
        Ok(self.inner.tree.borrow().node(node)?.kind())
    }

    /// The parent of a node, if it has one. A [context menu](Self::set_context_menu) has none.
    pub fn parent(&self, node: NodeId) -> Result<Option<NodeId>, UsageError> {
        self.inner.tree.borrow().parent(node)
    }

    /// The children of a node, in order.
    pub fn children(&self, node: NodeId) -> Result<Vec<NodeId>, UsageError> {
        Ok(self.inner.tree.borrow().node(node)?.children.clone())
    }

    /// The current value of a property.
    pub fn property(&self, node: NodeId, property: PropertyId) -> Result<Value, UsageError> {
        let tree = self.inner.tree.borrow();
        let node = tree.node(node)?;
        node.check_property(property)?;
        Ok(node.value(property))
    }

    /// Whether a node has a handler for an event.
    pub fn has_handler(&self, node: NodeId, event: EventKind) -> Result<bool, UsageError> {
        let tree = self.inner.tree.borrow();
        let node = tree.node(node)?;
        node.check_event(event)?;
        Ok(node.handler(event).is_some())
    }

    /// Whether the last root is gone, or [`quit`](Self::quit) has closed the
    /// windows. An application that never had a root is not finished.
    pub fn is_finished(&self) -> bool {
        self.inner.has_quit.get() || self.inner.tree.borrow().is_finished()
    }

    /// Whether a turn is under way.
    pub fn is_in_turn(&self) -> bool {
        self.inner.in_turn.get()
    }

    /// Whether a turn has been requested and has not started yet. `false` after
    /// a turn means that the application has settled, or that the turn ended
    /// with [`TurnError::Unsettled`](crate::TurnError::Unsettled).
    pub fn is_turn_requested(&self) -> bool {
        self.inner.shared.is_turn_requested()
    }

    /// Whether the last turn has left posted callbacks to the next one, for lack of
    /// time (see [`POST_BUDGET`](crate::POST_BUDGET)). A tool that runs turns until
    /// the application has settled can tell by it that there is just much to do.
    pub fn is_behind(&self) -> bool {
        !self.inner.has_quit.get() && !self.inner.posted.borrow().is_empty()
    }

    /// The way for other threads to run something on the UI thread.
    pub fn poster(&self) -> Poster {
        Poster(Arc::clone(&self.inner.shared))
    }

    /// What the backend is and can do.
    pub fn backend_info(&self) -> &BackendInfo {
        &self.inner.info
    }

    /// Why an Image shows nothing. `None` for one that shows its picture or has
    /// none, and for every other node. While the platform decodes the file, which
    /// is until its root is [current](crate::Backend::is_current), the answer may
    /// be `None` as well.
    pub fn image_error(&self, node: NodeId) -> Result<Option<ImageFileError>, UsageError> {
        let is_sent = self.inner.tree.borrow().node(node)?.sent.created;
        if self.kind(node)? != WidgetKind::Image || !is_sent {
            return Ok(None);
        }
        let Value::Bytes(file) = self.property(node, PropertyId::Data)? else {
            return Ok(None);
        };
        if file.is_empty() {
            return Ok(None);
        }
        if let Err(error) = ImageFile::read(&file) {
            return Ok(Some(error));
        }
        let error = self
            .inner
            .with_backend(Caller::Core, |backend| backend.decode_error(node));
        Ok(error.flatten())
    }

    /// What the platform really shows for a node, see [`Backend::observe`].
    /// `None` also if no turn has sent the node yet.
    pub fn observe(&self, node: NodeId) -> Result<Option<Observed>, UsageError> {
        if !self.inner.tree.borrow().node(node)?.sent.created {
            return Ok(None);
        }
        if self.kind(node)?.is_file_dialog() {
            // The platform tells nothing of its dialog, which may belong to another process.
            let obstacle = self.inner.tree.borrow().obstacle(node);
            let is_hidden = matches!(obstacle, Some(Obstacle::Hidden));
            return Ok((!is_hidden).then(|| Observed {
                frame: Rect::default(),
                window_frame: Rect::default(),
                content_size: Size::default(),
                focused: false,
            }));
        }
        let observed = self
            .inner
            .with_backend(Caller::Core, |backend| backend.observe(node));
        Ok(observed.flatten())
    }

    /// Whether the user has to scroll to see anything of a node: it is shown, but
    /// nothing of it lies in the view of the ScrollViews that it is in.
    pub fn is_out_of_view(&self, node: NodeId) -> Result<bool, UsageError> {
        let views = self.inner.tree.borrow().views_around(node)?;
        if views.is_empty() {
            return Ok(false);
        }
        let Some(observed) = self.observe(node)? else {
            return Ok(false);
        };
        let all = observed.window_frame;
        let mut seen = all;
        for view in views {
            let Some(observed) = self.observe(view)? else {
                return Ok(false);
            };
            let insets = self.inner.call_backend(|backend| backend.insets(view));
            let frame = observed.window_frame;
            seen = seen.within(&frame.without(insets.unwrap_or_default()));
        }
        // Less than half a pixel is nothing to see. A node without a size is in
        // view if its place is.
        let is_gone = |seen: f64, all: f64| seen < all.min(0.5);
        Ok(is_gone(seen.width, all.width) || is_gone(seen.height, all.height))
    }

    /// Whether the platform shows a root as the last turn has sent it, see
    /// [`Backend::is_current`], no text is missing in the rows in view of a
    /// Table, and no row of a List still has to be built, in view or around it. Until then
    /// [`observe`](Self::observe) may tell of what it showed before.
    pub fn is_current(&self, root: NodeId) -> Result<bool, UsageError> {
        if !self.inner.tree.borrow().node(root)?.sent.created {
            return Ok(true);
        }
        if self.kind(root)?.is_file_dialog() {
            return Ok(true);
        }
        if self.lacks_rows(root) || self.lacks_list_rows(root) {
            return Ok(false);
        }
        let is_current = self
            .inner
            .with_backend(Caller::Core, |backend| backend.is_current(root));
        Ok(is_current.unwrap_or(false))
    }

    /// Has the platform draw a root that is not
    /// [current](Self::is_current), see [`Backend::request_drawing`]. Ask
    /// `is_current` afterwards, and [`watch`](Self::watch) for it to become so.
    /// That may never happen, for example while the user has minimized the
    /// window, so whoever waits needs a limit of its own.
    pub fn request_drawing(&self, root: NodeId) -> Result<(), UsageError> {
        if self.inner.tree.borrow().node(root)?.sent.created {
            self.inner
                .with_backend(Caller::Core, |backend| backend.request_drawing(root));
        }
        Ok(())
    }

    /// Calls `callback` at every [`Moment`] until it returns `Break`. For
    /// tools such as the inspection, which look at what the platform shows.
    ///
    /// It must neither run a turn nor change the application, and should not
    /// hold a clone of it, which would keep the application alive. It is
    /// dropped with the application.
    pub fn watch(&self, callback: impl FnMut(&Application, Moment) -> ControlFlow<()> + 'static) {
        self.inner.watchers.borrow_mut().push(Box::new(callback));
    }

    pub(crate) fn notify(&self, moment: Moment) {
        // Not borrowed while they run, as one may add another.
        let mut watchers = self.inner.watchers.take();
        watchers.retain_mut(|watcher| watcher(self, moment).is_continue());
        let added = self.inner.watchers.replace(watchers);
        self.inner.watchers.borrow_mut().extend(added);
    }

    /// The platform's name for the type of the widget in a NativeHost, see
    /// [`Backend::content_type`]. `None` also if no turn has sent the node yet.
    pub fn content_type(&self, node: NodeId) -> Result<Option<String>, UsageError> {
        if !self.inner.tree.borrow().node(node)?.sent.created {
            return Ok(None);
        }
        let name = self
            .inner
            .with_backend(Caller::Core, |backend| backend.content_type(node));
        Ok(name.flatten())
    }

    /// The frame that the core's layout has computed for a node, relative to
    /// its parent; for a root the size of its content area. The platform may
    /// show another one, see [`observe`](Self::observe).
    ///
    /// `None` with [`LayoutMode::Platform`](crate::LayoutMode::Platform), and
    /// for a node that was not laid out yet. One that has become invisible
    /// keeps its last frame.
    pub fn computed_frame(&self, node: NodeId) -> Result<Option<Rect>, UsageError> {
        self.inner.tree.borrow().node(node)?;
        Ok(self.inner.layout.frame(node))
    }

    /// Does what the user would do, through the platform control. The effect
    /// arrives as input, so it is complete after the next turn. An action the
    /// user could not perform is an error, and so is any action while changes
    /// wait for a turn, because the control does not show them yet.
    ///
    /// A node that is wholly out of view in a ScrollView is scrolled into view
    /// first, as the user would have to do, and for the focus also one that is
    /// partly out of view. An action that its kind does not have moves nothing.
    pub fn perform(&self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        if let Action::Resize { width, height } = *action {
            let is_length = |length: f64| length.is_finite() && length > 0.0;
            let given = [width, height];
            if given == [None, None] || !given.into_iter().flatten().all(is_length) {
                let reason = "a size needs a width or a height, finite and greater than 0";
                return Err(ActionError::Failed(reason.into()));
            }
        }
        // An option and a page are one line, and so is what an action chooses. A TextArea
        // gets the line breaks that it would have in the end.
        let normal = match (action, self.kind(node)) {
            (Action::SetValue(value), Ok(kind))
                if kind.has_options()
                    || matches!(kind, WidgetKind::TextArea | WidgetKind::Tabs) =>
            {
                let value = PropertyId::Value.normalize(kind, value.clone());
                Some(Action::SetValue(value))
            }
            _ => None,
        };
        let action = normal.as_ref().unwrap_or(action);
        self.check_reach(node, action)?;
        {
            let kind = self.kind(node);
            let kind = kind.map_err(|_| ActionError::StaleNode(node))?;
            action.check(kind)?;
            if kind == WidgetKind::MenuItem
                && !self.inner.info.capabilities.contains(&Capability::Menus)
            {
                return Err(ActionError::Unsupported);
            }
            if let Action::SetValue(Value::String(text)) = action
                && let Ok(Value::Strings(options)) = self.property(node, PropertyId::Options)
                && !options.contains(text)
            {
                let reason = format!("{text:?} is none of the options");
                return Err(ActionError::Failed(reason));
            }
        }
        if self.kind(node).is_ok_and(WidgetKind::is_file_dialog) {
            return self.answer_by_action(node, action);
        }
        if let Action::Answer(answer) = action
            && let Ok(answers) = self.answers(node)
            && !answers.contains(answer)
        {
            let names: Vec<_> = answers.iter().map(|there| there.name()).collect();
            let (asked, there) = (answer.name(), names.join(", "));
            let reason = format!("the Message has no button {asked}, only: {there}");
            return Err(ActionError::Failed(reason));
        }
        if let Action::SetValue(_) | Action::ClickPart(_) = action
            && self.kind(node) == Ok(WidgetKind::NativeHost)
        {
            // First, as nothing moves for an action that is refused.
            self.ask_host(node, action)?;
            if self.is_out_of_view(node) != Ok(false) {
                self.scroll_to(node);
            }
            return Ok(());
        }
        // Whether anybody hears the click is what its header shows.
        if self.kind(node) == Ok(WidgetKind::TableColumn)
            && self.has_handler(node, EventKind::Click) != Ok(true)
        {
            let reason = "the application does not hear a click on this header";
            return Err(ActionError::Failed(reason.into()));
        }
        let places = match self.kind(node) {
            Ok(WidgetKind::Table) => self.with_places(node, action)?,
            Ok(WidgetKind::Tabs) => match action {
                Action::SetValue(Value::String(name)) => Some(self.page_action(node, name)?),
                _ => None,
            },
            Ok(WidgetKind::List) => match action {
                Action::ScrollToKey(key) => {
                    let place = self.find_row(node, key).map_err(ActionError::Failed)?;
                    Some(Action::ScrollToRow(place))
                }
                _ => None,
            },
            _ => None,
        };
        let action = places.as_ref().unwrap_or(action);
        // An item of a context menu is reached at the node that has that.
        let place = self.inner.tree.borrow().shown_at(node);
        let views = self.inner.tree.borrow().views_around(place);
        let is_in_none = views.is_ok_and(|views| views.is_empty());
        match action {
            // About the rows, wherever the Table is.
            Action::ScrollToRow(_) => {}
            Action::ScrollTo if is_in_none || place != node => {
                return Err(ActionError::Unsupported);
            }
            Action::ScrollTo => {}
            _ if is_in_none => {}
            Action::Focus => self.scroll_to(node),
            // It may be so new that the platform has not laid it out.
            _ if self.is_out_of_view(place) != Ok(false) || self.observe(place) == Ok(None) => {
                self.scroll_to(place);
            }
            _ => {}
        }
        self.inner
            .with_backend(Caller::User, |backend| backend.perform(node, action))
            .unwrap_or(Err(ActionError::NotReady))
    }

    /// Whether the user can get at a node with this action.
    pub(crate) fn check_reach(&self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        let tree = self.inner.tree.borrow();
        tree.node(node).map_err(|_| ActionError::StaleNode(node))?;
        match tree.obstacle(node) {
            Some(Obstacle::Hidden) => Err(ActionError::Hidden),
            // The user can look at it.
            Some(Obstacle::Covered(_) | Obstacle::Disabled)
                if matches!(action, Action::ScrollTo | Action::ScrollToKey(_)) =>
            {
                Ok(())
            }
            Some(Obstacle::Covered(front)) => Err(ActionError::Covered(front)),
            Some(Obstacle::Disabled) => Err(ActionError::Disabled),
            None if tree.has_unsent() || self.inner.signals.borrow().is_pending() => {
                Err(ActionError::NotReady)
            }
            None => Ok(()),
        }
    }

    fn page_action(&self, tabs: NodeId, name: &str) -> Result<Action, ActionError> {
        let tree = self.inner.tree.borrow();
        let failed = |reason: String| Err(ActionError::Failed(reason));
        let Some(page) = tree.page_named(tabs, name) else {
            return failed(format!("there is no Tab {name:?}"));
        };
        let is_on = |page: &Node| page.value(PropertyId::Enabled) == Value::Bool(true);
        if !tree.node(page).is_ok_and(is_on) {
            return failed(format!("the Tab {name:?} is disabled"));
        }
        Ok(Action::ShowPage(page))
    }

    /// The page that Tabs show, one of their Tabs: the first that is visible and has their
    /// `value` as its `key`, or as its `text` without one, or else the first visible one.
    /// `None` if there is none. An error if the node is gone or of another kind.
    pub fn shown_page(&self, tabs: NodeId) -> Result<Option<NodeId>, UsageError> {
        let tree = self.inner.tree.borrow();
        let kind = tree.node(tabs)?.kind();
        match kind {
            WidgetKind::Tabs => Ok(tree.shown_page(tabs)),
            _ => Err(UsageError::NoSuchProperty {
                kind,
                property: PropertyId::Value,
            }),
        }
    }

    /// What the user does to an OpenDialog or a SaveDialog. The dialog of macOS is drawn by
    /// another process, so nothing here can operate it, and those of the other platforms
    /// change with their versions. So the answer goes beside the platform, whose dialog goes
    /// with the node.
    fn answer_by_action(&self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        let failed = |reason: &str| Err(ActionError::Failed(reason.into()));
        let is_save = self.kind(node) == Ok(WidgetKind::SaveDialog);
        let files = match action {
            Action::Close => Files::Cancelled,
            Action::SetValue(Value::String(path)) => Files::Chosen(vec![path.clone()]),
            Action::SetValue(Value::Strings(paths)) if !is_save => Files::Chosen(paths.to_vec()),
            Action::SetValue(_) if is_save => return failed("a SaveDialog takes one path"),
            Action::SetValue(_) => return failed("an OpenDialog takes a path or a list of them"),
            _ => return Err(ActionError::Unsupported),
        };
        if let Files::Chosen(paths) = &files {
            let several = self.property(node, PropertyId::Multiple) == Ok(Value::Bool(true));
            if paths.is_empty() || paths.iter().any(String::is_empty) {
                return failed("a path is missing; \"close\" chooses nothing");
            }
            // No platform has one, and C would read another path, the part before it.
            if paths.iter().any(|path| path.contains('\0')) {
                return failed("a path cannot contain NUL");
            }
            if paths.len() > 1 && !several {
                return failed("only one can be chosen, as \"multiple\" is false");
            }
        }
        self.inner.answer_files(node, files);
        Ok(())
    }

    /// Before another action, which is refused itself if the node cannot be shown.
    pub(crate) fn scroll_to(&self, node: NodeId) {
        let _ = self.inner.with_backend(Caller::User, |backend| {
            backend.perform(node, &Action::ScrollTo)
        });
    }

    /// A picture of a node, see [`Backend::capture`]. An error if nothing of it is
    /// [in view](Self::is_out_of_view).
    pub fn capture(&self, node: NodeId) -> Result<Image, CaptureError> {
        match self.inner.tree.borrow().node(node) {
            Err(_) => return Err(CaptureError::StaleNode(node)),
            Ok(state) if !state.sent.created => return Err(CaptureError::NotReady),
            Ok(_) => {}
        }
        if self.kind(node).is_ok_and(WidgetKind::is_file_dialog) {
            let reason = "the dialog for files is the platform's, and there is no picture of it";
            return Err(CaptureError::Failed(reason.into()));
        }
        if self.is_out_of_view(node) == Ok(true) {
            let reason = "the node is out of view, scroll to it first";
            return Err(CaptureError::Failed(reason.into()));
        }
        self.inner
            .with_backend(Caller::Core, |backend| backend.capture(node))
            .unwrap_or(Err(CaptureError::NotReady))
    }

    /// Changes the tree and makes sure that a turn follows.
    pub(crate) fn change<T>(
        &self,
        change: impl FnOnce(&mut Tree) -> Result<T, UsageError>,
    ) -> Result<T, UsageError> {
        let (result, has_unsent) = {
            let mut tree = self.inner.tree.borrow_mut();
            (change(&mut tree), tree.has_unsent())
        };
        if has_unsent {
            self.inner.request_turn();
        }
        result
    }
}

/// Whether `id` can be the id of an application, such as `org.example.Notes`,
/// by which the platform knows it. The rule is that of GLib, for every platform:
/// at least two parts with a `.` between them, each of ASCII letters, digits,
/// `_` and `-` and without a digit at its beginning.
pub fn is_application_id(id: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let is_part = |part: &str| {
        part.starts_with(|c: char| is_allowed(c) && !c.is_ascii_digit())
            && part.chars().all(is_allowed)
    };
    id.len() <= 255 && id.contains('.') && id.split('.').all(is_part)
}

impl Inner {
    /// An answer to an OpenDialog or a SaveDialog that does not come from the platform.
    fn answer_files(&self, node: NodeId, files: Files) {
        self.enqueue(Work::Input {
            event: InputEvent::Files { node, files },
            echo: false,
            seen: None,
        });
    }

    /// Adds work to the current turn, or requests one.
    pub fn enqueue(&self, work: Work) {
        self.queue.borrow_mut().push_back(work);
        self.request_turn();
    }

    /// A turn under way continues until nothing is left, so it needs no other.
    pub fn request_turn(&self) {
        if !self.in_turn.get() {
            self.shared.request_turn();
        }
    }

    /// Whether input pushed now cannot come from the user.
    pub fn is_echo(&self) -> bool {
        self.in_backend.get() == Some(Caller::Core)
    }

    /// Whether a call to the backend is under way.
    pub fn is_backend_busy(&self) -> bool {
        self.in_backend.get().is_some()
    }

    pub fn call_backend<T>(&self, call: impl FnOnce(&mut dyn Backend) -> T) -> Option<T> {
        self.with_backend(Caller::Core, call)
    }

    /// Returns `None` inside another call to the backend.
    pub(crate) fn with_backend<T>(
        &self,
        caller: Caller,
        call: impl FnOnce(&mut dyn Backend) -> T,
    ) -> Option<T> {
        let result = {
            let mut backend = self.backend.try_borrow_mut().ok()?;
            self.in_backend.set(Some(caller));
            // Also when a panic unwinds that a binding catches.
            let _reset = OnDrop(|| self.in_backend.set(None));
            call(backend.as_mut())
        };
        if !self.in_turn.get() {
            self.repeat_refused_turn();
        }
        Some(result)
    }

    /// A platform may run its loop inside a call, a modal dialog for example.
    /// The turn it asked for then was refused, but is still due.
    pub fn repeat_refused_turn(&self) {
        if self.refused.take() {
            self.shared.repeat_request();
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // First, so that nothing can be posted while the callbacks are dropped.
        let waiting = self.shared.close();
        // In the order in which they were posted.
        drop(self.posted.take());
        drop(waiting);
    }
}

pub(crate) struct OnDrop<F: FnMut()>(pub F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}
