//! The state of the backend and its implementation of [`Backend`].
//!
//! No borrow of the state is held while the core is called, or AppKit in a way that
//! may call back: a window tells its delegate at once that it has another size, and
//! the core comes out of `resize`.
//!
//! An op changes the state alone. What the controls have to follow of it is done
//! once, at the end of the batch: so a node that moves within its window keeps its
//! control where it is, with the focus.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use nativane_core::{
    Action, ActionError, Answer, Application, Backend, BackendError, BackendInfo, Capability,
    CaptureError, CopyRequest, EnumValue, Image, ImageFile, ImageFileError, ImageFit, InputEvent,
    InputRequest, InputSink, Insets, LayoutMode, MeasureRequest, NodeId, Observed, Op,
    PasteRequest, Pictures, PropertyId, Rect, ScrollAxis, ShownFile, Size, Strings, TextStyle,
    TurnError, Value, WidgetKind,
};
use objc2::MainThreadMarker;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObject};
use objc2_app_kit::{NSAccessibility, NSControl, NSControlStateValueOn, NSView, NSWindow};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSString};

use crate::context_menu::{Asked, Open};
use crate::controls::{
    Control, Look, Native, Range, Rulers, area, chosen_radio, focused_radio, has_control, logical,
    radio_target, whole_area,
};
use crate::dialog::{Opened, Sheets};
use crate::embedded::{self, Embedded, Tabbed};
use crate::event_loop::{self, Requests};
use crate::files::FileDialog;
use crate::focus::Chain;
use crate::host::{self, Content};
use crate::list::{Item, List, is_row};
use crate::menu::Entry;
use crate::menu_bar;
use crate::message::Question;
use crate::presence;
use crate::radio::focus_radio;
use crate::scale::Scale;
use crate::scroll::Kept;
use crate::sys::{self, Clipboard, Group, Listener, Observer, Picture, RowView, TURNS};
use crate::table::{Column, Table, inside};
use crate::tabs::{Pages, is_hidden_page};
use crate::text;
use crate::window::Window;

/// What [`BackendInfo::name`] is.
pub(crate) const NAME: &str = "appkit";

/// Whether this backend does not have a kind yet. The place of such a node stays
/// empty: neither it nor what is in it is shown. The API spec has the list, and
/// only while a milestone is built.
pub(crate) fn is_unfinished(kind: WidgetKind) -> bool {
    kind.unfinished().contains(&NAME)
}

thread_local! {
    static NUMBERS: Cell<u64> = const { Cell::new(0) };
    /// The backends of this thread, for the menu and for NativeHosts.
    static BACKENDS: RefCell<Vec<Weak<Shared>>> = const { RefCell::new(Vec::new()) };
}

/// What the user does with a control or a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Click,
    /// The text of a TextInput or a TextArea, the mark of a Checkbox, the state of a Toggle, the
    /// option of a Select or a RadioGroup or what is selected in a Table is another
    /// one.
    Change,
    Submit,
    /// Return in a window, which no control has taken.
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
    is_primary: bool,
    pub text: String,
    wraps: bool,
    style: TextStyle,
    placeholder: String,
    pub label: String,
    pub description: String,
    /// Whether the control says that it is in a group.
    pub is_in_group: bool,
    /// Of a Column, a Row or a Grid with a name, once something is in it or asks.
    pub group: Option<Retained<Group>>,
    /// Of a TextInput, TextArea, Checkbox or Toggle, as the core knows it. Of a Select or a
    /// RadioGroup it is what the user has chosen as soon as that is so.
    value: Option<Value>,
    options: Strings,
    /// Of a Select, a RadioGroup or Tabs: the user has chosen the value or the page, and
    /// the core does not know yet.
    pub is_untold: bool,
    /// Of Tabs.
    pub pages: Pages,
    padding: [f64; 4],
    /// Of a Slider or a ProgressBar.
    range: Range,
    /// Of an Image: its file.
    pub picture: Option<ShownFile<Picture>>,
    pub fit: ImageFit,
    /// Of a ScrollView, and that of a List.
    pub axis: ScrollAxis,
    /// Of a List.
    pub list: List,
    /// Of a row of a List: the view around it.
    pub item: Option<Item>,
    /// Of a Table.
    pub table: Table,
    /// Of a TableColumn.
    pub column: Column,
    /// Of a kind that has one, if it is or was in a window. It is away while it
    /// follows the state, when AppKit may call code of the application.
    pub control: Option<Control>,
    /// Of a Window, a Dialog or a Message.
    pub window: Option<Window>,
    /// Of a Message.
    pub question: Option<Question>,
    /// Of an OpenDialog or a SaveDialog.
    pub files: Option<FileDialog>,
    /// Of a Menu, a MenuItem or a Separator in a Menu.
    pub entry: Option<Entry>,
}

impl Node {
    /// Whether the application would have what is a window of its own on the screen. The
    /// core has no frame for what is only answered.
    pub fn is_wanted(&self) -> bool {
        self.visible && (self.has_frame || self.kind.is_answered())
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Whether a Window is there for the user, also behind something else, or a Dialog or
    /// Message is a sheet that is, as long as its Window is: see [`Shared::is_shown`].
    pub fn is_shown(&self) -> bool {
        let is_up = self.window.as_ref().is_some_and(|window| window.is_up)
            || self.files.as_ref().is_some_and(FileDialog::is_up);
        self.is_wanted() && (is_up || self.kind == WidgetKind::Window)
    }

    pub fn shows_children(&self) -> bool {
        self.visible && self.kind != WidgetKind::Menu && !is_unfinished(self.kind)
    }

    /// Whether a MenuItem has a mark.
    pub fn has_mark(&self) -> bool {
        self.value == Some(Value::Bool(true))
    }
}

pub(crate) struct Shared {
    /// The backends of a process count from 0.
    pub id: u64,
    /// The Windows that are in a window of a program, also before the turn that creates them.
    pub embedded: RefCell<HashMap<NodeId, Embedded>>,
    /// Those whose shells are gone, until they close.
    pub lost: RefCell<Vec<NodeId>>,
    /// Whether the sheets follow what is around an embedded Window.
    pub is_following: Cell<bool>,
    /// Tab in a window of a program.
    pub tabbed: RefCell<Option<Tabbed>>,
    /// Whether the loop is that of a program, see [`start`](crate::start).
    pub is_guest: Cell<bool>,
    /// Is called after a turn, outside of it.
    pub after_turn: RefCell<Option<Rc<dyn Fn() -> bool>>>,
    /// This.
    pub own: Weak<Shared>,
    pub main: MainThreadMarker,
    pub sink: InputSink,
    pub requests: Arc<Requests>,
    pub nodes: RefCell<HashMap<NodeId, Node>>,
    /// The Dialogs and Messages that are open, in this order.
    pub opened: RefCell<Vec<Opened>>,
    /// Those that are on the screen.
    pub sheets: RefCell<Vec<Sheets>>,
    /// Whether the last key that went down in a window is one that repeats.
    pub is_key_held: Cell<bool>,
    /// The key that has chosen an item of a Menu, until another one goes down.
    pub chosen_with: Cell<Option<u16>>,
    /// The context menu that is open.
    pub open_menu: RefCell<Option<Open>>,
    pub asked_menu: RefCell<Option<Asked>>,
    /// The number of the window in which the last row of clicks has begun, or `None` after a
    /// key.
    pub first_click: Cell<Option<usize>>,
    /// The nodes of the controls and windows, by the address of the object.
    objects: RefCell<HashMap<usize, NodeId>>,
    pub listener: Retained<Listener>,
    pub rulers: Rulers,
    /// How many methods of [`Backend`] are running, `perform` not counted.
    pub busy: Cell<u32>,
    /// Whether `perform` is running.
    pub is_acting: Cell<bool>,
    /// What had the focus in a control that gets another parent.
    pub kept: RefCell<Option<Kept>>,
    /// How many times the core is being told a size.
    pub resizing: Cell<u32>,
    /// The control whose value the backend is writing.
    pub writing: Cell<Option<NodeId>>,
    /// The RadioGroups with the focus that have got other options.
    pub refocused: RefCell<Vec<NodeId>>,
    /// The nodes that have their name from a Label, each with that Label.
    titles: RefCell<HashMap<NodeId, NodeId>>,
    /// Real input that arrived during one of the methods.
    held: RefCell<Vec<(NodeId, Signal)>>,
    /// What the application has put into NativeHosts.
    pub contents: RefCell<HashMap<NodeId, Content>>,
    /// Whether the backend itself is moving that.
    pub is_placing: Cell<bool>,
    /// What the Images show.
    pub pictures: Pictures<Picture>,
    /// NativeHosts and Tables to be measured again once no method is running.
    pub resized: RefCell<HashSet<NodeId>>,
    /// Controls and windows of nodes that are gone. AppKit may be in the middle of
    /// one of their methods, as when it follows the mouse on a button.
    pub dead: RefCell<Vec<Retained<NSObject>>>,
    errors: RefCell<Vec<TurnError>>,
    on_error: RefCell<Option<ErrorHandler>>,
    pub has_failed: Cell<bool>,
    /// How many windows were made.
    pub windows_made: Cell<u64>,
    /// Where the next window goes. `None` before the first.
    pub next_place: Cell<Option<NSPoint>>,
    #[cfg(feature = "host-input")]
    pub host_input: crate::host_input::HostInput,
}

/// The views of nodes.
type Views = Vec<(NodeId, Retained<NSView>)>;

/// A view, and those that belong right in it, in their order.
type Container = (Retained<NSView>, Vec<Retained<NSView>>);

type ErrorHandler = Rc<dyn Fn(&TurnError)>;

/// The backend to give to [`Application::new`], on the main thread.
pub struct AppKitBackend {
    shared: Rc<Shared>,
    clipboard: Clipboard,
    /// Run the turns.
    _observers: [Observer; 2],
}

/// The handle to the side of AppKit of a backend: the windows, the controls and the
/// errors of the turns. It does not keep the backend alive.
#[derive(Clone)]
pub struct AppKit(Weak<Shared>);

impl AppKit {
    /// The window of a Window, a Dialog or a Message.
    pub fn window(&self, node: NodeId) -> Option<Retained<NSWindow>> {
        self.0.upgrade()?.window(node)
    }

