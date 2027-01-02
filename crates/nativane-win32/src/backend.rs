//! The state of the backend and its implementation of [`Backend`].
//!
//! No borrow of the state is held while Windows or the core is called, because
//! both call back: Windows tells a window at once what a call does to it, and the
//! core comes out of `resize`.
//!
//! An op changes the state alone. What the controls have to follow of it is done
//! once, at the end of the batch: so a node that moves within its window keeps its
//! control where it is, with the focus.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;

use nativane_core::{
    Action, ActionError, Answer, Application, Backend, BackendError, BackendInfo, Capability,
    CaptureError, CopyRequest, EnumValue, Image, ImageFileError, InputEvent, InputRequest,
    InputSink, Insets, LayoutMode, MeasureRequest, NodeId, Observed, Op, PasteRequest, Pictures,
    PropertyId, Rect, Size, SliderMove, Strings, TextStyle, TurnError, Value, WidgetKind,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    BN_CLICKED, BN_KILLFOCUS, BN_SETFOCUS, CBN_CLOSEUP, CBN_DROPDOWN, CBN_SELCHANGE,
    CBN_SELENDCANCEL, CBN_SELENDOK, EN_CHANGE, EN_SETFOCUS,
};

use crate::context_menu::Asked;
use crate::controls::{self, Control, FontSet, Look, Range};
use crate::dialog::Opened;
use crate::embedded::Embedded;
use crate::event_loop::{FLUSH, Requests};
use crate::files::FileDialog;
use crate::groups::{Extent, Group, Groups, WantedGroup};
use crate::host::Content;
use crate::image;
use crate::list::{Item, List, Part, is_row};
use crate::menu::{ItemIds, MenuEntry};
use crate::message::Question;
use crate::scale::{MAX_SIZE, Scale};
use crate::scroll::{Port, Scroll};
use crate::sys::{
    self, Area, Class, Clipboard, Colors, Composition, FontKey, Move, Names, OpenFiles, Picture,
    Popup, Sort, Styles, Theme, Watch,
};
use crate::table::{Column, Table};
use crate::tabs::Pages;
use crate::window::Window;

/// By which other backends are told apart.
pub(crate) const NAME: &str = "win32";

/// Whether this backend does not have a kind yet. The place of such a node stays
/// empty: neither it nor what is in it is shown. The API spec has the list, and
/// only while a milestone is built.
pub(crate) fn is_unfinished(kind: WidgetKind) -> bool {
    kind.unfinished().contains(&NAME)
}

thread_local! {
    /// The backends of this thread, for the loop to find.
    static BACKENDS: RefCell<HashMap<u64, Weak<Shared>>> = RefCell::default();
}

/// What the user does with a control or a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Click,
    /// The control has another text or mark, or the user has chosen another option.
    Change,
    Submit,
    /// Enter in a window, which no control has taken.
    Enter,
    Close,
    /// A button of a Message.
    Answer(Answer),
}

pub(crate) struct Node {
    pub kind: WidgetKind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub context_menu: Option<NodeId>,
    /// As the core has sent it, but for a Window the size that it has.
    pub frame: Rect,
    pub has_frame: bool,
    pub visible: bool,
    enabled: bool,
    pub text: String,
    placeholder: String,
    pub wraps: bool,
    style: TextStyle,
    is_primary: bool,
    pub label: String,
    pub description: String,
    padding: [f64; 4],
    /// Of a Slider or a ProgressBar.
    range: Range,
    /// What the user can edit, as the core knows it. Of a Select or a RadioGroup it
    /// is what the user has chosen as soon as that is so.
    pub value: Option<Value>,
    options: Strings,
    /// Of a Select, a RadioGroup or Tabs: the user has chosen the value or the page, and
    /// the core does not know yet.
    pub is_untold: bool,
    /// Of Tabs.
    pub pages: Pages,
    /// Of a Select whose list closes: the user has taken an option.
    is_taken: bool,
    /// Of a TextInput: whether its text was written since it had the focus last, so
    /// that the caret is nowhere in particular.
    is_caret_loose: bool,
    composition: Composition,
    /// Of a ScrollView or a List.
    pub scroll: Scroll,
    /// Of a List.
    pub list: List,
    /// Of a row of a List: the window around it.
    pub item: Option<Item>,
    /// Of a Table.
    pub table: Table,
    /// Of a TableColumn.
    pub column: Column,
    /// Of a Menu, a MenuItem or a Separator in a Menu.
    pub entry: MenuEntry,
    /// Of a kind that has one, if the node is or was in a window.
    pub control: Option<Control>,
    /// Of a Column, a Row or a Grid with a name, once somebody has asked for it.
    pub group: Option<Group>,
    /// Of an Image.
    pub image: image::Image,
    /// Of a Window, a Dialog or a Message.
    pub window: Option<Window>,
    /// Of a Message.
    pub question: Option<Question>,
    /// Of an OpenDialog or a SaveDialog.
    pub files: Option<FileDialog>,
}

impl Node {
    /// Whether the application would have what is a window of its own on the screen. The
    /// core has no frame for what is only answered.
    pub fn is_wanted(&self) -> bool {
        self.visible && (self.has_frame || self.kind.is_answered())
    }

    /// Whether a Dialog, or what is opened like one, is on the screen.
    pub fn is_up(&self) -> bool {
        let files = self.files.as_ref();
        self.window.as_ref().is_some_and(|window| window.is_up)
            || files.is_some_and(|files| files.shown.is_some())
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn is_checked(&self) -> bool {
        self.value == Some(Value::Bool(true))
    }

    /// Whether what is in it may be shown in the content area.
    pub fn shows_children(&self) -> bool {
        self.visible && self.kind != WidgetKind::Menu && !is_unfinished(self.kind)
    }
}

pub(crate) struct Shared {
    /// For an application with a loop of its own: none for one within a program.
    awareness: RefCell<Option<sys::Awareness>>,
    pub id: u64,
    pub sink: InputSink,
    pub requests: Arc<Requests>,
    /// A window that is never shown. It has the controls that are in no window, as
    /// Windows has none without one, is told of the settings of the user, and
    /// wakes the loop.
    pub hub: HWND,
    pub nodes: RefCell<HashMap<NodeId, Node>>,
    /// The Dialogs that are open, in this order.
    pub opened: RefCell<Vec<Opened>>,
    /// The threads of dialogs for files that are closing.
    pub leaving: RefCell<Vec<JoinHandle<()>>>,
    /// The nodes of the controls and windows, by the number of the handle.
    pub handles: RefCell<HashMap<isize, NodeId>>,
    /// The windows in the Lists and those of the groups, which are no control of a node, in
    /// the same way.
    pub parts: RefCell<HashMap<isize, Part>>,
    /// The windows of rows that are gone, which wait in the hub while a control that was
    /// made in one of them lives.
    pub kept_rows: RefCell<Vec<HWND>>,
    /// By the scale.
    fonts: RefCell<HashMap<u32, Rc<FontSet>>>,
    theme: RefCell<Rc<Theme>>,
    /// That of the pages of Tabs.
    page_theme: RefCell<Rc<Theme>>,
    /// How many methods of [`Backend`] are running, `perform` not counted.
    pub busy: Cell<u32>,
    /// Whether `perform` is running.
    pub is_acting: Cell<bool>,
    /// How many times the core is being told a size.
    pub resizing: Cell<u32>,
    pub item_ids: RefCell<ItemIds>,
    /// The context menu that is open.
    pub open_menu: Cell<Option<NodeId>>,
    pub asked_menu: Cell<Option<Asked>>,
    /// The key that has chosen an item of a menu, by its number, for as long as it may
    /// be held.
    pub chosen_key: Cell<Option<u16>>,
    /// Real input that arrived during one of the methods.
    pub held: RefCell<Vec<(NodeId, Signal)>>,
    /// The node whose control gets a value of the core: what it tells of that is
    /// no input.
    writing: Cell<Option<NodeId>>,
    /// The windows of the application in the NativeHosts, also before the turn that
    /// creates the control of the host.
    pub contents: RefCell<HashMap<NodeId, Content>>,
    /// Whether the backend itself moves one of these.
    pub is_placing: Cell<bool>,
    /// NativeHosts and Tables to be measured again once no method is running.
    pub resized: RefCell<HashSet<NodeId>>,
    errors: RefCell<Vec<TurnError>>,
    on_error: RefCell<Option<ErrorHandler>>,
    has_failed: Cell<bool>,
    /// The room of the scroll bars, at the scale of 96 dpi.
    bars: Cell<(i32, i32)>,
    /// The font of the menus and the height of a line of a bar, as the windows have
    /// been sized for them.
    pub menu_font: Cell<(FontKey, i32)>,
    pub pictures: Pictures<Arc<Picture>>,
    pub styles: Styles,
    pub names: Names,
    clipboard: RefCell<Clipboard>,
    /// The Windows that are in a window of the program around, also before the turn that
    /// creates them.
    pub embedded: RefCell<HashMap<NodeId, Embedded>>,
    /// Those that are closed, until the turn is over.
    pub emptied: RefCell<Vec<Embedded>>,
    /// Whether what is around them has changed while a method was running.
    pub is_outdated: Cell<bool>,
    /// Whether the containers with a name have their windows.
    pub groups: Cell<Groups>,
    /// Tells when the user lets go of what the groups wait for.
    pub release: RefCell<Option<sys::Release>>,
    /// The windows of containers that are no groups any more, until the controls are where
    /// they belong, see [`follow`](Self::follow).
    pub spent_groups: RefCell<Vec<HWND>>,
    /// Whether groups have come or gone since the controls were put in order.
    pub is_unordered: Cell<bool>,
    /// Whether one closes as the window around it is destroyed. The loop of the program may
    /// be about to end.
    pub is_losing: Cell<bool>,
    /// Whether the loop is that of the program around, see [`start`](crate::start).
    pub is_guest: Cell<bool>,
    pub watch: RefCell<Option<Rc<Watch>>>,
    /// Is called after each turn, unless that is inside of another.
    pub after_turn: RefCell<Option<Rc<dyn Fn()>>>,
    #[cfg(feature = "host-input")]
    pub host_input: crate::host_input::HostInput,
}

type ErrorHandler = Rc<dyn Fn(&TurnError)>;

/// The backend to give to [`Application::new`]. Its windows belong to the calling
/// thread.
pub struct Win32Backend(Rc<Shared>);

/// The handle to the side of Windows of a backend: the windows and the errors of
/// the turns. It does not keep the backend alive.
#[derive(Clone)]
pub struct Win32(Weak<Shared>);

impl Win32 {
    /// The window of a Window, or the control of any other kind; that of a
    /// NativeHost is the window around its content. `None` for a Column or Row,
    /// which has none, and for a control that was in no window yet.
    pub fn handle(&self, node: NodeId) -> Option<HWND> {
        self.0.upgrade()?.handle(node)
    }

    /// Runs what builds the interface with the current look, which a program with a
    /// loop of its own has not given the thread.
    pub(crate) fn with_styles<R>(&self, build: impl FnOnce() -> R) -> R {
        let shared = self.0.upgrade();
        let _active = shared.as_ref().map(|shared| shared.styles.activate());
        build()
    }

    /// For tests: how long a paste waits for a program that has only promised its text.
    #[doc(hidden)]
    pub fn set_clipboard_patience(&self, patience: std::time::Duration) {
        if let Some(shared) = self.0.upgrade() {
            shared.clipboard.borrow_mut().set_patience(patience);
        }
    }

    /// The errors that turns and layout have returned since the last call.
    pub fn take_errors(&self) -> Vec<TurnError> {
        let shared = self.0.upgrade();
        shared.map_or_else(Vec::new, |shared| shared.errors.take())
    }

    /// Calls `handler` for each of these errors when it happens. Without one it is
    /// printed to stderr.
    pub fn on_error(&self, handler: impl Fn(&TurnError) + 'static) {
        if let Some(shared) = self.0.upgrade() {
            *shared.on_error.borrow_mut() = Some(Rc::new(handler));
        }
    }

    /// Runs rounds of the loop of the application. Its thread is aware of the scale of
    /// each monitor in them, and until they are over: the thread has what it had before
    /// once the application is finished, or has failed, or a panic leaves.
    pub(crate) fn in_its_loop<T>(&self, app: &Application, rounds: impl FnOnce() -> T) -> T {
        struct Rounds<'a>(&'a Win32, &'a Application);
        impl Drop for Rounds<'_> {
            fn drop(&mut self) {
                if std::thread::panicking() || self.0.is_over(self.1) {
                    self.0.with_awareness(sys::Awareness::let_go);
                }
            }
        }
        // It has held it before, so Windows does not refuse it.
        self.with_awareness(|awareness| drop(awareness.hold()));
        let _rounds = Rounds(self, app);
        rounds()
    }

