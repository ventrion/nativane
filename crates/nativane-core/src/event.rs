//! Input events, which go from the backend to the core, and events, which go
//! from the core to the application's handlers.

use std::cell::{OnceCell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use crate::application::{Application, Inner, Moment};
use crate::focus::TabOrder;
use crate::turn::Work;
use crate::{
    Answer, EventKind, EventSignature, MenuRole, NodeId, RootSizes, Shortcut, Size, TurnError,
    UsageError, Value, WidgetKind,
};

/// What a handler is told.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// The node that emits the event.
    pub node: NodeId,
    /// The kind of the event.
    pub kind: EventKind,
    /// The value it carries, if its [`EventSignature`] has one.
    pub value: Option<Value>,
}

/// An application's handler. It is shared so that it can run, and outlive its
/// node or its replacement, while nothing in the core is borrowed.
pub(crate) type Handler = Rc<RefCell<dyn FnMut(&Event)>>;

/// Something the user did to a platform control.
#[derive(Clone, Debug, PartialEq)]
pub enum InputEvent {
    /// The user changed the value the control holds: the text of a TextInput
    /// or a TextArea, the state of a Checkbox or a Toggle, or the number of a Slider. The
    /// property it belongs to is the one the [`EventSignature`] of the node's
    /// kind names.
    Edit {
        /// The edited node.
        node: NodeId,
        /// The whole new value, not the difference.
        value: Value,
    },
    /// The user selected other rows of a Table. The control shows them already.
    SelectRows {
        /// The table.
        node: NodeId,
        /// All that are selected now, by their place in the last
        /// [`Op::SetRows`](crate::Op::SetRows), in any order. The core knows
        /// which record was there, also if the records have changed since.
        rows: Arc<[Range<usize>]>,
    },
    /// The user chose a page of Tabs. The control shows it already.
    ShowPage {
        /// The Tabs.
        node: NodeId,
        /// The Tab.
        page: NodeId,
    },
    /// The user activated a Button, or the header of a TableColumn that is
    /// [clickable](crate::Op::SetClickable), by pointer, keyboard or otherwise.
    Click {
        /// The button.
        node: NodeId,
    },
    /// The user confirmed a TextInput, usually with the Enter key. Without a handler
    /// for `submit` the core presses the primary Button of the root instead. For a
    /// Table it is a double click on a row, and never that. A row that is not selected
    /// yet is selected first, with a `SelectRows` before this.
    Submit {
        /// The text input or table.
        node: NodeId,
    },
    /// The user pressed Enter in a root, and no control took the key: the focus is
    /// neither on a Button, nor on a TextInput, which reports `Submit`, nor in a
    /// NativeHost, nor in anything that is open, such as a list. The core presses the
    /// primary Button, if there is one, and confirms a Message.
    ///
    /// With the focus in a Table, it names that, whatever is selected and whether or
    /// not anybody hears `submit`: the core knows whether the Table has a use for it.
    Enter {
        /// The root, or the table.
        node: NodeId,
    },
    /// The user asked to close a Window or Dialog, a Dialog also with Escape. The
    /// platform must leave it open: the core sends `Destroy` if it is to go.
    ///
    /// For a Message it is Escape or a close button of the platform, and the core
    /// decides which button it stands for, if any.
    CloseRequested {
        /// The window, or the message.
        node: NodeId,
    },
    /// The platform has closed the dialog of an OpenDialog or a SaveDialog, which the user
    /// has answered. It is so also if another window is in front of it by then.
    Files {
        /// The dialog.
        node: NodeId,
        /// What came of it.
        files: Files,
    },
    /// An agent asks something of the widget in a NativeHost. Only the core makes it.
    Ask {
        /// The host.
        node: NodeId,
        /// `SetValue` or `ClickPart`.
        event: EventKind,
        /// The value, or the name of the part.
        text: String,
    },
    /// The user pressed a button of a Message. The platform must leave it open, as with
    /// `CloseRequested`; the first answer counts, and every later one is dropped. With
    /// the focus on none of its buttons, Enter is `Enter`.
    Answer {
        /// The message.
        node: NodeId,
        /// The button.
        answer: Answer,
    },
}

/// What came of an OpenDialog or a SaveDialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Files {
    /// The full paths of what the user has chosen. Never empty, and one for a SaveDialog.
    Chosen(Vec<String>),
    /// The user has chosen nothing.
    Cancelled,
    /// The user has chosen something of which at least one has no path that is a text: its
    /// name is not valid Unicode, or it is at a place that the platform reaches without a
    /// path. These are the names of those, as well as they can be shown. The core
    /// tells the user, and to the application the dialog was cancelled.
    WithoutPath(Vec<String>),
    /// The platform could not show the dialog, and says why. To the application it was
    /// cancelled.
    Failed(String),
}