    /// The control of a node, and for a NativeHost the view around that of the
    /// application. `None` for a Column or Row, which has none, and for a control that
    /// was in no window yet.
    pub fn view(&self, node: NodeId) -> Option<Retained<NSView>> {
        let shared = self.0.upgrade()?;
        let nodes = shared.nodes.borrow();
        let control = nodes.get(&node)?.control.as_ref()?;
        Some(retain(control.native.view()))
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

    /// Has the loop of a program run the turns.
    pub(crate) fn be_guest(&self) {
        if let Some(shared) = self.0.upgrade() {
            shared.is_guest.set(true);
        }
    }

    /// Has `after` called after each turn, with the number of the backend, which this returns,
    /// and whether the application is over. That is the last call then.
    pub(crate) fn after_turns(&self, after: impl Fn(u64, bool) + 'static) -> Option<u64> {
        let shared = self.0.upgrade()?;
        let id = shared.id;
        let weak = Rc::downgrade(&shared);
        let after = move || {
            // Not kept, as the backend may end.
            let shared = weak.upgrade();
            let is_over =
                shared.is_none_or(|shared| shared.has_failed.get() || shared.sink.is_finished());
            after(id, is_over);
            is_over
        };
        shared.after_turn.replace(Some(Rc::new(after)));
        Some(id)
    }

    /// Runs the turns that are asked for without waiting for the loop. Within a turn that is
    /// refused, and the loop runs one after it.
    pub(crate) fn run_turns_now(&self) {
        if let Some(shared) = self.0.upgrade() {
            shared.run_turns_now();
        }
    }

    pub(crate) fn quit_now(&self) {
        if let Some(shared) = self.0.upgrade() {
            shared.sink.quit();
            shared.run_turns_now();
        }
    }

    /// Whether the loop for this application has to end.
    pub(crate) fn is_over(&self, app: &Application) -> bool {
        let shared = self.0.upgrade();
        shared.is_none_or(|shared| shared.has_failed.get()) || app.is_finished()
    }
}

/// Whether a view is right in that around a row that has left its List.
fn is_in_left_row(view: &NSView) -> bool {
    let around = sys::around(view).and_then(|around| around.downcast::<RowView>().ok());
    around.is_some_and(|around| around.is_left())
}

pub(crate) fn retain(view: &NSView) -> Retained<NSView> {
    use objc2::Message as _;
    view.retain()
}

/// The backends of this thread, the oldest first.
pub(crate) fn all_backends() -> Vec<Rc<Shared>> {
    let all = BACKENDS.try_with(|all| all.borrow().iter().filter_map(Weak::upgrade).collect());
    all.unwrap_or_default()
}

impl AppKitBackend {
    /// A backend for the sink that the core made for it.
    pub fn new(sink: InputSink) -> Result<AppKitBackend, BackendError> {
        let main = crate::main_thread()?;
        // AppKit wants the application to exist before anything else.
        let _ = objc2_app_kit::NSApplication::sharedApplication(main);
        let shared = autoreleasepool(|_| {
            Rc::new_cyclic(|shared| Shared {
                id: NUMBERS.replace(NUMBERS.get() + 1),
                embedded: RefCell::default(),
                lost: RefCell::default(),
                is_following: Cell::new(false),
                tabbed: RefCell::default(),
                is_guest: Cell::new(false),
                after_turn: RefCell::default(),
                own: Weak::clone(shared),
                main,
                sink,
                requests: Arc::default(),
                nodes: RefCell::default(),
                opened: RefCell::default(),
                sheets: RefCell::default(),
                is_key_held: Cell::new(false),
                chosen_with: Cell::new(None),
                open_menu: RefCell::default(),
                asked_menu: RefCell::default(),
                first_click: Cell::new(None),
                objects: RefCell::default(),
                listener: Listener::new(main, Weak::clone(shared)),
                rulers: Rulers::new(main),
                busy: Cell::new(0),
                is_acting: Cell::new(false),
                kept: RefCell::default(),
                resizing: Cell::new(0),
                writing: Cell::new(None),
                refocused: RefCell::default(),
                titles: RefCell::default(),
                held: RefCell::default(),
                contents: RefCell::default(),
                is_placing: Cell::new(false),
                pictures: Pictures::default(),
                resized: RefCell::default(),
                dead: RefCell::default(),
                errors: RefCell::default(),
                on_error: RefCell::default(),
                has_failed: Cell::new(false),
                windows_made: Cell::new(0),
                next_place: Cell::new(None),
                #[cfg(feature = "host-input")]
                host_input: crate::host_input::HostInput::new(Weak::clone(shared)),
            })
        });
        BACKENDS.with_borrow_mut(|all| {
            all.retain(|shared| shared.strong_count() > 0);
            all.push(Rc::downgrade(&shared));
        });
        let pass = || {
            let own = Rc::downgrade(&shared);
            move || {
                if let Some(shared) = own.upgrade() {
                    shared.pass();
                }
            }
        };
        // A loop of the program itself may never sleep, so its turns also run when
        // a run of it ends. In that of `run` they wait until it sleeps, so that they
        // come after the event that has ended a run.
        let (in_any, in_foreign) = (pass(), pass());
        let observers = [
            Observer::before_sleep(main, TURNS, in_any),
            Observer::after_run(main, TURNS, move || {
                if !event_loop::is_running() {
                    in_foreign();
                }
            }),
        ];
        Ok(AppKitBackend {
            shared,
            clipboard: Clipboard::default(),
            _observers: observers,
        })
    }

    /// The handle to this backend's windows.
    pub fn handle(&self) -> AppKit {
        AppKit(Rc::downgrade(&self.shared))
    }
}

impl Drop for AppKitBackend {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            #[cfg(feature = "host-input")]
            self.shared.host_input.end();
            self.shared.release_all();
            self.shared.opened.take();
            self.shared.take_sheets_down();
            // The shells belong to the program, and are empty from now on.
            for embedded in self.shared.embedded.take().into_values() {
                embedded.empty();
            }
            embedded::leave_events();
            let nodes = self.shared.nodes.take();
            for node in nodes.into_values() {
                self.shared.bury(node);
            }
            self.shared.dead.take();
            menu_bar::update_now();
        });
    }
}

/// What the controls of a node are in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Holder {
    /// The content view of the window.
    Window,
    /// That of this ScrollView or page of Tabs, the innermost one, or of a List, which has
    /// nothing but the views around its rows right in it.
    View(NodeId),
    /// The view around this row of a List.
    Row(NodeId),
}

/// Where a node is: in which window, and what is around it says of it.
pub(crate) struct Surroundings {
    /// The content view of the window.
    inside: Option<Retained<NSView>>,
    pub scale: Scale,
    pub holder: Holder,
    /// The corner of the parent in what the holder scrolls or shows.
    corner: (f64, f64),
    pub is_visible: bool,
    /// The same whichever pages Tabs show. What is on a page stays as it is while the view
    /// of that is hidden.
    pub is_wanted: bool,
    pub is_enabled: bool,
}

/// What a control has to follow.
struct Wanted {
    node: NodeId,
    look: Look,
    holder: Holder,
    place: NSRect,
    is_visible: bool,
}

/// On the way from a node down to what is in it.
#[derive(Clone, Copy)]
struct Step {
    node: NodeId,
    holder: Holder,
    corner: (f64, f64),
    is_visible: bool,
    is_enabled: bool,
    /// What is there has no place in the window.
    is_in_menu: bool,
}

/// What a batch leaves to do once the state is that after it.
#[derive(Default)]
pub(crate) struct Batch {
    /// Nodes whose controls, or those in them, have to follow.
    changed: HashSet<NodeId>,
    /// Nodes that were put somewhere.
    inserted: Vec<NodeId>,
    /// Columns and Rows that have got a name or lost it.
    named: Vec<NodeId>,
    /// The groups that are none any more.
    ungrouped: Vec<Retained<Group>>,
    /// Nodes that the application has given a value.
    written: Vec<NodeId>,
    /// Nodes that were taken out of something, such as a List.
    removed: Vec<NodeId>,
    /// Windows that something was taken out of.
    left: HashSet<NodeId>,
    /// Windows that get the size of their frame.
    sized: Vec<(NodeId, bool)>,
    /// Windows with another title.
    retitled: Vec<NodeId>,
    /// Windows that are shown or hidden.
    toggled: Vec<NodeId>,
    /// Messages that show something else than before.
    asked: HashSet<NodeId>,
    /// Tabs that show this page from now on.
    pages: Vec<(NodeId, Option<NodeId>)>,
    /// Windows with Menus that have changed.
    pub menus: HashSet<NodeId>,
    /// Context menus that have changed.
    pub context_menus: HashSet<NodeId>,
    destroyed: Vec<(NodeId, Node)>,
}

impl Shared {
    // ----------------------------------------------------- the tree -----

    /// The root that a node is in.
    pub fn top(nodes: &HashMap<NodeId, Node>, node: NodeId) -> Option<NodeId> {
        nodes.get(&node)?;
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        std::iter::successors(Some(node), parent).last()
    }

    /// The window of a node, and for an embedded Window that of the program, if it is in one.
    pub fn window(&self, node: NodeId) -> Option<Retained<NSWindow>> {
        let nodes = self.nodes.borrow();
        self.native_window(node, nodes.get(&node)?.window.as_ref()?)
    }

    fn native_window(&self, node: NodeId, window: &Window) -> Option<Retained<NSWindow>> {
        match &window.native {
            Some(native) => Some(native.clone()),
            None => self.shell(node)?.window(),
        }
    }

    /// The Window or Dialog with this content view.
    pub fn root_of_content(&self, content: &NSView) -> Option<NodeId> {
        let nodes = self.nodes.borrow();
        let mut windows = nodes.iter();
        let found = windows.find(|(_, entry)| {
            let window = entry.window.as_ref();
            window.is_some_and(|window| std::ptr::eq(&*window.content, content))
        });
        found.map(|(node, _)| *node)
    }