    fn with_awareness(&self, work: impl Fn(&sys::Awareness)) {
        if let Some(shared) = self.0.upgrade() {
            shared.awareness.borrow().iter().for_each(work);
        }
    }

    /// Has the loop of the program around run the turns.
    pub(crate) fn be_guest(&self) -> Result<(), BackendError> {
        let shared = self.0.upgrade();
        let shared = shared.ok_or_else(|| BackendError::new("the application has ended"))?;
        shared.watch().map_err(|error| {
            BackendError::new(format!("Windows lets nobody follow the loop: {error}"))
        })?;
        shared.is_guest.set(true);
        Ok(())
    }

    /// Has `after` called after each turn, with the number of the backend, which this returns,
    /// and whether the application is over.
    pub(crate) fn after_turns(&self, after: impl Fn(u64, bool) + 'static) -> Option<u64> {
        let shared = self.0.upgrade()?;
        let id = shared.id;
        let weak = Rc::downgrade(&shared);
        // Not kept, as the backend may end.
        let after = move || after(id, Win32(Weak::clone(&weak)).has_ended());
        *shared.after_turn.borrow_mut() = Some(Rc::new(after));
        Some(id)
    }

    /// Does not wait for the loop. Within a turn this is refused, and another one is asked
    /// for after it.
    pub(crate) fn run_turn_now(&self) {
        if let Some(shared) = self.0.upgrade() {
            shared.run_requested_turn();
        }
    }

    pub(crate) fn quit_now(&self) {
        if let Some(shared) = self.0.upgrade() {
            shared.sink.quit();
        }
        self.run_turn_now();
    }

    /// The thread ends: no other one waits for it any more.
    pub(crate) fn let_go(&self) {
        if let Some(shared) = self.0.upgrade() {
            shared.requests.end();
        }
    }

    /// Whether there is nothing more to do for the loop of a program.
    pub(crate) fn has_ended(&self) -> bool {
        let shared = self.0.upgrade();
        shared.is_none_or(|shared| shared.has_failed.get() || shared.sink.is_finished())
    }

    /// Whether the loop for this application has to end.
    pub(crate) fn is_over(&self, app: &Application) -> bool {
        let has_failed = self
            .0
            .upgrade()
            .is_none_or(|shared| shared.has_failed.get());
        has_failed || app.is_finished()
    }
}

/// Whether the loop of this thread may be that of a program around.
pub(crate) fn is_guest_here() -> bool {
    all_backends().iter().any(|shared| shared.is_guest.get())
}

/// The backends of this thread.
pub(crate) fn all_backends() -> Vec<Rc<Shared>> {
    let all = BACKENDS.try_with(|all| {
        let all = all.borrow();
        let mut all: Vec<_> = all.values().filter_map(Weak::upgrade).collect();
        all.sort_by_key(|shared| shared.id);
        all
    });
    all.unwrap_or_default()
}

impl Win32Backend {
    /// A backend for the sink that the core made for it.
    pub fn new(sink: InputSink) -> Result<Win32Backend, BackendError> {
        let failed =
            |what: &str, error: windows::core::Error| BackendError::new(format!("{what}: {error}"));
        let awareness = sys::Awareness::default();
        awareness.hold().map_err(|error| {
            failed(
                "this Windows has no scale for each monitor (it needs version 1703)",
                error,
            )
        })?;
        let backend = Win32Backend::within(sink)?;
        backend.0.styles.keep();
        backend.0.awareness.replace(Some(awareness));
        Ok(backend)
    }

    /// The same for a program that has windows of its own: the thread keeps the awareness of
    /// the scale that it has. Windows lets a window into another one only if both have the
    /// same.
    pub fn within(sink: InputSink) -> Result<Win32Backend, BackendError> {
        let failed =
            |what: &str, error: windows::core::Error| BackendError::new(format!("{what}: {error}"));
        let styles = Styles::new()
            .map_err(|error| failed("Windows has no Common Controls of version 6", error))?;
        // Windows gives a window procedure the look that the window was made with, so
        // the turns, which run in that of the hub, have it, and so has what they make.
        let active = styles.activate();
        let hub = sys::create_window(Class::Hub)
            .map_err(|error| failed("Windows cannot make a window", error))?;
        drop(active);
        // Only version 6 answers.
        let has_current =
            sys::create_control(&styles, hub, Sort::Button, true).is_ok_and(|button| {
                let size = sys::ideal_size(button);
                sys::destroy(button);
                size.is_some()
            });
        if !has_current {
            sys::destroy(hub);
            let message = "Windows does not give the Common Controls of version 6";
            return Err(BackendError::new(message));
        }

        static NEXT: AtomicU64 = AtomicU64::new(0);
        let shared = Rc::new(Shared {
            awareness: RefCell::default(),
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            sink,
            requests: Arc::new(Requests::new(hub)),
            hub,
            nodes: RefCell::default(),
            opened: RefCell::default(),
            leaving: RefCell::default(),
            handles: RefCell::default(),
            parts: RefCell::default(),
            kept_rows: RefCell::default(),
            fonts: RefCell::default(),
            theme: RefCell::new(Rc::new(Theme::new(is_dark()))),
            page_theme: RefCell::new(Rc::new(Theme::of_page(is_dark(), hub))),
            busy: Cell::new(0),
            is_acting: Cell::new(false),
            resizing: Cell::new(0),
            item_ids: RefCell::default(),
            open_menu: Cell::new(None),
            asked_menu: Cell::new(None),
            chosen_key: Cell::new(None),
            held: RefCell::default(),
            writing: Cell::new(None),
            contents: RefCell::default(),
            is_placing: Cell::new(false),
            resized: RefCell::default(),
            errors: RefCell::default(),
            on_error: RefCell::default(),
            has_failed: Cell::new(false),
            bars: Cell::new(sys::bar_sizes(96)),
            menu_font: Cell::new(sys::menu_font()),
            pictures: Pictures::default(),
            styles,
            names: Names::new(),
            clipboard: RefCell::default(),
            embedded: RefCell::default(),
            emptied: RefCell::default(),
            is_outdated: Cell::new(false),
            groups: Cell::new(Groups::Unasked),
            release: RefCell::default(),
            spent_groups: RefCell::default(),
            is_unordered: Cell::new(false),
            is_losing: Cell::new(false),
            is_guest: Cell::new(false),
            watch: RefCell::default(),
            after_turn: RefCell::default(),
            #[cfg(feature = "host-input")]
            host_input: Default::default(),
        });
        BACKENDS.with_borrow_mut(|all| all.insert(shared.id, Rc::downgrade(&shared)));
        Ok(Win32Backend(shared))
    }

    /// The handle to this backend's windows.
    pub fn handle(&self) -> Win32 {
        Win32(Rc::downgrade(&self.0))
    }
}

impl Drop for Win32Backend {
    fn drop(&mut self) {
        let shared = &self.0;
        shared.requests.end();
        // First, so that nobody finds what is taken apart. Without the variable,
        // the thread is ending.
        let _ = BACKENDS.try_with(|all| all.borrow_mut().remove(&shared.id));
        #[cfg(feature = "host-input")]
        shared.host_input.end();
        // Not borrowed any more, as it handles messages while it waits.
        drop(shared.clipboard.take());
        shared.end_files();
        shared.release_all();
        shared.forget_covers();
        // The controls go with the window that they are in.
        for node in shared.nodes.take().into_values() {
            shared.forget_names(&node);
            drop(shared.forget_entry(node.entry));
            if let Some(window) = node.window {
                window.bar.iter().for_each(|bar| shared.forget_bar(bar));
                sys::destroy(window.handle);
            }
        }
        // The shells belong to the program, and are empty now.
        for (_, embedded) in shared.embedded.take() {
            embedded.end();
        }
        sys::destroy(shared.hub);
    }
}

fn is_dark() -> bool {
    sys::wants_dark() && !sys::high_contrast()
}

/// Why nobody can operate a control.
pub(crate) fn disabled() -> ActionError {
    ActionError::Failed("Windows has it disabled".into())
}

/// A text as Windows can hold it: without U+0000.
pub(crate) fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.replace('\0', "\u{fffd}"),
        _ => String::new(),
    }
}

/// A value of the user as Windows can hold it.
fn clean(value: &Value) -> Value {
    match value {
        Value::String(_) => Value::String(text(value)),
        _ => value.clone(),
    }
}

/// What the controls of a node are in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Holder {
    /// The Window or Dialog itself, or the hub.
    Window,
    /// The control of this ScrollView, the innermost one.
    View(NodeId),
    /// The window around this row of a List.
    Row(NodeId),
}

/// Where a node is: in which window, and what is around it says of it.
pub(crate) struct Surroundings {
    /// The window that it is in, or the hub.
    window: HWND,
    pub dpi: u32,
    pub holder: Holder,
    /// The corner of the parent in what the holder scrolls or shows.
    pub corner: (f64, f64),
    pub is_visible: bool,
    /// Whether it is on no page of Tabs that they do not show.
    is_on_shown_page: bool,
    pub is_enabled: bool,
}

/// What a control has to follow.
struct Wanted {
    node: NodeId,
    kind: WidgetKind,
    sort: Sort,
    look: Look,
    /// For a control that is still to be made.
    value: Option<Value>,
    holder: Holder,
    /// The group that it is in there, and where that begins.
    group: Option<NodeId>,
    origin: (i32, i32),
    place: Area,
    in_content: Area,
    is_beyond: bool,
    is_visible: bool,
    had: Option<Control>,
}

/// What [`Shared::sync`] sees to, one after the other: what is around something comes
/// before that.
enum Piece {
    Control(Box<Wanted>),
    Group(WantedGroup),
}

/// On the way from a node down to what is in it.
#[derive(Clone, Copy)]
struct Step {
    node: NodeId,
    holder: Holder,
    /// As in [`Wanted`].
    group: Option<NodeId>,
    origin: (i32, i32),
    /// What the holder shows, if it is a ScrollView.
    port: Option<Port>,
    corner: (f64, f64),
    is_visible: bool,
    is_enabled: bool,
}

/// What a batch leaves to do once the state is that after it.
#[derive(Default)]
struct Batch {
    /// Nodes whose controls, or those in them, have to follow.
    changed: HashSet<NodeId>,
    /// Nodes that were put somewhere, which changes the order of Tab.
    inserted: Vec<NodeId>,
    /// Nodes that were taken out of something, such as a List.
    removed: Vec<NodeId>,
    /// Tabs that show this page from now on.
    pages: Vec<(NodeId, Option<NodeId>)>,
    /// Nodes with another text or mark than the user has left.
    valued: Vec<NodeId>,
    /// Windows that get the size of their frame.
    sized: Vec<(NodeId, bool)>,
    /// Dialogs that are shown over a window from now on, and which one.
    opened: Vec<(NodeId, NodeId)>,
    /// Messages that show something else than before.
    asked: HashSet<NodeId>,
    /// Windows that are shown or hidden.
    toggled: Vec<NodeId>,
    destroyed: Vec<HWND>,
    /// The dialogs of Windows for files whose nodes are destroyed.
    files: Vec<OpenFiles>,
    /// Menus, and Windows with Menus, that have other entries than they show.
    menus: HashSet<NodeId>,
    /// Those of Menus that are destroyed. They go once nothing shows them.
    popups: Vec<Popup>,
}

impl Shared {
    // ----------------------------------------------------- the tree -----

    /// The root that a node is in.
    pub fn top(nodes: &HashMap<NodeId, Node>, node: NodeId) -> Option<NodeId> {
        nodes.get(&node)?;
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        std::iter::successors(Some(node), parent).last()
    }

    pub fn handle(&self, node: NodeId) -> Option<HWND> {
        let nodes = self.nodes.borrow();
        let entry = nodes.get(&node)?;
        let window = entry.window.as_ref().map(|window| window.handle);
        window.or_else(|| entry.control.as_ref().map(|control| control.handle))
    }

    pub fn control(&self, node: NodeId) -> Option<Control> {
        self.nodes.borrow().get(&node)?.control.clone()
    }

