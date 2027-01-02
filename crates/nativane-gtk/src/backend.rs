//! The state of the backend and its implementation of [`Backend`].
//!
//! No borrow of the state is held while GTK or the core is called, because
//! both call back: GTK the layout manager and the signal handlers, and the
//! core, out of `resize`, `measure` and `apply`.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::mem::ManuallyDrop;
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gtk4::glib::thread_guard::ThreadGuard;
use gtk4::prelude::*;
use gtk4::{gdk, glib, graphene};
use nativane_core::{
    Action, ActionError, Answer, Application, Around, Backend, BackendError, BackendInfo,
    Capability, CaptureError, CopyRequest, DecodedFile, EnumValue, Files, FilesShown, Image,
    ImageFileError, InputEvent, InputRequest, InputSink, Insets, LayoutMode, MeasureRequest,
    NodeId, Observed, Op, PasteRequest, PropertyId, Rect, ScrollAxis, Size, TurnError, UsageError,
    Value, View, WidgetKind, cut_to_row, positions_to_show,
};

use crate::click::Clicks;
use crate::clipboard;
use crate::container::{Container, Role};
use crate::controls;
use crate::dialog::{self, Change, Keys, Opened};
use crate::drawing::{Drawing, is_laid_out};
use crate::embedded::Embedded;
use crate::files::{self, FileDialog};
use crate::host::Host;
use crate::image::{self, ImageView};
use crate::list::{self, Rows};
use crate::menu::Menus;
use crate::message::Message;
use crate::ours::Ours;
use crate::radio::RadioGroup;
use crate::select::{self, Select};
use crate::slider::Slider;
use crate::table::{self, Column, Table};
use crate::tabs::{self, Tabs};
use crate::text_area::TextArea;
use crate::toggle::Toggle;

/// The name in [`BackendInfo`].
const NAME: &str = "gtk4";

/// The properties of GTK that change how text is measured, or whether scroll bars
/// take room.
const MEASURE_SETTINGS: [&str; 7] = [
    "gtk-overlay-scrolling",
    "gtk-font-name",
    "gtk-theme-name",
    "gtk-xft-dpi",
    "gtk-xft-hinting",
    "gtk-xft-hintstyle",
    "gtk-xft-antialias",
];

/// Work that an application that has ended leaves to the main loop.
type Left = Box<dyn FnOnce()>;

thread_local! {
    // An application may be dropped by another thread-local, when the thread ends and in
    // any order, and its `Drop` uses these. So they are never torn down, which would
    // make it panic.

    /// The backends of this thread, for the turn requests to find.
    static BACKENDS: ManuallyDrop<RefCell<HashMap<u64, Weak<Shared>>>> =
        ManuallyDrop::new(RefCell::default());
    /// What takes the controls apart of applications that have ended. What is still
    /// there when the thread ends is forgotten: no loop comes for it any more.
    static LEFT: ManuallyDrop<RefCell<Vec<Left>>> = ManuallyDrop::new(RefCell::default());
    /// Whether the last loop that has run a turn here was one of
    /// [`run_application`](crate::run_application) and has ended, so that none
    /// may come any more.
    static IS_WITHOUT_LOOP: Cell<bool> = const { Cell::new(false) };
}

/// What a control tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Change,
    Click,
    Submit,
    /// Enter in a window, with no control that takes the key.
    Enter,
    Close,
    /// A button of a Message.
    Answer(Answer),
}

pub(crate) struct Node {
    pub kind: WidgetKind,
    pub widget: gtk4::Widget,
    /// What is in the window of a Message.
    pub message: Option<Message>,
    /// Where the children go; for a Window its content area.
    pub host: Option<Container>,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub frame: Rect,
    pub has_frame: bool,
    /// The `visible` property of a Dialog, whose window follows it and its
    /// owner.
    pub is_visible: bool,
    min_size: Size,
    padding: [f64; 4],
    /// The direction in which a ScrollView scrolls.
    axis: ScrollAxis,
    label: String,
    description: String,
    /// The Label that the label comes from.
    named_by: Option<NodeId>,
    /// The `text` property, if it was set, without what GTK is given in addition.
    text: Option<String>,
    /// The editable value that the core knows: what it last sent or was told.
    /// A change signal for this value is an echo, however late it comes.
    known: Option<Value>,
    /// The same for the selected rows of a Table.
    known_rows: Arc<[Range<usize>]>,
    /// The same for the page of Tabs.
    known_page: Option<NodeId>,
    /// For a Window, the size of the content area last given to the core.
    reported: Option<(i32, i32)>,
    /// For a Window, whether GTK has drawn it.
    pub drawing: Option<Drawing>,
}

pub(crate) struct Shared {
    pub id: u64,
    pub sink: InputSink,
    pub nodes: RefCell<HashMap<NodeId, Node>>,
    /// The controls of NativeHosts that were given a widget before the turn
    /// that creates them.
    prepared: RefCell<HashMap<NodeId, Host>>,
    /// The Windows that are in a widget of another application, also before the turn
    /// that creates them.
    pub embedded: RefCell<HashMap<NodeId, Embedded>>,
    /// What GTK has made of the files that Images show.
    pub pictures: FilesShown<DecodedFile<gdk::Texture>>,
    /// The Images that wait for a thread that decodes.
    pub decoding: RefCell<HashSet<NodeId>>,
    /// How many methods of [`Backend`] are running, `perform` not counted, and
    /// how many NativeHosts are being settled.
    busy: Cell<u32>,
    /// The NativeHosts that get the focus once GTK has their content, one in each window at
    /// most, as each has a focus of its own.
    awaited_focus: RefCell<Vec<AwaitedFocus>>,
    /// The node that had the focus when that was asked last, to find it again at once.
    pub last_focused: Cell<Option<NodeId>>,
    /// NativeHosts whose content has changed, see [`Host::settle`].
    pub unsettled: RefCell<Vec<(NodeId, Host)>>,
    /// Real input that arrived during one of them.
    held: RefCell<Vec<(NodeId, Signal)>>,
    /// Whether a turn was asked for, by any thread, and has not begun.
    is_turn_asked: Arc<AtomicBool>,
    /// Set while the backend writes a value into a control, which then fires
    /// its change signal.
    writing: Cell<Option<NodeId>>,
    /// How many containers are being allocated.
    allocating: Cell<u32>,
    errors: RefCell<Vec<TurnError>>,
    on_error: RefCell<Option<ErrorHandler>>,
    /// Whether the loop of [`run`](crate::run) has ended.
    is_loop_over: Cell<bool>,
    /// Ends the loop of [`run`](crate::run).
    quit: RefCell<Option<Rc<dyn Fn()>>>,
    application: RefCell<Option<glib::WeakRef<gtk4::Application>>>,
    /// The Dialogs in the order in which they were opened.
    pub opened: RefCell<Vec<Opened>>,
    /// The Windows whose Dialogs are to be put into order.
    pub changes: RefCell<Vec<Change>>,
    pub keys: RefCell<Keys>,
    pub clicks: Clicks,
    pub menus: Menus,
    pub file_dialogs: RefCell<HashMap<NodeId, FileDialog>>,
    settings: RefCell<Vec<(gtk4::Settings, glib::SignalHandlerId)>>,
    #[cfg(feature = "host-input")]
    pub host_input: crate::host_input::HostInput,
}

type ErrorHandler = Rc<dyn Fn(&TurnError)>;

/// The backend to give to [`Application::new`](nativane_core::Application::new).
/// GTK must be initialized on the calling thread.
pub struct GtkBackend(Ours<Rc<Shared>>);

/// The handle to the GTK side of a backend: the controls and the errors of the
/// turns. It does not keep the backend alive.
#[derive(Clone)]
pub struct Gtk(Weak<Shared>);

impl Gtk {
    /// The GTK control of a node: the `gtk::Window` of a Window, whose child
    /// is the content area.
    pub fn widget(&self, node: NodeId) -> Option<gtk4::Widget> {
        self.0.upgrade()?.widget(node)
    }

    /// The errors that turns and layout have returned since the last call.
    pub fn take_errors(&self) -> Vec<TurnError> {
        let shared = self.0.upgrade();
        shared.map_or_else(Vec::new, |shared| shared.errors.take())
    }

    /// Calls `handler` for each of these errors when it happens. Without one it
    /// is printed to stderr.
    pub fn on_error(&self, handler: impl Fn(&TurnError) + 'static) {
        if let Some(shared) = self.0.upgrade() {
            *shared.on_error.borrow_mut() = Some(Rc::new(handler));
        }
    }

    pub(crate) fn attach(&self, application: &gtk4::Application, quit: impl Fn() + 'static) {
        IS_WITHOUT_LOOP.set(false);
        if let Some(shared) = self.0.upgrade() {
            // Those of turns that ran before the loop did.
            for node in shared.nodes.borrow().values() {
                if let Some(window) = node.widget.downcast_ref::<gtk4::Window>() {
                    window.set_application(Some(application));
                }
            }
            *shared.application.borrow_mut() = Some(application.downgrade());
            *shared.quit.borrow_mut() = Some(Rc::new(quit));
        }
    }

    /// Calls `end` when the application is finished, with the number of the backend, which
    /// this returns.
    pub(crate) fn on_end(&self, end: impl Fn(u64) + 'static) -> Option<u64> {
        IS_WITHOUT_LOOP.set(false);
        let shared = self.0.upgrade()?;
        let id = shared.id;
        *shared.quit.borrow_mut() = Some(Rc::new(move || end(id)));
        Some(id)
    }

    pub(crate) fn quit_now(&self) {
        if let Some(shared) = self.0.upgrade() {
            shared.sink.quit();
        }
        self.run_turn_now();
    }

    /// Does not wait for the loop. Within a turn this is refused, and another one is asked
    /// for after it.
    pub(crate) fn run_turn_now(&self) {
        let id = self.0.upgrade().map(|shared| shared.id);
        if let Some(id) = id {
            run_turn(id);
        }
    }

    /// Nothing can be left to the main loop any more.
    pub(crate) fn loop_is_over(&self) {
        if let Some(shared) = self.0.upgrade() {
            shared.is_loop_over.set(true);
        }
        // This was the loop that others may have counted on.
        if glib::main_depth() == 0 {
            IS_WITHOUT_LOOP.set(true);
            take_left_apart();
        }
    }
}

impl GtkBackend {
    /// A backend for the sink that the core made for it.
    pub fn new(sink: InputSink) -> Result<GtkBackend, BackendError> {
        if !gtk4::is_initialized_main_thread() {
            return Err(BackendError::new("GTK is not initialized on this thread"));
        }
        files::name_program();
        let Some(display) = gdk::Display::default() else {
            return Err(BackendError::new("there is no display"));
        };
        add_style(&display);

        static NEXT: AtomicU64 = AtomicU64::new(0);
        let shared = Rc::new(Shared {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            sink,
            nodes: RefCell::default(),
            prepared: RefCell::default(),
            embedded: RefCell::default(),
            pictures: FilesShown::default(),
            decoding: RefCell::default(),
            busy: Cell::new(0),
            awaited_focus: RefCell::default(),
            last_focused: Cell::default(),
            unsettled: RefCell::default(),
            held: RefCell::default(),
            is_turn_asked: Arc::default(),
            writing: Cell::new(None),
            allocating: Cell::new(0),
            errors: RefCell::default(),
            on_error: RefCell::default(),
            is_loop_over: Cell::new(false),
            quit: RefCell::default(),
            application: RefCell::default(),
            opened: RefCell::default(),
            changes: RefCell::default(),
            keys: RefCell::default(),
            clicks: Clicks::default(),
            menus: Menus::default(),
            file_dialogs: RefCell::default(),
            settings: RefCell::default(),
            #[cfg(feature = "host-input")]
            host_input: crate::host_input::HostInput::new(&display),
        });
        BACKENDS.with(|all| all.borrow_mut().insert(shared.id, Rc::downgrade(&shared)));

        if let Some(settings) = gtk4::Settings::default() {
            for name in MEASURE_SETTINGS {
                let weak = Rc::downgrade(&shared);
                let id = settings.connect_notify_local(Some(name), move |_, _| {
                    if let Some(shared) = weak.upgrade() {
                        shared.fonts_changed();
                    }
                });
                shared.settings.borrow_mut().push((settings.clone(), id));
            }
        }
        Ok(GtkBackend(Ours::new(shared)))
    }