    /// The node of a window or a control.
    pub fn node_of(&self, object: &AnyObject) -> Option<NodeId> {
        self.objects.borrow().get(&sys::number(object)).copied()
    }

    /// All Windows and Dialogs that are in a window, the oldest first.
    pub fn windows(&self) -> Vec<(NodeId, Retained<NSWindow>)> {
        let nodes = self.nodes.borrow();
        let windows = nodes.iter();
        let mut windows: Vec<_> = windows
            .filter_map(|(node, entry)| Some((*node, entry.window.as_ref()?)))
            .collect();
        windows.sort_by_key(|(_, window)| window.number);
        let windows = windows.into_iter();
        windows
            .filter_map(|(node, window)| Some((node, self.native_window(node, window)?)))
            .collect()
    }

    pub fn surroundings(nodes: &HashMap<NodeId, Node>, node: NodeId) -> Surroundings {
        let mut around = Surroundings {
            inside: None,
            scale: Scale(1.0),
            holder: Holder::Window,
            corner: (0.0, 0.0),
            is_visible: true,
            is_wanted: true,
            is_enabled: true,
        };
        if is_row(nodes, node)
            && let Some(entry) = nodes.get(&node)
        {
            around.holder = Holder::Row(node);
            // A row is in the corner of the view around it.
            around.corner = (-entry.frame.x, -entry.frame.y);
        }
        // A Window or Dialog is around itself.
        let is_window = nodes.get(&node).is_some_and(|entry| entry.window.is_some());
        let mut above = if is_window {
            Some(node)
        } else {
            nodes.get(&node).and_then(|entry| entry.parent)
        };
        while let Some((node, entry)) = above.and_then(|above| nodes.get_key_value(&above)) {
            if let Some(window) = &entry.window {
                around.inside = Some(window.content.clone());
                around.scale = window.scale;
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
            around.is_wanted &= entry.shows_children();
            around.is_visible &= entry.shows_children() && !is_hidden_page(nodes, *node);
            around.is_enabled &= entry.enabled;
            above = entry.parent;
        }
        // It is in no window.
        (around.is_visible, around.is_wanted) = (false, false);
        around
    }

    /// Whether the user can reach a node: it is in a Window, and neither it nor
    /// what it is in is invisible or disabled. The Window itself may be hidden.
    pub fn is_reachable(&self, node: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let around = Self::surroundings(&nodes, node);
        let own = nodes.get(&node).map(|e| e.visible && e.enabled);
        around.is_visible && around.is_enabled && own == Some(true)
    }

    /// Whether what has the focus may keep it: it is shown in a Window and not
    /// disabled. A ScrollView scrolls also then, so Tab gives it the focus.
    pub fn keeps_focus(&self, node: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let around = Self::surroundings(&nodes, node);
        let Some(entry) = nodes.get(&node) else {
            return false;
        };
        let is_enabled = entry.kind == WidgetKind::ScrollView || around.is_enabled && entry.enabled;
        // There is nothing in it that could have it.
        let is_empty = entry.kind == WidgetKind::RadioGroup && entry.options.is_empty()
            || entry.kind == WidgetKind::Tabs && entry.pages.shown.is_none();
        around.is_visible && entry.visible && is_enabled && !is_empty
    }

    // -------------------------------------------------- the controls -----

    /// What the controls of a node and all in it have to follow, each after the one
    /// that it is in, and the content view of their window.
    fn wanted(&self, node: NodeId) -> (Vec<Wanted>, Option<Retained<NSView>>) {
        let nodes = self.nodes.borrow();
        let around = Self::surroundings(&nodes, node);
        let root = Self::top(&nodes, node);
        let is_in_program = root.is_some_and(|root| self.is_embedded(root));
        let mut all = Vec::new();
        let mut waiting = vec![Step {
            node,
            holder: around.holder,
            corner: around.corner,
            is_visible: around.is_wanted,
            is_enabled: around.is_enabled,
            is_in_menu: nodes
                .get(&node)
                .and_then(|entry| nodes.get(&entry.parent?))
                .is_some_and(|parent| parent.kind == WidgetKind::Menu),
        }];
        while let Some(step) = waiting.pop() {
            let node = step.node;
            let Some(entry) = nodes.get(&node) else {
                continue;
            };
            // AppKit itself hides what is in a window that is hidden.
            let is_visible = step.is_visible && (entry.visible || entry.window.is_some());
            let is_enabled = step.is_enabled && entry.enabled;
            let (x, y) = step.corner;
            let own = (x + entry.frame.x, y + entry.frame.y);
            let (holder, corner) = match entry.kind {
                WidgetKind::Window => (Holder::Window, (0.0, 0.0)),
                WidgetKind::ScrollView | WidgetKind::Tab => (Holder::View(node), (0.0, 0.0)),
                _ => (step.holder, own),
            };
            waiting.extend(entry.children.iter().map(|child| {
                let row = nodes.get(child).filter(|_| entry.kind == WidgetKind::List);
                let (holder, corner) = match row {
                    Some(row) => (Holder::Row(*child), (-row.frame.x, -row.frame.y)),
                    None => (holder, corner),
                };
                Step {
                    node: *child,
                    holder,
                    corner,
                    is_visible: is_visible && !is_unfinished(entry.kind),
                    is_enabled,
                    is_in_menu: step.is_in_menu || entry.kind == WidgetKind::Menu,
                }
            }));
            // A Separator that comes into a Menu has one, which nobody sees any more.
            if has_control(entry.kind) && !(step.is_in_menu && entry.control.is_none()) {
                all.push(Wanted {
                    node,
                    look: Look {
                        text: entry.text.clone(),
                        wraps: entry.wraps,
                        style: entry.style,
                        is_primary: entry.is_primary,
                        is_in_program,
                        is_upright: entry
                            .parent
                            .and_then(|parent| nodes.get(&parent))
                            .is_some_and(|parent| parent.kind == WidgetKind::Row),
                        placeholder: entry.placeholder.clone(),
                        is_enabled,
                        range: entry.range,
                        axis: entry.axis,
                        label: entry.label.clone(),
                        description: entry.description.clone(),
                        options: entry.options.clone(),
                    },
                    holder: step.holder,
                    place: area(around.scale, own, entry.frame),
                    is_visible: is_visible && !step.is_in_menu && !is_hidden_page(&nodes, node),
                });
            }
        }
        (all, around.inside)
    }

    /// Has the controls of a node and all in it follow the state. A control is
    /// made when it is needed first.
    pub fn sync(&self, node: NodeId) {
        let (all, content) = self.wanted(node);
        for wanted in all {
            let node = wanted.node;
            // That of the ScrollView is there by now, unless both are in no window.
            let view = match wanted.holder {
                Holder::Window => None,
                Holder::View(view) => self.view_content(view),
                Holder::Row(row) => self.item(row),
            };
            let inside = view.or_else(|| content.clone());
            let Some((kind, control, value)) = self.with_node(node, |entry| {
                (entry.kind, entry.control.take(), entry.value.clone())
            }) else {
                continue;
            };
            if control.is_none() && content.is_none() {
                continue;
            }
            let look = wanted.look;
            let is_new = control.is_none();
            let mut control = control.unwrap_or_else(|| {
                let control = Control::new(
                    self.main,
                    kind,
                    node,
                    look.clone(),
                    &self.listener,
                    &self.rulers,
                );
                // The same view, but for a Toggle, whose switch tells of the user.
                // And that with the content of a ScrollView.
                for view in [control.native.view(), control.native.told()] {
                    self.objects.borrow_mut().insert(sys::number(view), node);
                }
                if let Some(value) = &value {
                    control.native.write(value, &look.options);
                }
                if let Native::Image(view) = &control.native {
                    let shown = self.with_node(node, |entry| (entry.picture.clone(), entry.fit));
                    if let Some((file, fit)) = shown {
                        view.set_file(file);
                        view.set_fit(fit);
                    }
                }
                control
            });
            // What the place of the control depends on, apart from the frame.
            let is_same_shape = control.look.text == look.text
                && control.look.wraps == look.wraps
                && control.look.style == look.style
                && control.look.is_upright == look.is_upright;
            let has_new_options = control.look.options != look.options;
            // Before the button with the focus may go.
            if has_new_options
                && let Native::RadioGroup(group) = &control.native
                && focused_radio(group).is_some()
            {
                self.refocused.borrow_mut().push(node);
            }
            control.update(look, &self.listener);
            if has_new_options
                && let Native::RadioGroup(_) = &control.native
                && let Some(value) = &value
            {
                control.native.write(value, &control.look.options);
            }
            if let Native::Select(select) = &control.native {
                if has_new_options && let Some(value) = &value {
                    control.native.write(value, &control.look.options);
                }
                if !(wanted.is_visible && control.look.is_enabled) {
                    sys::close_menu(select);
                }
            }
            if kind == WidgetKind::Table && !(wanted.is_visible && control.look.is_enabled) {
                control.native.end_drag();
            }
            if control.inside != inside {
                self.keep_focus(node, &control.native);
                control.native.view().removeFromSuperview();
                control.native.unchain();
                control.inside.clone_from(&inside);
            }
            // Its buttons are arranged as it is placed.
            let is_rearranged = has_new_options && kind == WidgetKind::RadioGroup;
            if is_new || control.place != wanted.place || !is_same_shape || is_rearranged {
                control.place(wanted.place, &self.rulers);
            }
            if control.is_visible != wanted.is_visible {
                control.native.view().setHidden(!wanted.is_visible);
                control.is_visible = wanted.is_visible;
            }
            self.with_node(node, |entry| entry.control = Some(control));
            if kind == WidgetKind::NativeHost {
                self.settle(node);
            }
        }
    }

    /// Has each ProgressBar that is indeterminate move while it is shown, and
    /// stops each other one.
    pub fn animate(&self) {
        let mut nodes = self.nodes.borrow_mut();
        let is_bar = |(_, entry): &(&NodeId, &Node)| entry.kind == WidgetKind::ProgressBar;
        let bars: Vec<NodeId> = nodes.iter().filter(is_bar).map(|(node, _)| *node).collect();
        for bar in bars {
            let window = Self::top(&nodes, bar);
            let is_shown = window.is_some_and(|window| self.is_shown(&nodes, window))
                && Self::surroundings(&nodes, bar).is_visible;
            if let Some(control) = nodes.get_mut(&bar).and_then(|entry| entry.control.as_mut()) {
                control.animate(is_shown);
            }
        }
    }

    pub fn with_node<T>(&self, node: NodeId, work: impl FnOnce(&mut Node) -> T) -> Option<T> {
        self.nodes.borrow_mut().get_mut(&node).map(work)
    }

    /// Puts the controls of a window, and those in each ScrollView and page in it, into the
    /// order of the tree. It is the order in which they are drawn, in which Tab goes and
    /// in which a screen reader finds them.
    fn arrange(&self, window: NodeId) {
        // What is in a new row before the row itself, which so gets into the window in one
        // piece.
        let (containers, items) = self.containers_of(window);
        for (container, views) in containers.into_iter().rev() {
            let current = container.subviews().to_vec();
            let is_same = current.len() == views.len()
                && current
                    .iter()
                    .zip(&views)
                    .all(|(a, b)| std::ptr::eq(&**a, &**b));
            if !is_same {
                let views: Vec<&NSView> = views.iter().map(|view| &**view).collect();
                // It leaves alone what is there already, with the focus.
                container.setSubviews(&NSArray::from_slice(&views));
            }
        }
        for [rows, item] in items {
            // Beside those that have left the List. No row lies over another one, so their
            // order says nothing.
            if sys::around(&item).is_none_or(|around| around != rows) {
                rows.addSubview(&item);
            }
        }
        self.color_buttons(window);
        // In any case, as the view before one that is gone still leads to that.
        self.order_tab(window);
    }

    /// Gives the primary Buttons of a window their colour again, once they are in it and
    /// once it is shown: AppKit leaves it to one of them then.
    pub fn color_buttons(&self, window: NodeId) {
        if let Some(question) = self.question(window) {
            question.color();
        }
        let views = self.controls_of(window).map(|(_, views)| views);
        for (node, _) in views.unwrap_or_default() {
            let is_primary = self.with_node(node, |entry| entry.is_primary);
            if let Some((native, is_primary)) = self.native(node).zip(is_primary) {
                match self.is_embedded(window) {
                    true => native.tint(is_primary),
                    false => native.color(is_primary),
                }
            }
        }
    }

    /// The content view of a window and of each ScrollView and page in it, and those around the
    /// rows of Lists, with the views that belong right in them, in the order of the tree. And
    /// the views around rows, each after that of its List.
    fn containers_of(&self, window: NodeId) -> (Vec<Container>, Vec<[Retained<NSView>; 2]>) {
        let nodes = self.nodes.borrow();
        let (mut all, mut all_items) = (Vec::new(), Vec::new());
        let content = |node: NodeId| {
            let entry = nodes.get(&node)?;
            let native = entry.control.as_ref().map(|control| &control.native);
            let content = match (&entry.window, native) {
                (Some(window), _) => window.content.clone(),
                (None, Some(Native::View(view))) => retain(view.content()),
                (None, Some(Native::Page(page))) => retain(page),
                _ => return None,
            };
            Some((content, entry.children.clone()))
        };
        // A view, and the nodes whose controls are in it.
        let mut containers: Vec<_> = content(window).into_iter().collect();
        while let Some((content_view, children)) = containers.pop() {
            let mut views = Vec::new();
            let mut waiting: Vec<_> = children.into_iter().rev().collect();
            while let Some(node) = waiting.pop() {
                let Some(entry) = nodes.get(&node) else {
                    continue;
                };
                let control = entry.control.as_ref();
                views.extend(control.map(|control| retain(control.native.view())));
                if matches!(entry.kind, WidgetKind::ScrollView | WidgetKind::Tab) {
                    containers.extend(content(node));
                } else if entry.kind == WidgetKind::List {
                    let Some((rows, children)) = content(node) else {
                        continue;
                    };
                    for row in children {
                        let item = nodes.get(&row).and_then(|entry| entry.item.as_ref());
                        if let Some(item) = item.map(|item| retain(&item.view)) {
                            all_items.push([rows.clone(), item.clone()]);
                            containers.push((item, vec![row]));
                        }
                    }
                } else {
                    waiting.extend(entry.children.iter().rev());
                }
            }
            all.push((content_view, views));
        }
        (all, all_items)
    }

    /// The content view of a window, and the views of its nodes in the order of the
    /// tree.
    pub fn controls_of(&self, window: NodeId) -> Option<(Retained<NSView>, Views)> {
        self.controls_with_rows(window, |list| {
            let rows = self.with_node(list, |entry| entry.children.clone());
            rows.unwrap_or_default()
        })
    }

    /// The same without the rows of Lists that nobody sees, but for one with the focus.
    fn controls_at_hand(&self, window: NodeId) -> Option<(Retained<NSView>, Views)> {
        self.controls_with_rows(window, |list| self.rows_at_hand(list))
    }

    fn controls_with_rows(
        &self,
        window: NodeId,
        rows: impl Fn(NodeId) -> Vec<NodeId>,
    ) -> Option<(Retained<NSView>, Views)> {
        let nodes = self.nodes.borrow();
        let content = nodes.get(&window)?.window.as_ref()?.content.clone();
        let mut views = Vec::new();
        let mut waiting = vec![window];
        drop(nodes);
        while let Some(node) = waiting.pop() {
            let nodes = self.nodes.borrow();
            let Some(entry) = nodes.get(&node) else {
                continue;
            };
            let control = entry.control.as_ref();
            views.extend(control.map(|control| (node, retain(control.native.view()))));
            if entry.kind == WidgetKind::List {
                drop(nodes);
                waiting.extend(rows(node).into_iter().rev());
            } else {
                waiting.extend(entry.children.iter().rev());
            }
        }
        Some((content, views))
    }

    /// Tells the views of a window which one is next with Tab: the order of the tree,
    /// and in a NativeHost that of its content. Returns it, but for a Message, in which are
    /// no nodes.
    pub fn order_tab(&self, window: NodeId) -> Option<Chain> {
        let (content, views) = self.controls_at_hand(window)?;
        if let Some(question) = self.question(window) {
            question.chain(&content);
            return None;
        }
        // The content view does not take the focus. It stands for the place before
        // the first control and after the last, where Tab begins.
        let mut last = content.clone();
        // That of the program stands around it, and leads on to what comes after.
        let shell = self.shell(window);
        let exit = shell.as_ref().and_then(|_| self.exit_of(window));
        if let Some(shell) = &shell {
            host::link(shell, &content);
        }
        let mut entered = Vec::new();
        let mut stops = Vec::new();
        self.choose_stops(&views);
        for (node, view) in views {
            let view = match self.native(node) {
                // Tab goes into it. The links of `NSScrollView` itself stay.
                Some(Native::View(scrolled)) if !scrolled.content().is_stop() => continue,
                Some(Native::Page(_)) => continue,
                Some(native) => {
                    // Tab stops at one button of a RadioGroup only.
                    if let Native::RadioGroup(_) = native {
                        native.unchain();
                    }
                    native.keyed()
                }
                None => view,
            };
            host::link(&last, &view);
            let first = view.clone();
            last = view;
            // Not into one that the user cannot reach. AppKit passes over what is
            // hidden, but knows nothing of the rest.
            let inside = match self.is_reachable(node) {
                true => {
                    entered.push(node);
                    self.order_in(node)
                }
                false => Vec::new(),
            };
            for view in inside {
                host::link(&last, &view);
                last = view;
            }
            stops.push((node, first, last.clone()));
        }
        // Without anything after a shell, Tab goes around in it.
        let behind = exit.unwrap_or_else(|| content.clone());
        host::link_anew(&last, &behind);
        entered.into_iter().for_each(|node| self.note_order(node));
        Some(Chain {
            before: content,
            stops,
            behind,
        })
    }

    /// Takes the control or the window of a node that is gone off the screen.
    fn bury(&self, node: Node) {
        if let Some(mut control) = node.control {
            // Ends what moves in it.
            control.animate(false);
            let view = control.native.view();
            for view in [view, control.native.told()] {
                self.objects.borrow_mut().remove(&sys::number(view));
            }
            control.native.silence();
            if let Native::Select(select) = &control.native {
                sys::close_menu(select);
            }
            // It goes with the view around its row, if that goes too.
            if !is_in_left_row(view) {
                view.removeFromSuperview();
            }
            control.native.unchain();
            if let Native::Image(image) = &control.native {
                // Its picture may be large, and nobody sees it any more.
                image.set_file(None);
            }
            let view = retain(view).into_super().into_super();
            self.dead.borrow_mut().push(view);
        }
        if let Some(item) = node.item {
            self.bury_item(item);
        }
        if let Some(question) = &node.question {
            question.silence();
        }
        if let Some(entry) = node.entry {
            entry.remove();
            for number in entry.numbers() {
                self.objects.borrow_mut().remove(&number);
            }
            self.dead.borrow_mut().push(entry.item.into_super());
        }
        if let Some(window) = node.window {
            menu_bar::outdate();
            let Some(native) = window.native else {
                self.dead
                    .borrow_mut()
                    .push(window.content.into_super().into_super());
                return;
            };
            self.objects.borrow_mut().remove(&sys::number(&native));
            native.setDelegate(None);
            native.close();
            let window = native.into_super().into_super();
            self.dead.borrow_mut().push(window);
        }
    }

    /// Releases what is gone, once AppKit is done with it.
    pub fn release_the_dead(&self) {
        if !self.dead.borrow().is_empty() && sys::is_outermost() {
            drop(self.dead.take());
        }
    }

    /// The fonts have changed.
    pub fn measure_again(&self) {
        self.rulers.forget_sizes();
        for entry in self.nodes.borrow_mut().values_mut() {
            if let Some(control) = &mut entry.control {
                control.measure_again(&self.rulers);
            }
        }
        self.renew_messages();
        self.sink.invalidate_measurements();
    }

    // ------------------------------------------------------- the ops -----

    /// Changes the state, and notes what is to be done for it.
    fn change(&self, op: &Op, batch: &mut Batch) -> Result<(), BackendError> {
        match *op {
            Op::Create { node, kind } => self.create(node, kind),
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
                self.opened.borrow_mut().push(Opened { node, owner });
                // With the room on the screen of its owner.
                batch.asked.insert(node);
            }
            Op::Remove { child, .. } => {
                self.unlink(child, batch);
                batch.removed.push(child);
                batch.changed.insert(child);
            }
            Op::Destroy { node } => {
                self.unlink(node, batch);
                self.opened
                    .borrow_mut()
                    .retain(|opened| opened.node != node);
                let mut entry = self.nodes.borrow_mut().remove(&node);
                let group = entry.as_mut().and_then(|entry| entry.group.take());
                batch.ungrouped.extend(group);
                batch.destroyed.extend(entry.map(|entry| (node, entry)));
            }
            Op::SetFrame { node, frame } => {
                let mut nodes = self.nodes.borrow_mut();
                let Some(entry) = nodes.get_mut(&node) else {
                    return Ok(());
                };
                let before = std::mem::replace(&mut entry.frame, frame);
                let is_first = !std::mem::replace(&mut entry.has_frame, true);
                let is_same_size = (before.width, before.height) == (frame.width, frame.height);
                if entry.window.is_some() {
                    batch.sized.push((node, is_first));
                } else if is_first || !is_same_size || !is_row(&nodes, node) {
                    batch.changed.insert(node);
                }
            }
            Op::SetMinSize { node, size } => {
                let mut nodes = self.nodes.borrow_mut();
                let window = nodes.get_mut(&node).and_then(|entry| entry.window.as_mut());
                if let Some(window) = window {
                    window.set_min_size(size);
                }
            }
            Op::SetRows { node, ref rows } => {
                self.with_node(node, |entry| entry.table.next = Some(rows.clone()));
            }
            Op::SetContextMenu { node, menu } => self.set_context_menu(node, menu, batch),
            Op::SetNamedBy {
                node,
                label,
                gives_name,
            } => {
                let mut titles = self.titles.borrow_mut();
                if let Some(label) = label.filter(|_| gives_name) {
                    titles.insert(node, label);
                } else if titles.remove(&node).is_some()
                    && let Some((native, label)) = self.native_and_label(node)
                {
                    native.entitle(&label, None);
                }
            }
            Op::SetListRows { node, ref rows } => {
                self.with_node(node, |entry| entry.list.rows = rows.clone());
            }
            Op::ShowPage { node, page } => batch.pages.push((node, page)),
            Op::SetClickable { node, is_clickable } => {
                self.with_node(node, |entry| entry.column.is_clickable = is_clickable);
            }
        }
        Ok(())
    }