    /// The node of a window or a control.
    pub fn node_of(&self, handle: HWND) -> Option<NodeId> {
        self.handles.borrow().get(&(handle.0 as isize)).copied()
    }

    pub fn has_window(&self, handle: HWND) -> bool {
        self.kind_of(handle).is_some_and(WidgetKind::has_own_window)
    }

    pub fn kind_of(&self, handle: HWND) -> Option<WidgetKind> {
        let node = self.node_of(handle)?;
        self.nodes.borrow().get(&node).map(|entry| entry.kind)
    }

    /// The handles of all Windows and Dialogs.
    pub fn windows(&self) -> Vec<(NodeId, HWND)> {
        let nodes = self.nodes.borrow();
        let windows = nodes.iter();
        windows
            .filter_map(|(node, entry)| Some((*node, entry.window.as_ref()?.handle)))
            .collect()
    }

    pub fn surroundings(&self, nodes: &HashMap<NodeId, Node>, node: NodeId) -> Surroundings {
        let mut around = Surroundings {
            window: self.hub,
            dpi: 96,
            holder: Holder::Window,
            corner: (0.0, 0.0),
            is_visible: true,
            is_on_shown_page: true,
            is_enabled: true,
        };
        // A Window or Dialog is around itself.
        let is_window = nodes.get(&node).is_some_and(|entry| entry.window.is_some());
        if is_row(nodes, node)
            && let Some(entry) = nodes.get(&node)
        {
            around.holder = Holder::Row(node);
            // A row is in the corner of the window around it.
            around.corner = (-entry.frame.x, -entry.frame.y);
        }
        let mut above = if is_window {
            Some(node)
        } else {
            nodes.get(&node).and_then(|entry| entry.parent)
        };
        while let Some((node, entry)) = above.and_then(|above| nodes.get_key_value(&above)) {
            if let Some(window) = &entry.window {
                around.window = window.handle;
                around.dpi = window.dpi;
                return around;
            }
            if around.holder == Holder::Window {
                if matches!(entry.kind, WidgetKind::ScrollView | WidgetKind::Tab) {
                    around.holder = Holder::View(*node);
                } else if is_row(nodes, *node) {
                    around.holder = Holder::Row(*node);
                } else {
                    around.corner.0 += entry.frame.x;
                    around.corner.1 += entry.frame.y;
                }
            }
            around.is_visible &= entry.shows_children();
            around.is_on_shown_page &= Self::is_page_shown(nodes, *node, entry);
            around.is_enabled &= entry.enabled;
            above = entry.parent;
        }
        // It is in no window.
        around.is_visible = false;
        around
    }

    /// Whether Tabs show a node, if it is a page of them.
    fn is_page_shown(nodes: &HashMap<NodeId, Node>, node: NodeId, entry: &Node) -> bool {
        let tabs = entry.parent.filter(|_| entry.kind == WidgetKind::Tab);
        let tabs = tabs.and_then(|tabs| nodes.get(&tabs));
        tabs.is_none_or(|tabs| tabs.pages.shown == Some(node))
    }

    /// Whether neither a node nor what it is in is hidden by its `visible`, whichever
    /// pages Tabs show.
    pub fn is_visible_in_tree(&self, nodes: &HashMap<NodeId, Node>, node: NodeId) -> bool {
        let is_visible = nodes.get(&node).is_some_and(|entry| entry.visible);
        is_visible && self.surroundings(nodes, node).is_visible
    }

    /// Whether a node is in a window and shown there, as far as the application and the
    /// pages of Tabs say.
    pub fn is_shown_by_application(&self, nodes: &HashMap<NodeId, Node>, node: NodeId) -> bool {
        let is_own_shown = |entry| Self::is_page_shown(nodes, node, entry);
        self.is_visible_in_tree(nodes, node)
            && nodes.get(&node).is_some_and(is_own_shown)
            && self.surroundings(nodes, node).is_on_shown_page
    }

    /// Whether what has the focus may keep it: it is shown in a Window and not
    /// disabled. A ScrollView scrolls also then, so Tab gives it the focus.
    pub fn keeps_focus(&self, node: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let around = self.surroundings(&nodes, node);
        let Some(entry) = nodes.get(&node) else {
            return false;
        };
        let is_enabled = entry.kind == WidgetKind::ScrollView || around.is_enabled && entry.enabled;
        // There is nothing in it that could have it.
        let is_empty = entry.kind == WidgetKind::RadioGroup && entry.options.is_empty()
            || entry.kind == WidgetKind::Tabs && entry.pages.shown.is_none();
        let is_shown = around.is_visible && around.is_on_shown_page && entry.visible;
        is_shown && is_enabled && !is_empty
    }

    // -------------------------------------------------- the controls -----

    pub fn fonts(&self, dpi: u32) -> Rc<FontSet> {
        let known = self.fonts.borrow().get(&dpi).cloned();
        known.unwrap_or_else(|| {
            let fonts = Rc::new(FontSet::new(sys::font_key(dpi)));
            self.fonts.borrow_mut().insert(dpi, Rc::clone(&fonts));
            fonts
        })
    }

    pub fn theme(&self) -> Rc<Theme> {
        Rc::clone(&self.theme.borrow())
    }

    pub fn page_theme(&self) -> Rc<Theme> {
        Rc::clone(&self.page_theme.borrow())
    }

    /// What the controls and the groups of a node and all in it have to follow, each after
    /// the one that it is in, the window that they are in with its scale, and the nodes that
    /// are no groups any more.
    fn wanted(&self, node: NodeId) -> (Vec<Piece>, HWND, u32, Vec<NodeId>) {
        let nodes = self.nodes.borrow();
        let around = self.surroundings(&nodes, node);
        let (window, dpi) = (around.window, around.dpi);
        let scale = Scale::of(dpi);
        let has_groups = self.groups.get() == Groups::There && window != self.hub;
        let (mut all, mut ungrouped) = (Vec::new(), Vec::new());
        let mut waiting = vec![Step {
            node,
            holder: around.holder,
            // One in a group comes with that, see `with_group_around`.
            group: None,
            origin: (0, 0),
            port: around
                .holder
                .view()
                .and_then(|view| self.port(&nodes, view)),
            corner: around.corner,
            is_visible: around.is_visible,
            is_enabled: around.is_enabled,
        }];
        while let Some(step) = waiting.pop() {
            let node = step.node;
            let Some(entry) = nodes.get(&node) else {
                continue;
            };
            // Windows itself hides what is in a window that is hidden.
            let is_visible = step.is_visible && (entry.visible || entry.window.is_some());
            let is_enabled = step.is_enabled && entry.enabled;
            let area = area(scale, step.corner, entry);
            let wanted = has_groups.then(|| {
                let extent = || Extent::of(&nodes, node, scale, step.corner, step.port);
                let state = (is_visible, is_enabled);
                let (holder, around) = (step.holder, step.group);
                WantedGroup::of(entry, node, holder, around, step.origin, extent, state)
            });
            let (mut group, mut origin) = (step.group, step.origin);
            if let Some(wanted) = wanted.flatten() {
                (group, origin) = (Some(node), wanted.corner());
                all.push(Piece::Group(wanted));
            } else if entry.group.is_some() {
                ungrouped.push(node);
            }
            let (holder, port, corner) = match entry.kind {
                WidgetKind::Window => (Holder::Window, None, (0.0, 0.0)),
                // A page is a view that does not scroll.
                WidgetKind::ScrollView | WidgetKind::Tab => {
                    let port = Port::new(area, scale, &entry.scroll);
                    (Holder::View(node), Some(port), (0.0, 0.0))
                }
                _ => {
                    let (x, y) = step.corner;
                    let corner = (x + entry.frame.x, y + entry.frame.y);
                    (step.holder, step.port, corner)
                }
            };
            if holder != step.holder {
                (group, origin) = (None, (0, 0));
            }
            let steps = entry.children.iter().map(|child| {
                let row = nodes.get(child).filter(|_| entry.kind == WidgetKind::List);
                let (holder, port, corner) = match row {
                    Some(row) => (Holder::Row(*child), None, (-row.frame.x, -row.frame.y)),
                    None => (holder, port, corner),
                };
                Step {
                    node: *child,
                    holder,
                    group: group.filter(|_| row.is_none()),
                    origin: row.map_or(origin, |_| (0, 0)),
                    port,
                    corner,
                    is_visible: is_visible && entry.shows_children(),
                    is_enabled,
                }
            });
            // The last one that is put in here is taken first. What is moved into a window
            // is before the others there, and what is made in one, as in a row, behind them.
            match holder {
                Holder::Row(_) => waiting.extend(steps.rev()),
                _ => waiting.extend(steps),
            }
            let Some(sort) = controls::sort(entry.kind, entry.wraps) else {
                continue;
            };
            // What is on a page stays as it is while the window of that is hidden.
            let is_visible = is_visible && Self::is_page_shown(&nodes, node, entry);
            let (place, is_beyond) = match step.port {
                Some(port) => port.place(area),
                None => (area, false),
            };
            let parent = entry.parent.and_then(|parent| nodes.get(&parent));
            // A Separator that was beside controls before is hidden there.
            let is_in_menu = parent.is_some_and(|parent| parent.kind == WidgetKind::Menu);
            if is_in_menu && entry.control.is_none() {
                continue;
            }
            all.push(Piece::Control(Box::new(Wanted {
                node,
                kind: entry.kind,
                sort,
                value: entry.value.clone(),
                look: Look {
                    text: entry.text.clone(),
                    placeholder: entry.placeholder.clone(),
                    wraps: entry.wraps,
                    style: entry.style,
                    is_primary: entry.is_primary,
                    is_upright: parent.is_some_and(|parent| parent.kind == WidgetKind::Row),
                    // One that is disabled scrolls all the same.
                    is_enabled: is_enabled
                        || matches!(
                            entry.kind,
                            WidgetKind::ScrollView | WidgetKind::List | WidgetKind::Tab
                        ),
                    range: entry.range,
                    axis: entry.scroll.axis,
                    label: entry.label.clone(),
                    description: entry.description.clone(),
                    options: entry.options.clone(),
                },
                holder: step.holder,
                group: step.group,
                origin: step.origin,
                place,
                in_content: area,
                is_beyond,
                is_visible,
                had: entry.control.clone(),
            })));
        }
        (all, window, dpi, ungrouped)
    }

    /// Has the controls of these nodes and all in them follow the state, and then ends the
    /// groups that there are no more. Not before: what has left one may be in it until its own
    /// node has its turn.
    pub fn follow(&self, nodes: impl IntoIterator<Item = NodeId>) -> Result<(), BackendError> {
        let nodes = nodes.into_iter().map(|node| self.sync(node));
        let result = nodes.fold(Ok(()), Result::and);
        let spent = self.spent_groups.take();
        result.and(self.end_windows(spent))
    }