    /// The handle to this backend's controls.
    pub fn handle(&self) -> Gtk {
        Gtk(Rc::downgrade(&self.0))
    }
}

impl Drop for GtkBackend {
    fn drop(&mut self) {
        // A fork leaves all of it as it is: see `Ours`.
        if !self.0.is_own() {
            return;
        }
        let shared: &Rc<Shared> = &self.0;
        // While its windows are there, for what is pressed to be released.
        #[cfg(feature = "host-input")]
        shared.host_input.end();
        BACKENDS.with(|all| all.borrow_mut().remove(&shared.id));
        for (settings, id) in shared.settings.take() {
            settings.disconnect(id);
        }
        // Whoever else has a reference to a host, its content is free.
        let hosts = shared.hosts();
        hosts.iter().for_each(|host| host.set_content(None));
        for (_, embedded) in shared.embedded.take() {
            embedded.end();
        }
        let shared = Rc::clone(shared);
        let take_apart = move || {
            shared.close_context_menu();
            shared.busy(|| {
                let nodes = shared.nodes.take();
                // GTK keeps a window alive until it is destroyed.
                for node in nodes.values() {
                    if let Some(window) = node.widget.downcast_ref::<gtk4::Window>() {
                        window.destroy();
                    }
                }
                hosts.iter().for_each(Host::take_out);
            });
            dialog::release_groups();
        };
        if self.0.is_loop_over.get() {
            take_apart();
        } else {
            // The application may end in a signal of GTK too.
            leave_to_loop(take_apart);
        }
    }
}

/// Does something with the next iteration of the main loop, whatever has ended by then,
/// or at once if there may be none any more.
pub(crate) fn leave_to_loop(work: impl FnOnce() + 'static) {
    if IS_WITHOUT_LOOP.get() {
        work();
    } else {
        LEFT.with(|left| left.borrow_mut().push(Box::new(work)));
        when_idle_here(take_left_apart);
    }
}

/// When what waits for the main loop to be idle stops waiting, if the loop never is: then
/// with the priority of GDK's drawing, and later with that of its input. GTK can lay out
/// over and over, as with a menu that it opens with no size, until the user does
/// something.
///
/// A loop that is only slow gets to the first one, which comes after input and drawing as
/// an idle source does, so nothing changes its order. Where GTK's input is what never
/// ends, as with that menu, only the second one gets through.
pub(crate) fn instead_of_idle() -> [(Duration, glib::Priority); 2] {
    // A small number, which is what the header of GDK has.
    let drawing = i32::try_from(gdk::PRIORITY_REDRAW).unwrap_or(120);
    [
        (Duration::from_millis(50), glib::Priority::from(drawing)),
        (Duration::from_millis(250), glib::Priority::DEFAULT),
    ]
}

/// Does something in the default main context, which the UI thread runs, from whatever
/// thread this is called on: when the loop is idle, so that GTK takes input and draws
/// first, also if there is always more to do, and at the latest as [`instead_of_idle`]
/// says.
pub(crate) fn when_idle<W: FnOnce() + Send + 'static>(work: W) {
    type Waiting<W> = Mutex<Option<(W, [Option<glib::SourceId>; 3])>>;
    /// Taken by the source that comes first, which removes the other ones.
    fn run<W: FnOnce()>(waiting: &Waiting<W>, own: usize) {
        let taken = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some((work, sources)) = taken {
            let others = sources.into_iter().enumerate().filter(|(at, _)| *at != own);
            others
                .filter_map(|(_, source)| source)
                .for_each(glib::SourceId::remove);
            work();
        }
    }
    let waiting: Arc<Waiting<W>> = Arc::default();
    // Held until all sources are known to them.
    let mut slot = waiting.lock().unwrap_or_else(PoisonError::into_inner);
    let first = Arc::clone(&waiting);
    let mut sources = [
        Some(glib::idle_add_once(move || run(&first, 0))),
        None,
        None,
    ];
    let context = glib::MainContext::default();
    for (at, (after, priority)) in (1..).zip(instead_of_idle()) {
        let waiting = Arc::clone(&waiting);
        let timer = glib::timeout_source_new(after, None, priority, move || {
            run(&waiting, at);
            glib::ControlFlow::Break
        });
        sources[at] = Some(timer.attach(Some(&context)));
    }
    *slot = Some((work, sources));
}

/// [`when_idle`] on the UI thread, for what has to stay on it.
pub(crate) fn when_idle_here(work: impl FnOnce() + 'static) {
    let work = ThreadGuard::new(work);
    when_idle(move || work.into_inner()());
}

/// Takes the controls apart that an application has left to the main loop.
fn take_left_apart() {
    for take_apart in LEFT.with(|left| left.take()) {
        take_apart();
    }
}