    fn create(&self, node: NodeId, kind: WidgetKind) {
        let window = (kind.has_own_window() && !kind.is_file_dialog()).then(|| {
            let number = self.windows_made.get();
            let is_embedded = self.is_embedded(node);
            let window = Window::new(self.main, &self.listener, number, kind, is_embedded);
            self.windows_made.set(self.windows_made.get() + 1);
            if let Some(native) = &window.native {
                let number = sys::number(native);
                self.objects.borrow_mut().insert(number, node);
            }
            self.fill_shell(node, &window.content);
            window
        });
        let own = Entry::new(self.main, &self.listener, kind);
        for number in own.iter().flat_map(Entry::numbers) {
            self.objects.borrow_mut().insert(number, node);
        }
        let entry = Node {
            kind,
            parent: None,
            children: Vec::new(),
            context_menu: None,
            frame: Rect::default(),
            has_frame: false,
            visible: true,
            enabled: true,
            is_primary: false,
            text: String::new(),
            wraps: true,
            style: TextStyle::Body,
            placeholder: String::new(),
            label: String::new(),
            description: String::new(),
            is_in_group: false,
            group: None,
            value: match kind {
                WidgetKind::TextInput
                | WidgetKind::TextArea
                | WidgetKind::Select
                | WidgetKind::RadioGroup => Some(Value::String(String::new())),
                WidgetKind::Checkbox | WidgetKind::Toggle => Some(Value::Bool(false)),
                _ => None,
            },
            options: Strings::default(),
            is_untold: false,
            pages: Pages::default(),
            padding: [0.0; 4],
            range: Range::default(),
            axis: ScrollAxis::Vertical,
            picture: None,
            fit: ImageFit::Contain,
            list: List::default(),
            item: None,
            table: Table::default(),
            column: Column::default(),
            control: None,
            question: window
                .as_ref()
                .filter(|_| kind == WidgetKind::Message)
                .map(|window| Question::new(self.main, &self.listener, &window.content)),
            files: kind.is_file_dialog().then(|| FileDialog::new(kind)),
            window,
            entry: own,
        };
        self.nodes.borrow_mut().insert(node, entry);
    }