    /// Has the controls of a node and all in it follow the state. A control is
    /// made when it is needed first.
    fn sync(&self, node: NodeId) -> Result<(), BackendError> {
        let (all, window, dpi, ungrouped) = self.wanted(node);
        let (theme, fonts) = (self.theme(), self.fonts(dpi));
        let mut moves = Vec::new();
        let mut hosts = Vec::new();
        let mut selects = Vec::new();
        let mut lists = Vec::new();
        let mut groups = Vec::new();
        let mut areas = Vec::new();
        // The RadioGroups that have the focus and get other options. Before anything
        // is moved, which takes the focus from where it is.
        let refocused: Vec<(NodeId, HWND)> = all
            .iter()
            .filter_map(|piece| match piece {
                Piece::Control(wanted) => Some(wanted),
                Piece::Group(_) => None,
            })
            .filter(|wanted| wanted.kind == WidgetKind::RadioGroup)
            .filter_map(|wanted| {
                let had = wanted.had.as_ref()?;
                let is_new = had.look.options != wanted.look.options;
                let has_focus = is_new && self.has_radio_focus(wanted.node, had.handle);
                has_focus.then_some((wanted.node, had.handle))
            })
            .collect();
        let mut focus = None;
        for piece in all {
            let wanted = match piece {
                Piece::Control(wanted) => *wanted,
                Piece::Group(wanted) => {
                    let (way, lost) = self.settle_group(window, wanted)?;
                    moves.extend(way);
                    focus = focus.or(lost);
                    continue;
                }
            };
            let Wanted {
                node,
                kind,
                sort,
                look,
                value,
                holder,
                group,
                origin,
                place,
                in_content,
                is_beyond,
                is_visible,
                had,
            } = wanted;
            if matches!(holder, Holder::Row(_)) && window == self.hub && had.is_none() {
                // Nothing is made for what is in no window.
                continue;
            }
            let inside = self.window_in(window, holder, group)?;
            let common = controls::Common {
                styles: &self.styles,
                theme: &theme,
                names: &self.names,
                fonts: &fonts,
                dpi,
            };
            let had = match had {
                Some(had) if kind == WidgetKind::TextArea && had.look.wraps != look.wraps => {
                    let was_focused = sys::focus() == had.handle;
                    let (had, scrolled) = self.renew_area(node, sort, had, inside, &common)?;
                    areas.push((had.handle, scrolled));
                    focus = focus.or(was_focused.then_some(had.handle));
                    Some(had)
                }
                had => had,
            };
            // What is in a row can be made there, which saves a move. The window around
            // the row then lasts as long as it, see `keep_row_windows`.
            let is_made_here = had.is_none() && matches!(holder, Holder::Row(_));
            let row = match group {
                // A group may go before what is in it.
                Some(_) if is_made_here => self.window_in(window, holder, None)?,
                _ => inside,
            };
            let has_new_options = had
                .as_ref()
                .is_some_and(|had| had.look.options != look.options);
            let handle = match &had {
                None if window == self.hub => continue,
                None => {
                    // A text control tells the window that it was made in, also
                    // when it is in another since. So all are made in the hub,
                    // which lasts, or in the window around their row, which is
                    // made to last as long.
                    let first = if is_made_here { row } else { self.hub };
                    let is_shown = is_made_here && is_visible && row == inside;
                    let value = value.as_ref();
                    let made = controls::create(kind, sort, &look, value, first, is_shown, &common);
                    let handle = made?;
                    if look.is_primary {
                        sys::mark_as_default(handle, true);
                    }
                    if first != inside {
                        sys::move_into(handle, inside);
                    }
                    self.handles.borrow_mut().insert(handle.0 as isize, node);
                    handle
                }
                Some(had) => {
                    if had.inside != inside {
                        if kind == WidgetKind::Select {
                            // Windows would leave the list open where it was.
                            sys::close_list(had.handle);
                        }
                        // Windows takes the focus from what gets another parent.
                        let has_focus = sys::contains(had.handle, sys::focus());
                        focus = focus.or(has_focus.then(sys::focus));
                        sys::release_mouse(had.handle);
                        sys::move_into(had.handle, inside);
                        self.is_unordered.set(self.groups.get() == Groups::There);
                    }
                    let is_lost = match kind {
                        WidgetKind::ScrollView | WidgetKind::List => !is_visible,
                        WidgetKind::Table => !(is_visible && look.is_enabled),
                        _ => false,
                    };
                    if had.is_visible && is_lost {
                        // The user may be dragging its bar, or in it.
                        sys::release_mouse(had.handle);
                    }
                    if had.dpi != dpi || had.look.style != look.style {
                        controls::rescale(kind, had.handle, fonts.of(&look), dpi);
                    }
                    if kind == WidgetKind::Select && !(is_visible && look.is_enabled) {
                        // Windows may leave it open.
                        sys::close_list(had.handle);
                    }
                    // What a Select tells of its new options is no choice.
                    let before = self.writing.get();
                    if has_new_options {
                        self.writing.set(Some(node));
                        selects.push(node);
                    }
                    controls::update(kind, had.handle, &had.look, &look, &self.names);
                    if kind == WidgetKind::RadioGroup
                        && (has_new_options || had.look.is_enabled != look.is_enabled)
                    {
                        controls::show_radios(had.handle, &look, &common)?;
                    }
                    if kind == WidgetKind::Table && had.look.is_enabled != look.is_enabled {
                        controls::dress(had.handle, kind, &theme);
                    }
                    self.writing.set(before);
                    had.handle
                }
            };
            let is_resized = had.as_ref().is_none_or(|had| {
                (had.place.width, had.place.height) != (place.width, place.height)
            });
            let is_moved = match &had {
                Some(had) => {
                    (had.place, had.origin) != (place, origin)
                        || had.is_visible != is_visible
                        || had.inside != inside
                }
                None => !is_made_here || row != inside || place != Area::default(),
            };
            if kind == WidgetKind::Select && is_resized {
                sys::set_select_height(handle, place.height);
            }
            let is_rescaled = had.as_ref().is_some_and(|had| had.dpi != dpi);
            if kind == WidgetKind::RadioGroup && (is_resized || has_new_options || is_rescaled) {
                groups.push(handle);
            }
            let holds_others = matches!(
                kind,
                WidgetKind::ScrollView | WidgetKind::List | WidgetKind::Tab
            );
            if holds_others && had.is_some() && is_moved {
                self.close_lists_in(node);
            }
            if let Some(had) = &had
                && kind == WidgetKind::Select
                && is_moved
                && had.inside == inside
            {
                if is_beyond {
                    sys::close_list(handle);
                }
                lists.push((handle, (place.x - had.place.x, place.y - had.place.y)));
            }
            if is_moved {
                moves.push(Move {
                    control: handle,
                    inside,
                    place: place.seen_from(origin),
                    is_resized,
                    is_visible,
                });
            }
            if kind == WidgetKind::NativeHost {
                hosts.push(node);
            }
            if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
                entry.control = Some(Control {
                    handle,
                    inside,
                    made_in_row: match &had {
                        Some(had) => had.made_in_row,
                        None => is_made_here.then_some(row),
                    },
                    dpi,
                    place,
                    origin,
                    in_content,
                    is_beyond,
                    is_visible,
                    runs: had.is_some_and(|had| had.runs),
                    look,
                });
            }
        }
        sys::place(&moves);
        ungrouped.into_iter().for_each(|node| self.end_group(node));
        for (area, scrolled) in areas {
            sys::scroll_back(area, scrolled);
        }
        // As wide as their group is by now.
        for group in groups {
            controls::arrange_radios(group, dpi, &fonts);
        }
        for (select, way) in lists {
            sys::move_list(select, way);
        }
        // Once the node has the control with these options.
        selects.into_iter().for_each(|node| self.write_value(node));
        if let Some(focus) = focus {
            sys::set_focus(focus);
        }
        // To the chosen option, or the first one.
        for (node, group) in refocused {
            self.focus_radio(node, group, sys::radio_target(group));
        }
        hosts.into_iter().for_each(|host| self.settle(host));
        Ok(())
    }

    /// Makes a new control for a TextArea, as Windows asks for `wrap` only once. It has
    /// the text and the selection of the old one, whose place in the order of Tab it
    /// takes, and is to be scrolled once it has its size. What the user did before cannot
    /// be undone any more.
    fn renew_area(
        &self,
        node: NodeId,
        sort: Sort,
        had: Control,
        inside: HWND,
        common: &controls::Common,
    ) -> Result<(Control, sys::Scrolled), BackendError> {
        let old = had.handle;
        // Else it would go on in a control that is gone.
        if self.composition(node) == Composition::Beside {
            sys::end_composition(old);
        }
        let kind = WidgetKind::TextArea;
        let text = Value::String(sys::area_value(&sys::content(old)));
        let mut look = had.look.clone();
        look.wraps = !look.wraps;
        let handle = controls::create(kind, sort, &look, Some(&text), self.hub, false, common)?;
        sys::move_into(handle, inside);
        sys::place_behind(handle, old);
        sys::copy_selection(old, handle);
        let scrolled = sys::scrolled(old);
        {
            let mut handles = self.handles.borrow_mut();
            handles.remove(&(old.0 as isize));
            handles.insert(handle.0 as isize, node);
        }
        // The window gives it the focus when the user comes back.
        for entry in self.nodes.borrow_mut().values_mut() {
            if let Some(window) = &mut entry.window
                && window.focus == Some(old)
            {
                window.focus = Some(handle);
            }
        }
        // The new one has the letter. Windows would take it out here, and type it later.
        if self.composition(node) == Composition::Within {
            sys::drop_composition(old);
        }
        self.set_composition(node, Composition::None);
        self.names.forget(old);
        sys::destroy(old);
        let control = Control {
            handle,
            inside,
            made_in_row: None,
            dpi: common.dpi,
            place: Area::default(),
            is_visible: false,
            look,
            ..had
        };
        Ok((control, scrolled))
    }

    /// Has each ProgressBar that runs move while it can be seen, and stops the
    /// timer of each other one.
    pub fn animate(&self) {
        let changed: Vec<_> = {
            let mut nodes = self.nodes.borrow_mut();
            let bars = nodes.values_mut();
            let bars = bars.filter(|entry| entry.kind == WidgetKind::ProgressBar);
            bars.filter_map(|entry| {
                let control = entry.control.as_mut()?;
                let runs = control.look.range.indeterminate && sys::is_visible(control.handle);
                let is_new = runs != std::mem::replace(&mut control.runs, runs);
                is_new.then_some((control.handle, runs))
            })
            .collect()
        };
        for (bar, runs) in changed {
            sys::run_progress(bar, runs);
        }
    }

    /// Puts the controls of a window, and those in each ScrollView in it, into the
    /// order of the tree, which is that of Tab.
    pub fn order(&self, window: NodeId) {
        let all: Vec<(HWND, Vec<HWND>)> = {
            let nodes = self.nodes.borrow();
            let mut all = Vec::new();
            let content = |node: NodeId| {
                let entry = nodes.get(&node)?;
                let window = entry.window.as_ref().map(|window| window.handle);
                let handle = window.or_else(|| Some(entry.control.as_ref()?.handle))?;
                Some((handle, entry.children.clone()))
            };
            // A window, and the nodes whose controls are in it.
            let mut containers: Vec<(HWND, Vec<NodeId>)> = content(window).into_iter().collect();
            while let Some((handle, children)) = containers.pop() {
                let mut controls = Vec::new();
                let mut waiting: Vec<_> = children.into_iter().rev().collect();
                while let Some(node) = waiting.pop() {
                    let Some(entry) = nodes.get(&node) else {
                        continue;
                    };
                    if let Some(group) = &entry.group {
                        controls.push(group.handle);
                        containers.push((group.handle, entry.children.clone()));
                        continue;
                    }
                    controls.extend(entry.control.as_ref().map(|control| control.handle));
                    if matches!(entry.kind, WidgetKind::ScrollView | WidgetKind::Tab) {
                        containers.extend(content(node));
                    } else if entry.kind == WidgetKind::List {
                        let rows = entry.children.iter();
                        let item = |row| nodes.get(row)?.item.as_ref().map(|item| item.handle);
                        let rows: Vec<_> =
                            rows.filter_map(|row| Some((item(row)?, *row))).collect();
                        if let Some(control) = &entry.control {
                            // Over all others.
                            let ring = entry.list.ring.into_iter();
                            let items = rows.iter().map(|(item, _)| *item);
                            all.push((control.handle, ring.chain(items).collect()));
                        }
                        containers.extend(rows.into_iter().map(|(item, row)| (item, vec![row])));
                    } else {
                        waiting.extend(entry.children.iter().rev());
                    }
                }
                all.push((handle, controls));
            }
            all
        };
        for (window, controls) in all {
            sys::order(window, &controls);
        }
    }

    /// The user has changed the font, the colours or something else.
    pub fn settings_changed(&self, is_remeasured: bool) {
        // Before anything sizes a window for the content that it has now.
        self.keep_contents();
        let theme = self.theme();
        let is_dark = self.is_dark();
        // Windows may tell of new colours before it has the look for them, and with that a
        // page gets another one.
        let of_page = Theme::of_page(is_dark, self.hub);
        let has_new_look = is_dark != theme.is_dark
            || Colors::new(is_dark) != theme.colors
            || of_page.colors != self.page_theme().colors;
        if has_new_look {
            // The menus have its brush.
            let _old = self.theme.replace(Rc::new(Theme::new(is_dark)));
            let _old_of_page = self.page_theme.replace(Rc::new(of_page));
            self.renew_menus();
            let theme = self.theme();
            for (kind, control) in self.controls() {
                controls::dress(control.handle, kind, &theme);
            }
            for (_, window) in self.windows() {
                sys::darken(window, is_dark);
                sys::repaint_all(window);
            }
            self.forget_places();
        }
        // Before anything is measured for the new look.
        if has_new_look || is_remeasured {
            self.fonts.borrow().values().for_each(|f| f.forget_sizes());
        }
        let is_old = |(dpi, fonts): (&u32, &Rc<FontSet>)| sys::font_key(*dpi) != fonts.key;
        let has_other_font = self.fonts.borrow().iter().any(is_old);
        if has_other_font {
            // They live until all controls have the new ones.
            let _old = self.fonts.take();
            for (kind, control) in self.controls() {
                let fonts = self.fonts(control.dpi);
                if kind == WidgetKind::RadioGroup {
                    controls::rescale(kind, control.handle, &fonts.font, control.dpi);
                    controls::arrange_radios(control.handle, control.dpi, &fonts);
                } else {
                    fonts.of(&control.look).give_to(control.handle);
                }
            }
            self.renew_messages();
            self.renew_menus();
            self.settle_all();
        }
        let bars = sys::bar_sizes(96);
        let has_other_bars = self.bars.replace(bars) != bars;
        if has_new_look && !has_other_font || is_remeasured {
            self.renew_messages();
        }
        if has_other_font || has_other_bars || is_remeasured {
            self.sink.invalidate_measurements();
        }
    }

    /// Windows wants the names back before a control goes.
    fn forget_names(&self, node: &Node) {
        self.forget_headings(node);
        if let Some(question) = &node.question {
            self.forget_question(question);
        }
        let window = node.window.as_ref().map(|window| window.handle);
        let handle = window.or_else(|| Some(node.control.as_ref()?.handle));
        // A control with an `&` in its text has a name too.
        let is_named =
            node.question.is_some() || !node.label.is_empty() || !node.description.is_empty();
        let is_answered = matches!(node.kind, WidgetKind::Slider | WidgetKind::Image);
        let is_known = is_named || node.text.contains('&') || is_answered;
        if let Some(item) = &node.item {
            // It may stay a while, and is told of its controls until then.
            self.names.forget_in_group(item.handle);
        }
        if let Some(list) = handle.filter(|_| node.kind == WidgetKind::List) {
            self.names.forget_in_group(list);
        }
        if let Some(ring) = node.list.ring {
            self.forget_part(ring);
        }
        if let Some(tabs) = handle.filter(|_| node.kind == WidgetKind::Tabs) {
            (0..node.pages.count()).for_each(|place| self.names.forget_tab(tabs, place));
        }
        if let Some(page) = handle.filter(|_| node.kind == WidgetKind::Tab) {
            self.names.forget_in_group(page);
        }
        if let Some(group) = &node.group {
            self.names.forget_group(group.handle);
        }
        let is_group = node.kind == WidgetKind::RadioGroup;
        if let Some(group) = handle.filter(|_| is_group) {
            for button in sys::radios(group) {
                controls::forget_radio(button, &self.names);
            }
            self.names.forget_in_group(group);
        }
        if let Some(handle) = handle.filter(|_| is_known) {
            self.names.forget(handle);
        }
    }

    fn controls(&self) -> Vec<(WidgetKind, Control)> {
        let nodes = self.nodes.borrow();
        let controls = nodes.values();
        controls
            .filter_map(|entry| Some((entry.kind, entry.control.clone()?)))
            .collect()
    }

    // ------------------------------------------------------- the ops -----

    /// Changes the state, and notes what is to be done for it.
    fn change(&self, op: &Op, batch: &mut Batch) -> Result<(), BackendError> {
        batch.menus.extend(self.menu_around(op));
        match *op {
            Op::Create { node, kind } => self.create(node, kind)?,
            Op::Set {
                node,
                property,
                ref value,
            } => self.set(node, property, value, batch),
            Op::Insert {
                parent,
                child,
                index,
            } => {
                let mut nodes = self.nodes.borrow_mut();
                if let Some(entry) = nodes.get_mut(&parent) {
                    let index = index.min(entry.children.len());
                    entry.children.insert(index, child);
                }
                if let Some(entry) = nodes.get_mut(&child) {
                    entry.parent = Some(parent);
                }
                batch.inserted.push(child);
                batch.changed.insert(child);
            }
            Op::Open { node, owner } => {
                batch.opened.push((node, owner));
                batch.asked.insert(node);
            }
            Op::Remove { child, .. } => {
                batch.changed.extend(self.unlink(child));
                batch.changed.insert(child);
                batch.removed.push(child);
            }
            Op::Destroy { node } => {
                batch.changed.extend(self.unlink(node));
                // Else it would go with the control of the host.
                self.release(node);
                self.forget_dialog(node);
                self.leave_shell(node);
                batch.opened.retain(|(opened, _)| *opened != node);
                batch.asked.remove(&node);
                let entry = self.nodes.borrow_mut().remove(&node);
                if let Some(entry) = entry {
                    self.forget_names(&entry);
                    batch
                        .files
                        .extend(entry.files.and_then(|files| files.shown));
                    // All that is in it goes with it, at once.
                    batch.destroyed.extend(entry.item.map(|item| item.handle));
                    batch
                        .destroyed
                        .extend(entry.group.map(|group| group.handle));
                    batch.popups.extend(self.forget_entry(entry.entry));
                    let bar = entry.window.as_ref().and_then(|window| window.bar.as_ref());
                    bar.into_iter().for_each(|bar| self.forget_bar(bar));
                    let window = entry.window.map(|window| window.handle);
                    let control = entry.control.map(|control| control.handle);
                    batch.destroyed.extend(window.or(control));
                }
            }
            Op::SetFrame { node, frame } => {
                let mut nodes = self.nodes.borrow_mut();
                let Some(entry) = nodes.get_mut(&node) else {
                    return Ok(());
                };
                entry.frame = frame;
                let is_first = !std::mem::replace(&mut entry.has_frame, true);
                if entry.window.is_some() {
                    batch.sized.push((node, is_first));
                } else {
                    batch.changed.insert(node);
                }
            }
            Op::SetMinSize { node, size } => {
                let mut nodes = self.nodes.borrow_mut();
                let window = nodes.get_mut(&node).and_then(|entry| entry.window.as_mut());
                if let Some(window) = window {
                    window.min_size = size;
                    window.may_be_small = true;
                }
            }
            Op::SetRows { node, ref rows } => {
                if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
                    entry.table.next = Some(rows.clone());
                }
            }
            // Windows takes the name of a control as a text, which comes as its label.
            Op::SetNamedBy { .. } => {}
            Op::SetContextMenu { node, menu } => {
                self.set_context_menu(node, menu);
                batch.menus.extend(menu);
            }
            Op::SetListRows { node, ref rows } => {
                if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
                    entry.list.rows = rows.clone();
                }
            }
            Op::ShowPage { node, page } => batch.pages.push((node, page)),
            Op::SetClickable { node, is_clickable } => {
                if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
                    entry.column.is_clickable = is_clickable;
                }
            }
        }
        Ok(())
    }

    fn create(&self, node: NodeId, kind: WidgetKind) -> Result<(), BackendError> {
        let window = (kind.has_own_window() && !kind.is_file_dialog())
            .then(|| {
                let class = match kind {
                    WidgetKind::Dialog => Class::Dialog,
                    WidgetKind::Message => Class::Message,
                    _ => Class::Window,
                };
                let (class, made) = match self.embedded_content(node) {
                    Some(content) => (Class::Embedded, Ok(content)),
                    None => (class, sys::create_window(class)),
                };
                let handle = made.map_err(|error| {
                    BackendError::new(format!("Windows cannot make a window: {error}"))
                })?;
                sys::darken(handle, self.theme().is_dark);
                if matches!(class, Class::Dialog | Class::Message) {
                    self.names.set_dialog(handle);
                }
                self.handles.borrow_mut().insert(handle.0 as isize, node);
                Ok(Window::new(handle, class))
            })
            .transpose()?;
        let handle = window.as_ref().map(|window| window.handle);
        let question = handle.filter(|_| kind == WidgetKind::Message);
        let question = question.map(|handle| self.create_question(handle));
        let entry = Node {
            kind,
            parent: None,
            children: Vec::new(),
            context_menu: None,
            frame: Rect::default(),
            has_frame: false,
            visible: true,
            enabled: true,
            text: String::new(),
            placeholder: String::new(),
            wraps: true,
            style: TextStyle::Body,
            is_primary: false,
            label: String::new(),
            description: String::new(),
            padding: [0.0; 4],
            range: Range::default(),
            value: controls::first_content(kind),
            options: Strings::default(),
            is_untold: false,
            pages: Pages::default(),
            is_taken: false,
            is_caret_loose: true,
            composition: Composition::None,
            scroll: Scroll::default(),
            list: List::default(),
            item: None,
            table: Table::default(),
            column: Column::default(),
            entry: MenuEntry::new(kind, &self.theme())?,
            control: None,
            group: None,
            image: image::Image::default(),
            window,
            question: question.transpose()?,
            files: kind.is_file_dialog().then(|| FileDialog::new(kind)),
        };
        self.nodes.borrow_mut().insert(node, entry);
        Ok(())
    }

    fn set(&self, node: NodeId, property: PropertyId, value: &Value, batch: &mut Batch) {
        match value {
            Value::Bytes(file) => return self.set_file(node, file),
            Value::Enum(EnumValue::ImageFit(fit)) => return self.set_fit(node, *fit),
            _ => {}
        }
        let is_on = *value == Value::Bool(true);
        let (window, label, description) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&node) else {
                return;
            };
            if let Some(question) = &mut entry.question {
                if Self::set_question(question, property, value) {
                    batch.asked.insert(node);
                    return;
                }
                if property != PropertyId::Visible {
                    // Its name: see `name_message`.
                    batch.asked.insert(node);
                }
            }
            if let Some(files) = &mut entry.files
                && files.set(property, value)
            {
                return;
            }
            match (property, value) {
                (PropertyId::Visible, _) => entry.visible = is_on,
                (PropertyId::Enabled, _) => entry.enabled = is_on,
                (PropertyId::Text, _) => entry.text = text(value),
                (PropertyId::Placeholder, _) => entry.placeholder = text(value),
                (PropertyId::Value | PropertyId::Checked, _) => {
                    // An option is found by the text that the core has.
                    entry.value = Some(match entry.kind {
                        WidgetKind::Select | WidgetKind::RadioGroup => value.clone(),
                        _ => clean(value),
                    });
                    entry.is_untold = false;
                    batch.valued.push(node);
                    return;
                }
                (PropertyId::Shortcut | PropertyId::Role, _) => {
                    entry.entry.set(value);
                    return;
                }
                (PropertyId::Wrap, _) => entry.wraps = is_on,
                (PropertyId::Style, Value::Enum(EnumValue::TextStyle(style))) => {
                    entry.style = *style;
                }
                (PropertyId::Primary, _) => entry.is_primary = is_on,
                (PropertyId::Number, Value::F64(number)) => entry.range.number = *number,
                (PropertyId::Minimum, Value::F64(number)) => entry.range.minimum = *number,
                (PropertyId::Maximum, Value::F64(number)) => entry.range.maximum = *number,
                (PropertyId::Step, Value::F64(number)) => entry.range.step = *number,
                (PropertyId::Indeterminate, _) => entry.range.indeterminate = is_on,
                (PropertyId::Axis, Value::Enum(EnumValue::ScrollAxis(axis))) => {
                    // It begins anew.
                    entry.scroll = Scroll::on(*axis);
                }
                (PropertyId::AccessibleLabel, _) => entry.label = text(value),
                (PropertyId::AccessibleDescription, _) => entry.description = text(value),
                (PropertyId::Padding, Value::Insets(p)) => {
                    // Only the inspection asks for it.
                    entry.padding = [p.top(), p.right(), p.bottom(), p.left()];
                    return;
                }
                (PropertyId::Options, Value::Strings(options)) => {
                    entry.options = options.clone();
                }
                (PropertyId::Multiple, _) => entry.table.is_multiple = is_on,
                (PropertyId::Width | PropertyId::Grow, _)
                | (PropertyId::TextAlign | PropertyId::Sort, _)
                    if entry.kind == WidgetKind::TableColumn =>
                {
                    entry.column.set(value, property);
                }
                (PropertyId::Title, _) => {}
                // The others are the business of the core.
                _ => return,
            }
            let Some(window) = &entry.window else {
                batch.changed.insert(node);
                return;
            };
            (
                window.handle,
                entry.label.clone(),
                entry.description.clone(),
            )
        };
        match property {
            PropertyId::Title => {
                sys::set_text(window, &text(value));
                batch.asked.extend(self.messages(Some(node)));
            }
            PropertyId::Visible => batch.toggled.push(node),
            _ if batch.asked.contains(&node) => {}
            _ => self.names.set(window, &label, &description),
        }
    }

    /// Takes a node away from its parent. Returns the group that it was in, which is as
    /// large as what is in it.
    fn unlink(&self, child: NodeId) -> Option<NodeId> {
        let mut nodes = self.nodes.borrow_mut();
        let parent = nodes.get_mut(&child)?.parent.take()?;
        let entry = nodes.get_mut(&parent)?;
        entry.children.retain(|sibling| *sibling != child);
        if matches!(
            entry.kind,
            WidgetKind::ScrollView | WidgetKind::List | WidgetKind::Tab
        ) {
            // It has shown what is in it, and nobody else.
            return None;
        }
        let around = self.with_group_around(&nodes, parent);
        nodes.get(&around)?.group.as_ref().map(|_| around)
    }

    fn apply(&self, ops: &[Op]) -> Result<(), BackendError> {
        let mut batch = Batch::default();
        for op in ops {
            self.change(op, &mut batch)?;
        }
        for (node, owner) in batch.opened {
            self.open(node, owner);
        }
        for (tabs, page) in batch.pages {
            if let Some(entry) = self.nodes.borrow_mut().get_mut(&tabs) {
                entry.is_untold = false;
            }
            self.turn_page(tabs, page);
        }
        self.close_lost_menu();
        self.drop_lost_focus();
        let topmost: HashSet<NodeId> = {
            let nodes = self.nodes.borrow();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            // A row that has left its List goes as it is, with the window around it.
            let is_left = |node: &NodeId| parent(node).is_none() && is_row(&nodes, *node);
            // What is put into one of these is not synced with it.
            let is_covered = |node: &NodeId| {
                let mut above = std::iter::successors(parent(node), parent);
                above.any(|above| batch.changed.contains(&above) && !is_left(&above))
            };
            let changed = batch.changed.iter();
            let changed = changed
                .filter(|node| nodes.contains_key(node) && !is_covered(node) && !is_left(node));
            changed
                .map(|node| self.with_group_around(&nodes, *node))
                .collect()
        };
        self.follow(topmost)?;
        // Also what is put somewhere: a row that was detached turns ago leaves its List then.
        let moved = batch.removed.iter().chain(&batch.inserted);
        self.leave_list(&moved.copied().collect::<Vec<_>>());
        self.settle_views();
        self.settle_tabs();
        self.settle_lists()?;
        self.settle_tables();
        for node in batch.valued {
            self.write_value(node);
        }
        for parent in batch.menus {
            self.write_menu(parent);
        }
        drop(batch.popups);
        self.hide_dialogs(&batch.destroyed, batch.files);
        self.keep_row_windows(&mut batch.destroyed);
        self.end_windows(batch.destroyed)?;
        let windows: HashSet<NodeId> = {
            let nodes = self.nodes.borrow();
            let inserted = batch.inserted.iter();
            inserted
                .filter_map(|node| Self::top(&nodes, *node))
                .collect()
        };
        windows.into_iter().for_each(|window| self.order(window));
        self.order_groups();
        // At last, so that nobody sees a window that is not complete.
        for node in batch.toggled {
            self.toggle(node);
        }
        for (node, is_first) in batch.sized {
            self.size_window(node, is_first);
        }
        for message in batch.asked {
            self.lay_out_message(message);
        }
        self.show_dialogs();
        // With the windows as they are shown by now.
        self.animate();
        // Not while the core is being told a size: whoever does that sees to it.
        if self.resizing.get() == 0 {
            self.keep_minimum_sizes();
        }
        Ok(())
    }

    // ----------------------------------------------------- the focus -----

    /// The control that has the focus in a window, or gets it once the window has
    /// the keyboard again.
    pub fn focus_in(&self, window: NodeId) -> Option<HWND> {
        let (handle, saved) = {
            let nodes = self.nodes.borrow();
            let window = nodes.get(&window)?.window.as_ref()?;
            (window.handle, window.focus)
        };
        if !sys::has_keyboard(handle) {
            return saved;
        }
        let focus = sys::focus();
        (focus != handle && sys::contains(handle, focus)).then_some(focus)
    }

    /// Takes the focus from a control that the user cannot reach any more. Windows
    /// would give it to nobody, and then no key would arrive in the window, or
    /// leave it where it is.
    fn drop_lost_focus(&self) {
        for (window, handle) in self.windows() {
            let Some(focus) = self.focus_in(window) else {
                continue;
            };
            let owner = sys::find_above(focus, |handle| self.node_of(handle));
            let is_kept = owner.is_some_and(|owner| {
                self.keeps_focus(owner) && Self::top(&self.nodes.borrow(), owner) == Some(window)
            });
            if !is_kept {
                self.save_focus(window, None);
                if sys::has_keyboard(handle) {
                    sys::set_focus(handle);
                }
            }
        }
    }

    pub fn save_focus(&self, window: NodeId, focus: Option<HWND>) {
        if let Some(entry) = self.nodes.borrow_mut().get_mut(&window)
            && let Some(window) = &mut entry.window
        {
            window.focus = focus;
        }
    }

    /// Gives the focus to the control that a window with the keyboard remembers.
    pub fn restore_focus(&self, window: NodeId) {
        let focus = self.with_window(window, |window| window.focus.take());
        focus.flatten().into_iter().for_each(sys::set_focus);
    }

    /// Puts the caret of a TextInput that gets the focus behind the text, unless the
    /// user has put it somewhere.
    pub fn settle_caret(&self, node: NodeId, control: HWND) {
        let is_loose = {
            let mut nodes = self.nodes.borrow_mut();
            let entry = nodes.get_mut(&node);
            entry.is_some_and(|entry| {
                let is_loose = std::mem::take(&mut entry.is_caret_loose);
                is_loose && entry.kind == WidgetKind::TextInput
            })
        };
        if is_loose {
            sys::move_caret(control, sys::content(control).len());
        }
    }

    pub fn give_focus(&self, node: NodeId, control: HWND) -> Result<(), ActionError> {
        let window = Self::top(&self.nodes.borrow(), node);
        let window = window.and_then(|window| Some((window, self.handle(window)?)));
        let (window, handle) = window.ok_or(ActionError::Hidden)?;
        self.settle_caret(node, control);
        self.reveal(node);
        if !sys::has_keyboard(handle) {
            // It has it as soon as the user turns to the window.
            self.save_focus(window, Some(control));
            return Ok(());
        }
        sys::set_focus(control);
        // A window of the application may hand it on to one in it.
        if sys::contains(control, sys::focus()) {
            Ok(())
        } else {
            let reason = "Windows did not give it the focus";
            Err(ActionError::Failed(reason.into()))
        }
    }

    // --------------------------------------------------- the values -----

    /// Has the control of a node show the value that the core knows.
    fn write_value(&self, node: NodeId) {
        let found = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node);
            entry.and_then(|entry| Some((entry.control.as_ref()?.handle, entry.value.clone()?)))
        };
        if let Some((control, value)) = found {
            let before = self.writing.replace(Some(node));
            let caret = self.write(node, control, &value);
            self.writing.set(before);
            self.follow_choice(node, control);
            // What an input method does because of this is input.
            if let Some(caret) = caret {
                self.put_caret(control, caret);
            }
        }
    }

    /// Puts the caret somewhere, where it is in view in a TextInput. A TextArea stays
    /// scrolled.
    fn put_caret(&self, control: HWND, caret: usize) {
        if self.kind_of(control) == Some(WidgetKind::TextArea) {
            sys::put_caret(control, caret);
        } else {
            sys::move_caret(control, caret);
        }
    }

    /// The focus of a RadioGroup follows the option that the application chooses.
    fn follow_choice(&self, node: NodeId, control: HWND) {
        if self.kind_of(control) != Some(WidgetKind::RadioGroup) {
            return;
        }
        let chosen = sys::radios(control)
            .into_iter()
            .find(|button| sys::is_checked(*button));
        if chosen.is_some() && self.has_radio_focus(node, control) {
            self.focus_radio(node, control, chosen);
        }
    }

    /// Writes a text or a mark into a control, if it has another one: rule 5 of the
    /// architecture document. Returns where the caret of the text belongs, if it is
    /// to be seen.
    fn write(&self, node: NodeId, control: HWND, value: &Value) -> Option<usize> {
        match value {
            _ if self.kind_of(control) == Some(WidgetKind::RadioGroup) => {
                let look = self.control(node)?.look;
                sys::mark_radios(control, look.option(value));
                None
            }
            _ if self.kind_of(control) == Some(WidgetKind::Select) => {
                let look = self.control(node)?.look;
                sys::choose(control, look.option(value));
                None
            }
            Value::String(new) if self.kind_of(control) == Some(WidgetKind::TextArea) => {
                let is_composed = self.composition(node) == Composition::Within;
                sys::write_area(control, new, is_composed)
            }
            Value::String(new) => {
                let old = sys::content(control);
                if old.iter().copied().eq(new.encode_utf16()) {
                    return None;
                }
                let caret = controls::caret_after(&old, sys::caret(control), new);
                // The new text has the letter or not, as the application wants, and
                // the control would add it once more. What is beside the text goes
                // on, and comes in behind the caret.
                if self.composition(node) == Composition::Within {
                    sys::drop_composition(control);
                }
                sys::set_text(control, new);
                let window = Self::top(&self.nodes.borrow(), node);
                let is_focused = window.and_then(|window| self.focus_in(window)) == Some(control);
                if !is_focused && let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
                    entry.is_caret_loose = true;
                }
                is_focused.then_some(caret)
            }
            Value::Bool(is_on) => {
                if sys::is_checked(control) != *is_on {
                    sys::set_checked(control, *is_on);
                }
                None
            }
            _ => None,
        }
    }

    pub fn set_composition(&self, node: NodeId, composition: Composition) {
        if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
            entry.composition = composition;
        }
    }

    pub fn composition(&self, node: NodeId) -> Composition {
        let nodes = self.nodes.borrow();
        nodes
            .get(&node)
            .map_or(Composition::None, |entry| entry.composition)
    }

    // ----------------------------------------------------- the input -----

    /// A control has told its window something. Returns whether that means
    /// anything here.
    pub fn notified(&self, control: HWND, what: u32) -> bool {
        let (Some(node), Some(kind)) = (self.node_of(control), self.kind_of(control)) else {
            return false;
        };
        if kind == WidgetKind::Select {
            return self.select_notified(node, control, what);
        }
        match (kind, what) {
            (WidgetKind::TextArea, EN_CHANGE) if sys::is_changing(control) => {}
            (WidgetKind::Button, BN_CLICKED) => self.signal(node, Signal::Click),
            (WidgetKind::Checkbox | WidgetKind::Toggle, BN_CLICKED)
            | (WidgetKind::TextInput | WidgetKind::TextArea, EN_CHANGE) => {
                self.signal(node, Signal::Change);
            }
            // As in a dialog: Enter presses the button with the focus, and the mark
            // of the default button says so.
            (WidgetKind::Button, BN_SETFOCUS) => self.mark_button(node, control, true),
            (WidgetKind::Button, BN_KILLFOCUS) => self.mark_button(node, control, false),
            (WidgetKind::TextInput, EN_SETFOCUS) => {
                if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
                    entry.is_caret_loose = false;
                }
            }
            _ => return false,
        }
        true
    }

    /// What a Select has told. While its list is open, the arrow keys and the pointer
    /// change what it shows, and Windows leaves it so when the user gives up. So what
    /// counts is what it shows once the user has taken an option, and anything else is
    /// undone.
    fn select_notified(&self, node: NodeId, control: HWND, what: u32) -> bool {
        if self.writing.get() == Some(node) {
            return true;
        }
        let take = |is_taken| {
            let mut nodes = self.nodes.borrow_mut();
            let entry = nodes.get_mut(&node);
            entry.is_some_and(|entry| std::mem::replace(&mut entry.is_taken, is_taken))
        };
        match what {
            CBN_DROPDOWN => {
                take(false);
                if let Some(select) = self.control(node) {
                    let fonts = self.fonts(select.dpi);
                    sys::fit_list(control, controls::options_width(&select.look, &fonts));
                }
            }
            CBN_SELENDOK => {
                take(!sys::is_interrupted());
            }
            CBN_SELENDCANCEL => {
                take(false);
            }
            CBN_CLOSEUP if take(false) => self.choose_option(node, control),
            CBN_CLOSEUP => self.write_value(node),
            // By a key or a letter, or by a click in a list that has just closed.
            CBN_SELCHANGE if !sys::is_open(control) => self.choose_option(node, control),
            CBN_SELCHANGE => {}
            _ => return false,
        }
        true
    }

    /// A tool has selected an option of a Select, which is as if the user had taken
    /// it: that is the choice, and an open list closes.
    pub fn take_selected(&self, node: NodeId, control: HWND) {
        if sys::is_enabled(control) {
            self.choose_option(node, control);
            sys::close_list(control);
        } else {
            self.write_value(node);
        }
    }

    /// Closes the lists of the Selects in a window or a ScrollView. Windows would take
    /// what the arrow keys have reached for the choice of the user, and leaves a list
    /// where it is as its control moves.
    pub fn close_lists_in(&self, around: NodeId) {
        if let Some(around) = self.handle(around) {
            self.close_lists_inside(around);
        }
    }

    pub fn close_lists_inside(&self, around: HWND) {
        // Only the handles: this is done for each step of the wheel. They are
        // collected first, as closing a list calls back.
        let selects: Vec<HWND> = {
            let nodes = self.nodes.borrow();
            let selects = nodes
                .values()
                .filter(|entry| entry.kind == WidgetKind::Select);
            selects
                .filter_map(|entry| Some(entry.control.as_ref()?.handle))
                .collect()
        };
        for select in selects {
            if sys::contains(around, select) {
                sys::close_list(select);
            }
        }
    }

    /// The user has chosen what a Select shows. It is the value from now on, also for
    /// options that come before the core hears of it.
    fn choose_option(&self, node: NodeId, control: HWND) {
        let chosen = sys::chosen(control);
        let is_new = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&node) else {
                return;
            };
            // Those that the control has.
            let options = entry.control.as_ref().map(|control| &control.look.options);
            let option = options
                .zip(chosen)
                .and_then(|(all, chosen)| all.get(chosen));
            let value = option.map(|option| Value::String(option.clone()));
            let is_new = value.is_some() && value != entry.value;
            if is_new {
                entry.value = value;
                entry.is_untold = true;
            }
            is_new
        };
        if is_new {
            self.signal(node, Signal::Change);
        }
    }

    /// The user has moved the thumb of a trackbar.
    pub fn scrolled(&self, control: HWND) -> bool {
        let Some((node, range)) = self.slider(control) else {
            return false;
        };
        // Windows goes on with a drag whatever happens to the control meanwhile.
        if !sys::is_enabled(control) || !sys::is_visible(control) {
            controls::show_position(control, &range, &self.names);
            return true;
        }
        let position = sys::position(control);
        // It tells of a move that ends where it began, too.
        if position != range.position(range.shown()) {
            self.choose(node, control, range.at(position));
        }
        true
    }

    /// A key of a Slider was pressed.
    pub fn step(&self, control: HWND, way: SliderMove) {
        if let Some((node, range)) = self.slider(control) {
            self.choose(node, control, range.steps().moved(range.shown(), way));
        }
    }

    /// A tool has asked for a value of a Slider, see [`Names::take_wanted`].
    /// Whether the Slider has it now.
    pub fn choose_wanted(&self, node: NodeId, control: HWND) -> bool {
        let wanted = self.names.take_wanted(control);
        wanted.is_some_and(|wanted| self.choose_number(node, control, wanted).is_ok())
    }

    /// Moves the thumb of a Slider as a user could, to the allowed number that is
    /// nearest.
    fn choose_number(&self, node: NodeId, control: HWND, number: f64) -> Result<(), ActionError> {
        if !sys::is_enabled(control) {
            return Err(disabled());
        }
        if let Some((_, range)) = self.slider(control) {
            let chosen = range.steps().chosen(number);
            let chosen = chosen.map_err(|error| ActionError::Failed(error.to_string()))?;
            self.choose(node, control, chosen);
        }
        Ok(())
    }

    fn slider(&self, control: HWND) -> Option<(NodeId, Range)> {
        let node = self.node_of(control)?;
        let nodes = self.nodes.borrow();
        let entry = nodes.get(&node)?;
        (entry.kind == WidgetKind::Slider).then_some((node, entry.range))
    }

    /// Has a Slider show `value`, one that is allowed, and reports it if it
    /// showed another.
    fn choose(&self, node: NodeId, control: HWND, value: f64) {
        let (range, is_new) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&node) else {
                return;
            };
            #[allow(clippy::float_cmp)]
            let is_new = value != entry.range.shown();
            // Else the value stays, which may be outside the limits.
            if is_new {
                entry.range.number = value;
                if let Some(control) = &mut entry.control {
                    control.look.range.number = value;
                }
            }
            (entry.range, is_new)
        };
        // Also where nothing changes: the thumb may be between two steps.
        controls::show_position(control, &range, &self.names);
        if is_new {
            self.signal(node, Signal::Change);
        }
    }

    /// The user has done something.
    pub fn signal(&self, node: NodeId, signal: Signal) {
        if signal == Signal::Change && self.writing.get() == Some(node) {
            return;
        }
        if self.busy.get() > 0 {
            self.held.borrow_mut().push((node, signal));
        } else if signal == Signal::Change && self.composition(node) == Composition::Within {
            // Windows takes the letter out of the text once it is finished, and then
            // types it. By the turn, which comes after all that waits, it is there.
            self.held.borrow_mut().push((node, signal));
            self.requests.ask();
        } else {
            self.flush();
            self.push(node, signal);
        }
    }

    /// Pushes the input that was held, in its order.
    pub fn flush(&self) {
        if self.busy.get() == 0 {
            for (node, signal) in self.held.take() {
                self.push(node, signal);
            }
            for host in self.resized.take() {
                self.sink.invalidate_measurement(host);
            }
            self.take_answers();
        }
    }

    fn push(&self, node: NodeId, signal: Signal) {
        let (kind, control) = {
            let nodes = self.nodes.borrow();
            let Some(entry) = nodes.get(&node) else {
                return;
            };
            let control = entry.control.as_ref().map(|control| control.handle);
            (entry.kind, control)
        };
        let event = match signal {
            Signal::Click => InputEvent::Click { node },
            Signal::Submit => InputEvent::Submit { node },
            Signal::Enter => InputEvent::Enter { node },
            Signal::Close => InputEvent::CloseRequested { node },
            Signal::Answer(answer) => InputEvent::Answer { node, answer },
            Signal::Change if matches!(kind, WidgetKind::Select | WidgetKind::RadioGroup) => {
                let mut nodes = self.nodes.borrow_mut();
                let Some(entry) = nodes.get_mut(&node) else {
                    return;
                };
                let is_untold = std::mem::take(&mut entry.is_untold);
                let Some(value) = entry.value.clone().filter(|_| is_untold) else {
                    return;
                };
                InputEvent::Edit { node, value }
            }
            Signal::Change if kind == WidgetKind::Tabs => {
                let mut nodes = self.nodes.borrow_mut();
                let Some(entry) = nodes.get_mut(&node) else {
                    return;
                };
                let is_untold = std::mem::take(&mut entry.is_untold);
                let Some(page) = entry.pages.shown.filter(|_| is_untold) else {
                    return;
                };
                InputEvent::ShowPage { node, page }
            }
            Signal::Change if kind == WidgetKind::Table => {
                let rows = control.and_then(|control| self.take_selection(node, control));
                let Some(rows) = rows else {
                    return;
                };
                InputEvent::SelectRows { node, rows }
            }
            Signal::Change if kind == WidgetKind::Slider => {
                let range = self.nodes.borrow().get(&node).map(|entry| entry.range);
                let Some(range) = range else {
                    return;
                };
                let value = Value::F64(range.shown());
                InputEvent::Edit { node, value }
            }
            Signal::Change => {
                // What the control has by now.
                let value = control.and_then(|control| controls::content(kind, control));
                let mut nodes = self.nodes.borrow_mut();
                let entry = nodes.get_mut(&node).filter(|entry| entry.value != value);
                let (Some(entry), Some(value)) = (entry, value) else {
                    return;
                };
                entry.value = Some(value.clone());
                InputEvent::Edit { node, value }
            }
        };
        self.sink.push(event);
    }

    /// Runs a method of [`Backend`]. What the user does during it is pushed once
    /// it has returned.
    pub fn busy<T>(&self, work: impl FnOnce() -> T) -> T {
        self.busy.set(self.busy.get() + 1);
        let result = work();
        self.busy.set(self.busy.get() - 1);
        if self.busy.get() == 0 && !self.held.borrow().is_empty() {
            sys::post(self.hub, FLUSH);
        }
        self.follow_outdated();
        self.follow_looks();
        result
    }

    pub fn report(&self, error: TurnError) {
        let handler = self.on_error.borrow().clone();
        match handler {
            Some(handler) => handler(&error),
            // Not `eprintln!`, which panics if stderr is broken.
            None => {
                // With what the backend has said, which ends the application.
                let cause = match &error {
                    TurnError::Apply(cause) => format!(": {cause}"),
                    _ => String::new(),
                };
                let _ = writeln!(std::io::stderr(), "nativane-win32: {error}{cause}");
            }
        }
        if matches!(error, TurnError::Apply(_)) {
            self.has_failed.set(true);
        }
        self.errors.borrow_mut().push(error);
    }

    // ------------------------------------------------ the inspection -----

    /// Where a node is in the content area of its window, and where its parent is,
    /// both in physical pixels.
    pub fn places(&self, node: NodeId) -> Option<(Area, Area)> {
        let nodes = self.nodes.borrow();
        let entry = nodes.get(&node)?;
        if let Some(window) = &entry.window {
            let (width, height) = window.size();
            let area = Area {
                width,
                height,
                ..Area::default()
            };
            return Some((area, Area::default()));
        }
        if entry.kind == WidgetKind::TableColumn {
            drop(nodes);
            return self.heading_place(node);
        }
        let around = self.surroundings(&nodes, node);
        let scale = Scale::of(around.dpi);
        let origin = match around.holder {
            Holder::View(view) => {
                let (place, _) = self.places(view)?;
                let (x, y) = self.port(&nodes, view)?.shift();
                (place.x - x, place.y - y)
            }
            Holder::Row(row) => self.row_corner(&nodes, row)?,
            Holder::Window => (0, 0),
        };
        let (x, y) = around.corner;
        let mut parent = Area {
            x: origin.0 + scale.edge(x),
            y: origin.1 + scale.edge(y),
            ..Area::default()
        };
        if let Some(item) = entry
            .item
            .as_ref()
            .filter(|_| around.holder == Holder::Row(node))
        {
            // The first of all rows.
            parent.y = origin.1 - item.top();
        }
        // A control is where Windows has it, unless it is only in the middle of
        // its frame, or it or a ScrollView around it is far away.
        let above = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        let is_beyond = std::iter::successors(Some(node), above)
            .filter_map(|node| nodes.get(&node))
            .any(|entry| {
                let is_beyond = entry.control.as_ref().is_some_and(|c| c.is_beyond);
                is_beyond || entry.item.as_ref().is_some_and(|item| item.is_beyond)
            });
        let is_there = |_: &&Control| !is_beyond && controls::centered_height(entry.kind).is_none();
        let area = match entry.control.as_ref().filter(is_there) {
            Some(control) => {
                let handle = control.handle;
                drop(nodes);
                sys::place_in(around.window, handle)
            }
            None => {
                let area = frame_area(scale, around.corner, entry.frame);
                Area {
                    x: origin.0 + area.x,
                    y: origin.1 + area.y,
                    ..area
                }
            }
        };
        Some((area, parent))
    }

    fn observed(&self, node: NodeId) -> Option<Observed> {
        let window = Self::top(&self.nodes.borrow(), node)?;
        if !self.is_shown(node, window) {
            return None;
        }
        let (dpi, kind, padding, children, control) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node)?;
            let dpi = nodes.get(&window)?.window.as_ref()?.dpi;
            let shown = entry.children.iter();
            let shown = shown.filter(|child| nodes.get(child).is_some_and(|child| child.visible));
            (
                dpi,
                entry.kind,
                entry.padding,
                shown.copied().collect::<Vec<_>>(),
                entry.control.clone(),
            )
        };
        let scale = Scale::of(dpi);
        let (area, parent) = self.places(node)?;
        let frame = |x: i32, y: i32| Rect {
            x: scale.logical(x),
            y: scale.logical(y),
            width: scale.logical(area.width),
            height: scale.logical(area.height),
        };
        let content_size = match &control {
            Some(_) if kind == WidgetKind::NativeHost => self.natural_size(node),
            Some(control) if kind == WidgetKind::ScrollView => {
                self.view_content(node, control, &children)
            }
            None if kind == WidgetKind::TableColumn => self.heading_size(node, dpi),
            Some(control) => controls::content_size(kind, control, &self.fonts(control.dpi)),
            None if kind == WidgetKind::Message => Size {
                width: scale.logical(area.width),
                height: scale.logical(area.height),
            },
            None => {
                let [top, right, bottom, left] = padding;
                let mut size = Size {
                    width: left + right,
                    height: top + bottom,
                };
                for child in children {
                    let Some((child, _)) = self.places(child) else {
                        continue;
                    };
                    let far = scale.logical(child.x - area.x + child.width) + right;
                    let low = scale.logical(child.y - area.y + child.height) + bottom;
                    size.width = size.width.max(far);
                    size.height = size.height.max(low);
                }
                size
            }
        };
        Some(Observed {
            frame: frame(area.x - parent.x, area.y - parent.y),
            window_frame: frame(area.x, area.y),
            content_size,
            focused: self.is_focus_at(node),
        })
    }

    /// Whether the control of a node has the focus, or what is in it, if that is no node
    /// of its own.
    fn is_focus_at(&self, node: NodeId) -> bool {
        let found = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node);
            let found = entry.and_then(|entry| Some((entry.kind, entry.control.as_ref()?.handle)));
            found.zip(Self::top(&nodes, node))
        };
        let Some(((kind, control), window)) = found else {
            return false;
        };
        let has_nodes = matches!(
            kind,
            WidgetKind::ScrollView | WidgetKind::List | WidgetKind::Tab
        );
        let is_at = self
            .focus_in(window)
            .is_some_and(|focus| focus == control || !has_nodes && sys::contains(control, focus));
        // Most have it not, and then nothing else has to be looked at. A window behind a
        // Dialog remembers its focus, and no key reaches it.
        is_at && !self.is_behind_dialog(window) && self.is_shown(node, window)
    }

    /// Whether a node is shown in this window, which is one that can be seen.
    fn is_shown(&self, node: NodeId, window: NodeId) -> bool {
        let handle = {
            let nodes = self.nodes.borrow();
            let top = nodes.get(&window).filter(|top| top.visible);
            let handle = top.and_then(|top| Some(top.window.as_ref()?.handle));
            let is_visible = node == window || self.is_shown_by_application(&nodes, node);
            handle.filter(|_| is_visible)
        };
        handle.is_some_and(sys::is_visible)
    }

    fn act(&self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        let kind = self.nodes.borrow().get(&node).map(|entry| entry.kind);
        let kind = kind.ok_or(ActionError::StaleNode(node))?;
        let window = Self::top(&self.nodes.borrow(), node);
        let window = window.filter(|window| self.is_embedded(*window));
        if let Some(window) = window {
            let is_scrolling = matches!(action, Action::ScrollTo | Action::ScrollToRow(_));
            self.check_place(window, is_scrolling)?;
            // The program around does both.
            let is_its = matches!(action, Action::Close | Action::Resize { .. });
            if is_its && window == node {
                return Err(ActionError::Unsupported);
            }
        }
        let handle = self.handle(node);
        match (action, kind, handle) {
            // Not `BM_CLICK`, which would take the focus from where it is.
            (Action::Click, WidgetKind::Button, Some(button)) => {
                if !sys::notify_click(button) {
                    return Err(disabled());
                }
            }
            (
                Action::Click | Action::Toggle,
                WidgetKind::Checkbox | WidgetKind::Toggle,
                Some(checkbox),
            ) => {
                if !sys::toggle(checkbox) {
                    return Err(disabled());
                }
            }
            (
                Action::SetValue(value),
                WidgetKind::TextInput | WidgetKind::TextArea,
                Some(input),
            ) => {
                let allowed = PropertyId::Value.check(value);
                allowed.map_err(|error| ActionError::Failed(error.to_string()))?;
                if let Some(caret) = self.write(node, input, &clean(value)) {
                    self.put_caret(input, caret);
                }
            }
            (Action::SetValue(value), WidgetKind::Select, Some(select)) => {
                let control = self.control(node);
                let option = control.and_then(|control| control.look.option(value));
                let missing = || ActionError::Failed("the control does not have it".into());
                if !sys::take_option(select, option.ok_or_else(missing)?) {
                    return Err(disabled());
                }
            }
            (Action::SetValue(value), WidgetKind::RadioGroup, Some(group)) => {
                let control = self.control(node);
                let option = control.and_then(|control| control.look.option(value));
                let missing = || ActionError::Failed("the control does not have it".into());
                let button = sys::radios(group)
                    .into_iter()
                    .nth(option.ok_or_else(missing)?);
                if !sys::notify_click(button.ok_or_else(missing)?) {
                    return Err(disabled());
                }
            }
            (Action::Focus, WidgetKind::RadioGroup, Some(group)) => {
                let missing = || ActionError::Failed("the RadioGroup has no options".into());
                let button = sys::radio_stop(group).ok_or_else(missing)?;
                self.give_focus(node, button)?;
                self.show_within(node, group, button);
            }
            (&Action::ShowPage(page), WidgetKind::Tabs, Some(tabs)) => {
                if !self.choose_page(node, tabs, page) {
                    return Err(disabled());
                }
            }
            (Action::Focus, WidgetKind::Tabs, Some(tabs)) => {
                let shown = self.nodes.borrow().get(&node).and_then(|e| e.pages.shown);
                if shown.is_none() {
                    return Err(ActionError::Failed("the Tabs have no page".into()));
                }
                self.give_focus(node, tabs)?;
            }
            (Action::SetValue(value), WidgetKind::Slider, Some(slider)) => {
                let allowed = PropertyId::Number.check(value);
                allowed.map_err(|error| ActionError::Failed(error.to_string()))?;
                if let Value::F64(number) = value {
                    self.choose_number(node, slider, *number)?;
                }
            }
            (Action::Click, WidgetKind::MenuItem, _) => self.choose_item(node)?,
            (Action::Click, WidgetKind::TableColumn, _) => self.click_heading(node)?,
            (Action::SelectRows(rows), WidgetKind::Table, Some(table)) => {
                if !sys::is_enabled(table) {
                    return Err(disabled());
                }
                self.select_as_user(node, table, rows);
                self.flush();
            }
            (&Action::ScrollToRow(row), WidgetKind::Table, Some(table)) => {
                sys::show_row(table, row);
                self.report_rows(node);
            }
            (&Action::ScrollToRow(row), WidgetKind::List, Some(_)) => self.show_row(node, row),
            // What Enter says there: the core decides what is done with it.
            (Action::Submit, WidgetKind::Table, Some(_)) => self.signal(node, Signal::Enter),
            (Action::Submit, WidgetKind::TextInput, Some(input)) => {
                // Enter would end the composition, and do no more.
                if self.composition(node) != Composition::None {
                    let reason = "an input method is composing in it";
                    return Err(ActionError::Failed(reason.into()));
                }
                sys::press_enter(input);
            }
            (
                Action::Focus,
                WidgetKind::Button
                | WidgetKind::Checkbox
                | WidgetKind::Toggle
                | WidgetKind::Select
                | WidgetKind::TextInput
                | WidgetKind::TextArea
                | WidgetKind::Slider
                | WidgetKind::Table
                | WidgetKind::List,
                Some(control),
            ) => self.give_focus(node, control)?,
            (&Action::Answer(answer), WidgetKind::Message, _) => {
                let missing = || ActionError::Failed("the Message does not have the button".into());
                let button = self.answer_button(node, answer);
                if !sys::notify_click(button.ok_or_else(missing)?) {
                    return Err(disabled());
                }
            }
            (Action::Focus, WidgetKind::NativeHost, Some(host)) => self.focus_host(node, host)?,
            (Action::ScrollTo, ..) => self.show_part(node, None),
            (Action::Close, WidgetKind::Window | WidgetKind::Dialog, Some(window)) => {
                sys::ask_to_close(window);
            }
            (&Action::Resize { width, height }, WidgetKind::Window | WidgetKind::Dialog, _) => {
                self.drag_border(node, width, height);
            }
            _ => return Err(ActionError::Unsupported),
        }
        Ok(())
    }
}