impl InputEvent {
    /// The node the user acted on.
    pub const fn node(&self) -> NodeId {
        match self {
            InputEvent::Edit { node, .. }
            | InputEvent::SelectRows { node, .. }
            | InputEvent::ShowPage { node, .. }
            | InputEvent::Click { node }
            | InputEvent::Submit { node }
            | InputEvent::Enter { node }
            | InputEvent::Files { node, .. }
            | InputEvent::Answer { node, .. }
            | InputEvent::Ask { node, .. }
            | InputEvent::CloseRequested { node } => *node,
        }
    }

    /// The event it becomes on a node of this kind, if it fits the kind.
    pub(crate) fn signature(&self, kind: WidgetKind) -> Option<EventSignature> {
        match self {
            // A kind has at most one editable property; a test checks this.
            InputEvent::SelectRows { .. } if kind != WidgetKind::Table => None,
            InputEvent::ShowPage { .. } if kind != WidgetKind::Tabs => None,
            InputEvent::Edit { .. } if kind == WidgetKind::Tabs => None,
            InputEvent::Edit { .. }
            | InputEvent::SelectRows { .. }
            | InputEvent::ShowPage { .. } => {
                let mut events = kind.events().iter().copied();
                events.find(|event| event.property.is_some())
            }
            InputEvent::Click { .. } => kind.event(EventKind::Click),
            InputEvent::Submit { .. } => kind.event(EventKind::Submit),
            InputEvent::Enter { .. } => None,
            InputEvent::Files { files, .. } if kind.is_file_dialog() => kind.event(match files {
                Files::Chosen(paths) if !paths.is_empty() => EventKind::Confirm,
                _ => EventKind::Cancel,
            }),
            InputEvent::Files { .. } => None,
            InputEvent::CloseRequested { .. } => kind.event(EventKind::CloseRequested),
            InputEvent::Answer { answer, .. } => kind.event(answer.event()),
            InputEvent::Ask { event, .. } if kind == WidgetKind::NativeHost => kind.event(*event),
            InputEvent::Ask { .. } => None,
        }
    }
}

/// The backend's connection to the core, given to it at construction.
///
/// It belongs to the UI thread and does not keep the application alive, so
/// the backend may clone it into any platform callback. While the backend is
/// still being built there is no application yet, and the sink does nothing.
#[derive(Clone)]
pub struct InputSink(Rc<OnceCell<Weak<Inner>>>);

impl InputSink {
    pub(crate) fn new() -> Self {
        InputSink(Rc::default())
    }

    /// Called once, when the application exists.
    pub(crate) fn connect(&self, inner: &Rc<Inner>) {
        let _ = self.0.set(Rc::downgrade(inner));
    }

    /// Queues what the user did and requests a turn. It never runs
    /// application code, so a platform callback may call it at any time.
    ///
    /// Push events in the order in which they happened. Input for a node that
    /// is destroyed by the time it is handled is dropped without an error, as
    /// is everything once the application no longer exists.
    pub fn push(&self, event: InputEvent) {
        if let Some(app) = self.application() {
            let echo = app.inner.is_echo();
            let seen = if echo {
                None
            } else {
                app.inner.seen_rows(&event)
            };
            app.inner.enqueue(Work::Input { event, echo, seen });
        }
    }

    /// The least and the natural size of an embedded Window (section 6 of the
    /// architecture document), for a platform that asks before it gives a widget a size.
    /// `width` is the one that the heights are for, and without it they are for the natural
    /// one. A width below the least one counts as that. Nothing is sent, and no size changes.
    ///
    /// It asks the backend for measurements, so there is no answer, `None`, while one
    /// of its methods is running. An invisible root asks for nothing. After a change the
    /// answer may be another one, which is seen at the end of the turn.
    pub fn measure_root(&self, root: NodeId, width: Option<f64>) -> Option<RootSizes> {
        self.application()?.inner.measure_root(root, width)
    }

    /// The same as [`Application::quit`].
    pub fn quit(&self) {
        if let Some(app) = self.application() {
            app.quit();
        }
    }

    /// The platform has taken away what an embedded Window was shown in. It closes as with
    /// [`Application::close`], and nobody is asked. Not for a backend to call out of one of
    /// its methods.
    pub fn close(&self, window: NodeId) {
        if let Some(app) = self.application() {
            // One that is gone already is what was wanted.
            let _ = app.close(window);
        }
    }