/// Removes the theme's margins around Nativane's controls, once per display.
fn add_style(display: &gdk::Display) {
    thread_local! {
        static STYLED: RefCell<Vec<gdk::Display>> = RefCell::default();
    }
    STYLED.with_borrow_mut(|styled| {
        if !styled.contains(display) {
            let provider = gtk4::CssProvider::new();
            // The row of a Select that stands for no option takes no room, and
            // the theme would have a ProgressBar be 150 wide at least.
            //
            // It also animates the scroll bar of a context menu that opens, and the size
            // with it, for 300 ms. That bar is hidden, but the menu may be no smaller than
            // it. So a menu with one entry that gets its size again meanwhile, as entries
            // change, becomes a little too small, and GTK closes it at the end (4.18,
            // `gtk_popover_native_layout`). Only the colours change slowly here.
            let rows = list::CSS_NAME;
            let area = crate::text_area::CSS_NAME;
            let no_row = format!("popover listview > row.{}", select::NO_ROW);
            let menu = crate::context_menu::NAME;
            provider.load_from_string(&format!(
                ".nativane {{ margin: 0; }}\n\
                 {no_row} {{ min-height: 0; padding: 0; margin: 0; }}\n\
                 .{menu} scrollbar, .{menu} scrollbar slider {{\n\
                 transition-property: background-color, border-color; }}\n\
                 .nativane progressbar.horizontal > trough,\n\
                 .nativane progressbar.horizontal > trough > progress {{ min-width: 0; }}\n\
                 {rows}:focus-visible {{\n\
                 outline: 2px solid alpha(@theme_selected_bg_color, 0.7);\n\
                 outline-offset: -2px; }}\n\
                 {area}:focus-within > scrolledwindow {{\n\
                 outline: 2px solid alpha(@theme_selected_bg_color, 0.7);\n\
                 outline-offset: -2px; }}"
            ));
            gtk4::style_context_add_provider_for_display(
                display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
            styled.push(display.clone());
        }
    });
}

/// The backends of this thread.
pub(crate) fn all() -> Vec<Rc<Shared>> {
    BACKENDS.with(|all| all.borrow().values().filter_map(Weak::upgrade).collect())
}

/// The backend with this number, if it still exists.
pub(crate) fn find(id: u64) -> Option<Rc<Shared>> {
    BACKENDS.with(|all| all.borrow().get(&id).and_then(Weak::upgrade))
}

/// Runs a requested turn.
fn run_turn(id: u64) {
    let Some(shared) = find(id) else {
        return;
    };
    IS_WITHOUT_LOOP.set(false);
    // First, for the turn to measure it.
    shared.settle();
    shared.flush();
    shared.is_turn_asked.store(false, Ordering::SeqCst);
    let result = shared.sink.run_turn();
    shared.drop_unused();
    // A handler runs a loop of its own. The core asks again afterwards, and what the user
    // has done waits for that.
    if result != Err(TurnError::Reentrant) {
        if result.is_ok() {
            shared.drop_unused_embedded();
        }
        shared.follow_embedded_sizes();
        shared.open_asked_menu();
        if let Err(error) = result {
            shared.report(error);
        }
    }
    if shared.sink.is_finished() {
        shared.quit();
    }
}

/// The focus that waits for the widget of a NativeHost.
struct AwaitedFocus {
    node: NodeId,
    /// The Window or Dialog that it is in.
    root: NodeId,
    /// Whether nobody has asked for this node, but it is the first one in a Dialog that has
    /// come up. If its widget takes no focus, the next one gets it.
    is_first: bool,
    /// What had the focus when it was asked for, in a window that the user had
    /// seen.
    before: Option<Option<glib::WeakRef<gtk4::Widget>>>,
}

/// Puts the focus into the content of a NativeHost, or leaves it if it is there.
fn give_focus_into(host: &Host) -> Result<(), ActionError> {
    let content = host.shown();
    let window = host.root().and_downcast::<gtk4::Window>();
    let focus = window.and_then(|window| gtk4::prelude::GtkWindowExt::focus(&window));
    let is_focused = content.as_ref().is_some_and(|content| {
        focus.is_some_and(|focus| focus == *content || focus.is_ancestor(content))
    });
    if is_focused || content.is_some_and(|content| grab_focus_in(&content)) {
        return Ok(());
    }
    let reason = "nothing in the NativeHost takes the focus";
    Err(ActionError::Failed(reason.into()))
}

/// Gives the focus to a widget, or to the first one in it that takes it. GTK
/// does not look into a container such as a `GtkBox` by itself, and moving the
/// focus as Tab does needs a layout, which there is none yet in the first turn.
fn grab_focus_in(widget: &gtk4::Widget) -> bool {
    // What Tab passes over, with all that is in it.
    let is_reachable = widget.is_visible()
        && widget.is_child_visible()
        && widget.is_sensitive()
        && widget.can_focus();
    if !is_reachable {
        return false;
    }
    if widget.grab_focus() {
        return true;
    }
    let mut next = widget.first_child();
    while let Some(child) = next {
        if grab_focus_in(&child) {
            return true;
        }
        next = child.next_sibling();
    }
    false
}

/// The largest width and height given to GTK, in logical pixels (architecture,
/// section 5). GTK does not check what X11 can take, and an X11 error ends the
/// process: a window addresses at most 65,535 device pixels, cairo 32,767, and
/// the picture of a large window needs more memory than the server gives.
pub(crate) const MAX_SIZE: i32 = 8_192;

/// The same for a widget that is not drawn itself, but only what is in it: a
/// Column or Row in a ScrollView. GTK draws what is in view, whatever the size of the
/// content. It computes positions in `f32`, which has whole pixels up to here.
const MAX_CONTENT: i32 = 1 << 24;

/// The same for a Label in a ScrollView, which GTK draws letter by letter. Pango
/// counts 1,024 parts of a pixel in 32 bits.
const MAX_TEXT: i32 = 1 << 20;

/// An edge in whole pixels, within what GTK's arithmetic can take.
pub(crate) fn round(edge: f64) -> i32 {
    const LIMIT: f64 = (1 << 26) as f64;
    edge.round().clamp(-LIMIT, LIMIT) as i32
}

pub(crate) fn ceil(length: f64) -> i32 {
    // The slack is for a sum that the core computed in f32.
    round((length - 0.01).ceil().max(0.0)).min(MAX_SIZE)
}

/// The size that a control gets in a frame of this size, inside of a view that scrolls or
/// not.
pub(crate) fn fit(widget: &gtk4::Widget, width: i32, height: i32, is_scrolled: bool) -> (i32, i32) {
    let limit = match () {
        () if !is_scrolled => MAX_SIZE,
        () if widget.is::<Container>() => MAX_CONTENT,
        () if widget.is::<gtk4::Label>() => MAX_TEXT,
        () => MAX_SIZE,
    };
    // GTK wants to have asked before it allocates.
    let (min_width, ..) = widget.measure(gtk4::Orientation::Horizontal, -1);
    let room = width;
    let width = width.max(min_width).min(limit);
    // GTK takes no width below the minimum for a question.
    let for_width = width.max(min_width);
    let (min_height, ..) = widget.measure(gtk4::Orientation::Vertical, for_width);
    // A control with a decoration cannot be smaller than it is. A Label is only text,
    // which overflows its frame as in CSS, and a ScrollView or a List cuts its bar off.
    let is_flexible = widget.is::<gtk4::Label>() || widget.is::<gtk4::ScrolledWindow>();
    match is_flexible {
        true => (room.min(limit), height.min(limit)),
        false => (width, height.max(min_height).min(limit)),
    }
}

/// The width of a window that its minimum height was computed for.
fn minimum_holds_to(window: &Node) -> i32 {
    ceil(window.frame.width.max(window.min_size.width))
}

/// Puts a widget into a NativeHost, see [`attach`](crate::attach).
pub(crate) fn attach(
    app: &Application,
    node: NodeId,
    widget: &gtk4::Widget,
) -> Result<(), UsageError> {
    Shared::of(app)?.attach(node, widget)
}

/// Takes the widget out of a NativeHost, see [`detach`](crate::detach).
pub(crate) fn detach(app: &Application, node: NodeId) -> Result<Option<gtk4::Widget>, UsageError> {
    Shared::of(app)?.detach(node)
}

impl Shared {
    fn has_host_input(&self) -> bool {
        #[cfg(feature = "host-input")]
        return self.host_input.is_possible();
        #[cfg(not(feature = "host-input"))]
        false
    }

    /// The backend of an application, if it is this one and not another.
    pub fn of(app: &Application) -> Result<Rc<Shared>, UsageError> {
        let shared = BACKENDS.with(|all| {
            let all = all.borrow();
            let mut all = all.values().filter_map(Weak::upgrade);
            all.find(|shared| shared.sink.belongs_to(app))
        });
        shared.ok_or_else(|| {
            if app.backend_info().name == NAME {
                UsageError::ApplicationGone
            } else {
                UsageError::MissingCapability(Capability::NativeHost)
            }
        })
    }

    fn attach(self: &Rc<Self>, node: NodeId, widget: &gtk4::Widget) -> Result<(), UsageError> {
        self.sink.check_host(node)?;
        let host = self.content_host(node);
        if host.as_ref().and_then(Host::content).as_ref() == Some(widget) {
            return Ok(());
        }
        self.give_up_destroyed();
        self.check_content(host.as_ref(), widget)?;
        let host = host.unwrap_or_else(|| {
            let host = Host::new(Rc::downgrade(self), node);
            self.prepared.borrow_mut().insert(node, host.clone());
            host
        });
        host.set_content(Some(widget));
        self.content_changed(node, host);
        Ok(())
    }

    fn detach(&self, node: NodeId) -> Result<Option<gtk4::Widget>, UsageError> {
        self.sink.check_host(node)?;
        let host = self.content_host(node);
        let content = host.as_ref().and_then(Host::content);
        if let Some(host) = host {
            host.set_content(None);
            self.content_changed(node, host);
        }
        Ok(content)
    }

    /// Lets GTK's widgets follow the content of a NativeHost, always from the
    /// main loop: GTK does not bear it in many of its signals and functions, and
    /// does not say which.
    fn content_changed(&self, node: NodeId, host: Host) {
        self.outdate(node);
        self.unsettled.borrow_mut().push((node, host));
        self.later(Shared::settle);
        self.sink.invalidate_measurement(node);
    }

    /// Settles the NativeHosts whose content has changed. What changes in their
    /// signals waits for the next time.
    fn settle(&self) {
        for (node, host) in self.unsettled.take() {
            self.busy(|| host.settle());
            self.outdate(node);
            // GTK need not see a reason to draw, but somebody may wait.
            self.draw_if_wanted(node);
            // The content could not be measured before.
            self.sink.invalidate_measurement(node);
        }
        for awaited in self.awaited_focus.take() {
            self.give_awaited_focus(awaited);
        }
    }

    /// Gives the focus to the content of a NativeHost, unless it is inside it
    /// already. It waits for a widget that GTK does not have yet, and `is_first` says what
    /// happens if that takes none, see [`AwaitedFocus`].
    pub fn focus_host(&self, node: NodeId, host: &Host, is_first: bool) -> Result<(), ActionError> {
        if host.content().is_none() {
            return Err(ActionError::Failed("the NativeHost is empty".into()));
        }
        if host.shown().is_some() {
            return give_focus_into(host);
        }
        let root = self.top(node).ok_or(ActionError::StaleNode(node))?;
        let window = host.root().and_downcast::<gtk4::Window>();
        // One that has not been laid out is not shown to the user yet, and GTK
        // gives it a focus by itself. It has done so when a Dialog comes up.
        let window = window.filter(|window| is_first || window.width() > 0);
        let before = window.map(|window| {
            let focus = gtk4::prelude::GtkWindowExt::focus(&window);
            focus.map(|focus| focus.downgrade())
        });
        self.awaited_focus.borrow_mut().push(AwaitedFocus {
            node,
            root,
            is_first,
            before,
        });
        Ok(())
    }

    /// Another focus counts in the window of this root now.
    pub fn forget_awaited_focus(&self, root: NodeId) {
        let mut awaited = self.awaited_focus.borrow_mut();
        awaited.retain(|one| one.root != root);
    }

    /// The focus that was asked for before GTK had the widget, unless the user
    /// has moved it meanwhile.
    fn give_awaited_focus(&self, awaited: AwaitedFocus) {
        let host = self.content_host(awaited.node);
        let is_early = |host: &Host| host.content().is_some() && host.shown().is_none();
        if host.as_ref().is_some_and(is_early) {
            self.awaited_focus.borrow_mut().push(awaited);
            return;
        }
        let window = match awaited.is_first {
            // The node may have gone.
            true => self.gtk_window(awaited.root),
            false => host.as_ref().and_then(|host| host.root().and_downcast()),
        };
        let Some(window) = window else {
            return;
        };
        let now = gtk4::prelude::GtkWindowExt::focus(&window);
        let has_moved = awaited.before.is_some_and(|before| {
            // To nobody is what happens to a widget that goes.
            now.is_some() && now != before.and_then(|before| before.upgrade())
        });
        if has_moved {
            return;
        }
        let host = host
            .filter(|host| host.is_ancestor(&window) && host.is_mapped() && host.is_sensitive());
        let is_given = host.is_some_and(|host| self.busy(|| give_focus_into(&host)).is_ok());
        if !is_given && awaited.is_first && self.is_up(awaited.root) {
            // The same question again, which this widget now refuses at once. A Dialog in
            // front of this one keeps the keyboard, as only the window here changes its focus.
            self.busy(|| self.give_first_focus(awaited.root));
        }
        // Without one that was asked for there may be nothing to focus, which is no error.
        self.outdate(awaited.root);
        self.draw_if_wanted(awaited.root);
    }

    /// Does something from the main loop, if the backend still exists then.
    pub fn later(&self, work: impl FnOnce(&Shared) + 'static) {
        let id = self.id;
        when_idle_here(move || {
            if let Some(shared) = find(id) {
                work(&shared);
            }
        });
    }

    /// Whether GTK allows a widget in a NativeHost.
    fn check_content(&self, host: Option<&Host>, widget: &gtk4::Widget) -> Result<(), UsageError> {
        let is_control = || {
            let nodes = self.nodes.borrow();
            nodes.values().any(|entry| entry.widget == *widget)
        };
        // The parent does not tell: what is no longer the content of a
        // NativeHost may still be in there, and what is may not be yet.
        let is_in_host = |parent: gtk4::Widget| parent.is::<Host>();
        let is_content = || {
            let all = all();
            let mut hosts = all.iter().flat_map(|shared| shared.hosts());
            hosts.any(|host| host.content().as_ref() == Some(widget))
        };
        let reason = if widget.is::<gtk4::Native>() {
            "it is a window or a popover"
        } else if host.is_some_and(|host| host.is_ancestor(widget)) {
            "the NativeHost is inside it"
        } else if !widget.parent().is_none_or(is_in_host) || is_content() {
            "it has a parent already"
        } else if is_control() {
            "it is the control of a node"
        } else {
            return Ok(());
        };
        Err(UsageError::InvalidContent(reason))
    }

    /// The controls of all NativeHosts, also before the turn that creates them.
    fn hosts(&self) -> Vec<Host> {
        let nodes = self.nodes.borrow();
        let created = nodes
            .values()
            .map(|node| node.widget.downcast_ref::<Host>());
        let prepared = self.prepared.borrow();
        created
            .flatten()
            .chain(prepared.values())
            .cloned()
            .collect()
    }

    /// The control of a NativeHost, also before the turn that creates it.
    fn content_host(&self, node: NodeId) -> Option<Host> {
        let host = self.widget(node).and_downcast::<Host>();
        host.or_else(|| self.prepared.borrow().get(&node).cloned())
    }

    /// Gives up the content of NativeHosts that were destroyed before a turn
    /// has created their controls. The core never mentions those.
    fn drop_unused(&self) {
        let unused: Vec<Host> = {
            let mut prepared = self.prepared.borrow_mut();
            let gone = prepared.extract_if(|node, _| self.sink.check_host(*node).is_err());
            gone.map(|(_, host)| host).collect()
        };
        unused.iter().for_each(|host| self.release(host));
    }

    /// The content of a NativeHost that was destroyed is free, also before the turn
    /// that tells of it. The widgets follow with that.
    fn give_up_destroyed(&self) {
        for host in self.hosts() {
            let node = host.node();
            if node.is_some_and(|node| self.sink.check_host(node).is_err()) {
                host.set_content(None);
            }
        }
    }

    /// Takes the content out of a NativeHost whose node is destroyed.
    fn release(&self, host: &Host) {
        host.set_content(None);
        self.busy(|| host.take_out());
    }

    /// The content of a NativeHost asks for another size.
    pub fn content_resized(&self, node: NodeId) {
        if self.busy.get() == 0 {
            self.sink.invalidate_measurement(node);
            return;
        }
        // Not in the turn under way: content that asks again whenever it is
        // measured would keep the turn from ending.
        self.later(move |shared| shared.sink.invalidate_measurement(node));
    }

    fn enter(&self) {
        self.busy.set(self.busy.get() + 1);
    }

    /// Ends a method of [`Backend`]. What the user did during it is pushed
    /// once the method has returned.
    fn leave(&self) {
        self.busy.set(self.busy.get() - 1);
        if self.busy.get() == 0 && !self.held.borrow().is_empty() {
            self.later(Shared::flush);
        }
    }

    pub fn busy<T>(&self, work: impl FnOnce() -> T) -> T {
        self.enter();
        let result = work();
        self.leave();
        result
    }

    /// A signal of a control.
    pub fn signal(&self, node: NodeId, signal: Signal) {
        if signal == Signal::Change && self.writing.get() == Some(node) {
            return;
        }
        if self.busy.get() > 0 {
            self.held.borrow_mut().push((node, signal));
        } else {
            self.flush();
            self.push(node, signal);
        }
    }

    /// The text of a TextArea has changed. GTK types over a selection, and undoes that, by
    /// taking a text out and then putting another in, and says after each that the text
    /// has changed. So this waits until GTK has done with the key, or until something
    /// else is pushed.
    pub fn signal_step(&self, node: NodeId) {
        if self.writing.get() == Some(node) {
            return;
        }
        self.held.borrow_mut().push((node, Signal::Change));
        let id = self.id;
        // Before the next event of the user.
        glib::idle_add_local_full(glib::Priority::HIGH, move || {
            if let Some(shared) = find(id) {
                shared.flush();
            }
            glib::ControlFlow::Break
        });
    }

    pub fn is_turn_asked(&self) -> bool {
        self.is_turn_asked.load(Ordering::SeqCst)
    }

    /// Pushes the input that was held, in its order.
    fn flush(&self) {
        if self.busy.get() == 0 {
            for (node, signal) in self.held.take() {
                self.push(node, signal);
            }
        }
    }

    fn push(&self, node: NodeId, signal: Signal) {
        let page = self.page_of(node);
        let event = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&node) else {
                return;
            };
            match signal {
                Signal::Change if entry.kind == WidgetKind::Tabs => {
                    let page = page.filter(|page| entry.known_page != Some(*page));
                    let Some(page) = page else {
                        return;
                    };
                    entry.known_page = Some(page);
                    InputEvent::ShowPage { node, page }
                }
                Signal::Change if entry.kind == WidgetKind::Table => {
                    let table = entry.widget.downcast_ref::<Table>();
                    let rows = table.map(Table::selected).unwrap_or_default();
                    if rows == entry.known_rows {
                        return;
                    }
                    entry.known_rows = Arc::clone(&rows);
                    InputEvent::SelectRows { node, rows }
                }
                Signal::Change => {
                    // The content the control has by now.
                    let value = controls::content(&entry.widget);
                    if value == entry.known {
                        return;
                    }
                    entry.known.clone_from(&value);
                    let Some(value) = value else {
                        return;
                    };
                    InputEvent::Edit { node, value }
                }
                Signal::Click => InputEvent::Click { node },
                Signal::Submit => InputEvent::Submit { node },
                Signal::Enter => InputEvent::Enter { node },
                Signal::Close => InputEvent::CloseRequested { node },
                Signal::Answer(answer) => InputEvent::Answer { node, answer },
            }
        };
        // The control looks different, whatever the application makes of it.
        self.outdate(node);
        self.sink.push(event);
    }

    /// For what GTK keeps and calls later.
    pub fn weak(&self) -> Weak<Shared> {
        let own = BACKENDS.with(|all| all.borrow().get(&self.id).cloned());
        own.unwrap_or_default()
    }

    /// The user has answered an OpenDialog or a SaveDialog.
    pub fn answer_files(&self, node: NodeId, files: Files) {
        self.sink.push(InputEvent::Files { node, files });
    }

    fn report(&self, error: TurnError) {
        let handler = self.on_error.borrow().clone();
        match handler {
            Some(handler) => handler(&error),
            // Not `eprintln!`, which panics if stderr is broken.
            None => {
                let _ = writeln!(std::io::stderr(), "nativane-gtk: {error}");
            }
        }
        let is_fatal = matches!(error, TurnError::Apply(_));
        self.errors.borrow_mut().push(error);
        if is_fatal {
            self.quit();
        }
    }

    fn quit(&self) {
        let quit = self.quit.borrow().clone();
        if let Some(quit) = quit {
            quit();
        }
    }

    pub fn fonts_changed(&self) {
        // With another font a menu bar gets another height, and the content keeps its
        // size. What it has now is read before anything changes.
        let with_bars: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let nodes = nodes.keys().copied();
            nodes.filter(|node| self.has_bar(*node)).collect()
        };
        let sizes: Vec<(NodeId, gtk4::Window, (i32, i32))> = with_bars
            .into_iter()
            .filter_map(|node| Some((node, self.gtk_window(node)?, self.coming_size(node)?)))
            .collect();
        self.outdate_all();
        table::forget_sizes();
        let tables: Vec<Table> = {
            let nodes = self.nodes.borrow();
            let widgets = nodes.values().map(|entry| entry.widget.clone());
            widgets.filter_map(|w| w.downcast().ok()).collect()
        };
        // How many rows GTK can count follows from their height.
        self.busy(|| tables.iter().for_each(Table::sizes_changed));
        for (node, window, size) in sizes {
            self.keep_size(node, &window, size);
        }
        self.sink.invalidate_measurements();
    }

    pub fn kind(&self, node: NodeId) -> Option<WidgetKind> {
        self.nodes.borrow().get(&node).map(|entry| entry.kind)
    }

    pub fn widget(&self, node: NodeId) -> Option<gtk4::Widget> {
        let nodes = self.nodes.borrow();
        nodes.get(&node).map(|entry| entry.widget.clone())
    }

    /// The window of a node that has one. That of an embedded Window is the one around it,
    /// if there is one.
    pub fn gtk_window(&self, node: NodeId) -> Option<gtk4::Window> {
        let embedded = || self.embedded_content(node)?.root().and_downcast();
        self.widget(node).and_downcast().or_else(embedded)
    }

    pub fn host(&self, node: NodeId) -> Option<Container> {
        let nodes = self.nodes.borrow();
        nodes.get(&node).and_then(|entry| entry.host.clone())
    }

    /// The minimum and natural size that a container asks GTK for. `for_size`
    /// is the width that GTK asks a height for, or -1.
    pub fn request(
        &self,
        role: &Role,
        orientation: gtk4::Orientation,
        for_size: i32,
    ) -> (i32, i32) {
        let nodes = self.nodes.borrow();
        let Some(entry) = nodes.get(&role.node) else {
            return (0, 0);
        };
        let along = |width, height| match orientation {
            gtk4::Orientation::Horizontal => width,
            _ => height,
        };
        if role.is_scrolled {
            // On the axis GTK scrolls to what is beyond the view. Across there
            // is nothing to see beyond it.
            let is_horizontal = orientation == gtk4::Orientation::Horizontal;
            if is_horizontal != (entry.axis == ScrollAxis::Horizontal) {
                return (0, 0);
            }
            drop(nodes);
            let end = self.end_of_content(role.node);
            return (end, end);
        }
        let frame = ceil(along(entry.frame.width, entry.frame.height));
        if role.is_content && !entry.widget.is::<gtk4::Window>() {
            drop(nodes);
            return self.embedded_request(role.node, orientation, for_size);
        }
        if role.is_content {
            let mut min = ceil(along(entry.min_size.width, entry.min_size.height));
            // The core knows the height that the content needs at the current
            // width. At a greater one it may need less, so this is no limit
            // there: else a window that is widened and flattened in one step
            // would keep the old height. The core then says the new minimum.
            // Without a width (-1), GTK asks for the least height at any
            // width, which the core does not know, and warns of a window that
            // is lower than the answer.
            let is_another_width = for_size < 0 || for_size > minimum_holds_to(entry);
            if orientation == gtk4::Orientation::Vertical && is_another_width {
                min = 0;
            }
            (min, frame.max(min))
        } else {
            (0, frame)
        }
    }

    /// GTK gives a container its size: report that of a window, and put the
    /// children at their frames.
    pub fn allocate(&self, role: &Role, width: i32, height: i32) {
        self.allocating.set(self.allocating.get() + 1);
        if role.is_content {
            // Whether GTK was told no minimum height for this width.
            let mut was_free = false;
            let is_new = self
                .nodes
                .borrow_mut()
                .get_mut(&role.node)
                .is_some_and(|e| {
                    let is_new =
                        e.has_frame && e.reported.replace((width, height)) != Some((width, height));
                    if is_new {
                        // GTK was told the exact height for an embedded Window.
                        was_free = e.widget.is::<gtk4::Window>() && width > minimum_holds_to(e);
                        // The core does not send this size back.
                        (e.frame.width, e.frame.height) = (width.into(), height.into());
                    }
                    is_new
                });
            if is_new {
                let size = Size {
                    width: width.into(),
                    height: height.into(),
                };
                // Computes the layout and applies the new frames before it
                // returns, unless a turn or a backend call is under way.
                if let Err(error) = self.sink.resize(role.node, size) {
                    self.report(error);
                }
                if was_free {
                    self.keep_minimum_height(role.node, height);
                }
                self.ask_if_lost(role.node, (width, height));
            }
        }
        let is_scrolled = role.is_scrolled || self.is_scrolled(role.node);
        for (child, rectangle) in self.places(role.node) {
            if child.should_layout() {
                let (width, height) =
                    fit(&child, rectangle.width(), rectangle.height(), is_scrolled);
                let place = gtk4::Allocation::new(rectangle.x(), rectangle.y(), width, height);
                child.size_allocate(&place, -1);
            }
        }
        self.allocating.set(self.allocating.get() - 1);
    }

    /// Whether a node is in a ScrollView.
    fn is_scrolled(&self, node: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        std::iter::successors(parent(&node), parent).any(|node| {
            nodes
                .get(&node)
                .is_some_and(|e| matches!(e.kind, WidgetKind::ScrollView | WidgetKind::List))
        })
    }

    /// Has GTK ask for the minimum height of a window again if the window is
    /// lower than it, because GTK was told none for the new width. The core
    /// says nothing when the minimum is the one it was before. Only a greater
    /// width leads here, so a platform that insists on the height is asked
    /// once.
    fn keep_minimum_height(&self, window: NodeId, height: i32) {
        let min = {
            let nodes = self.nodes.borrow();
            nodes.get(&window).map(|entry| ceil(entry.min_size.height))
        };
        if min.is_some_and(|min| height < min)
            && let Some(content) = self.host(window)
        {
            self.resize_later(window, content);
        }
    }

    /// Where the children of a node go, those of a List in all its rows. Edges are rounded as positions in the
    /// window, so rounding errors do not add up along the tree.
    pub fn places(&self, parent: NodeId) -> Vec<(gtk4::Widget, gdk::Rectangle)> {
        let nodes = self.nodes.borrow();
        let (mut x, mut y) = (0.0, 0.0);
        let mut above = nodes.get(&parent);
        while let Some(entry) = above.filter(|entry| entry.parent.is_some()) {
            x += entry.frame.x;
            y += entry.frame.y;
            above = entry.parent.and_then(|parent| nodes.get(&parent));
        }
        let Some(entry) = nodes.get(&parent) else {
            return Vec::new();
        };
        let children = entry.children.iter().filter_map(|child| nodes.get(child));
        let places = children.map(|child| {
            let (left, top) = (x + child.frame.x, y + child.frame.y);
            let place = gdk::Rectangle::new(
                round(left) - round(x),
                round(top) - round(y),
                round(left + child.frame.width) - round(left),
                round(top + child.frame.height) - round(top),
            );
            (child.widget.clone(), place)
        });
        places.collect()
    }

    /// Where the content of a ScrollView ends on its axis, in whole pixels from its
    /// start. Those of a List end with its last row.
    fn end_of_content(&self, view: NodeId) -> i32 {
        let axis = self.nodes.borrow().get(&view).map(|entry| entry.axis);
        let places = self.places(view).into_iter();
        let shown = places.filter(|(child, _)| child.is_visible());
        let ends = shown.map(|(_, place)| match axis {
            Some(ScrollAxis::Horizontal) => place.x() + place.width(),
            _ => place.y() + place.height(),
        });
        ends.max().unwrap_or(0).clamp(0, MAX_CONTENT)
    }

    /// Has the containers from a node down allocate their children again.
    fn reallocate(&self, node: NodeId) {
        let mut waiting = vec![node];
        while let Some(node) = waiting.pop() {
            let host = {
                let nodes = self.nodes.borrow();
                let Some(entry) = nodes.get(&node) else {
                    continue;
                };
                waiting.extend(&entry.children);
                let rows = list::rows_of(&entry.widget);
                let host = entry.host.clone();
                rows.map(|rows| rows.upcast())
                    .or(host.map(|host| host.upcast::<gtk4::Widget>()))
            };
            if let Some(host) = host {
                host.queue_allocate();
            }
        }
    }

    /// The widgets of the nodes that these ops take out of their parents.
    pub fn removed(&self, ops: &[Op]) -> impl Iterator<Item = gtk4::Widget> {
        ops.iter().filter_map(|op| match *op {
            Op::Remove { child: node, .. } | Op::Destroy { node } => self.widget(node),
            _ => None,
        })
    }

    /// Takes the focus from what is in a node that these ops take out of its
    /// parent, and returns the widgets that had it, each with its window and the
    /// RadioGroup that it is an option of. GTK would hand it on to another
    /// control, also if the node gets a parent again at once, as one that moves
    /// does.
    fn take_focus_from_removed(&self, ops: &[Op]) -> Vec<Taken> {
        self.removed(ops)
            .filter_map(|widget| {
                let window = widget.root().and_downcast::<gtk4::Window>()?;
                let focus = gtk4::prelude::GtkWindowExt::focus(&window)?;
                let group = focus.parent().and_downcast::<RadioGroup>();
                controls::take_focus_from(&widget);
                let is_taken = gtk4::prelude::GtkWindowExt::focus(&window).is_none();
                is_taken.then_some((window, focus, group))
            })
            .collect()
    }

    fn apply_op(self: &Rc<Self>, op: &Op) {
        match *op {
            Op::Create { node, kind } => self.create(node, kind),
            Op::Set {
                node,
                property,
                ref value,
            } => self.set(node, property, value),
            Op::Insert {
                parent,
                child,
                index,
            } => {
                let after = {
                    let mut nodes = self.nodes.borrow_mut();
                    let Some(entry) = nodes.get_mut(&parent) else {
                        return;
                    };
                    let index = index.min(entry.children.len());
                    entry.children.insert(index, child);
                    // Menus are elsewhere in the window, see `sync_menus`.
                    let siblings = nodes.get(&parent).map(|entry| &entry.children[..index]);
                    let is_menu = |id: &NodeId| {
                        let entry = nodes.get(id);
                        entry.is_some_and(|entry| entry.kind == WidgetKind::Menu)
                    };
                    let mut before = siblings.unwrap_or_default().iter().rev();
                    let previous = before.find(|id| !is_menu(id)).copied();
                    if let Some(entry) = nodes.get_mut(&child) {
                        entry.parent = Some(parent);
                    }
                    previous.and_then(|before| nodes.get(&before).map(|e| e.widget.clone()))
                };
                if let Some((table, column)) = self.in_table(parent, child) {
                    table.insert(index, &column);
                }
                if let (Some(tabs), Some(page)) = (self.tabs(parent), self.widget(child)) {
                    tabs.insert(&page, index);
                    self.dress_tab(child);
                }
                if let (Some(rows), Some(widget)) = (self.rows_of(parent), self.widget(child)) {
                    controls::lie_across(&widget, WidgetKind::List);
                    rows.insert(&widget, after.as_ref());
                }
                if self.kind(child) != Some(WidgetKind::Menu)
                    && let (Some(host), Some(widget)) = (self.host(parent), self.widget(child))
                {
                    if let Some(kind) = self.kind(parent) {
                        controls::lie_across(&widget, kind);
                    }
                    widget.insert_after(&host, after.as_ref());
                    self.reallocate(child);
                }
            }
            Op::Open { node, owner } => self.open(node, owner),
            Op::Remove { child, .. } => self.unlink(child),
            Op::Destroy { node } => {
                if let Some(host) = self.content_host(node) {
                    self.release(&host);
                }
                self.unlink(node);
                self.forget_dialog(node);
                self.file_dialogs.borrow_mut().remove(&node);
                self.forget_entry(node);
                self.decoding.borrow_mut().remove(&node);
                let embedded = self.embedded.borrow_mut().remove(&node);
                if let Some(embedded) = embedded {
                    embedded.end();
                }
                let entry = self.nodes.borrow_mut().remove(&node);
                if let Some(entry) = entry
                    && let Some(window) = entry.widget.downcast_ref::<gtk4::Window>()
                {
                    window.destroy();
                }
            }
            Op::SetFrame { node, frame } => self.set_frame(node, frame),
            Op::SetMinSize { node, size } => {
                if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
                    entry.min_size = size;
                }
                // An embedded Window is asked, see `embedded_request`.
                let host = self.host(node);
                let Some(host) = host.filter(|_| self.embedded_content(node).is_none()) else {
                    return;
                };
                if self.allocating.get() > 0 {
                    self.resize_later(node, host);
                } else {
                    host.queue_resize();
                }
            }
            Op::SetRows { node, ref rows } => {
                let table = {
                    let mut nodes = self.nodes.borrow_mut();
                    let Some(entry) = nodes.get_mut(&node) else {
                        return;
                    };
                    entry.known_rows = Arc::clone(&rows.selected);
                    entry.widget.clone().downcast::<Table>()
                };
                if let Ok(table) = table {
                    table.show(rows.clone());
                }
            }
            Op::SetListRows { node, ref rows } => {
                if let Some(list) = self.rows_of(node) {
                    list.show(rows);
                }
            }
            Op::ShowPage { node, page } => {
                if let Some(entry) = self.nodes.borrow_mut().get_mut(&node) {
                    entry.known_page = page;
                }
                if let Some(tabs) = self.tabs(node) {
                    tabs.show(page.and_then(|page| self.widget(page)));
                    self.follow_page();
                }
            }
            Op::SetContextMenu { node, menu } => {
                self.set_context_menu(node, menu);
                if let Some(menu) = menu {
                    self.outdate_menus(menu);
                }
            }
            Op::SetNamedBy {
                node,
                label,
                gives_name,
            } => {
                let label = label.filter(|_| gives_name);
                let widget = self.nodes.borrow_mut().get_mut(&node).map(|entry| {
                    entry.named_by = label;
                    entry.widget.clone()
                });
                if let Some(widget) = widget.filter(|_| label.is_none()) {
                    controls::relate(&widget, None);
                }
                self.name(node, PropertyId::AccessibleLabel);
            }
            Op::SetClickable { node, is_clickable } => {
                if let Some(column) = self.widget(node).and_downcast::<Column>() {
                    column.set_clickable(is_clickable);
                }
            }
        }
    }

    /// The controls of a Table and of a TableColumn in it, if they are such.
    fn in_table(&self, parent: NodeId, child: NodeId) -> Option<(Table, Column)> {
        let table = self.widget(parent).and_downcast::<Table>();
        table.zip(self.widget(child).and_downcast::<Column>())
    }

    /// The control of a node, if it is Tabs.
    pub fn tabs(&self, node: NodeId) -> Option<Tabs> {
        self.widget(node).and_downcast::<Tabs>()
    }

    /// The control that a Tab is in.
    fn tabs_around(&self, tab: NodeId) -> Option<Tabs> {
        let parent = self.nodes.borrow().get(&tab)?.parent;
        self.tabs(parent?)
    }

    /// The Tab whose page is shown by Tabs.
    fn page_of(&self, node: NodeId) -> Option<NodeId> {
        let page = self.tabs(node)?.page()?;
        let nodes = self.nodes.borrow();
        let mut tabs = nodes.get(&node)?.children.iter().copied();
        tabs.find(|tab| nodes.get(tab).is_some_and(|tab| tab.widget == page))
    }

    /// Writes what the tab of a Tab shows and says.
    fn dress_tab(&self, tab: NodeId) {
        let dress = {
            let nodes = self.nodes.borrow();
            nodes.get(&tab).map(|entry| {
                let text = entry.text.clone().unwrap_or_default();
                let names = (entry.label.clone(), entry.description.clone());
                (entry.widget.clone(), text, names)
            })
        };
        if let (Some(tabs), Some((page, text, (label, description)))) =
            (self.tabs_around(tab), dress)
        {
            tabs.dress(&page, &text, &label, &description);
        }
    }

    /// What holds the rows of a node, if it is a List.
    fn rows_of(&self, node: NodeId) -> Option<Rows> {
        self.widget(node).as_ref().and_then(list::rows_of)
    }

    /// What is on the screen of a node: of a TableColumn its header, and of any other
    /// its control.
    fn shown_widget(&self, node: NodeId) -> Option<gtk4::Widget> {
        let widget = self.widget(node)?;
        match widget.downcast_ref::<Column>() {
            Some(column) => column.header(),
            None => Some(widget),
        }
    }

    fn create(self: &Rc<Self>, node: NodeId, kind: WidgetKind) {
        let prepared = self.prepared.borrow_mut().remove(&node);
        let embedded = self.embedded_content(node);
        let (widget, host, message) = match (prepared, embedded) {
            (Some(host), _) => (host.upcast(), None, None),
            (None, Some(content)) => (content.clone().upcast(), Some(content), None),
            (None, None) => controls::create(Rc::downgrade(self), node, kind),
        };
        if matches!(kind, WidgetKind::Slider | WidgetKind::Table) {
            self.listen_before(node, &widget);
        }
        if let Some(window) = widget.downcast_ref::<gtk4::Window>() {
            let id = self.id;
            window.connect_realize(move |window| {
                if let Some(shared) = find(id) {
                    shared.follow(node, window);
                }
            });
            window.connect_focus_widget_notify(move |window| {
                if let Some(shared) = find(id) {
                    shared.follow_bar_focus(node, window);
                    shared.show_focus(window);
                }
            });
            let application = self.application.borrow().clone();
            window.set_application(application.and_then(|a| a.upgrade()).as_ref());
        }
        match kind {
            WidgetKind::Menu | WidgetKind::MenuItem => self.create_entry(node, kind),
            WidgetKind::OpenDialog | WidgetKind::SaveDialog => {
                let mut dialogs = self.file_dialogs.borrow_mut();
                dialogs.insert(node, FileDialog::default());
            }
            WidgetKind::TextInput | WidgetKind::TextArea | WidgetKind::NativeHost => {
                self.listen_before_menus(node, kind, &widget);
            }
            _ => {}
        }
        let entry = Node {
            kind,
            known: controls::content(&widget),
            widget,
            message,
            host,
            parent: None,
            children: Vec::new(),
            frame: Rect::default(),
            has_frame: false,
            is_visible: true,
            min_size: Size::default(),
            padding: [0.0; 4],
            axis: ScrollAxis::Vertical,
            label: String::new(),
            description: String::new(),
            named_by: None,
            text: None,
            known_rows: Arc::default(),
            known_page: None,
            reported: None,
            drawing: kind.has_own_window().then(Drawing::default),
        };
        self.nodes.borrow_mut().insert(node, entry);
    }

    /// The file of an Image is decoded, or cannot be.
    pub fn picture_arrived(&self, node: NodeId) {
        self.forget_decoded();
        let Some(view) = self.widget(node).and_downcast::<ImageView>() else {
            return;
        };
        if view.is_broken() {
            // It has had the size that the header says.
            self.sink.invalidate_measurement(node);
        }
        view.queue_draw();
        if let Some(window) = self.top(node) {
            self.outdate(window);
        }
        self.draw_if_wanted(node);
    }

    /// Whether an Image still waits for its picture, which may be another one than
    /// that which has just arrived.
    pub fn is_decoding(&self, node: NodeId) -> bool {
        let view = self.widget(node).and_downcast::<ImageView>();
        view.is_some_and(|view| view.is_decoding())
    }

    fn forget_decoded(&self) {
        let mut decoding = self.decoding.borrow_mut();
        decoding.retain(|node| self.is_decoding(*node));
    }

    fn set(self: &Rc<Self>, node: NodeId, property: PropertyId, value: &Value) {
        if let Value::Bytes(file) = value {
            if let Some(view) = self.widget(node).and_downcast::<ImageView>() {
                image::set_file(self, node, &view, file);
                self.forget_decoded();
                if view.is_decoding() {
                    self.decoding.borrow_mut().insert(node);
                }
            }
            return;
        }
        let (widget, kind) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&node) else {
                return;
            };
            match (property, value) {
                (PropertyId::Text, _) => entry.text = Some(controls::text(value)),
                (PropertyId::Visible, _) => entry.is_visible = *value == Value::Bool(true),
                (PropertyId::Padding, Value::Insets(p)) => {
                    entry.padding = [p.top(), p.right(), p.bottom(), p.left()];
                }
                (PropertyId::Axis, Value::Enum(EnumValue::ScrollAxis(axis))) => {
                    entry.axis = *axis;
                }
                (PropertyId::AccessibleLabel, _) => entry.label = controls::text(value),
                (PropertyId::AccessibleDescription, _) => {
                    entry.description = controls::text(value);
                }
                // As the control will have it, set before its signal fires.
                (PropertyId::Value, _) => {
                    entry.known = Some(Value::String(controls::text(value)));
                }
                (PropertyId::Checked | PropertyId::Number, _) => {
                    entry.known = Some(value.clone());
                }
                _ => {}
            }
            (entry.widget.clone(), entry.kind)
        };
        if self.set_entry(node, property, value) {
            return;
        }
        if kind == WidgetKind::Tab {
            // Its text and its names are those of its tab.
            if matches!(property, PropertyId::Visible | PropertyId::Enabled) {
                let write = || self.write(node, &widget, property, value);
                match self.tabs_around(node) {
                    Some(tabs) => tabs.change(write),
                    None => write(),
                }
            }
            self.dress_tab(node);
            return;
        }
        // Shown by `follow_dialogs`.
        if kind.is_owned() && property == PropertyId::Visible {
            return;
        }
        if self.set_file_dialog(node, property, value) {
            return;
        }
        if kind == WidgetKind::Message {
            self.set_message(node, property, value);
            return;
        }
        // A window is shown with its first frame, not before.
        let waits_for_frame = kind == WidgetKind::Window
            && property == PropertyId::Visible
            && *value == Value::Bool(true);
        if waits_for_frame {
            if self.nodes.borrow().get(&node).is_some_and(|e| e.has_frame) {
                widget.set_visible(true);
            }
        } else {
            self.write(node, &widget, property, value);
        }
        // Nothing else shows the title of an embedded Window.
        if property == PropertyId::Title
            && self.embedded_content(node).is_some()
            && let Some(entry) = self.nodes.borrow_mut().get_mut(&node)
        {
            entry.text = Some(controls::text(value));
        }
        // A new text renames a button again.
        let renames = matches!(
            property,
            PropertyId::Text
                | PropertyId::Title
                | PropertyId::AccessibleLabel
                | PropertyId::AccessibleDescription
        );
        if renames {
            self.name(node, property);
        }
    }

    /// Tells assistive technology what a control is called and described with, after a
    /// change of this property.
    fn name(&self, node: NodeId, property: PropertyId) {
        let names = {
            let nodes = self.nodes.borrow();
            nodes.get(&node).and_then(|entry| {
                let is_named = !entry.label.is_empty() || !entry.description.is_empty();
                let is_embedded =
                    entry.kind == WidgetKind::Window && !entry.widget.is::<gtk4::Window>();
                let changes = match property {
                    PropertyId::Text => is_named,
                    PropertyId::Title => is_embedded,
                    _ => true,
                };
                let title = entry.text.clone().filter(|_| is_embedded);
                let label = Some(entry.label.clone()).filter(|label| !label.is_empty());
                let label = label.or(title).unwrap_or_default();
                let by = entry.named_by.and_then(|label| nodes.get(&label));
                let by = by.map(|label| label.widget.clone());
                let names = (label, entry.description.clone(), entry.text.clone(), by);
                changes.then(|| (entry.widget.clone(), names))
            })
        };
        if let Some((widget, (label, description, text, by))) = names {
            controls::describe(&widget, &label, &description, text.as_deref());
            if by.is_some() {
                controls::relate(&widget, by.as_ref());
            }
        }
    }

    /// Writes a property into a Message and names it again, as GTK gives a
    /// window a new name with a new title.
    fn set_message(&self, node: NodeId, property: PropertyId, value: &Value) {
        let found = {
            let nodes = self.nodes.borrow();
            nodes.get(&node).and_then(|entry| {
                let names = (entry.label.clone(), entry.description.clone());
                entry.message.clone().map(|message| (message, names))
            })
        };
        if let Some((message, (label, description))) = found {
            message.set(property, value);
            message.name(&label, &description);
        }
    }

    /// Writes a property into a control. What the control says of its own
    /// value while the value is written is an echo. Everything else, also
    /// what an input method commits because the control is hidden or disabled,
    /// is input of the user.
    fn write(&self, node: NodeId, widget: &gtk4::Widget, property: PropertyId, value: &Value) {
        controls::end_composition(widget, property, value);
        let caret = controls::caret_after(widget, property, value);
        let writing = self.writing.get();
        if matches!(property, PropertyId::Value | PropertyId::Checked) {
            self.writing.set(Some(node));
        }
        controls::set(widget, property, value);
        self.writing.set(writing);
        // Not part of the echo: an input method may commit when the caret is
        // moved.
        if let Some(caret) = caret {
            controls::move_caret(widget, caret);
        }
    }

    /// Takes a node away from its parent and keeps its control.
    fn unlink(&self, child: NodeId) {
        let (widget, parent) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&child) else {
                return;
            };
            let Some(parent) = entry.parent.take() else {
                return;
            };
            let widget = entry.widget.clone();
            if let Some(entry) = nodes.get_mut(&parent) {
                entry.children.retain(|sibling| *sibling != child);
            }
            (widget, parent)
        };
        if let Some((table, column)) = self.in_table(parent, child) {
            table.remove(&column);
        }
        if let Some(tabs) = self.tabs(parent) {
            tabs.remove(&widget);
        }
        list::take_out(&widget);
        match self.rows_of(parent) {
            // Its other rows keep their frames, and there may be many.
            Some(rows) => rows.queue_allocate(),
            None => self.reallocate(parent),
        }
    }

    fn set_frame(&self, node: NodeId, frame: Rect) {
        let (parent, window, is_first) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(entry) = nodes.get_mut(&node) else {
                return;
            };
            entry.frame = frame;
            let is_first = !entry.has_frame;
            entry.has_frame = true;
            let window = entry.widget.downcast_ref::<gtk4::Window>().cloned();
            if entry.kind.is_window() {
                // Whatever GTK makes of the request is reported, even if it
                // is the size it had.
                entry.reported = None;
            }
            (entry.parent, window, is_first)
        };
        if self.embedded_content(node).is_some() {
            if is_first {
                self.widget(node).inspect(|widget| widget.set_visible(true));
            }
            // GTK gives it the size it has once more, or another one, and it is told.
            self.ask_again(node);
        } else if let Some(window) = window {
            // Its first size depends on the bar.
            self.sync_menus();
            self.size_window(&window, node, frame, is_first);
        } else if let Some(parent) = parent {
            if let Some(host) = self.host(parent) {
                let is_view = self
                    .widget(parent)
                    .is_some_and(|w| w.is::<gtk4::ScrolledWindow>());
                if is_view {
                    // How far GTK can scroll follows from this size. Also while a
                    // window is being allocated, as this is part of it that is not
                    // allocated yet.
                    host.queue_resize();
                } else {
                    host.queue_allocate();
                }
            }
            if let Some(rows) = self.rows_of(parent) {
                rows.queue_allocate();
            }
            if let Some(rows) = self.rows_of(node) {
                let bottom = self.view(node).map_or(0.0, |(_, insets)| insets.bottom());
                rows.set_page(frame.height - bottom);
            }
            // Rounding depends on the position, so a move alone reaches down.
            self.reallocate(node);
        }
    }

    /// Asks GTK for the size of a window's content area.
    fn size_window(&self, window: &gtk4::Window, node: NodeId, frame: Rect, is_first: bool) {
        let Some(content) = self.host(node) else {
            return;
        };
        let mut size = (
            round(frame.width).min(MAX_SIZE),
            round(frame.height).min(MAX_SIZE),
        );
        if self.has_bar(node) {
            // GTK makes no window narrower than its bar.
            let least = window.measure(gtk4::Orientation::Horizontal, -1).0;
            size.0 = size.0.max(least - around_width(window, &content));
        }
        // Without a layout there is no difference to take the decoration from.
        if is_first || !is_laid_out(window, &content) {
            // The natural size of the window then is the frame, plus the
            // title bar if GTK draws one.
            self.ask(node, window, size, (-1, -1));
            content.queue_resize();
        } else {
            let width = size.0 + around_width(window, &content);
            // GTK takes no width below the minimum for a question.
            let least = window.measure(gtk4::Orientation::Horizontal, -1).0;
            let height = size.1 + around_height(window, &content, width.max(least));
            self.ask(node, window, size, (width, height));
            content.queue_allocate();
        }
        // A window that the application keeps invisible gets no frame. A
        // Dialog is shown once its owner is, see `follow_dialogs`.
        if is_first && self.kind(node) == Some(WidgetKind::Window) {
            window.present();
        }
    }

    /// The bar of a window has come, gone or changed: asks GTK for a window whose content
    /// area has the size `size` as before, or is to get it.
    pub fn keep_size(&self, node: NodeId, window: &gtk4::Window, size: (i32, i32)) {
        let has_frame = self.nodes.borrow().get(&node).is_some_and(|e| e.has_frame);
        // Another size of one that fills the screen would only show later.
        if !has_frame || window.is_maximized() || window.is_fullscreen() {
            return;
        }
        let frame = Rect {
            x: 0.0,
            y: 0.0,
            width: size.0.into(),
            height: size.1.into(),
        };
        self.size_window(window, node, frame, false);
    }

    /// Does what a user does who drags the border of a window: asks GTK for
    /// another size of the content area, not below what the window needs. What
    /// GTK gives it is reported like any size; the core is asked for nothing,
    /// and the properties stay as they are.
    fn drag_border(
        &self,
        window: &gtk4::Window,
        node: NodeId,
        width: Option<f64>,
        height: Option<f64>,
    ) {
        // Such a window has no border to drag. A size asked for now would
        // only show once the user has restored it.
        if window.is_maximized() || window.is_fullscreen() {
            return;
        }
        let (Some(content), Some(current)) = (self.host(node), self.coming_size(node)) else {
            return;
        };
        let wanted = |length: Option<f64>, current| {
            length.map_or(current, |length| round(length).clamp(1, MAX_SIZE))
        };
        let (width, height) = (wanted(width, current.0), wanted(height, current.1));
        let around_width = around_width(window, &content);
        // GTK would give a window that is asked to be smaller than its minimum
        // that minimum. Asking for it at once leaves nothing to wait for. The
        // width first, as GTK warns of a height asked for a narrower one.
        let least_width = window.measure(gtk4::Orientation::Horizontal, -1).0;
        let width = (width + around_width).max(least_width);
        let least_height = window.measure(gtk4::Orientation::Vertical, width).0;
        let around_height = around_height(window, &content, width);
        let height = (height + around_height).max(least_height);
        let size = (width - around_width, height - around_height);
        self.ask(node, window, size, (width, height));
        content.queue_allocate();
    }

    fn observed(&self, node: NodeId) -> Option<Observed> {
        let widget = self.shown_widget(node)?;
        let (kind, host, parent, padding, children) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node)?;
            let parent = entry.parent.and_then(|parent| nodes.get(&parent));
            let children = entry.children.iter().filter_map(|child| nodes.get(child));
            let children = children.filter(|child| child.kind != WidgetKind::Menu);
            let children = children.map(|child| child.widget.clone());
            (
                entry.kind,
                entry.host.clone(),
                parent.and_then(|parent| match &parent.host {
                    Some(host) => Some(host.clone().upcast()),
                    None if matches!(parent.kind, WidgetKind::Table | WidgetKind::Tabs) => {
                        Some(parent.widget.clone())
                    }
                    None => list::rows_of(&parent.widget).map(|rows| rows.upcast()),
                }),
                entry.padding,
                children.collect::<Vec<_>>(),
            )
        };
        if !widget.is_mapped() {
            return None;
        }
        let window = widget.root()?.downcast::<gtk4::Window>().ok()?;
        let content = self.content_area(self.top(node)?)?;
        // Not what is still to be taken out of a NativeHost.
        let rows = list::rows_of(&widget);
        let tabs = widget.downcast_ref::<Tabs>();
        let focusable = match (widget.downcast_ref::<Host>(), &rows) {
            (Some(host), _) => host.shown(),
            _ if tabs.is_some() => tabs.map(|tabs| tabs.notebook().clone().upcast()),
            (None, Some(rows)) => Some(rows.clone().upcast()),
            (None, None) => Some(widget.clone()),
        };
        // What is in a row or a page has the focus itself, and so has what is in a container. A
        // ScrollView takes it only if nothing in it does.
        let is_in = |focus: &gtk4::Widget, widget: &gtk4::Widget| {
            let holds_nodes = rows.is_some() || host.is_some() || tabs.is_some();
            focus == widget || (!holds_nodes && focus.is_ancestor(widget))
        };
        let takes_it = host.is_none() || kind == WidgetKind::ScrollView;
        // The keyboard does not reach what is behind a Dialog, though its
        // window keeps the focus inside it.
        let is_covered = self
            .top(node)
            .is_some_and(|top| self.is_covered(top) || self.front_elsewhere(top).is_some());
        let focused = !kind.has_own_window()
            && !is_covered
            && takes_it
            && self
                .top(node)
                .and_then(|top| self.focus_of_content(top, &window))
                .zip(focusable)
                .is_some_and(|(focus, widget)| is_in(&focus, &widget));
        if kind == WidgetKind::Message {
            let frame = Rect {
                x: 0.0,
                y: 0.0,
                width: content.width().into(),
                height: content.height().into(),
            };
            return Some(Observed {
                frame,
                window_frame: frame,
                content_size: Size {
                    width: frame.width,
                    height: frame.height,
                },
                focused,
            });
        }
        if kind.is_window() {
            let frame = Rect {
                x: 0.0,
                y: 0.0,
                width: content.width().into(),
                height: content.height().into(),
            };
            let children = self.extent(&children, &content, padding);
            return Some(Observed {
                frame,
                window_frame: frame,
                content_size: children,
                focused,
            });
        }
        let parent: gtk4::Widget = parent?;
        let mut frame = bounds(&widget, &parent)?;
        let mut window_frame = bounds(&widget, &content)?;
        if let Some(rows) = parent.downcast_ref::<Rows>() {
            // Its place among all rows, and not in the view.
            frame.y += rows.first_pixel() + rows.displacement(&widget);
        }
        window_frame.y += self.displacement(node);
        if let Some(tabs) = parent.downcast_ref::<Tabs>() {
            // GTK makes the pages no smaller than the row of tabs, and the control cuts off
            // what sticks out.
            let insets = tabs.insets();
            let room = |size: i32, start: f64, end: f64| (f64::from(size) - start - end).max(0.0);
            frame.width = frame.width.min(room(tabs.width(), frame.x, insets.right()));
            frame.height = frame
                .height
                .min(room(tabs.height(), frame.y, insets.bottom()));
            (window_frame.width, window_frame.height) = (frame.width, frame.height);
        }
        let content_size = match &host {
            // Scrolls its content on the axis.
            Some(host) if kind == WidgetKind::ScrollView => {
                let (axis, insets) = self.view(node)?;
                let size = self.extent(&children, host.upcast_ref(), [0.0; 4]);
                match axis {
                    ScrollAxis::Vertical => Size {
                        width: size.width + insets.right(),
                        height: frame.height,
                    },
                    ScrollAxis::Horizontal => Size {
                        width: frame.width,
                        height: size.height + insets.bottom(),
                    },
                }
            }
            Some(_) => self.extent(&children, &widget, padding),
            // Scrolls its content, or has pages that cut theirs off.
            None if matches!(
                kind,
                WidgetKind::TextInput
                    | WidgetKind::TextArea
                    | WidgetKind::Table
                    | WidgetKind::List
                    | WidgetKind::Tabs
            ) =>
            {
                Size {
                    width: frame.width,
                    height: frame.height,
                }
            }
            None => controls::content_size(&widget, frame.width),
        };
        Some(Observed {
            frame,
            window_frame,
            content_size,
            focused,
        })
    }

    /// By how much a node is shown elsewhere than it is, as it is in a row of a List that
    /// is far from the view.
    fn displacement(&self, node: NodeId) -> f64 {
        let nodes = self.nodes.borrow();
        let parent = |entry: &&Node| entry.parent.and_then(|parent| nodes.get(&parent));
        let path = std::iter::successors(nodes.get(&node), parent);
        let pairs = path.filter_map(|entry| Some((entry, parent(&entry)?)));
        let in_rows = pairs.filter_map(|(entry, parent)| {
            let rows = list::rows_of(&parent.widget)?;
            Some(rows.displacement(&entry.widget))
        });
        in_rows.sum()
    }

    /// The size that shows all children of a container, with its padding.
    fn extent(&self, children: &[gtk4::Widget], host: &gtk4::Widget, padding: [f64; 4]) -> Size {
        let [top, right, bottom, left] = padding;
        let mut size = Size {
            width: left + right,
            height: top + bottom,
        };
        let shown = children.iter().filter(|child| child.is_visible());
        for frame in shown.filter_map(|child| bounds(child, host)) {
            size.width = size.width.max(frame.x + frame.width + right);
            size.height = size.height.max(frame.y + frame.height + bottom);
        }
        size
    }

    /// The axis of a ScrollView or a List and the room of its bar.
    fn view(&self, node: NodeId) -> Option<(ScrollAxis, Insets)> {
        let (axis, widget) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node)?;
            (entry.axis, entry.widget.clone())
        };
        let view = widget.downcast_ref::<gtk4::ScrolledWindow>()?;
        Some((axis, controls::insets(view, axis)))
    }

    /// Scrolls the ScrollViews around a node until it is in view, or with `part`
    /// this rectangle in it. By the frames, as GTK may not have allocated them yet.
    /// It then takes the positions over.
    pub fn scroll_to(&self, node: NodeId, part: Option<Rect>) {
        let above: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            std::iter::successors(parent(&node), parent).collect()
        };
        let mut views = Vec::new();
        let around = above.iter().copied().filter_map(|node| {
            let frame = self.nodes.borrow().get(&node)?.frame;
            let view = self.view(node).and_then(|(axis, insets)| {
                let widget = self.widget(node).and_downcast::<gtk4::ScrolledWindow>()?;
                let adjustment = controls::adjustment(&widget, axis);
                let position = adjustment.value();
                let (page, inset) = match axis {
                    ScrollAxis::Vertical => (frame.height, insets.bottom()),
                    ScrollAxis::Horizontal => (frame.width, insets.right()),
                };
                views.push((node, adjustment, page - inset));
                Some(View {
                    axis,
                    position,
                    insets,
                })
            });
            Some(Around { frame, view })
        });
        let mut around: Vec<Around> = around.collect();
        let Some(mut frame) = self.nodes.borrow().get(&node).map(|entry| entry.frame) else {
            return;
        };
        if let Some(part) = part {
            frame = Rect {
                x: frame.x + part.x,
                y: frame.y + part.y,
                ..part
            };
        }
        let mut pairs = above.windows(2);
        if let Some(row) = pairs.position(|pair| self.rows_of(pair[1]).is_some()) {
            cut_to_row(&mut frame, &mut around, row);
        }
        let positions = positions_to_show(frame, around);
        for ((view, adjustment, page), position) in views.into_iter().zip(positions) {
            if position == adjustment.value() {
                continue;
            }
            let end = match self.rows_of(view) {
                Some(rows) => rows.end(),
                None => self.end_of_content(view).into(),
            };
            let end = end.max(page);
            // GTK limits a position by the content that it knows.
            adjustment.set_upper(end.max(adjustment.upper()));
            adjustment.set_page_size(page.max(0.0));
            adjustment.set_value(position.min(end - page).max(0.0));
        }
    }

    /// What a window has for its nodes, without a menu bar above it.
    pub fn content_area(&self, window: NodeId) -> Option<gtk4::Widget> {
        let content = self.host(window).map(|host| host.upcast());
        // A Message has no container.
        content.or_else(|| self.gtk_window(window)?.child())
    }

    /// The focus of a window has moved, and nobody but the user has done that:
    /// scrolls to what has it.
    pub fn show_focus(&self, window: &gtk4::Window) {
        if self.busy.get() > 0 {
            return;
        }
        let Some(focus) = gtk4::prelude::GtkWindowExt::focus(window) else {
            return;
        };
        if self.is_in_context_menu(&focus) {
            return;
        }
        let above = std::iter::successors(Some(focus.clone()), WidgetExt::parent);
        let found = {
            let nodes = self.nodes.borrow();
            let mut above = above.filter_map(|widget| {
                let mut nodes = nodes.iter();
                nodes
                    .find(|(_, entry)| entry.widget == widget)
                    .map(|(node, entry)| (*node, entry.kind))
            });
            above.next()
        };
        let Some((node, kind)) = found else {
            return;
        };
        let part = match kind {
            // It may be larger than the view.
            WidgetKind::NativeHost | WidgetKind::RadioGroup => {
                self.widget(node).and_then(|outer| bounds(&focus, &outer))
            }
            // Its tabs have it, and the page may be larger than the view.
            WidgetKind::Tabs => self.tabs(node).and_then(|tabs| {
                let row = tabs.row_bounds()?;
                Some(Rect {
                    x: row.x().into(),
                    y: row.y().into(),
                    width: row.width().into(),
                    height: row.height().into(),
                })
            }),
            // Has it itself if nothing in it takes it.
            WidgetKind::ScrollView => return,
            // In its menu bar.
            WidgetKind::Window => return,
            // As it is once GTK has scrolled to the row, which it does after this.
            WidgetKind::Table => self.widget(node).and_then(|table| {
                let part = table.downcast_ref::<Table>()?.focused_part(&focus);
                part.map(|(y, height)| Rect {
                    x: 0.0,
                    y,
                    width: table.width().into(),
                    height,
                })
            }),
            _ => None,
        };
        self.scroll_to(node, part);
    }

    fn act(&self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        let widget = self.widget(node).ok_or(ActionError::StaleNode(node))?;
        if let Some(top) = self.top(node) {
            let scrolls = matches!(action, Action::ScrollTo | Action::ScrollToRow(_));
            self.check_place(top, scrolls)?;
        }
        let button = widget.downcast_ref::<gtk4::Button>();
        let check = widget.downcast_ref::<gtk4::CheckButton>();
        let entry = widget.downcast_ref::<gtk4::Entry>();
        let area = widget.downcast_ref::<TextArea>();
        let switch = widget.downcast_ref::<Toggle>().map(Toggle::switch);
        let select = widget.downcast_ref::<Select>();
        let group = widget.downcast_ref::<RadioGroup>();
        let slider = widget.downcast_ref::<Slider>();
        let window = widget.downcast_ref::<gtk4::Window>();
        let table = widget.downcast_ref::<Table>();
        let column = widget.downcast_ref::<Column>();
        let rows = list::rows_of(&widget);
        let tabs = widget.downcast_ref::<Tabs>();
        match action {
            // The core has refused one that is not there or is disabled.
            &Action::ShowPage(page) if tabs.is_some() => {
                if let Some((tabs, page)) = tabs.zip(self.widget(page)) {
                    tabs.choose(&page);
                    self.follow_page();
                }
            }
            Action::Focus if tabs.is_some() => {
                if !tabs.is_some_and(Tabs::has_pages) {
                    return Err(ActionError::Failed("the Tabs have no page".into()));
                }
                if !tabs.is_some_and(|tabs| tabs.notebook().grab_focus()) {
                    return Err(ActionError::Failed("GTK did not give it the focus".into()));
                }
            }
            Action::Click if self.kind(node) == Some(WidgetKind::MenuItem) => {
                self.choose(node)?;
            }
            &Action::Answer(answer) => {
                let message = {
                    let nodes = self.nodes.borrow();
                    nodes.get(&node).and_then(|entry| entry.message.clone())
                };
                let message = message.ok_or(ActionError::Unsupported)?;
                let button = message.button(answer);
                if !button.is_mapped() {
                    return Err(ActionError::Failed("the button is not shown".into()));
                }
                button.emit_clicked();
            }
            Action::SetValue(value) if slider.is_some() => {
                let allowed = PropertyId::Number.check(value);
                allowed.map_err(|error| ActionError::Failed(error.to_string()))?;
                if let (Some(slider), &Value::F64(number)) = (slider, value) {
                    slider.choose(number).map_err(ActionError::Failed)?;
                }
            }
            Action::Click if button.is_some() => {
                button
                    .into_iter()
                    .for_each(gtk4::prelude::ButtonExt::emit_clicked);
            }
            Action::Click | Action::Toggle if check.is_some() => {
                if !widget.activate() {
                    return Err(ActionError::Failed("GTK did not activate it".into()));
                }
            }
            // Not `activate`, which a switch carries out only once it has
            // moved.
            Action::Click | Action::Toggle if switch.is_some() => {
                switch
                    .into_iter()
                    .for_each(|switch| switch.set_active(!switch.is_active()));
            }
            Action::SetValue(value) if entry.is_some() || area.is_some() => {
                let allowed = PropertyId::Value.check(value);
                allowed.map_err(|error| ActionError::Failed(error.to_string()))?;
                // Replacing fires the signal for the removal as well; report
                // the end result only, once.
                self.write(node, &widget, PropertyId::Value, value);
                self.signal(node, Signal::Change);
            }
            // The core has refused what is none of the options.
            Action::SetValue(Value::String(value)) if select.is_some() => {
                select.into_iter().for_each(|select| select.choose(value));
            }
            Action::SetValue(Value::String(value)) if group.is_some() => {
                group.into_iter().for_each(|group| group.choose(value));
            }
            Action::SelectRows(rows) if table.is_some() => {
                table
                    .into_iter()
                    .for_each(|table| table.choose(Arc::clone(rows)));
            }
            &Action::ScrollToRow(row) if rows.is_some() => {
                rows.iter().for_each(|rows| rows.scroll_to(row));
            }
            Action::Focus if rows.is_some() => {
                if !rows.is_some_and(|rows| rows.grab_focus()) {
                    return Err(ActionError::Failed("GTK did not give it the focus".into()));
                }
            }
            &Action::ScrollToRow(row) if table.is_some() => {
                table.into_iter().for_each(|table| table.scroll_to(row));
            }
            Action::Submit if table.is_some() => self.signal(node, Signal::Enter),
            Action::Click if column.is_some() => {
                let table = {
                    let nodes = self.nodes.borrow();
                    let parent = nodes.get(&node).and_then(|entry| entry.parent);
                    let parent = parent.and_then(|parent| nodes.get(&parent));
                    parent.and_then(|parent| parent.widget.clone().downcast::<Table>().ok())
                };
                if let Some((table, column)) = table.zip(column) {
                    table.click(column);
                }
            }
            Action::Submit if entry.is_some() => {
                entry.into_iter().for_each(|entry| {
                    entry.emit_activate();
                });
            }
            Action::Focus if widget.is::<Host>() => {
                if let Some(host) = widget.downcast_ref::<Host>() {
                    self.focus_host(node, host, false)?;
                }
            }
            Action::Focus if table.is_some() => {
                if !table.is_some_and(Table::take_focus) {
                    return Err(ActionError::Failed("GTK did not give it the focus".into()));
                }
            }
            Action::Focus if group.is_some() => {
                if !group.is_some_and(RadioGroup::has_options) {
                    return Err(ActionError::Failed("the RadioGroup has no options".into()));
                }
                if !group.is_some_and(RadioGroup::take_focus) {
                    return Err(ActionError::Failed("GTK did not give it the focus".into()));
                }
                // GTK tells of no change where the option had the focus already,
                // as after the window has come up, maybe out of view.
                if let Some(window) = widget.root().and_downcast::<gtk4::Window>() {
                    self.show_focus(&window);
                }
            }
            Action::Focus
                if button.is_some()
                    || check.is_some()
                    || entry.is_some()
                    || area.is_some()
                    || switch.is_some()
                    || select.is_some()
                    || slider.is_some() =>
            {
                let inner = switch.map(|switch| switch.upcast_ref());
                let inner = inner.or(select.map(|select| select.drop_down().upcast_ref()));
                let inner = inner.or(area.map(|area| area.view().upcast_ref()));
                let control: &gtk4::Widget = inner.unwrap_or(&widget);
                if !control.grab_focus() {
                    return Err(ActionError::Failed("GTK did not give it the focus".into()));
                }
            }
            Action::ScrollTo => self.scroll_to(node, None),
            Action::Close if window.is_some() => {
                window.into_iter().for_each(GtkWindowExt::close);
            }
            &Action::Resize { width, height } if window.is_some() => {
                window
                    .into_iter()
                    .for_each(|window| self.drag_border(window, node, width, height));
            }
            _ => return Err(ActionError::Unsupported),
        }
        Ok(())
    }

    /// What the ScrollViews around a node leave of its `bounds` in the window.
    fn part_in_view(
        &self,
        node: NodeId,
        bounds: graphene::Rect,
        content: &Container,
    ) -> graphene::Rect {
        let views: Vec<gtk4::ScrolledWindow> = {
            let nodes = self.nodes.borrow();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            std::iter::successors(parent(&node), parent)
                .filter_map(|node| nodes.get(&node)?.widget.clone().downcast().ok())
                .collect()
        };
        let areas = views.iter().filter_map(|view| view.compute_bounds(content));
        areas.fold(bounds, |bounds, area| {
            let nothing = graphene::Rect::zero();
            bounds.intersection(&area).unwrap_or(nothing)
        })
    }

    fn picture(&self, node: NodeId) -> Result<Image, CaptureError> {
        let widget = self.widget(node).ok_or(CaptureError::StaleNode(node))?;
        let widget = self.shown_widget(node).unwrap_or(widget);
        let failed = |reason: &str| CaptureError::Failed(reason.into());
        if !widget.is_mapped() {
            return Err(failed("the node is not shown"));
        }
        let window = self.top(node).ok_or(CaptureError::StaleNode(node))?;
        // The part of the last picture of the window, because GTK drops that of
        // a widget as soon as it has to draw it again, if only for the cursor.
        let last = self.last_picture(window);
        let (picture, (width, height)) = last.ok_or(CaptureError::NotReady)?;
        let area = if node == window {
            graphene::Rect::new(0.0, 0.0, width as f32, height as f32)
        } else {
            let content = self.host(window).ok_or(CaptureError::NotReady)?;
            let bounds = widget.compute_bounds(&content);
            let bounds = bounds.ok_or(CaptureError::NotReady)?;
            self.part_in_view(node, bounds, &content).round_extents()
        };
        if area.width() < 1.0 || area.height() < 1.0 {
            return Err(failed("the node has no size"));
        }
        let renderer = widget.native().and_then(|native| native.renderer());
        let renderer = renderer.ok_or_else(|| failed("there is no renderer"))?;
        let texture = renderer.render_texture(&picture, Some(&area));
        Ok(Image {
            png: texture.save_to_png_bytes().to_vec(),
        })
    }
}