    fn set(&self, node: NodeId, property: PropertyId, value: &Value, batch: &mut Batch) {
        match value {
            Value::Bytes(file) => return self.set_file(node, file),
            Value::Enum(EnumValue::ImageFit(fit)) => return self.set_fit(node, *fit),
            _ => {}
        }
        let is_on = *value == Value::Bool(true);
        let text = match value {
            Value::String(text) => text.as_str(),
            _ => "",
        };
        let mut nodes = self.nodes.borrow_mut();
        let Some(entry) = nodes.get_mut(&node) else {
            return;
        };
        if let Some(question) = &mut entry.question
            && question.set(property, text)
        {
            batch.asked.insert(node);
            return;
        }
        if let Some(files) = &mut entry.files
            && files.set(property, value)
        {
            return;
        }
        match (property, value) {
            (PropertyId::Visible, _) => entry.visible = is_on,
            (PropertyId::Enabled, _) => entry.enabled = is_on,
            (PropertyId::Text, _) => entry.text = text.to_owned(),
            (PropertyId::Wrap, _) => entry.wraps = is_on,
            (PropertyId::Style, Value::Enum(EnumValue::TextStyle(style))) => entry.style = *style,
            (PropertyId::Primary, _) => entry.is_primary = is_on,
            (PropertyId::Number, Value::F64(number)) => entry.range.number = *number,
            (PropertyId::Minimum, Value::F64(number)) => entry.range.minimum = *number,
            (PropertyId::Maximum, Value::F64(number)) => entry.range.maximum = *number,
            (PropertyId::Step, Value::F64(number)) => entry.range.step = *number,
            (PropertyId::Indeterminate, _) => entry.range.indeterminate = is_on,
            (PropertyId::Axis, Value::Enum(EnumValue::ScrollAxis(axis))) => entry.axis = *axis,
            (PropertyId::Placeholder, _) => entry.placeholder = text.to_owned(),
            (PropertyId::Value | PropertyId::Checked, _) => {
                entry.value = Some(value.clone());
                entry.is_untold = false;
                batch.written.push(node);
                return;
            }
            (PropertyId::Options, Value::Strings(options)) => entry.options = options.clone(),
            (PropertyId::AccessibleLabel, _) => entry.label = text.to_owned(),
            (PropertyId::AccessibleDescription, _) => entry.description = text.to_owned(),
            (PropertyId::Padding, Value::Insets(p)) => {
                // Only the inspection asks for it.
                entry.padding = [p.top(), p.right(), p.bottom(), p.left()];
                return;
            }
            (PropertyId::Multiple, _) => entry.table.is_multiple = is_on,
            (
                PropertyId::Width | PropertyId::Grow | PropertyId::TextAlign | PropertyId::Sort,
                _,
            ) if entry.kind == WidgetKind::TableColumn => entry.column.set(property, value),
            (PropertyId::Shortcut | PropertyId::Role, _) => {
                if let Some(own) = &mut entry.entry {
                    own.set(value);
                }
                return;
            }
            (PropertyId::Title, _) => {}
            // The others are the business of the core.
            _ => return,
        }
        let is_group = crate::groups::is_group(entry);
        let Some(window) = &mut entry.window else {
            if matches!(
                property,
                PropertyId::AccessibleLabel | PropertyId::AccessibleDescription
            ) && !has_control(entry.kind)
            {
                batch.named.push(node);
                let group = entry.group.take_if(|_| !is_group);
                batch.ungrouped.extend(group);
            }
            batch.changed.insert(node);
            return;
        };
        if entry.question.is_some() && property != PropertyId::Visible {
            // Its name: see `name_message`.
            batch.asked.insert(node);
            return;
        }
        let string = NSString::from_str(text);
        let name = (!text.is_empty()).then_some(&*string);
        match property {
            PropertyId::Title => {
                window.set_title(&string);
                batch.retitled.push(node);
            }
            PropertyId::AccessibleLabel => window.set_name(name),
            PropertyId::AccessibleDescription => match &window.native {
                Some(native) => native.setAccessibilityHelp(name),
                None => {
                    if let Some(shell) = self.shell(node) {
                        shell.setAccessibilityHelp(name);
                    }
                }
            },
            _ => batch.toggled.push(node),
        }
        if let Some(shell) = self.shell(node) {
            let name = window.name_in_program();
            shell.setAccessibilityLabel(name.as_deref());
        }
    }

    /// Takes a node away from its parent.
    fn unlink(&self, child: NodeId, batch: &mut Batch) {
        let mut nodes = self.nodes.borrow_mut();
        batch.left.extend(Self::top(&nodes, child));
        let parent = nodes.get_mut(&child).and_then(|entry| entry.parent.take());
        if let Some(entry) = parent.and_then(|parent| nodes.get_mut(&parent)) {
            entry.children.retain(|sibling| *sibling != child);
        }
    }