/// The physical pixels of a frame in a parent whose corner is here.
pub(crate) fn frame_area(scale: Scale, (x, y): (f64, f64), frame: Rect) -> Area {
    let (left, top) = (x + frame.x, y + frame.y);
    let (x, y) = (scale.edge(left), scale.edge(top));
    Area {
        x,
        y,
        width: scale.edge(left + frame.width) - x,
        height: scale.edge(top + frame.height) - y,
    }
}

/// Where the control of a node goes in a parent whose corner is here.
pub(crate) fn area(scale: Scale, corner: (f64, f64), entry: &Node) -> Area {
    let mut area = frame_area(scale, corner, entry.frame);
    if let Some(height) = controls::centered_height(entry.kind) {
        let height = scale.up(height);
        if area.height > height {
            area.y += (area.height - height) / 2;
            area.height = height;
        }
    }
    Area {
        width: area.width.min(MAX_SIZE),
        height: area.height.min(MAX_SIZE),
        ..area
    }
}

impl Backend for Win32Backend {
    fn info(&self) -> BackendInfo {
        BackendInfo {
            name: NAME,
            capabilities: &[
                Capability::MultipleWindows,
                Capability::Screenshot,
                Capability::NativeHost,
                Capability::Menus,
                Capability::FileDialogs,
                #[cfg(feature = "host-input")]
                Capability::HostInput,
            ],
            layout: LayoutMode::Core,
        }
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        let requests = Arc::clone(&self.0.requests);
        Box::new(move || requests.ask())
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        self.0.busy(|| self.0.apply(ops))
    }

    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        let shared = &self.0;
        let found = {
            let nodes = shared.nodes.borrow();
            let entry = nodes.get(&node);
            if let Some(image) = entry.filter(|entry| entry.kind == WidgetKind::Image) {
                return image.image.measure(request);
            }
            entry.and_then(|entry| Some((entry.kind, entry.control.clone()?)))
        };
        shared.busy(|| {
            found.map_or_else(Size::default, |(kind, control)| {
                match kind {
                    WidgetKind::NativeHost => return shared.natural_size(node),
                    WidgetKind::Table => {
                        return shared.table_size(node, control.handle, control.dpi, request);
                    }
                    _ => {}
                }
                controls::measure(kind, &control, &shared.fonts(control.dpi), request)
            })
        })
    }

    fn insets(&self, node: NodeId) -> Insets {
        self.0.insets(node)
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        self.0.busy(|| self.0.observed(node))
    }

    fn focused(&self, root: NodeId) -> Option<NodeId> {
        self.0.busy(|| self.0.focused_in(root))
    }

    fn has_focus(&self, node: NodeId) -> bool {
        self.0.busy(|| self.0.is_focus_at(node))
    }

    fn decode_error(&self, node: NodeId) -> Option<ImageFileError> {
        let nodes = self.0.nodes.borrow();
        nodes
            .get(&node)
            .and_then(|entry| entry.image.decode_error())
    }

    fn is_current(&self, root: NodeId) -> bool {
        self.0.is_drawn(root)
    }

    fn request_drawing(&mut self, root: NodeId) {
        self.0.busy(|| self.0.draw(root));
    }

    fn content_type(&self, node: NodeId) -> Option<String> {
        self.0.content(node).map(sys::class_name)
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        // Not busy: what the control says now is what the user would say.
        self.0.flush();
        self.0.is_acting.set(true);
        let result = self.0.act(node, action);
        self.0.is_acting.set(false);
        self.0.follow_looks();
        result
    }

    fn input(&mut self, node: NodeId, request: InputRequest) {
        #[cfg(feature = "host-input")]
        self.0.begin_input(node, request);
        #[cfg(not(feature = "host-input"))]
        {
            let _ = node;
            let reason = "the backend was built without the pointer and keys for a NativeHost";
            request.answer(Err(ActionError::NotPossible(reason.into())));
        }
    }

    fn copy_text(&mut self, request: CopyRequest) {
        self.0.clipboard.borrow_mut().copy(request);
    }

    fn paste_text(&mut self, request: PasteRequest) {
        self.0.clipboard.borrow_mut().paste(request);
    }

    fn capture(&mut self, node: NodeId) -> Result<Image, CaptureError> {
        self.0.busy(|| self.0.picture(node))
    }
}