/// The node that an op changes, or that it moves.
fn node_of(op: &Op) -> NodeId {
    match *op {
        Op::Create { node, .. }
        | Op::Set { node, .. }
        | Op::Destroy { node }
        | Op::Open { node, .. }
        | Op::SetFrame { node, .. }
        | Op::SetMinSize { node, .. }
        | Op::SetRows { node, .. }
        | Op::SetListRows { node, .. }
        | Op::SetClickable { node, .. }
        | Op::SetContextMenu { node, .. }
        | Op::SetNamedBy { node, .. }
        | Op::ShowPage { node, .. } => node,
        Op::Insert { child, .. } | Op::Remove { child, .. } => child,
    }
}

/// How much wider a window is than its content area.
fn around_width(window: &gtk4::Window, content: &Container) -> i32 {
    if is_laid_out(window, content) {
        window.width() - content.width()
    } else {
        0
    }
}

/// How much higher a window of this width is than its content area: by its menu bar, and
/// a title bar if GTK draws one. The measures tell this also before GTK has laid it out.
fn around_height(window: &gtk4::Window, content: &Container, width: i32) -> i32 {
    let content_width = width - around_width(window, content);
    let natural = window.measure(gtk4::Orientation::Vertical, width).1;
    natural
        - content
            .measure(gtk4::Orientation::Vertical, content_width)
            .1
}