    fn apply(&self, ops: &[Op]) -> Result<(), BackendError> {
        let mut batch = Batch::default();
        for op in ops {
            self.note_menus(op, &mut batch);
            self.change(op, &mut batch)?;
            self.note_menus(op, &mut batch);
        }
        for (tabs, page) in std::mem::take(&mut batch.pages) {
            self.with_node(tabs, |entry| entry.is_untold = false);
            self.turn_page(tabs, page);
        }
        self.close_lost_menu();
        self.drop_lost_focus();
        let topmost: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            let is_covered = |node: &NodeId| {
                let mut above = std::iter::successors(parent(node), parent);
                above.any(|above| batch.changed.contains(&above))
            };
            let changed = batch.changed.iter();
            // A row that has left its List goes as it is, with the view around it.
            let is_left = |node: &NodeId| {
                let entry = nodes.get(node);
                entry.is_some_and(|entry| entry.parent.is_none() && entry.item.is_some())
            };
            let changed = changed
                .filter(|node| nodes.contains_key(node) && !is_covered(node) && !is_left(node));
            changed.copied().collect()
        };
        self.leave_lists(&batch.removed);
        topmost.into_iter().for_each(|node| self.sync(node));
        self.drop_empty_items(batch.inserted.iter().copied());
        self.settle_tables();
        self.settle_tabs();
        self.settle_views();
        self.settle_lists();
        self.take_sheets_down();
        // What is in a row goes with it in one piece.
        let items = batch.destroyed.iter();
        let items = items.filter_map(|(_, entry)| entry.item.as_ref());
        items.for_each(|item| item.view.set_left(true));
        // Before a window is chained anew, which leaves out what is gone.
        for (node, entry) in batch.destroyed {
            self.release(node);
            self.leave_shell(node);
            self.bury(entry);
        }
        let mut windows = batch.left;
        {
            let nodes = self.nodes.borrow();
            let inserted = batch.inserted.iter();
            windows.extend(inserted.filter_map(|node| Self::top(&nodes, *node)));
        }
        let named = batch.named.into_iter();
        let named: HashSet<NodeId> = {
            let nodes = self.nodes.borrow();
            let named = named.filter_map(|node| Self::top(&nodes, node));
            named.chain(windows.iter().copied()).collect()
        };
        windows.into_iter().for_each(|window| self.arrange(window));
        self.give_focus_back();
        batch
            .written
            .into_iter()
            .for_each(|node| self.write_value(node));
        self.refocus_radios();
        named
            .into_iter()
            .for_each(|window| self.arrange_groups(window));
        let ungrouped = batch.ungrouped.iter();
        ungrouped.for_each(|group| sys::tell_gone(group));
        self.entitle();
        for window in batch.menus {
            self.write_menus(window);
        }
        for menu in batch.context_menus {
            self.write_context_menu(menu);
        }
        // At last, so that nobody sees a window that is not complete.
        for node in batch.toggled {
            self.toggle(node);
        }
        for node in batch.retitled {
            self.retitled(node);
        }
        for (node, is_first) in batch.sized {
            self.size_window(node, is_first);
        }
        for message in batch.asked {
            self.lay_out_message(message);
        }
        self.put_sheets_up();
        self.follow_dialogs();
        menu_bar::update();
        // With the windows as they are shown by now.
        self.animate();
        // Not while the core is being told a size: whoever does that sees to it.
        if self.resizing.get() == 0 {
            self.keep_minimum_sizes();
        }
        Ok(())
    }

    /// Has each control that a Label names point a screen reader to that text, which then
    /// belongs to it. Where the Label is no plain text beside it, as it is in another
    /// window, hidden, a heading or called otherwise, the text alone is the name.
    fn entitle(&self) {
        let titles: Vec<_> = {
            let (nodes, titles) = (self.nodes.borrow(), self.titles.borrow());
            let title = |node: &NodeId, label: &NodeId| {
                let named = nodes.get(label)?;
                let is_plain = named.style == TextStyle::Body && named.label.is_empty();
                let is_beside = Self::top(&nodes, *node) == Self::top(&nodes, *label);
                let title = named.control.as_ref()?;
                let is_title = is_plain && is_beside && title.is_visible;
                title.native.control()?.cell().filter(|_| is_title)
            };
            let titles = titles.iter();
            titles.map(|(node, of)| (*node, title(node, of))).collect()
        };
        for (node, title) in titles {
            if let Some((native, label)) = self.native_and_label(node) {
                native.entitle(&label, title.as_deref());
            }
        }
    }

    /// The view of a node, and what it is called.
    fn native_and_label(&self, node: NodeId) -> Option<(Native, String)> {
        let nodes = self.nodes.borrow();
        let entry = nodes.get(&node)?;
        Some((entry.control.as_ref()?.native.clone(), entry.label.clone()))
    }

    // ----------------------------------------------------- the focus -----

    /// The node of the control that has the focus in a window, or gets the keys once
    /// the user turns to the window. AppKit remembers it for each window.
    pub fn focus_in(&self, window: &NSWindow) -> Option<NodeId> {
        let responder = window.firstResponder()?;
        let mut view = responder.downcast::<NSView>().ok();
        while let Some(current) = view {
            if let Some(node) = self.node_of(&current) {
                return Some(node);
            }
            view = sys::around(&current);
        }
        None
    }

    /// Takes the focus from a control that the user cannot reach any more. AppKit
    /// would give it to the next one.
    fn drop_lost_focus(&self) {
        for (window, native) in self.windows() {
            let Some(owner) = self.focus_in(&native) else {
                continue;
            };
            let top = Self::top(&self.nodes.borrow(), owner);
            // A program may have several embedded Windows in one window.
            let is_here = top == Some(window)
                || top.is_some_and(|top| {
                    self.is_embedded(top) && self.window(top).as_ref() == Some(&native)
                });
            let is_kept = self.keeps_focus(owner) && is_here;
            if !is_kept {
                native.makeFirstResponder(None);
            }
        }
    }

    pub fn give_focus(&self, node: NodeId) -> Result<(), ActionError> {
        let (window, view) = {
            let nodes = self.nodes.borrow();
            let window = Self::top(&nodes, node);
            let window = window.and_then(|window| Some((window, nodes.get(&window)?)));
            let window =
                window.and_then(|(node, window)| self.native_window(node, window.window.as_ref()?));
            let control = nodes.get(&node).and_then(|entry| entry.control.as_ref());
            let view = control.map(|control| control.native.keyed());
            window.zip(view).ok_or(ActionError::Hidden)?
        };
        if self.focus_in(&window) == Some(node) {
            return Ok(());
        }
        window.makeFirstResponder(Some(&view));
        if self.focus_in(&window) == Some(node) {
            Ok(())
        } else {
            let reason = "macOS did not give it the focus";
            Err(ActionError::Failed(reason.into()))
        }
    }

    // ----------------------------------------------------- the input -----

    /// The user has done something with a window or a control.
    pub fn signal_of(&self, object: &AnyObject, signal: Signal) {
        if let Some(node) = self.node_of(object) {
            self.signal(node, signal);
        }
    }

    pub fn signal(&self, node: NodeId, signal: Signal) {
        let is_edit = signal == Signal::Change;
        if is_edit && self.writing.get() == Some(node) {
            return;
        }
        let native = self.native(node);
        let choice = match &native {
            Some(Native::Select(select)) => Some(sys::chosen(select)),
            Some(Native::RadioGroup(group)) => Some(chosen_radio(group)),
            _ => None,
        };
        if is_edit
            && let Some(choice) = choice
            && !self.choose(node, choice)
        {
            // A button that the options no longer need may still be clicked, which
            // takes the mark from the one that is shown.
            if matches!(native, Some(Native::RadioGroup(_))) {
                self.write_value(node);
            }
            return;
        }
        // The core does not send it back, and the next change of anything around the
        // Slider writes its numbers anew.
        if is_edit && let Some(Native::Slider(slider)) = &native {
            self.with_node(node, |entry| entry.range.number = slider.value());
        }
        // Not for what is typed itself.
        let is_text = matches!(native, Some(Native::TextInput(_) | Native::TextArea(_)));
        if !(is_edit && is_text) {
            self.accept_composition(node);
        }
        if self.busy.get() > 0 {
            self.held.borrow_mut().push((node, signal));
        } else {
            self.flush();
            self.push(node, signal);
        }
    }

    /// The user has chosen this option of a Select or a RadioGroup. It is the value
    /// from now on, also for options that come before the core hears of it. Returns whether it is another one.
    fn choose(&self, node: NodeId, option: Option<usize>) -> bool {
        let is_new = self.with_node(node, |entry| {
            // Those that the control has.
            let options = &entry.control.as_ref()?.look.options;
            let value = Some(Value::String(options.get(option?)?.clone()));
            let is_new = entry.value != value;
            if is_new {
                entry.value = value;
                entry.is_untold = true;
            }
            Some(is_new)
        });
        is_new.flatten() == Some(true)
    }

    /// Closes the menus of a window and of the Selects in it.
    pub fn close_menus_in(&self, window: NodeId) {
        self.close_bar(window);
        self.close_context_menu_in(window);
        let selects: Vec<_> = {
            let nodes = self.nodes.borrow();
            let selects = nodes.keys().filter(|node| {
                nodes[node].kind == WidgetKind::Select && Self::top(&nodes, **node) == Some(window)
            });
            selects.copied().collect()
        };
        for select in selects {
            if let Some(Native::Select(select)) = self.native(select) {
                sys::close_menu(&select);
            }
        }
    }

    /// The text of a field may be another one, which is looked at once AppKit is done
    /// with it: it marks what an input method composes after it has put it in.
    pub fn look_later(&self, field: &AnyObject) {
        if let Some(node) = self.node_of(field)
            && self.writing.get() != Some(node)
        {
            self.held.borrow_mut().push((node, Signal::Change));
            sys::wake();
        }
    }

    /// The same for all fields that have the focus of their window.
    pub fn look_at_inputs(&self) {
        for (_, window) in self.windows() {
            let focus = self.focus_in(&window);
            if let Some(Native::TextInput(field)) = focus.and_then(|focus| self.native(focus)) {
                self.look_later(&field);
            }
        }
    }

    /// Whether something that the user has done was not pushed yet.
    pub fn has_input(&self) -> bool {
        !self.held.borrow().is_empty()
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
        let event = match signal {
            _ if !self.nodes.borrow().contains_key(&node) => return,
            Signal::Click => InputEvent::Click { node },
            Signal::Submit => InputEvent::Submit { node },
            Signal::Enter => InputEvent::Enter { node },
            Signal::Close => InputEvent::CloseRequested { node },
            Signal::Answer(answer) => InputEvent::Answer { node, answer },
            Signal::Change
                if matches!(
                    self.native(node),
                    Some(Native::Select(_) | Native::RadioGroup(_))
                ) =>
            {
                let untold = self.with_node(node, |entry| {
                    let is_untold = std::mem::take(&mut entry.is_untold);
                    entry.value.clone().filter(|_| is_untold)
                });
                let Some(value) = untold.flatten() else {
                    return;
                };
                InputEvent::Edit { node, value }
            }
            Signal::Change if matches!(self.native(node), Some(Native::Tabs(_))) => {
                let untold = self.with_node(node, |entry| {
                    let is_untold = std::mem::take(&mut entry.is_untold);
                    entry.pages.shown.filter(|_| is_untold)
                });
                let Some(page) = untold.flatten() else {
                    return;
                };
                InputEvent::ShowPage { node, page }
            }
            // A Slider tells only of a value that it did not show.
            Signal::Change if matches!(self.native(node), Some(Native::Slider(_))) => {
                let Some(number) = self.with_node(node, |entry| entry.range.number) else {
                    return;
                };
                let value = Value::F64(number);
                InputEvent::Edit { node, value }
            }
            Signal::Change if matches!(self.native(node), Some(Native::Table(_))) => {
                let rows = self.table(node);
                let rows = rows.and_then(|table| table.table().take_selected());
                let Some(rows) = rows else {
                    return;
                };
                InputEvent::SelectRows { node, rows }
            }
            Signal::Change => {
                // What the control has by now.
                let value = self.native(node).and_then(|native| native.value());
                let is_new = self.with_node(node, |entry| {
                    entry.value != value && value.is_some() && {
                        entry.value.clone_from(&value);
                        true
                    }
                });
                match value {
                    Some(value) if is_new == Some(true) => InputEvent::Edit { node, value },
                    _ => return,
                }
            }
        };
        self.sink.push(event);
    }

    /// What an input method is composing in the window of a node belongs to the text
    /// once the user does something else there, such as a click on a button. That does
    /// not take the focus in macOS, so nothing else would end the composition, and the
    /// application would get a text without what the user sees in it.
    pub fn accept_composition(&self, node: NodeId) {
        let window = Self::top(&self.nodes.borrow(), node);
        let window = window.and_then(|window| self.window(window));
        let focus = window.and_then(|window| self.focus_in(&window));
        if let Some(focus) = focus
            && let Some(native) = self.native(focus)
            && text::is_composing_in(&native)
        {
            text::accept_in(&native);
            self.signal(focus, Signal::Change);
        }
    }

    /// All controls.
    pub fn natives(&self) -> Vec<Native> {
        let nodes = self.nodes.borrow();
        let controls = nodes.values().filter_map(|entry| entry.control.as_ref());
        controls.map(|control| control.native.clone()).collect()
    }

    /// The control of a node.
    pub fn native(&self, node: NodeId) -> Option<Native> {
        let nodes = self.nodes.borrow();
        Some(nodes.get(&node)?.control.as_ref()?.native.clone())
    }

    /// Has the control of a node show the value that the core knows.
    fn write_value(&self, node: NodeId) {
        let shown = self.with_node(node, |entry| {
            Some((entry.value.clone()?, entry.options.clone()))
        });
        if let (Some(native), Some((value, options))) = (self.native(node), shown.flatten()) {
            let before = self.writing.replace(Some(node));
            native.write(&value, &options);
            self.writing.set(before);
            // The focus of a RadioGroup follows what the application chooses.
            if let Native::RadioGroup(group) = &native
                && chosen_radio(group).is_some()
                && focused_radio(group).is_some()
            {
                focus_radio(group, radio_target(group));
            }
        }
    }

    /// Runs a method of [`Backend`]. What the user does during it is pushed once
    /// it has returned.
    pub fn busy<T>(&self, work: impl FnOnce() -> T) -> T {
        self.busy.set(self.busy.get() + 1);
        let result = autoreleasepool(|_| work());
        self.busy.set(self.busy.get() - 1);
        let has_more = !self.held.borrow().is_empty() || !self.resized.borrow().is_empty();
        if self.busy.get() == 0 && has_more {
            sys::wake();
        }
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
                let _ = writeln!(std::io::stderr(), "nativane-appkit: {error}{cause}");
            }
        }
        if matches!(error, TurnError::Apply(_)) {
            self.has_failed.set(true);
        }
        self.errors.borrow_mut().push(error);
    }

    // ------------------------------------------------ the inspection -----

    /// Where a node is in the content area of its window.
    pub fn place(&self, node: NodeId) -> Option<NSRect> {
        let nodes = self.nodes.borrow();
        Self::place_in(&nodes, node)
    }

    pub fn place_in(nodes: &HashMap<NodeId, Node>, node: NodeId) -> Option<NSRect> {
        let entry = nodes.get(&node)?;
        if let Some(window) = &entry.window {
            return Some(NSRect::new(NSPoint::ZERO, window.size()));
        }
        if let Some(table) = Self::table_around(nodes, node) {
            let table = Self::place_in(nodes, entry.parent?).zip(table.heading(node));
            return table.map(|(around, area)| inside(around, area));
        }
        let around = Self::surroundings(nodes, node);
        // A control is where AppKit has it.
        let mut place = match &entry.control {
            Some(control) => control.seen(),
            None => {
                let (x, y) = around.corner;
                let corner = (x + entry.frame.x, y + entry.frame.y);
                whole_area(around.scale, corner, entry.frame)
            }
        };
        let origin = Self::origin(nodes, around.holder)?;
        place.origin.x += origin.x;
        place.origin.y += origin.y;
        Some(place)
    }

    fn observed(&self, node: NodeId) -> Option<Observed> {
        let nodes = self.nodes.borrow();
        // An entry of a menu has no place in the window.
        let entry = nodes.get(&node).filter(|_| !Self::is_entry(&nodes, node))?;
        let root = Self::top(&nodes, node)?;
        nodes.get(&root)?.window.as_ref()?;
        let around = Self::surroundings(&nodes, node);
        let is_shown = self.is_shown(&nodes, root)
            && entry.visible
            && around.is_visible
            && !is_hidden_page(&nodes, node);
        if !is_shown {
            return None;
        }
        let place = Self::place_in(&nodes, node)?;
        let origin = Self::origin(&nodes, around.holder)?;
        let parent = match &entry.item {
            // The corner of all rows.
            Some(item) if around.holder == Holder::Row(node) => NSPoint::new(
                origin.x - item.place.origin.x,
                origin.y - item.place.origin.y,
            ),
            _ => NSPoint::new(
                origin.x + around.scale.edge(around.corner.0),
                origin.y + around.scale.edge(around.corner.1),
            ),
        };
        let frame = |x: f64, y: f64| Rect {
            x,
            y,
            width: place.size.width,
            height: place.size.height,
        };
        // What sticks out of a page does so out of the Tab.
        let control = entry.control.as_ref();
        let content_size = match control.filter(|_| entry.kind != WidgetKind::Tab) {
            Some(control) if entry.kind == WidgetKind::ScrollView => {
                self.size_with_content(&nodes, entry, control)
            }
            Some(control) => control.content_size(&self.rulers),
            None if entry.question.is_some() => logical(place.size),
            None if entry.kind == WidgetKind::TableColumn => {
                let table = Self::table_around(&nodes, node);
                let needed = table.and_then(|table| table.heading_size(node));
                needed.map(logical).unwrap_or_default()
            }
            None => {
                let [top, right, bottom, left] = entry.padding;
                let mut size = Size {
                    width: left + right,
                    height: top + bottom,
                };
                for child in &entry.children {
                    if !nodes.get(child).is_some_and(|child| child.visible) {
                        continue;
                    }
                    let Some(child) = Self::place_in(&nodes, *child) else {
                        continue;
                    };
                    let far = child.origin.x - place.origin.x + child.size.width + right;
                    let low = child.origin.y - place.origin.y + child.size.height + bottom;
                    size.width = size.width.max(far);
                    size.height = size.height.max(low);
                }
                size
            }
        };
        Some(Observed {
            frame: frame(place.origin.x - parent.x, place.origin.y - parent.y),
            window_frame: frame(place.origin.x, place.origin.y),
            content_size,
            focused: self.is_focused(&nodes, node),
        })
    }

    /// Whether the control of a node has the focus, or something in it that is no node of
    /// its own.
    fn is_focused(&self, nodes: &HashMap<NodeId, Node>, node: NodeId) -> bool {
        let entry = nodes.get(&node).filter(|entry| entry.control.is_some());
        let Some((entry, root)) = entry.zip(Self::top(nodes, node)) else {
            return false;
        };
        let window = nodes.get(&root).and_then(|top| top.window.as_ref());
        let window = window.and_then(|window| self.native_window(root, window));
        // Most have it not, and then nothing else has to be looked at. A window behind a
        // Dialog remembers its focus, and no key reaches it.
        window.is_some_and(|window| self.focus_in(&window) == Some(node))
            && !self.is_covered(root)
            && self.is_shown(nodes, root)
            && entry.visible
            && Self::surroundings(nodes, node).is_visible
    }

    fn act(&self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        let kind = self.with_node(node, |entry| entry.kind);
        let kind = kind.ok_or(ActionError::StaleNode(node))?;
        let root = Self::top(&self.nodes.borrow(), node);
        if let Some(root) = root {
            let is_scrolling = matches!(action, Action::ScrollTo | Action::ScrollToRow(_));
            self.check_place(root, is_scrolling)?;
            // The program around does both.
            let is_its = matches!(action, Action::Close | Action::Resize { .. });
            if is_its && self.is_embedded(node) {
                return Err(ActionError::Unsupported);
            }
        }
        let send = |control: &NSControl| match sys::send_action(control) {
            true => Ok(()),
            false => Err(ActionError::Failed("the control has told nobody".into())),
        };
        match (action, kind, self.native(node)) {
            // Not `performClick`, which draws the button pressed first and lets time
            // pass.
            (Action::Click, _, Some(Native::Button(button))) => send(&button)?,
            (Action::Click | Action::Toggle, _, Some(Native::Checkbox(button))) => {
                button.setNextState();
                send(&button)?;
            }
            (Action::SetValue(value), _, Some(Native::TextInput(field))) => {
                let allowed = PropertyId::Value.check(value);
                allowed.map_err(|error| ActionError::Failed(error.to_string()))?;
                if let Value::String(value) = value {
                    text::type_in(&field, value);
                }
            }
            (Action::SetValue(value), _, Some(Native::TextArea(frame))) => {
                if !frame.area().isEditable() {
                    return Err(ActionError::Failed("AppKit has it disabled".into()));
                }
                let allowed = PropertyId::Value.check(value);
                allowed.map_err(|error| ActionError::Failed(error.to_string()))?;
                if let Value::String(value) = value {
                    text::type_in_area(frame.area(), value);
                }
            }
            (Action::SetValue(value), _, Some(Native::Select(select))) => {
                // With the menu open, the user would choose from that.
                sys::close_menu(&select);
                let options = self.with_node(node, |entry| entry.options.clone());
                Native::Select(select.clone()).write(value, &options.unwrap_or_default());
                send(&select)?;
            }
            (Action::Click | Action::Toggle, _, Some(Native::Toggle(toggle))) => {
                if !sys::flip(toggle.switch()) {
                    let reason = "the control has told nobody";
                    return Err(ActionError::Failed(reason.into()));
                }
            }
            (Action::SetValue(value), _, Some(Native::RadioGroup(group))) => {
                let options = self.with_node(node, |entry| entry.options.clone());
                let options = options.unwrap_or_default();
                let option = options
                    .iter()
                    .position(|o| Value::from(o.as_str()) == *value);
                let button = option.and_then(|option| group.buttons().into_iter().nth(option));
                let missing = || ActionError::Failed("the control does not have it".into());
                let button = button.ok_or_else(missing)?;
                if !button.isEnabled() {
                    return Err(ActionError::Failed("AppKit has it disabled".into()));
                }
                // As a click does, which AppKit has mark it before it tells.
                button.setState(NSControlStateValueOn);
                send(&button)?;
            }
            (Action::SetValue(value), _, Some(Native::Slider(slider))) => {
                let failed = |reason: String| ActionError::Failed(reason);
                if !slider.isEnabled() {
                    return Err(failed("AppKit has it disabled".into()));
                }
                let allowed = PropertyId::Number.check(value);
                allowed.map_err(|error| failed(error.to_string()))?;
                if let Value::F64(number) = value {
                    let range = self.with_node(node, |entry| entry.range);
                    let range = range.ok_or(ActionError::StaleNode(node))?;
                    let chosen = range.steps().chosen(*number);
                    let chosen = chosen.map_err(|error| failed(error.to_string()))?;
                    if !slider.choose(chosen) {
                        return Err(failed("the control has told nobody".into()));
                    }
                }
            }
            (&Action::Answer(answer), WidgetKind::Message, _) => {
                let missing = || ActionError::Failed("the Message does not have the button".into());
                let question = self.question(node).ok_or(ActionError::StaleNode(node))?;
                send(question.button(answer).ok_or_else(missing)?)?;
            }
            (Action::Click, WidgetKind::MenuItem, _) => self.click_item(node)?,
            (Action::Click, WidgetKind::TableColumn, _) => self.click_heading(node)?,
            (Action::SelectRows(rows), _, Some(Native::Table(table))) => {
                if !table.table().isEnabled() {
                    return Err(ActionError::Failed("AppKit has it disabled".into()));
                }
                table.table().choose(rows);
            }
            (&Action::ScrollToRow(row), _, Some(Native::Table(table))) => table.show_row(row),
            (&Action::ScrollToRow(row), WidgetKind::List, Some(_)) => {
                self.show_list_row(node, row);
            }
            (Action::Submit, _, Some(Native::Table(_))) => self.signal(node, Signal::Enter),
            (Action::Submit, _, Some(Native::TextInput(field))) => {
                // Return would end the composition, and do no more.
                if text::is_composing(&field) {
                    let reason = "an input method is composing in it";
                    return Err(ActionError::Failed(reason.into()));
                }
                send(&field)?;
            }
            (Action::Focus, WidgetKind::NativeHost, _) => self.focus_host(node)?,
            (Action::Focus, WidgetKind::RadioGroup, Some(native)) => {
                if !native.takes_focus() {
                    let reason = "the RadioGroup has no options";
                    return Err(ActionError::Failed(reason.into()));
                }
                self.give_focus(node)?;
                // The core has scrolled to the group, which may be larger than the view.
                if let Some(window) = native.view().window() {
                    self.show_focus(&window);
                }
            }
            (&Action::ShowPage(page), WidgetKind::Tabs, Some(_)) => {
                if !self.choose_page(node, page) {
                    return Err(ActionError::Failed("AppKit has it disabled".into()));
                }
            }
            (Action::Focus, WidgetKind::Tabs, Some(native)) if !native.takes_focus() => {
                return Err(ActionError::Failed("the Tabs have no page".into()));
            }
            (Action::Focus, WidgetKind::List, Some(_)) => self.give_focus(node)?,
            (Action::Focus, _, Some(native)) if native.takes_focus() => self.give_focus(node)?,
            (Action::ScrollTo, WidgetKind::TableColumn, _) => self.show_heading(node),
            (Action::ScrollTo, ..) => self.show_part(node, None),
            (Action::Close, WidgetKind::Window, _) => {
                if let Some(window) = self.window(node) {
                    window.performClose(None);
                }
            }
            // A sheet has no button for it.
            (Action::Close, WidgetKind::Dialog, _) => self.signal(node, Signal::Close),
            (&Action::Resize { width, height }, WidgetKind::Window | WidgetKind::Dialog, _) => {
                self.drag_border(node, width, height);
            }
            _ => return Err(ActionError::Unsupported),
        }
        Ok(())
    }
}