    /// Reports the size, in logical pixels, of the content area of a root:
    /// a Window, or another root that the application embeds somewhere. Call
    /// it whenever the platform has given a root a size of its own, the first
    /// time or a new one: the user resized the window, or the platform did not
    /// take the size that [`Op::SetFrame`](crate::Op::SetFrame) asked for.
    /// The size is not sent back, except as the first frame of a root.
    ///
    /// Outside a turn and outside a call to the backend, the core computes the
    /// layout and calls `measure` and `apply` before this returns, so that a
    /// platform that allocates sizes synchronously gets its frames without a
    /// delay. Those calls come from inside this function, so it must not be
    /// called while the backend's state is borrowed. An error is what a turn
    /// would return. During a turn or a call to the backend the size is only
    /// recorded, and the turn under way or a requested one computes the
    /// layout.
    ///
    /// Does nothing for a node that has a parent, with platform layout and
    /// once the application no longer exists. The size of a node without a
    /// parent that is not a root yet is used once it becomes one. A Window
    /// that has not had its first frame still opens with the size that the
    /// application asked for.
    pub fn resize(&self, node: NodeId, size: Size) -> Result<(), TurnError> {
        self.application()
            .map_or(Ok(()), |app| app.inner.resize(node, size))
    }

    /// Reports the rows of a Table or a List that are in view, wholly or in part, counted
    /// from 0. Call it whenever that has changed, whatever the reason: the user has
    /// scrolled, the control has another size, there are fewer rows. So this is no
    /// input, and unlike input it may come out of a call to the backend.
    ///
    /// It only records them. If texts or rows are missing, a turn follows, or the one under
    /// way goes on, and an [`Op::SetRows`](crate::Op::SetRows) or
    /// [`Op::SetListRows`](crate::Op::SetListRows) brings them. What comes must not change which rows are in view, so all rows are equally high. Should a
    /// backend report others each time nevertheless, the core stops answering after a few
    /// times.
    pub fn rows_in_view(&self, table: NodeId, rows: Range<usize>) {
        if let Some(app) = self.application() {
            app.inner.set_rows_in_view(table, rows);
        }
    }

    /// Says that every answer of `measure` is out of date, because the fonts
    /// or the scale factor changed for example. Requests a turn, which
    /// measures again.
    pub fn invalidate_measurements(&self) {
        if let Some(app) = self.application() {
            app.inner.invalidate_measurements();
        }
    }

    /// The same for the control of one node: the widget in a NativeHost asks
    /// for another size, or was replaced. Does nothing for a node that was not
    /// measured yet.
    pub fn invalidate_measurement(&self, node: NodeId) {
        if let Some(app) = self.application() {
            app.inner.invalidate_measurement(node);
        }
    }

    /// Says that a root has become [current](crate::Backend::is_current) after
    /// [`Backend::request_drawing`](crate::Backend::request_drawing). Those who
    /// wait look at the platform before this returns, so call it when the
    /// platform has drawn and nothing has changed since, and not while the
    /// backend's state is borrowed. It runs no application code and no turn, so
    /// a platform callback may call it.
    ///
    /// During a turn or a call to the backend it does nothing: those who wait
    /// look again after the next turn.
    pub fn drawn(&self) {
        if let Some(app) = self.application()
            && !app.inner.in_turn.get()
            && !app.inner.is_backend_busy()
        {
            app.find_heights();
            app.notify(Moment::Drawn);
        }
    }

    /// Whether a platform widget can be put into a node: it is a NativeHost
    /// of this application. For the function of a backend with which the
    /// application attaches one, which may come before the `Create` of the
    /// node.
    pub fn check_host(&self, node: NodeId) -> Result<(), UsageError> {
        let app = self.application().ok_or(UsageError::ApplicationGone)?;
        match app.kind(node)? {
            WidgetKind::NativeHost => Ok(()),
            kind => Err(UsageError::NotAHost(kind)),
        }
    }

    /// The items in the Menus of a window that the user can operate at this moment, with
    /// their shortcuts, in the order in which they are tried: each shortcut is there once.
    /// For a backend that has to find out what a pressed key means. Empty while a Dialog
    /// or a Message is in front of the window.
    ///
    /// `of_role` says which shortcut the platform has for an item with this role, where
    /// the application has set none. For those keys that the control with the focus takes
    /// itself, as it does `Ctrl+C`, it is `None`. Ask [`WidgetKind::keeps`] before one of
    /// them is chosen.
    pub fn shortcuts(
        &self,
        root: NodeId,
        of_role: impl Fn(MenuRole) -> Option<Shortcut>,
    ) -> Vec<(NodeId, Shortcut)> {
        self.application().map_or(Vec::new(), |app| {
            app.inner.tree.borrow().shortcuts(root, of_role)
        })
    }