/// A widget that had the focus of a window, see `Shared::take_focus_from_removed`.
type Taken = (gtk4::Window, gtk4::Widget, Option<RadioGroup>);

/// Where GTK has put a widget, relative to another.
fn bounds(widget: &gtk4::Widget, to: &impl IsA<gtk4::Widget>) -> Option<Rect> {
    let bounds = widget.compute_bounds(to)?;
    Some(Rect {
        x: bounds.x().into(),
        y: bounds.y().into(),
        width: bounds.width().into(),
        height: bounds.height().into(),
    })
}

/// What it can do, and as the last what not every GTK lets it do.
const ALL: [Capability; 6] = [
    Capability::MultipleWindows,
    Capability::Screenshot,
    Capability::NativeHost,
    Capability::Menus,
    Capability::FileDialogs,
    Capability::HostInput,
];

impl Backend for GtkBackend {
    fn info(&self) -> BackendInfo {
        BackendInfo {
            name: NAME,
            capabilities: match self.0.has_host_input() {
                true => &ALL,
                false => ALL.split_last().map_or(&[], |(_, others)| others),
            },
            layout: LayoutMode::Core,
        }
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        let id = self.0.id;
        let is_asked = Arc::clone(&self.0.is_turn_asked);
        Box::new(move || {
            is_asked.store(true, Ordering::SeqCst);
            when_idle(move || run_turn(id));
        })
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        let shared = &self.0;
        shared.busy(|| {
            // First, as it gives the focus back, which may then be in what goes too.
            shared.close_menu_of_removed(ops);
            let had_focus = shared.take_focus_from_removed(ops);
            for op in ops {
                // It may take the node from one window to another.
                shared.outdate(node_of(op));
                shared.outdate_menus(node_of(op));
                shared.apply_op(op);
                shared.outdate(node_of(op));
                shared.outdate_menus(node_of(op));
            }
            shared.sync_menus();
            shared.follow_dialogs();
            for (window, focus, group) in had_focus {
                // Which option has it may be another one by now.
                let focus = match group {
                    Some(group) => group.focus_after_move(focus),
                    None => focus,
                };
                // It has only moved, unless it has left the window or the user
                // can no longer reach it.
                let is_in_it =
                    focus.root().and_downcast::<gtk4::Window>().as_ref() == Some(&window);
                if !is_in_it || !focus.is_sensitive() {
                    continue;
                }
                if focus.is_mapped() {
                    gtk4::prelude::GtkWindowExt::set_focus(&window, Some(&focus));
                } else if let Some(tabs) = tabs::hiding(&focus) {
                    // On a page that has moved, and is no longer the one that is shown.
                    tabs.notebook().grab_focus();
                }
            }
        });
        Ok(())
    }

    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        let shared = &self.0;
        shared.busy(|| {
            let widget = shared.widget(node);
            widget.map_or_else(Size::default, |widget| {
                let size = controls::measure(&widget, request);
                if let Some(host) = widget.downcast_ref::<Host>() {
                    host.set_measured();
                }
                size
            })
        })
    }

    fn insets(&self, node: NodeId) -> Insets {
        if let Some(tabs) = self.0.tabs(node) {
            return self.0.busy(|| tabs.insets());
        }
        let view = self.0.busy(|| self.0.view(node));
        view.map_or_else(Insets::default, |(_, insets)| insets)
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        self.0.busy(|| self.0.observed(node))
    }

    fn focused(&self, root: NodeId) -> Option<NodeId> {
        self.0.focused_in(root)
    }

    fn has_focus(&self, node: NodeId) -> bool {
        // Most nodes are not around it, and then nothing has to be measured.
        let is_around = self.0.shown_widget(node).is_some_and(|widget| {
            let window = widget.root().and_downcast::<gtk4::Window>();
            let focus = window
                .zip(self.0.top(node))
                .and_then(|(window, top)| self.0.focus_of_content(top, &window));
            focus.is_some_and(|focus| focus == widget || focus.is_ancestor(&widget))
        });
        is_around && self.observe(node).is_some_and(|observed| observed.focused)
    }

    fn decode_error(&self, node: NodeId) -> Option<ImageFileError> {
        let view = self.0.widget(node).and_downcast::<ImageView>();
        view.and_then(|view| view.file()?.decode_error())
    }

    fn is_current(&self, root: NodeId) -> bool {
        self.0.is_drawn(root)
    }

    fn request_drawing(&mut self, root: NodeId) {
        self.0.busy(|| self.0.want(root));
    }

    fn content_type(&self, node: NodeId) -> Option<String> {
        let content = self.0.content_host(node)?.content()?;
        Some(content.type_().name().to_owned())
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        // Not busy: what the control says now is what the user would say.
        self.0.flush();
        // What it presses was not clicked twice. No other action presses a
        // button, and the application's own `focus` and `scroll_into_view` come
        // this way too, which are not to end a double click.
        if matches!(action, Action::Click | Action::Answer(_)) {
            self.0.clicks.end();
        }
        // The last one counts. Another Dialog still gets its first focus.
        if matches!(action, Action::Focus) {
            let root = self.0.top(node);
            root.into_iter()
                .for_each(|root| self.0.forget_awaited_focus(root));
            let mut awaited = self.0.awaited_focus.borrow_mut();
            awaited.retain(|one| one.is_first);
        }
        self.0.act(node, action)?;
        if matches!(action, Action::Focus) {
            self.0.keep_given_focus();
        }
        self.0.outdate(node);
        Ok(())
    }

    fn input(&mut self, node: NodeId, request: InputRequest) {
        #[cfg(feature = "host-input")]
        self.0.begin_input(node, request);
        #[cfg(not(feature = "host-input"))]
        {
            let _ = node;
            let reason = "the backend is built without the feature `host-input`";
            request.answer(Err(ActionError::NotPossible(reason.into())));
        }
    }

    fn copy_text(&mut self, request: CopyRequest) {
        if let Err(error) = self.0.busy(|| clipboard::copy(&request)) {
            request.fail(error.to_string());
        }
    }

    fn paste_text(&mut self, request: PasteRequest) {
        self.0.busy(|| clipboard::paste(request));
    }

    fn capture(&mut self, node: NodeId) -> Result<Image, CaptureError> {
        self.0.busy(|| self.0.picture(node))
    }
}