impl Backend for AppKitBackend {
    fn info(&self) -> BackendInfo {
        BackendInfo {
            name: NAME,
            capabilities: &[
                Capability::FileDialogs,
                Capability::MultipleWindows,
                Capability::Menus,
                Capability::NativeHost,
                Capability::Screenshot,
                #[cfg(feature = "host-input")]
                Capability::HostInput,
            ],
            layout: LayoutMode::Core,
        }
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        let requests = Arc::clone(&self.shared.requests);
        Box::new(move || requests.ask())
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        self.shared.busy(|| self.shared.apply(ops))
    }

    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        let shared = &self.shared;
        shared.busy(|| {
            if matches!(shared.native(node), Some(Native::Host(_))) {
                return shared.measure_host(node, request);
            }
            if let Some(table) = shared.table(node) {
                return shared.table_size(node, &table, request);
            }
            let nodes = shared.nodes.borrow();
            let entry = nodes.get(&node);
            if let Some(entry) = entry.filter(|entry| entry.kind == WidgetKind::Image) {
                let picture = entry.picture.as_ref().and_then(|file| file.picture());
                return ImageFile::measure(picture, request);
            }
            let scale = Shared::surroundings(&nodes, node).scale;
            let control = nodes.get(&node).and_then(|entry| entry.control.as_ref());
            control.map_or_else(Size::default, |control| {
                control.measure(request, scale, &shared.rulers)
            })
        })
    }

    fn insets(&self, node: NodeId) -> Insets {
        self.shared.insets(node)
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        self.shared.busy(|| self.shared.observed(node))
    }

    fn focused(&self, root: NodeId) -> Option<NodeId> {
        let shared = &self.shared;
        // A turn may give the focus to another embedded Window, and then take it from there.
        shared.end_places();
        shared.busy(|| shared.focused_in(root))
    }

    fn has_focus(&self, node: NodeId) -> bool {
        let shared = &self.shared;
        shared.busy(|| shared.is_focused(&shared.nodes.borrow(), node))
    }

    fn decode_error(&self, node: NodeId) -> Option<ImageFileError> {
        self.shared.decode_error(node)
    }

    fn is_current(&self, root: NodeId) -> bool {
        self.shared.is_drawn(root)
    }

    fn request_drawing(&mut self, root: NodeId) {
        self.shared.busy(|| self.shared.draw(root));
    }

    fn content_type(&self, node: NodeId) -> Option<String> {
        Some(sys::class_name(&*self.shared.content(node)?))
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        // Not busy: what the control says now is what the user would say.
        self.shared.flush();
        self.shared.is_acting.set(true);
        let result = autoreleasepool(|_| self.shared.act(node, action));
        self.shared.is_acting.set(false);
        result
    }

    fn input(&mut self, node: NodeId, request: InputRequest) {
        #[cfg(feature = "host-input")]
        self.shared.begin_input(node, request);
        #[cfg(not(feature = "host-input"))]
        {
            let _ = node;
            let reason = "the backend is built without the feature `host-input`";
            request.answer(Err(ActionError::NotPossible(reason.into())));
        }
    }

    fn copy_text(&mut self, request: CopyRequest) {
        self.clipboard.copy(request, presence::clipboard());
    }

    fn paste_text(&mut self, request: PasteRequest) {
        self.clipboard.paste(request, presence::clipboard());
    }

    fn capture(&mut self, node: NodeId) -> Result<Image, CaptureError> {
        self.shared.busy(|| self.shared.picture(node))
    }
}