    /// The context menu that opens when the user asks for one at a node, with the node that
    /// has it: the node itself, or the nearest one around it. A node that is disabled, or in
    /// something disabled, is passed over, and so is a Menu that is hidden or disabled or
    /// has no visible entry. `None` if none is left, or while a Dialog or a Message is in
    /// front of the window.
    ///
    /// The answer is about the tree as it is at this moment. Where the request for the menu
    /// also changes something, as a right click selects the row of a Table, the backend lets
    /// a turn handle that before it asks.
    pub fn context_menu_at(&self, node: NodeId) -> Option<(NodeId, NodeId)> {
        self.application()
            .and_then(|app| app.inner.tree.borrow().context_menu_at(node))
    }

    /// Which control gets the focus when a Dialog comes up, given `first`, the first
    /// control in it that takes the focus, in the platform's own order of Tab.
    ///
    /// A Button with the focus presses itself on Enter, so where `first` is a Button, it
    /// is the primary Button of the Dialog, if there is one that can be pressed. Else it
    /// is `first`. It may be called during a call to the backend.
    pub fn initial_focus(&self, first: NodeId) -> NodeId {
        self.application()
            .map_or(first, |app| app.inner.tree.borrow().initial_focus(first))
    }

    /// Where Tab goes in a root in which nothing has the focus, as the control that had it
    /// was disabled, hidden or taken away: on from the place where it was, by the order of
    /// the tree as it is now. `None` if there is no such place, and Tab begins anew.
    ///
    /// A backend that reports what has the focus with
    /// [`Backend::focused`](crate::Backend::focused) asks this when the user presses Tab
    /// and nothing in the root has the focus, and gives it to the first of these nodes
    /// that takes it, in a NativeHost to the first thing in it, or the last with Shift. It
    /// may be called during a call to the backend.
    pub fn tab_order(&self, root: NodeId) -> Option<TabOrder> {
        self.application().and_then(|app| app.tab_order(root))
    }

    /// The same from a node, whatever has the focus: for a platform that has no Tab of its
    /// own. From a root it is the whole tree.
    pub fn tab_order_from(&self, node: NodeId) -> TabOrder {
        self.application()
            .map_or_else(TabOrder::default, |app| app.tab_order_from(node))
    }

    /// The control of a node has lost the focus without a batch, and nothing got it, as
    /// when the application takes the widget out of a NativeHost. What a batch does to the
    /// focus, the core sees by itself.
    pub fn focus_lost(&self, node: NodeId) {
        if let Some(app) = self.application() {
            app.note_lost_focus(node);
        }
    }

    /// Something has got the focus in the window that a root is in, so the place of
    /// [`tab_order`](Self::tab_order) counts no more. The core asks itself before and after
    /// each batch what has it in the root. This is for a focus that may come and go between
    /// two of them, as in a NativeHost, or around an embedded root, also in another one there.
    pub fn focus_gained(&self, root: NodeId) {
        if let Some(app) = self.application() {
            app.forget_place(root);
        }
    }

    /// Whether this is the sink of an application. So a function that is given
    /// the application finds its backend.
    pub fn belongs_to(&self, app: &Application) -> bool {
        let own = self.0.get();
        own.is_some_and(|own| std::ptr::eq(own.as_ptr(), Rc::as_ptr(&app.inner)))
    }

    /// The same as [`Application::run_turn`]. The platform loop calls it for
    /// every requested turn. Does nothing once the application no longer
    /// exists.
    pub fn run_turn(&self) -> Result<(), TurnError> {
        self.application().map_or(Ok(()), |app| app.run_turn())
    }

    /// The same as [`Application::is_finished`], and `true` once the
    /// application no longer exists. The platform loop asks after every turn
    /// and ends when it is `true`.
    pub fn is_finished(&self) -> bool {
        let is_connected = self.0.get().is_some();
        is_connected && self.application().is_none_or(|app| app.is_finished())
    }

    /// How many posted callbacks have run since the start. Together with
    /// [`posted`](Self::posted), a loop that is to end by itself can tell whether
    /// what waited at some moment has been done.
    pub fn posted_run(&self) -> u64 {
        self.application()
            .map_or(0, |app| app.inner.posted_run.get())
    }

    /// How many callbacks have been posted since the start: those that have run and
    /// those that wait.
    pub fn posted(&self) -> u64 {
        self.application().map_or(0, |app| {
            let waiting = app.inner.posted.borrow().len() + app.inner.shared.posted();
            app.inner.posted_run.get() + waiting as u64
        })
    }

    fn application(&self) -> Option<Application> {
        let inner = self.0.get()?.upgrade()?;
        Some(Application { inner })
    }
}
