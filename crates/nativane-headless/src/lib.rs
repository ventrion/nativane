//! The reference backend of Nativane: controls in memory, fixed text metrics and
//! no platform. It shows how a backend behaves, and what it computes can be
//! calculated by hand.
//!
//! ```
//! use nativane_core::{PropertyId, WidgetKind};
//!
//! let (app, headless) = nativane_headless::application()?;
//! let window = app.create(WidgetKind::Window)?;
//! let label = app.create(WidgetKind::Label)?;
//! app.set(label, PropertyId::Text, "Hello")?;
//! app.append(window, label)?;
//! headless.run()?;
//! let frame = headless.control(window).map(|window| window.frame);
//! assert_eq!(frame.map(|frame| (frame.width, frame.height)), Some((40.0, 16.0)));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Metrics
//!
//! All sizes are in logical pixels.
//!
//! | What | Size |
//! |---|---|
//! | A character (a `char`, spaces included) | 8 wide |
//! | A line of text | 16 high |
//! | Label | its text; an empty text is one empty line, 0 x 16. With the `style` heading a character is 9 wide, and with title 12 in a line 24 high |
//! | Button | its text on one line, plus 8 left and right and 4 above and below: width + 16, height 24 |
//! | TextInput | 160 x 24, whatever its content and placeholder |
//! | TextArea | 160 x 72, four lines and what a TextInput has above and below its one, whatever its content |
//! | Checkbox | a 16 x 16 box; with a text, 8 of space and the text on one line: width + 24, height 16 |
//! | RadioGroup | each option like a Checkbox, one below the other with 4 between them: as wide as the widest and as high as all; none, 0 x 0 |
//! | Select | its longest option on one line, 8 of padding at each side and 16 for the arrow, 4 above and below |
//! | Toggle | a 32 x 16 switch; with a text, the text on one line and 8 of space before it: width + 40, height 16 |
//! | Slider | 160 x 16, whatever its numbers |
//! | ProgressBar | 160 x 8, whatever its numbers |
//! | Image | what the header of its file says; nothing is decoded |
//! | Table | a header 24 high and rows of 20 each. Ten of them and the header are its natural height, its visible columns its natural width, 120 for one without a `width`; it can be made as narrow as one likes |
//! | Separator | 1 x 1, the thickness of its line |
//! | Tabs | a row of tabs 30 high above the pages, and 2 around them at the other sides |
//! | List | 240 wide and as high as its rows, but no more than ten of them, which the core says; keeps 12 for its bar, at the right |
//! | ScrollView | keeps 12 for its bar, at the right, or at the bottom if it scrolls horizontally |
//! | NativeHost | that of the [`StandIn`] it was given with [`Headless::attach`]; empty 0 x 0 |
//!
//! A Label with `wrap` breaks its text after spaces so that no line is wider
//! than the width it is given; the spaces at a break count for neither line.
//! A word that is wider than that gets its own line and overflows. `\n` starts
//! a new line with and without `wrap`. The smallest width of a wrapping Label
//! is that of its longest word.
//!
//! # Behaviour
//!
//! A control holds its own state, as a platform's does: `perform` changes the
//! control and reports what happened as input, the way a user's action would.
//! A control also fires its change signal when `apply` changes it, which the
//! backend filters; see [`Headless::send_echoes`]. Visibility and enabled state
//! are inherited. A ScrollView is scrolled by the action `scroll_to` and by
//! [`Headless::scroll`], never past its content. The focus moves through the action `focus`
//! and [`Headless::press_tab`], and is lost when its control is destroyed or can no longer be
//! operated. A window cannot
//! be made smaller than the minimum size of its content.
//!
//! `apply` returns an error for an op that breaks rule 1 of the architecture
//! document or the documentation of [`Op`], such as one for an unknown node,
//! and does not carry out the rest of its batch. A backend for a platform need
//! not check this; it finds mistakes of the core in tests.
//!
//! The backend has the capability `multiple_windows`, but neither `screenshot`
//! nor `native_host`: a NativeHost can only be given a stand-in, for tests that
//! need something with a size and a type name in it. That takes the pointer and keys too, which
//! [`Headless::take_inputs`] tells. [`Headless::run`] runs the turns that were requested, and
//! [`Headless::run_until_finished`] is a loop for an application that is
//! operated from outside, through inspection for example.
//!
//! What `apply` changes is shown at once, unless
//! [`Headless::draw_later`] has turned the platform into one that draws in its
//! own time.

mod drawing;
#[cfg(feature = "fault")]
pub mod fault;
mod metrics;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Thread};
use std::time::Duration;

use nativane_core::{
    Action, ActionError, Application, Around, Backend, BackendError, BackendInfo, Capability,
    CaptureError, Children, CopyRequest, EnumValue, HostKey, Image, ImageFileError, InputEvent,
    InputRequest, InputSink, InputStep, Insets, Key, LayoutMode, ListRows, MAX_LENGTH,
    MeasureRequest, MenuRole, Modifiers, NodeId, Observed, Op, PasteRequest, PropertyId, Rect,
    Scale, ScrollAxis, Shortcut, Size, TableRows, TurnError, UsageError, Value, View, WidgetKind,
    column_widths, positions_to_show,
};

use drawing::Drawing;

pub(crate) type Properties = HashMap<PropertyId, Value>;

/// How many turns [`Headless::run`] runs before it gives up on an application
/// that keeps posting to itself.
const MAX_TURNS: usize = 100;

/// Makes an application with a headless backend.
pub fn application() -> Result<(Application, Headless), BackendError> {
    #[cfg(feature = "fault")]
    if let Some(fault) = fault::take() {
        return fault::application(fault);
    }
    let mut handle = None;
    let app = Application::new(|sink| {
        let (backend, headless) = HeadlessBackend::new(sink);
        handle = Some(headless);
        Ok(backend)
    })?;
    // `Application::new` has called the closure if it succeeded.
    let handle = handle.ok_or_else(|| BackendError::new("no backend was built"))?;
    Ok((app, handle))
}

/// The backend to give to [`Application::new`].
pub struct HeadlessBackend(Headless);

/// The handle to the headless platform: what the user of the application, or a
/// test, sees and does. Clones refer to the same platform.
#[derive(Clone)]
pub struct Headless(Rc<Platform>);

struct Platform {
    sink: InputSink,
    requested: Arc<AtomicBool>,
    /// The UI thread, which waits for turns in `run_until_finished`.
    thread: Thread,
    /// Not borrowed while the sink is called.
    controls: RefCell<HashMap<NodeId, Control>>,
    /// What is in the NativeHosts, also in those that have no control yet.
    contents: RefCell<HashMap<NodeId, StandIn>>,
    /// What the stand-ins have got of the pointer and of keys.
    inputs: RefCell<Vec<(NodeId, InputStep, Modifiers)>>,
    is_input_late: Cell<bool>,
    inputs_asked: RefCell<Vec<(NodeId, InputRequest)>>,
    focus: Cell<Option<NodeId>>,
    /// The TextInput or TextArea whose text is selected.
    selected: Cell<Option<NodeId>>,
    clipboard: RefCell<String>,
    /// Why the clipboard is refused, from [`Headless::refuse_clipboard`].
    clipboard_refused: RefCell<Option<String>>,
    /// From [`Headless::delay_clipboard`], with the questions that wait.
    is_clipboard_late: Cell<bool>,
    clipboard_asked: RefCell<Vec<PasteRequest>>,
    /// The Dialogs in the order in which they were opened.
    opened: RefCell<Vec<Opened>>,
    /// Set while `apply` changes controls, to tell its signals from the
    /// user's.
    applying: Cell<bool>,
    sends_echoes: Cell<bool>,
    /// From [`Headless::be_restless`].
    is_restless: Cell<bool>,
    /// `Some` after [`Headless::draw_later`].
    drawing: RefCell<Option<Drawing>>,
}

struct Control {
    kind: WidgetKind,
    parent: Option<NodeId>,
    /// What a Dialog was opened over.
    owner: Option<NodeId>,
    children: Vec<NodeId>,
    context_menu: Option<NodeId>,
    /// The node whose context menu it is.
    menu_of: Option<NodeId>,
    /// The Label that names it.
    named_by: Option<NodeId>,
    properties: Properties,
    frame: Rect,
    /// Whether a `SetFrame` has arrived.
    has_frame: bool,
    min_size: Size,
    /// How far a ScrollView or a Table is scrolled.
    scrolled: f64,
    /// Of a Table.
    rows: TableRows,
    /// What a List shows.
    list: ListRows,
    /// The rows in view that the core was told last.
    reported: Range<usize>,
    /// Whether the header of a TableColumn reacts.
    is_clickable: bool,
    /// The page that Tabs show.
    page: Option<NodeId>,
}

struct Opened {
    node: NodeId,
    /// What had the focus before it was shown; `None` while it is not shown.
    before: Option<Option<NodeId>>,
}

/// Takes the place of a platform widget in a NativeHost, as this backend has
/// no platform to take one from. It draws nothing and handles no input.
#[derive(Clone, Debug, PartialEq)]
pub struct StandIn {
    /// What the inspection reports as the type of the content.
    pub type_name: String,
    /// The width it can be made as narrow as; one above the natural width
    /// counts as that. The layout asks for no minimum height.
    pub min_width: f64,
    /// The size it has if nothing says otherwise. The height is the same at
    /// every width.
    pub natural: Size,
    /// Whether it takes the focus, or something in it does.
    pub takes_focus: bool,
}

/// What this platform has for "Quit".
const QUIT: Shortcut = Shortcut {
    ctrl: true,
    alt: false,
    shift: false,
    key: Key::Character('Q'),
};

/// The state of one control.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlState {
    /// The kind of its node.
    pub kind: WidgetKind,
    /// The control it is in.
    pub parent: Option<NodeId>,
    /// The controls in it, in order.
    pub children: Vec<NodeId>,
    /// Where it was put, relative to its parent; for a root the content area.
    pub frame: Rect,
    /// The smallest content area of a root.
    pub min_size: Size,
    /// Whether it and all its ancestors are visible.
    pub visible: bool,
    /// Whether it and all its ancestors are enabled.
    pub enabled: bool,
    /// Whether it has the keyboard focus.
    pub focused: bool,
    /// How far it is scrolled, if it is a ScrollView, a Table or a List.
    pub scrolled: f64,
    /// The rows it shows, if it is a Table.
    pub rows: TableRows,
    /// The rows it shows, if it is a List.
    pub list: ListRows,
    /// Those of them that are in view, wholly or in part.
    pub rows_in_view: Range<usize>,
    /// Whether it is the header of a TableColumn that reacts to a click.
    pub is_clickable: bool,
    /// The page it shows, if it is Tabs.
    pub page: Option<NodeId>,
    properties: Properties,
}

impl ControlState {
    /// The value the control holds, `None` if its kind lacks the property.
    pub fn value(&self, property: PropertyId) -> Option<&Value> {
        self.properties.get(&property)
    }
}

impl HeadlessBackend {
    /// The backend and the handle to its platform.
    pub fn new(sink: InputSink) -> (HeadlessBackend, Headless) {
        let headless = Headless(Rc::new(Platform {
            sink,
            requested: Arc::default(),
            thread: thread::current(),
            controls: RefCell::default(),
            contents: RefCell::default(),
            inputs: RefCell::default(),
            is_input_late: Cell::new(false),
            inputs_asked: RefCell::default(),
            focus: Cell::new(None),
            selected: Cell::new(None),
            clipboard: RefCell::default(),
            clipboard_refused: RefCell::default(),
            is_clipboard_late: Cell::new(false),
            clipboard_asked: RefCell::default(),
            opened: RefCell::default(),
            applying: Cell::new(false),
            sends_echoes: Cell::new(false),
            is_restless: Cell::new(false),
            drawing: RefCell::default(),
        }));
        (HeadlessBackend(headless.clone()), headless)
    }
}

impl Headless {
    /// Runs turns until none is requested. An error ends it, as it would be
    /// handled by a platform's loop. After 100 turns that each asked for
    /// another, the error is [`TurnError::Unsettled`], so that a test ends. The
    /// turns that it takes to run the callbacks that were posted before the call
    /// do not count, however many that are; so a second call goes on.
    /// That may also be the work of other threads, such as clients of the
    /// inspection; [`run_until_finished`](Self::run_until_finished) is the
    /// loop for an application that has them.
    pub fn run(&self) -> Result<(), TurnError> {
        let waiting = self.0.sink.posted();
        let mut turns = 0;
        while turns < MAX_TURNS {
            if !self.0.requested.swap(false, Ordering::SeqCst) {
                return self.ask_for_minimum_sizes();
            }
            if self.0.sink.posted_run() >= waiting {
                turns += 1;
            }
            self.0.sink.run_turn()?;
        }
        Err(TurnError::Unsettled)
    }

    /// Runs a turn whenever one is requested, however often that is, and waits
    /// in between, until the last root is gone. An error ends it as well; call
    /// it again to go on.
    pub fn run_until_finished(&self) -> Result<(), TurnError> {
        while self.step(None)? {}
        Ok(())
    }

    /// One round of [`run_until_finished`](Self::run_until_finished): runs the turn that is
    /// requested, or waits for a request first, at most for `timeout`. It may return without
    /// either. Returns whether a root is left.
    pub fn step(&self, timeout: Option<Duration>) -> Result<bool, TurnError> {
        if !self.0.requested.load(Ordering::SeqCst) && !self.0.sink.is_finished() {
            // Both return at once if a request has come in since.
            match timeout {
                Some(timeout) => thread::park_timeout(timeout),
                None => thread::park(),
            }
        }
        if self.0.requested.swap(false, Ordering::SeqCst) {
            self.0.sink.run_turn()?;
        }
        if self.0.sink.is_finished() {
            return Ok(false);
        }
        // After every turn, as the next may be requested already each time.
        self.ask_for_minimum_sizes()?;
        Ok(true)
    }

    /// Grows the windows that a resize left lower than their minimum size:
    /// after one that widens a window, the batches need not say it again.
    fn ask_for_minimum_sizes(&self) -> Result<(), TurnError> {
        // Fails only if the core cannot take the size, which `resize` reports.
        self.keep_minimum_sizes().map_err(TurnError::Apply)
    }

    /// The text on the clipboard, which belongs to this platform alone. Empty if there is
    /// none.
    pub fn clipboard(&self) -> String {
        self.0.clipboard.borrow().clone()
    }

    /// Another program puts a text on the clipboard; an empty one stands for something
    /// that is no text.
    pub fn set_clipboard(&self, text: impl Into<String>) {
        *self.0.clipboard.borrow_mut() = text.into();
    }

    /// From now on the platform refuses the clipboard to the application, for this reason,
    /// or with `None` does not any more.
    pub fn refuse_clipboard(&self, reason: Option<&str>) {
        *self.0.clipboard_refused.borrow_mut() = reason.map(str::to_owned);
    }

    /// Whether what the application asks the clipboard for has to wait, for the user for
    /// example. With `false`, what waits gets its answer.
    pub fn delay_clipboard(&self, delay: bool) {
        self.0.is_clipboard_late.set(delay);
        if !delay {
            let waiting = self.0.clipboard_asked.take();
            waiting
                .into_iter()
                .for_each(|request| self.answer_paste(request));
        }
    }

    fn answer_paste(&self, request: PasteRequest) {
        match self.0.clipboard_refused.borrow().as_ref() {
            Some(reason) => request.fail(reason),
            None => request.answer(self.clipboard()),
        }
    }

    /// The user resizes a window, or a foreign application resizes a root it
    /// embeds. A window does not get smaller than its minimum size. The minimum
    /// height holds for the width it was computed at, so a window that is
    /// widened takes any height and grows afterwards if it has to. Frames are
    /// up to date on return unless the new size changes the minimum size,
    /// leaves the window lower than that, or this is called during a turn;
    /// [`run`](Self::run) does the rest. Does nothing for a node that is not a
    /// control without a parent.
    pub fn resize(&self, root: NodeId, size: Size) -> Result<(), TurnError> {
        self.outdate(root);
        let size = {
            let mut controls = self.0.controls.borrow_mut();
            let Some(control) = controls.get_mut(&root).filter(|c| c.parent.is_none()) else {
                return Ok(());
            };
            let size = match control.kind {
                WidgetKind::Window | WidgetKind::Dialog => {
                    let mut min = control.min_size;
                    if size.width > control.frame.width.max(min.width) {
                        min.height = 0.0;
                    }
                    at_least(size, min)
                }
                _ => size,
            };
            control.frame.width = size.width;
            control.frame.height = size.height;
            size
        };
        let resized = self.0.sink.resize(root, size);
        self.report_rows();
        resized
    }

    /// The user scrolls a ScrollView, a Table or a List to this position, as far as it goes.
    /// Does nothing for any other node.
    pub fn scroll(&self, view: NodeId, position: f64) {
        self.move_to(view, position);
        self.report_rows();
    }

    fn move_to(&self, view: NodeId, position: f64) {
        self.outdate(view);
        let mut controls = self.0.controls.borrow_mut();
        let end = end_of_scrolling(&controls, view);
        if let Some(control) = controls.get_mut(&view) {
            control.scrolled = position.min(end).max(0.0);
        }
    }

    /// No ScrollView stays scrolled past its content, which may have become
    /// smaller.
    fn limit_scrolling(&self) {
        let views: Vec<(NodeId, f64)> = {
            let controls = self.0.controls.borrow();
            let views = controls.iter().filter(|(_, c)| c.scrolled > 0.0);
            views.map(|(node, c)| (*node, c.scrolled)).collect()
        };
        for (view, position) in views {
            // Without a frame nothing is known of it.
            if is_shown(&self.0.controls.borrow(), view) {
                self.move_to(view, position);
            }
        }
    }

    /// Tells the core which rows of each Table are in view, where that has changed.
    fn report_rows(&self) {
        let changed: Vec<(NodeId, Range<usize>)> = {
            let mut controls = self.0.controls.borrow_mut();
            let is_table = |(_, control): &(&NodeId, &Control)| {
                matches!(control.kind, WidgetKind::Table | WidgetKind::List)
            };
            let tables: Vec<NodeId> = controls.iter().filter(is_table).map(|(n, _)| *n).collect();
            let shown = tables
                .into_iter()
                .filter(|table| is_shown(&controls, *table));
            let shown: Vec<NodeId> = shown.collect();
            let mut changed = Vec::new();
            for table in shown {
                let Some(control) = controls.get_mut(&table) else {
                    continue;
                };
                let rows = rows_in_view(control);
                if control.reported != rows {
                    control.reported = rows.clone();
                    changed.push((table, rows));
                }
            }
            changed
        };
        for (table, rows) in changed {
            self.0.sink.rows_in_view(table, rows);
        }
    }

    /// Makes a Table or a List show other rows with every batch about its rows, a thousand
    /// further down each time and from the end at the top again, as a careless backend
    /// may whose rows get another height with their texts.
    pub fn be_restless(&self, is_restless: bool) {
        self.0.is_restless.set(is_restless);
    }

    /// The user selects these rows of a Table and no other. Does nothing if they are
    /// selected, and for any other node.
    pub fn select_rows(&self, table: NodeId, rows: &[Range<usize>]) {
        let rows: Arc<[Range<usize>]> = rows.into();
        let is_change = {
            let mut controls = self.0.controls.borrow_mut();
            let table = controls.get_mut(&table);
            let table = table.filter(|c| c.kind == WidgetKind::Table && c.rows.selected != rows);
            table
                .map(|control| control.rows.selected = Arc::clone(&rows))
                .is_some()
        };
        if is_change {
            let event = InputEvent::SelectRows { node: table, rows };
            self.0.sink.push(event);
        }
    }

    /// The user clicks the tab of a page, which has to be visible and enabled.
    pub fn choose_page(&self, tabs: NodeId, page: NodeId) {
        let before = self.control(tabs).and_then(|control| control.page);
        if before != Some(page) {
            self.outdate(tabs);
            self.show_page(tabs, Some(page));
            self.0.sink.push(InputEvent::ShowPage { node: tabs, page });
        }
    }

    /// Shows a page of Tabs. The focus does not stay on the one that goes.
    fn show_page(&self, tabs: NodeId, page: Option<NodeId>) {
        let mut controls = self.0.controls.borrow_mut();
        let is_on = |page: NodeId| {
            let focus = self.0.focus.get();
            let mut above = focus
                .into_iter()
                .flat_map(|focus| nodes_to_top(&controls, focus));
            let is_there = !inherits_off(&controls, page, PropertyId::Visible);
            is_there && above.any(|node| node == page)
        };
        let before = controls.get(&tabs).and_then(|control| control.page);
        let has_focus = before
            .filter(|before| Some(*before) != page)
            .is_some_and(is_on);
        if let Some(control) = controls.get_mut(&tabs) {
            control.page = page;
        }
        if has_focus {
            self.0.focus.set(Some(tabs));
        }
    }

    /// Scrolls a Table no further than needed to show a row.
    fn scroll_to_row(&self, table: NodeId, row: usize) {
        let position = {
            let controls = self.0.controls.borrow();
            let Some(control) = controls.get(&table) else {
                return;
            };
            let (height, above) = match control.kind {
                WidgetKind::List => (control.list.height.unwrap_or_default(), 0.0),
                _ => (metrics::TABLE_ROW, metrics::TABLE_HEADER),
            };
            let top = row as f64 * height;
            let room = control.frame.height - above - height;
            control.scrolled.max(top - room).min(top)
        };
        self.scroll(table, position);
    }

    /// Scrolls the ScrollViews around a node until it is in view.
    fn scroll_to(&self, node: NodeId) {
        let mut views = Vec::new();
        let positions = {
            let controls = self.0.controls.borrow();
            let Some(control) = controls.get(&node) else {
                return;
            };
            let parent = |node: &NodeId| controls.get(node).and_then(|control| control.parent);
            let above = std::iter::successors(control.parent, parent);
            let around = above.filter_map(|node| {
                let control = controls.get(&node)?;
                let view =
                    matches!(control.kind, WidgetKind::ScrollView | WidgetKind::List).then(|| {
                        views.push(node);
                        View {
                            axis: axis(control),
                            position: control.scrolled,
                            insets: insets(control),
                        }
                    });
                let frame = control.frame;
                Some(Around { frame, view })
            });
            positions_to_show(control.frame, around)
        };
        for (view, position) in views.into_iter().zip(positions) {
            self.scroll(view, position);
        }
    }

    /// Puts a stand-in into a NativeHost, in place of the one it has. The
    /// layout follows in the next turn. It stays until
    /// [`detach`](Self::detach) or until the node is destroyed. An error if the
    /// node is no NativeHost of this application.
    pub fn attach(&self, host: NodeId, content: StandIn) -> Result<(), UsageError> {
        self.0.sink.check_host(host)?;
        let same = self.0.contents.borrow().get(&host) == Some(&content);
        if !same {
            self.drop_focus_of(host);
        }
        self.0.contents.borrow_mut().insert(host, content);
        self.0.sink.invalidate_measurement(host);
        Ok(())
    }

    /// Takes the stand-in out of a NativeHost and returns it, if it has one.
    pub fn detach(&self, host: NodeId) -> Result<Option<StandIn>, UsageError> {
        self.0.sink.check_host(host)?;
        self.drop_focus_of(host);
        let content = self.0.contents.borrow_mut().remove(&host);
        self.0.sink.invalidate_measurement(host);
        Ok(content)
    }

    /// What the stand-ins have got of the pointer and of keys since this was called last, each
    /// step with the host and the keys that were held.
    pub fn take_inputs(&self) -> Vec<(NodeId, InputStep, Modifiers)> {
        self.0.inputs.take()
    }

    /// Whether input for a stand-in is on its way until [`input_arrives`](Self::input_arrives),
    /// as on a platform, where it takes some turns of the loop.
    pub fn input_later(&self, is_late: bool) {
        self.0.is_input_late.set(is_late);
    }

    /// The stand-ins get the input that is on its way.
    pub fn input_arrives(&self) {
        for (host, request) in self.0.inputs_asked.take() {
            self.give_input(host, request);
        }
    }

    /// A stand-in takes the focus when it is pressed, and Tab takes it out again.
    fn give_input(&self, host: NodeId, request: InputRequest) {
        let takes_focus = {
            let contents = self.0.contents.borrow();
            contents.get(&host).map(|content| content.takes_focus)
        };
        let Some(takes_focus) = takes_focus else {
            let reason = "the widget is no longer in the NativeHost";
            return request.answer(Err(ActionError::Failed(reason.into())));
        };
        for step in request.steps() {
            let mut with = request.with();
            match step {
                InputStep::Key(key) => {
                    if self.0.focus.get() != Some(host) {
                        let error = request.focus_is_elsewhere();
                        return request.answer(Err(error));
                    }
                    with = key.with;
                    if key.key == HostKey::Tab {
                        self.0.focus.set(None);
                    }
                }
                InputStep::Down(_) if takes_focus => self.0.focus.set(Some(host)),
                _ => {}
            }
            self.0.inputs.borrow_mut().push((host, *step, with));
            request.given(*step);
        }
        request.answer(Ok(()));
    }

    /// The control of a node, if the backend has one.
    pub fn control(&self, node: NodeId) -> Option<ControlState> {
        let controls = self.0.controls.borrow();
        let control = controls.get(&node)?;
        Some(ControlState {
            kind: control.kind,
            parent: control.parent,
            children: control.children.clone(),
            frame: control.frame,
            min_size: control.min_size,
            visible: !inherits_off(&controls, node, PropertyId::Visible)
                && !is_on_hidden_page(&controls, node),
            enabled: !inherits_off(&controls, node, PropertyId::Enabled),
            focused: self.0.focus.get() == Some(node),
            scrolled: control.scrolled,
            rows: control.rows.clone(),
            list: control.list.clone(),
            rows_in_view: rows_in_view(control),
            is_clickable: control.is_clickable,
            page: control.page,
            properties: control.properties.clone(),
        })
    }

    /// The platform's fonts or scale factor changed: every measurement is
    /// taken again in the next turn.
    pub fn change_fonts(&self) {
        self.0.sink.invalidate_measurements();
    }

    /// Stops the backend from filtering the signals that its own changes make
    /// the controls fire, as a careless backend would. The core then refuses
    /// that input with [`InputError::Echo`](nativane_core::InputError::Echo).
    pub fn send_echoes(&self, send: bool) {
        self.0.sends_echoes.set(send);
    }

    /// A control gets a new value, from the user or from `apply`, and fires
    /// its change signal if the value is the one the user can edit.
    fn write(&self, node: NodeId, property: PropertyId, value: Value) {
        let is_edit = {
            let mut controls = self.0.controls.borrow_mut();
            let Some(control) = controls.get_mut(&node) else {
                return;
            };
            if control.properties.get(&property) == Some(&value) {
                return;
            }
            control.properties.insert(property, value.clone());
            if self.0.selected.get() == Some(node) {
                self.0.selected.set(None);
            }
            let events = control.kind.events();
            events.iter().any(|event| event.property == Some(property))
        };
        if is_edit && (!self.0.applying.get() || self.0.sends_echoes.get()) {
            self.0.sink.push(InputEvent::Edit { node, value });
        }
    }

    /// Whether the user finds this text among the options.
    fn has_option(&self, node: NodeId, value: &Value) -> bool {
        let controls = self.0.controls.borrow();
        let options = controls.get(&node).map(|c| metrics::options(&c.properties));
        matches!(value, Value::String(text) if options.is_some_and(|o| o.contains(text)))
    }

    fn has_options(&self, node: NodeId) -> bool {
        let controls = self.0.controls.borrow();
        let control = controls.get(&node);
        control.is_some_and(|control| !metrics::options(&control.properties).is_empty())
    }

    /// Moves a slider as a user would: to the allowed number nearest to
    /// `value`, which reports a change only if the handle moves.
    fn choose(&self, node: NodeId, value: &Value) -> Result<(), ActionError> {
        let refused = |error: &dyn std::fmt::Display| ActionError::Failed(error.to_string());
        let checked = PropertyId::Number.check(value);
        checked.map_err(|error| refused(&error))?;
        let &Value::F64(wanted) = value else {
            return Ok(());
        };
        let (chosen, shown) = {
            let controls = self.0.controls.borrow();
            let control = controls.get(&node).ok_or(ActionError::StaleNode(node))?;
            let number = |property: PropertyId| match control.properties.get(&property) {
                Some(&Value::F64(number)) => number,
                _ => match property.default_value() {
                    Value::F64(number) => number,
                    _ => 0.0,
                },
            };
            let scale = Scale::new(
                number(PropertyId::Minimum),
                number(PropertyId::Maximum),
                number(PropertyId::Step),
            );
            let chosen = scale.chosen(wanted).map_err(|error| refused(&error))?;
            (chosen, scale.shown(number(PropertyId::Number)))
        };
        if chosen != shown {
            self.write(node, PropertyId::Number, Value::F64(chosen));
        }
        Ok(())
    }

    /// Carries out an op, or refuses it and changes nothing.
    fn apply_op(&self, op: &Op) -> Result<(), BackendError> {
        self.check(op).map_err(|reason| {
            BackendError::new(format!("the op {op:?} is not possible: {reason}"))
        })?;
        let node = match *op {
            Op::Create { node, .. }
            | Op::Set { node, .. }
            | Op::Destroy { node }
            | Op::Open { node, .. }
            | Op::SetRows { node, .. }
            | Op::SetListRows { node, .. }
            | Op::SetClickable { node, .. }
            | Op::ShowPage { node, .. }
            | Op::SetContextMenu { node, .. }
            | Op::SetNamedBy { node, .. }
            | Op::SetFrame { node, .. }
            | Op::SetMinSize { node, .. } => node,
            Op::Insert { child, .. } | Op::Remove { child, .. } => child,
        };
        // An op may take the node from one root to another.
        self.outdate(node);
        self.change(op);
        self.outdate(node);
        Ok(())
    }

    fn change(&self, op: &Op) {
        if let Op::Set {
            node,
            property,
            ref value,
        } = *op
        {
            if property == PropertyId::Axis {
                self.scroll(node, 0.0);
            }
            // Fires a signal, for which the controls must not be borrowed.
            self.write(node, property, value.clone());
            return;
        }
        if let Op::ShowPage { node, page } = *op {
            self.show_page(node, page);
            return;
        }
        let mut controls = self.0.controls.borrow_mut();
        match *op {
            Op::Create { node, kind } => {
                let properties = kind.properties().iter();
                let control = Control {
                    kind,
                    parent: None,
                    owner: None,
                    children: Vec::new(),
                    context_menu: None,
                    menu_of: None,
                    named_by: None,
                    properties: properties.map(|p| (*p, p.default_value())).collect(),
                    frame: Rect::default(),
                    has_frame: false,
                    min_size: Size::default(),
                    scrolled: 0.0,
                    rows: TableRows::default(),
                    list: ListRows::default(),
                    reported: 0..0,
                    is_clickable: false,
                    page: None,
                };
                controls.insert(node, control);
            }
            Op::Set { .. } | Op::ShowPage { .. } => {}
            Op::Insert {
                parent,
                child,
                index,
            } => {
                if let Some(above) = controls.get_mut(&parent) {
                    above.children.insert(index, child);
                }
                if let Some(below) = controls.get_mut(&child) {
                    below.parent = Some(parent);
                }
            }
            Op::Open { node, owner } => {
                if let Some(control) = controls.get_mut(&node) {
                    control.owner = Some(owner);
                }
                let opened = Opened { node, before: None };
                self.0.opened.borrow_mut().push(opened);
            }
            Op::SetRows { node, ref rows } => {
                if let Some(control) = controls.get_mut(&node) {
                    control.rows = rows.clone();
                    if self.0.is_restless.get() {
                        let next = control.scrolled + 1000.0 * metrics::TABLE_ROW;
                        let end = rows.count as f64 * metrics::TABLE_ROW;
                        control.scrolled = if next < end { next } else { 0.0 };
                    }
                }
            }
            Op::SetListRows { node, ref rows } => {
                if let Some(control) = controls.get_mut(&node) {
                    control.list = rows.clone();
                    if self.0.is_restless.get() {
                        let height = rows.height.unwrap_or_default();
                        let next = control.scrolled + 1000.0 * height;
                        let is_within = next < rows.count as f64 * height;
                        control.scrolled = if is_within { next } else { 0.0 };
                    }
                }
            }
            Op::SetClickable { node, is_clickable } => {
                if let Some(control) = controls.get_mut(&node) {
                    control.is_clickable = is_clickable;
                }
            }
            Op::SetNamedBy { node, label, .. } => {
                if let Some(control) = controls.get_mut(&node) {
                    control.named_by = label;
                }
            }
            Op::SetContextMenu { node, menu } => {
                let old = controls.get_mut(&node).map(|control| control.context_menu);
                for (menu, of) in [(old.flatten(), None), (menu, Some(node))] {
                    if let Some(menu) = menu.and_then(|menu| controls.get_mut(&menu)) {
                        menu.menu_of = of;
                    }
                }
                if let Some(control) = controls.get_mut(&node) {
                    control.context_menu = menu;
                }
            }
            Op::Remove { child, .. } => unlink(&mut controls, child),
            Op::Destroy { node } => {
                unlink(&mut controls, node);
                controls.remove(&node);
            }
            Op::SetFrame { node, frame } => {
                if let Some(control) = controls.get_mut(&node) {
                    control.frame = frame;
                    control.has_frame = true;
                }
            }
            Op::SetMinSize { node, size } => {
                if let Some(control) = controls.get_mut(&node) {
                    control.min_size = size;
                }
            }
        }
    }

    /// Why an op cannot follow the ones before it.
    fn check(&self, op: &Op) -> Result<(), &'static str> {
        let controls = self.0.controls.borrow();
        let find = |node| controls.get(&node).ok_or("a node has no control");
        let require = |is_met: bool, reason| if is_met { Ok(()) } else { Err(reason) };
        let is_length = |number: f64| number.is_finite() && number >= 0.0;
        match *op {
            Op::Create { node, .. } => {
                require(!controls.contains_key(&node), "the node has a control")
            }
            Op::Set {
                node,
                property,
                ref value,
            } => {
                let has_property = find(node)?.kind.has_property(property);
                require(has_property, "the kind does not have the property")?;
                require(property.check(value).is_ok(), "the value is not allowed")
            }
            Op::Insert {
                parent,
                child,
                index,
            } => {
                let (above, below) = (find(parent)?, find(child)?);
                let is_item = |child: &NodeId| {
                    let child = controls.get(child);
                    child.is_some_and(|child| child.kind.is_item())
                };
                let has_place = match above.kind.children() {
                    Children::None => above.kind == WidgetKind::List,
                    // Menus come besides.
                    Children::One => !below.kind.is_item() || !above.children.iter().any(is_item),
                    Children::Any => true,
                };
                require(has_place, "the parent takes no more children")?;
                let (homes, takes) = (below.kind.only_in(), above.kind.takes());
                let is_at_home = (homes.is_empty() || homes.contains(&above.kind))
                    && (takes.is_empty() || takes.contains(&below.kind));
                require(is_at_home, "the kind of the child cannot be there")?;
                require(!below.kind.has_own_window(), "a window has no parent")?;
                require(below.parent.is_none(), "the child has a parent")?;
                require(below.menu_of.is_none(), "it is a context menu")?;
                let mut path = path_to_top(&controls, parent);
                let is_cycle = path.any(|above| std::ptr::eq(above, below));
                require(!is_cycle, "the child contains the parent")?;
                require(index <= above.children.len(), "there is no such index")
            }
            Op::Open { node, owner } => {
                let (over, below) = (find(node)?, find(owner)?);
                let is_open = below.kind == WidgetKind::Window || below.owner.is_some();
                require(over.kind.is_owned(), "it is not of a kind that is opened")?;
                require(over.owner.is_none(), "it is open already")?;
                require(below.kind.is_window(), "the owner is no window")?;
                require(is_open, "the owner is not open")
            }
            Op::SetListRows { node, ref rows } => {
                let list = find(node)?;
                require(list.kind == WidgetKind::List, "it is no List")?;
                let is_whole = rows.places.len() == list.children.len();
                require(is_whole, "a child has no place, or a place no child")?;
                let is_ascending = rows.places.windows(2).all(|pair| pair[0] < pair[1]);
                require(is_ascending, "the places are not in ascending order")?;
                let is_within = rows.places.last().is_none_or(|last| *last < rows.count);
                require(is_within, "there are rows past the end")
            }
            Op::SetRows { node, ref rows } => {
                require(find(node)?.kind == WidgetKind::Table, "it is no Table")?;
                let end = rows.first + rows.rows.len();
                require(end <= rows.count, "there are rows past the end")?;
                let is_apart = rows
                    .selected
                    .windows(2)
                    .all(|two| two[0].end < two[1].start);
                let is_within =
                    |range: &Range<usize>| range.start < range.end && range.end <= rows.count;
                let is_right = is_apart && rows.selected.iter().all(is_within);
                require(is_right, "the selected rows are no ascending ranges")
            }
            Op::SetClickable { node, .. } => {
                let is_column = find(node)?.kind == WidgetKind::TableColumn;
                require(is_column, "it is no TableColumn")
            }
            Op::ShowPage { node, page } => {
                let tabs = find(node)?;
                require(tabs.kind == WidgetKind::Tabs, "it is not Tabs")?;
                let is_visible = |page: &NodeId| {
                    let tab = controls.get(page);
                    let visible = tab.and_then(|tab| tab.properties.get(&PropertyId::Visible));
                    tabs.children.contains(page) && visible != Some(&Value::Bool(false))
                };
                require(page.as_ref().is_none_or(is_visible), "it has no such page")
            }
            Op::SetNamedBy {
                node,
                label,
                gives_name,
            } => {
                let control = find(node)?;
                let takes = PropertyId::Names.takes().contains(&control.kind);
                require(takes, "a Label cannot name this kind")?;
                let Some(label) = label else {
                    let is_named = control.named_by.is_some() && !gives_name;
                    return require(is_named, "no Label names the node");
                };
                let is_next = control.named_by.is_none_or(|by| by == label);
                require(is_next, "another Label names the node")?;
                let label_kind = find(label)?.kind;
                require(label_kind == WidgetKind::Label, "it is no Label")?;
                let is_other = |of: &NodeId, c: &Control| *of != node && c.named_by == Some(label);
                let is_free = !controls.iter().any(|(of, c)| is_other(of, c));
                require(is_free, "the Label names another node")
            }
            Op::SetContextMenu { node, menu } => {
                let control = find(node)?;
                require(control.kind.is_item(), "the kind has no context menu")?;
                let Some(menu) = menu else {
                    return require(control.context_menu.is_some(), "the node has none");
                };
                let below = find(menu)?;
                require(below.kind == WidgetKind::Menu, "it is no Menu")?;
                require(control.context_menu.is_none(), "the node has another one")?;
                let is_free = below.parent.is_none() && below.menu_of.is_none();
                require(is_free, "the Menu is somewhere else")
            }
            Op::Remove { parent, child } => {
                let below = find(child)?;
                find(parent)?;
                require(below.parent == Some(parent), "it is not the child's parent")
            }
            Op::Destroy { node } => {
                let is_empty = find(node)?.children.is_empty();
                require(is_empty, "the node still has children")?;
                let control = find(node)?;
                let is_apart = control.context_menu.is_none() && control.menu_of.is_none();
                require(is_apart, "the node has a context menu, or is one")?;
                let has_name = control.named_by.is_some()
                    || controls.values().any(|c| c.named_by == Some(node));
                require(!has_name, "a Label still names the node, or it names one")?;
                let is_owner = controls.values().any(|c| c.owner == Some(node));
                require(!is_owner, "a Dialog is still open over the node")
            }
            Op::SetFrame { node, frame } => {
                find(node)?;
                let is_frame = frame.x.is_finite() && frame.y.is_finite();
                let is_frame = is_frame && is_length(frame.width) && is_length(frame.height);
                require(is_frame, "that is no frame")
            }
            Op::SetMinSize { node, size } => {
                require(find(node)?.parent.is_none(), "the node is no root")?;
                let is_size = is_length(size.width) && is_length(size.height);
                require(is_size, "that is no size")
            }
        }
    }

    /// Grows the windows that a batch left smaller than their minimum, and
    /// reports their sizes, as a platform does.
    fn keep_minimum_sizes(&self) -> Result<(), BackendError> {
        let grown: Vec<(NodeId, Size)> = {
            let controls = self.0.controls.borrow();
            let windows = controls
                .iter()
                .filter(|(_, c)| c.kind.is_window() && c.has_frame);
            windows
                .filter_map(|(node, control)| {
                    let size = Size {
                        width: control.frame.width,
                        height: control.frame.height,
                    };
                    let grown = at_least(size, control.min_size);
                    (grown != size).then_some((*node, grown))
                })
                .collect()
        };
        for (node, size) in grown {
            self.outdate(node);
            if let Some(control) = self.0.controls.borrow_mut().get_mut(&node) {
                control.frame.width = size.width;
                control.frame.height = size.height;
            }
            let reported = self.0.sink.resize(node, size);
            reported.map_err(|error| BackendError::new(error.to_string()))?;
        }
        Ok(())
    }

    /// What [`Backend::observe`] tells of a node.
    fn observe(&self, node: NodeId) -> Option<Observed> {
        let controls = self.0.controls.borrow();
        let control = controls.get(&node)?;
        let is_in_menu = |control: &Control| control.kind == WidgetKind::Menu;
        let is_hidden_page = control.kind == WidgetKind::Tab
            && control.parent.and_then(|tabs| controls.get(&tabs)?.page) != Some(node);
        if !is_shown(&controls, node)
            || is_hidden_page
            || control.kind == WidgetKind::MenuItem
            || path_to_top(&controls, node).any(is_in_menu)
        {
            return None;
        }
        if let Some(shown) = self.drawn_before(&controls, node) {
            return Some(shown);
        }
        let is_root = control.parent.is_none();
        let at_origin = |frame: Rect| Rect {
            x: 0.0,
            y: 0.0,
            ..frame
        };
        let frame = if control.kind == WidgetKind::Message {
            let size = metrics::natural(control.kind, &control.properties, None);
            Rect {
                width: size.width,
                height: size.height,
                ..Rect::default()
            }
        } else if is_root {
            at_origin(control.frame)
        } else if control.kind == WidgetKind::TableColumn {
            header_frame(&controls, node, control)
        } else {
            control.frame
        };
        let mut window_frame = frame;
        // The root is the origin, so its own position does not count.
        let above = path_to_top(&controls, node).skip(1);
        for ancestor in above {
            match axis(ancestor) {
                // Its header stays, which is all that is in it.
                _ if ancestor.kind == WidgetKind::Table => {}
                ScrollAxis::Vertical => window_frame.y -= ancestor.scrolled,
                ScrollAxis::Horizontal => window_frame.x -= ancestor.scrolled,
            }
            if ancestor.parent.is_some() {
                window_frame.x += ancestor.frame.x;
                window_frame.y += ancestor.frame.y;
            }
        }
        let content = self.0.contents.borrow().get(&node).map(|c| c.natural);
        Some(Observed {
            frame,
            window_frame,
            content_size: content.unwrap_or_else(|| content_size(&controls, control)),
            focused: self.0.focus.get() == Some(node),
        })
    }

    /// A content that goes takes the focus with it.
    fn drop_focus_of(&self, host: NodeId) {
        if self.0.focus.get() == Some(host) {
            self.0.focus.set(None);
            self.0.sink.focus_lost(host);
        }
    }

    /// Gives the focus to a Dialog that has come up, and back once it is gone.
    fn follow_dialogs(&self) {
        let controls = self.0.controls.borrow();
        let mut opened = self.0.opened.borrow_mut();
        let mut index = 0;
        while index < opened.len() {
            let node = opened[index].node;
            let is_there = is_shown(&controls, node);
            if let Some(before) = opened[index].before.filter(|_| !is_there) {
                opened[index].before = None;
                // To the next one that came up while this one was there, if any.
                let mut later = opened[index + 1..].iter_mut();
                match later.find_map(|later| later.before.as_mut()) {
                    Some(later) => *later = before,
                    None => self.0.focus.set(before),
                }
            } else if is_there && opened[index].before.is_none() {
                let first = self.first_in_order(&controls, node);
                let first = first.map(|first| self.0.sink.initial_focus(first));
                // Only the Dialog in front of its window takes the focus. One that
                // comes up behind gets it from the one in front, later.
                let window = window_of(&controls, node);
                let (this, later) = opened.split_at_mut(index + 1);
                let mut later = later.iter_mut();
                let front = later.find_map(|later| {
                    let is_over_it = window_of(&controls, later.node) == window;
                    later.before.as_mut().filter(|_| is_over_it)
                });
                this[index].before = Some(match front {
                    Some(before) => std::mem::replace(before, first),
                    None => {
                        let before = self.0.focus.get();
                        self.0.focus.set(first);
                        before
                    }
                });
            }
            if controls.contains_key(&node) {
                index += 1;
            } else {
                opened.remove(index);
            }
        }
    }

    /// The first control below a node that takes the focus.
    fn first_in_order(&self, controls: &HashMap<NodeId, Control>, node: NodeId) -> Option<NodeId> {
        let control = controls.get(&node)?;
        let is_off = |property| control.properties.get(&property) == Some(&Value::Bool(false));
        if is_off(PropertyId::Visible) || is_off(PropertyId::Enabled) {
            return None;
        }
        if self.takes_focus(node, control) {
            return Some(node);
        }
        let mut children = control.children.iter();
        children.find_map(|child| self.first_in_order(controls, *child))
    }

    /// Whether an enabled control takes the focus, as one of its kind does.
    fn takes_focus(&self, node: NodeId, control: &Control) -> bool {
        match control.kind {
            WidgetKind::NativeHost => {
                let contents = self.0.contents.borrow();
                contents.get(&node).is_some_and(|c| c.takes_focus)
            }
            // There is nothing in it to go to.
            WidgetKind::RadioGroup => !metrics::options(&control.properties).is_empty(),
            WidgetKind::Tabs => control.page.is_some(),
            kind => kind.is_focusable(),
        }
    }

    /// The topmost node around the control with the focus.
    fn root_with_focus(&self) -> Option<NodeId> {
        let controls = self.0.controls.borrow();
        nodes_to_top(&controls, self.0.focus.get()?).last()
    }

    /// What has the focus in a root, also behind a Dialog, which gives it back.
    fn focused_in(&self, root: NodeId) -> Option<NodeId> {
        let controls = self.0.controls.borrow();
        let opened = self.0.opened.borrow();
        let before = opened.iter().filter_map(|opened| opened.before.flatten());
        let mut all = self.0.focus.get().into_iter().chain(before);
        all.find(|node| {
            nodes_to_top(&controls, *node).last() == Some(root)
                && self.keeps_focus(&controls, *node)
        })
    }

    /// Nothing has the focus any more, as on a platform whose loss of it no batch has
    /// caused. Where it was does not change for it.
    pub fn leave_focus(&self) {
        self.0.focus.set(None);
    }

    /// The user presses Tab in a window, or Shift and Tab with `is_back`. At the end it
    /// goes around. A ScrollView is passed over, as no key scrolls one here.
    pub fn press_tab(&self, root: NodeId, is_back: bool) {
        let sink = &self.0.sink;
        let order = match self.focused_in(root) {
            Some(node) => sink.tab_order_from(node),
            None => match sink.tab_order(root) {
                Some(order) => order,
                None => sink.tab_order_from(root),
            },
        };
        let controls = self.0.controls.borrow();
        let onward = order.onward(is_back).into_iter();
        let mut all = onward.chain(order.around(is_back));
        let next = all.find(|node| {
            let control = controls.get(node);
            control.is_some_and(|control| self.takes_focus(*node, control))
        });
        if next.is_some() {
            self.0.focus.set(next);
        }
    }

    /// The user presses Enter in a window: the control with the focus takes the key, or
    /// the window reports it.
    pub fn press_enter(&self, root: NodeId) {
        let focused = self.0.focus.get().filter(|focus| {
            let controls = self.0.controls.borrow();
            let mut above = path_to_top(&controls, *focus);
            let is_root = |top: &Control| {
                let root = controls.get(&root);
                root.is_some_and(|root| std::ptr::eq(root, top))
            };
            above.any(is_root)
        });
        let kind = focused.and_then(|focus| Some(self.0.controls.borrow().get(&focus)?.kind));
        let event = match (focused, kind) {
            (Some(node), Some(WidgetKind::Button)) => InputEvent::Click { node },
            (Some(node), Some(WidgetKind::TextInput)) => InputEvent::Submit { node },
            (Some(node), Some(WidgetKind::Table)) => InputEvent::Enter { node },
            (Some(_), Some(WidgetKind::NativeHost)) => return,
            (Some(node), Some(WidgetKind::TextArea)) => {
                self.break_line(node);
                return;
            }
            _ => InputEvent::Enter { node: root },
        };
        self.0.sink.push(event);
    }

    /// Enter in a TextArea, whose caret is at the end. What is selected goes.
    fn break_line(&self, area: NodeId) {
        let text = if self.0.selected.get() == Some(area) {
            String::new()
        } else {
            let controls = self.0.controls.borrow();
            match controls
                .get(&area)
                .and_then(|control| control.properties.get(&PropertyId::Value))
            {
                Some(Value::String(text)) => text.clone(),
                _ => String::new(),
            }
        };
        self.write(area, PropertyId::Value, Value::String(text + "\n"));
    }

    /// The user presses Escape in a window, which asks to close a Dialog or Message.
    pub fn press_escape(&self, root: NodeId) {
        let kind = self.0.controls.borrow().get(&root).map(|root| root.kind);
        if matches!(kind, Some(WidgetKind::Dialog | WidgetKind::Message)) {
            self.0.sink.push(InputEvent::CloseRequested { node: root });
        }
    }

    /// The user asks for a context menu with the right button on a node, of a Table on the
    /// row at this place, or beside the rows. If there is a menu to open, the row is selected
    /// first unless it is. Returns the Menu that opens; an error if a turn before that fails.
    pub fn right_click(
        &self,
        node: NodeId,
        row: Option<usize>,
    ) -> Result<Option<NodeId>, TurnError> {
        let menu = || self.0.sink.context_menu_at(node).map(|(_, menu)| menu);
        let control = self.control(node).filter(|control| control.enabled);
        if let (Some(row), Some(control), Some(_)) = (row, control, menu()) {
            let mut selected = control.rows.selected.iter();
            if !selected.any(|range| range.contains(&row)) {
                self.select_rows(node, std::slice::from_ref(&(row..row + 1)));
                self.run()?;
            }
        }
        Ok(menu())
    }

    /// The user presses the keys of a shortcut in a window. The control with the focus
    /// comes first. Whether an item was chosen.
    pub fn press_shortcut(&self, root: NodeId, keys: Shortcut) -> bool {
        let focused = self.0.focus.get();
        let kind = focused.and_then(|focus| Some(self.0.controls.borrow().get(&focus)?.kind));
        if kind.is_some_and(|kind| kind.keeps(&keys)) {
            return false;
        }
        let quit = |role| (role == MenuRole::Quit).then_some(QUIT);
        let mut items = self.0.sink.shortcuts(root, quit).into_iter();
        let item = items.find(|(_, shortcut)| *shortcut == keys);
        item.is_some_and(|(item, _)| self.choose_item(item).is_ok())
    }

    /// The user chooses an item of a menu. Of the editing roles, undo and redo can do
    /// nothing here.
    fn choose_item(&self, item: NodeId) -> Result<(), ActionError> {
        let of = |node: NodeId, property| {
            let controls = self.0.controls.borrow();
            controls.get(&node)?.properties.get(&property).cloned()
        };
        let role = match of(item, PropertyId::Role) {
            Some(Value::Enum(EnumValue::MenuRole(role))) => role,
            _ => MenuRole::None,
        };
        let has_text = |node: &NodeId| {
            let controls = self.0.controls.borrow();
            let control = controls.get(node);
            control.is_some_and(|control| {
                matches!(control.kind, WidgetKind::TextInput | WidgetKind::TextArea)
            })
        };
        let input = self.0.focus.get().filter(has_text);
        let text = match input.and_then(|input| of(input, PropertyId::Value)) {
            Some(Value::String(text)) => text,
            _ => String::new(),
        };
        let selected = self.0.selected.get().filter(|_| !text.is_empty());
        let is_selected = selected.is_some() && selected == input;
        match (role, input) {
            (MenuRole::None | MenuRole::About | MenuRole::Settings | MenuRole::Quit, _) => {
                self.0.sink.push(InputEvent::Click { node: item });
            }
            (MenuRole::SelectAll, Some(input)) if !text.is_empty() => {
                self.0.selected.set(Some(input));
            }
            (MenuRole::Copy, Some(_)) if is_selected => {
                self.0.clipboard.replace(text);
            }
            (MenuRole::Cut, Some(input)) if is_selected => {
                self.0.clipboard.replace(text);
                self.write(input, PropertyId::Value, Value::String(String::new()));
            }
            (MenuRole::Paste, Some(input)) if !self.0.clipboard.borrow().is_empty() => {
                let before = if is_selected { "" } else { &text };
                let text = format!("{before}{}", self.0.clipboard.borrow());
                self.write(input, PropertyId::Value, Value::String(text));
            }
            _ => return Err(ActionError::Disabled),
        }
        Ok(())
    }

    /// Takes the focus from a control that cannot have it any more.
    fn check_focus(&self) {
        if let Some(node) = self.0.focus.get()
            && !self.keeps_focus(&self.0.controls.borrow(), node)
        {
            self.0.focus.set(None);
        }
    }

    /// Whether a control that has the focus may keep it.
    fn keeps_focus(&self, controls: &HashMap<NodeId, Control>, node: NodeId) -> bool {
        let is_empty = controls.get(&node).is_some_and(|control| {
            let has_none = metrics::options(&control.properties).is_empty();
            control.kind == WidgetKind::RadioGroup && has_none
                || control.kind == WidgetKind::Tabs && control.page.is_none()
        });
        !is_empty && is_shown(controls, node) && !inherits_off(controls, node, PropertyId::Enabled)
    }
}

/// A size that is not a number stays one, for the core to report.
fn at_least(size: Size, min: Size) -> Size {
    let at_least = |length: f64, min: f64| if length < min { min } else { length };
    Size {
        width: at_least(size.width, min.width),
        height: at_least(size.height, min.height),
    }
}

fn unlink(controls: &mut HashMap<NodeId, Control>, child: NodeId) {
    if let Some(parent) = controls.get_mut(&child).and_then(|c| c.parent.take())
        && let Some(parent) = controls.get_mut(&parent)
    {
        parent.children.retain(|sibling| *sibling != child);
    }
}

/// The node, its parent and so on. A context menu is followed by the node that has it.
fn path_to_top(
    controls: &HashMap<NodeId, Control>,
    node: NodeId,
) -> impl Iterator<Item = &Control> {
    let parent = |control: &&Control| controls.get(&control.parent.or(control.menu_of)?);
    std::iter::successors(controls.get(&node), parent)
}

fn inherits_off(controls: &HashMap<NodeId, Control>, node: NodeId, property: PropertyId) -> bool {
    path_to_top(controls, node)
        .any(|control| control.properties.get(&property) == Some(&Value::Bool(false)))
}

/// The ids of the node, its parent and so on.
fn nodes_to_top(controls: &HashMap<NodeId, Control>, node: NodeId) -> impl Iterator<Item = NodeId> {
    let parent = |node: &NodeId| controls.get(node).and_then(|control| control.parent);
    std::iter::successors(Some(node), parent)
}

/// Whether a control is on a page that its Tabs do not show. A Tab is not on itself.
fn is_on_hidden_page(controls: &HashMap<NodeId, Control>, node: NodeId) -> bool {
    nodes_to_top(controls, node).skip(1).any(|page| {
        let tab = controls.get(&page);
        let tabs = tab.filter(|tab| tab.kind == WidgetKind::Tab);
        let tabs = tabs.and_then(|tab| controls.get(&tab.parent?));
        tabs.is_some_and(|tabs| tabs.page != Some(page))
    })
}

/// Whether the user sees the control: it is visible, and below a window or a
/// root that was given a frame.
fn is_shown(controls: &HashMap<NodeId, Control>, node: NodeId) -> bool {
    !inherits_off(controls, node, PropertyId::Visible)
        && !is_on_hidden_page(controls, node)
        && path_to_top(controls, node).last().is_some_and(|top| {
            let is_there = match top.kind {
                WidgetKind::Window => true,
                // It gets no frame.
                kind if kind.is_answered() => top.owner.is_some(),
                _ => top.has_frame,
            };
            is_there && top.owner.is_none_or(|owner| is_shown(controls, owner))
        })
}

/// The Window that a root is over, or is.
fn window_of(controls: &HashMap<NodeId, Control>, root: NodeId) -> NodeId {
    let owner = |node: &NodeId| controls.get(node).and_then(|control| control.owner);
    std::iter::successors(Some(root), owner)
        .last()
        .unwrap_or(root)
}

/// The direction in which a ScrollView scrolls; any other control is never
/// scrolled.
fn axis(control: &Control) -> ScrollAxis {
    match control.properties.get(&PropertyId::Axis) {
        Some(Value::Enum(EnumValue::ScrollAxis(axis))) => *axis,
        _ => ScrollAxis::Vertical,
    }
}

/// The room for the bar of a ScrollView.
fn insets(control: &Control) -> Insets {
    if control.kind == WidgetKind::Tabs {
        let frame = metrics::TABS_FRAME;
        let insets = Insets::new(metrics::TAB_ROW, frame, frame, frame);
        return insets.unwrap_or_default();
    }
    let bar = match control.kind {
        WidgetKind::ScrollView | WidgetKind::List => metrics::SCROLL_BAR,
        _ => 0.0,
    };
    let insets = match axis(control) {
        ScrollAxis::Vertical => Insets::new(0.0, bar, 0.0, 0.0),
        ScrollAxis::Horizontal => Insets::new(0.0, 0.0, bar, 0.0),
    };
    insets.unwrap_or_default()
}

/// The furthest position of a ScrollView, 0 if its content fits.
fn end_of_scrolling(controls: &HashMap<NodeId, Control>, view: NodeId) -> f64 {
    let Some(control) = controls.get(&view) else {
        return 0.0;
    };
    if control.kind == WidgetKind::Table {
        let rows = control.rows.count as f64 * metrics::TABLE_ROW;
        return (rows + metrics::TABLE_HEADER - control.frame.height).max(0.0);
    }
    if control.kind == WidgetKind::List {
        let height = control.list.height.unwrap_or_default();
        return (control.list.count as f64 * height - control.frame.height).max(0.0);
    }
    let shown = Rect {
        width: control.frame.width - insets(control).right(),
        height: control.frame.height - insets(control).bottom(),
        ..control.frame
    };
    let children = control.children.iter().filter_map(|c| controls.get(c));
    let beyond = children.map(|child| match axis(control) {
        ScrollAxis::Vertical => child.frame.y + child.frame.height - shown.height,
        ScrollAxis::Horizontal => child.frame.x + child.frame.width - shown.width,
    });
    beyond.fold(0.0, f64::max)
}

fn rows_in_view(control: &Control) -> Range<usize> {
    if control.kind == WidgetKind::List {
        let height = control.list.height.unwrap_or_default();
        if height <= 0.0 || control.frame.height <= 0.0 {
            return 0..0;
        }
        let end = ((control.scrolled + control.frame.height) / height).ceil() as usize;
        let end = end.min(control.list.count);
        return ((control.scrolled / height) as usize).min(end)..end;
    }
    let height = control.frame.height - metrics::TABLE_HEADER;
    if height <= 0.0 || control.kind != WidgetKind::Table {
        return 0..0;
    }
    let end = ((control.scrolled + height) / metrics::TABLE_ROW).ceil() as usize;
    let end = end.min(control.rows.count);
    ((control.scrolled / metrics::TABLE_ROW) as usize).min(end)..end
}

/// The `width` of a TableColumn, and its `grow`.
fn column(control: &Control) -> (Option<f64>, f64) {
    let width = match control.properties.get(&PropertyId::Width) {
        Some(Value::Length(width)) => width.as_px(),
        _ => None,
    };
    let grow = match control.properties.get(&PropertyId::Grow) {
        Some(&Value::F64(grow)) => grow,
        _ => 0.0,
    };
    (width, grow)
}

/// The visible columns of a Table, or the visible pages of Tabs, in their order.
fn columns<'a>(
    controls: &'a HashMap<NodeId, Control>,
    table: &'a Control,
) -> impl Iterator<Item = (NodeId, &'a Control)> {
    let columns = table.children.iter();
    let columns = columns.filter_map(|column| Some((*column, controls.get(column)?)));
    columns.filter(|(_, column)| {
        column.properties.get(&PropertyId::Visible) != Some(&Value::Bool(false))
    })
}

/// Where the header of a TableColumn is in its Table.
fn header_frame(controls: &HashMap<NodeId, Control>, node: NodeId, control: &Control) -> Rect {
    let Some(table) = control.parent.and_then(|table| controls.get(&table)) else {
        return Rect::default();
    };
    let (nodes, sizes): (Vec<_>, Vec<_>) = columns(controls, table)
        .map(|(node, control)| (node, column(control)))
        .unzip();
    let widths = column_widths(&sizes, table.frame.width);
    let place = nodes.iter().position(|other| *other == node).unwrap_or(0);
    Rect {
        x: widths.iter().take(place).sum(),
        y: 0.0,
        width: widths.get(place).copied().unwrap_or(0.0),
        height: metrics::TABLE_HEADER,
    }
}

/// The size that shows all of a control's content at its current width.
fn content_size(controls: &HashMap<NodeId, Control>, control: &Control) -> Size {
    let frame = control.frame;
    match control.kind {
        WidgetKind::Window
        | WidgetKind::Dialog
        | WidgetKind::Column
        | WidgetKind::Row
        | WidgetKind::Tab
        | WidgetKind::Grid => {
            let padding = match control.properties.get(&PropertyId::Padding) {
                Some(Value::Insets(padding)) => *padding,
                _ => Default::default(),
            };
            let mut size = Size {
                width: padding.left() + padding.right(),
                height: padding.top() + padding.bottom(),
            };
            let children = control.children.iter().filter_map(|c| controls.get(c));
            let shown = children
                .filter(|c| c.properties.get(&PropertyId::Visible) != Some(&Value::Bool(false)));
            for child in shown {
                let right = child.frame.x + child.frame.width + padding.right();
                let bottom = child.frame.y + child.frame.height + padding.bottom();
                size = at_least(
                    size,
                    Size {
                        width: right,
                        height: bottom,
                    },
                );
            }
            size
        }
        // Scrolls its content, a ScrollView on its axis.
        WidgetKind::ScrollView => {
            let insets = insets(control);
            let children = control.children.iter().filter_map(|c| controls.get(c));
            let children = children
                .filter(|c| c.properties.get(&PropertyId::Visible) != Some(&Value::Bool(false)));
            let (mut width, mut height) = (0.0, 0.0);
            for child in children {
                width = child.frame.x + child.frame.width + insets.right();
                height = child.frame.y + child.frame.height + insets.bottom();
            }
            match axis(control) {
                ScrollAxis::Vertical => height = frame.height,
                ScrollAxis::Horizontal => width = frame.width,
            }
            Size { width, height }
        }
        // A Table scrolls in both directions. What sticks out of a page does so out of
        // the Tab.
        WidgetKind::TextInput
        | WidgetKind::TextArea
        | WidgetKind::Table
        | WidgetKind::List
        | WidgetKind::Tabs => Size {
            width: frame.width,
            height: frame.height,
        },
        WidgetKind::Label
        | WidgetKind::Button
        | WidgetKind::Checkbox
        | WidgetKind::Toggle
        | WidgetKind::Slider
        | WidgetKind::ProgressBar
        | WidgetKind::Image
        | WidgetKind::Select
        | WidgetKind::RadioGroup
        | WidgetKind::TableColumn
        | WidgetKind::Separator
        | WidgetKind::Menu
        | WidgetKind::MenuItem
        | WidgetKind::Message
        | WidgetKind::OpenDialog
        | WidgetKind::SaveDialog
        | WidgetKind::NativeHost => {
            metrics::natural(control.kind, &control.properties, Some(frame.width))
        }
    }
}

impl Backend for HeadlessBackend {
    fn info(&self) -> BackendInfo {
        BackendInfo {
            name: "headless",
            capabilities: &[
                Capability::MultipleWindows,
                Capability::Menus,
                Capability::FileDialogs,
                Capability::HostInput,
            ],
            layout: LayoutMode::Core,
        }
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        let requested = Arc::clone(&self.0.0.requested);
        let thread = self.0.0.thread.clone();
        Box::new(move || {
            requested.store(true, Ordering::SeqCst);
            thread.unpark();
        })
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        let headless = &self.0;
        let root = headless.root_with_focus();
        headless.0.applying.set(true);
        let result = ops.iter().try_for_each(|op| headless.apply_op(op));
        headless.0.applying.set(false);
        result?;
        let mut contents = headless.0.contents.borrow_mut();
        contents.retain(|host, _| headless.0.sink.check_host(*host).is_ok());
        drop(contents);
        // What moves keeps it within its window only.
        if headless.root_with_focus() != root {
            headless.0.focus.set(None);
        }
        headless.check_focus();
        headless.follow_dialogs();
        headless.check_focus();
        headless.limit_scrolling();
        let result = headless.keep_minimum_sizes();
        headless.report_rows();
        result
    }

    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        if let Some(content) = self.0.0.contents.borrow().get(&node) {
            return metrics::measure_content(content, request);
        }
        let controls = self.0.0.controls.borrow();
        if let Some(table) = controls.get(&node).filter(|c| c.kind == WidgetKind::Table) {
            let sizes: Vec<_> = columns(&controls, table).map(|(_, c)| column(c)).collect();
            return Size {
                width: match request {
                    MeasureRequest::MinContent => 0.0,
                    _ => column_widths(&sizes, 0.0).iter().sum(),
                },
                height: metrics::TABLE_HEADER + metrics::TABLE_ROWS * metrics::TABLE_ROW,
            };
        }
        if let Some(tabs) = controls.get(&node).filter(|c| c.kind == WidgetKind::Tabs) {
            // The row of tabs alone.
            let tabs = columns(&controls, tabs).map(|(_, tab)| {
                let size = metrics::measure(tab.kind, &tab.properties, request);
                size.width
            });
            return Size {
                width: tabs.sum(),
                height: metrics::TAB_ROW,
            };
        }
        controls.get(&node).map_or_else(Size::default, |control| {
            metrics::measure(control.kind, &control.properties, request)
        })
    }

    fn insets(&self, node: NodeId) -> Insets {
        let controls = self.0.0.controls.borrow();
        controls.get(&node).map(insets).unwrap_or_default()
    }

    fn focused(&self, root: NodeId) -> Option<NodeId> {
        self.0.focused_in(root)
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        self.0.observe(node)
    }

    fn decode_error(&self, _: NodeId) -> Option<ImageFileError> {
        None
    }

    fn is_current(&self, root: NodeId) -> bool {
        self.0.is_drawn(root)
    }

    fn request_drawing(&mut self, root: NodeId) {
        // A platform settles the sizes of its windows with a picture. The core
        // names a minimum size only when it changes, so this is where a window
        // that was widened grows to the one it has had. Fails only for a size
        // that is none, which the core does not give as a minimum.
        let _ = self.0.keep_minimum_sizes();
        self.0.want(root);
    }

    fn content_type(&self, node: NodeId) -> Option<String> {
        let contents = self.0.0.contents.borrow();
        contents.get(&node).map(|content| content.type_name.clone())
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        let headless = &self.0;
        let (kind, checked, frame) = {
            let controls = headless.0.controls.borrow();
            let control = controls.get(&node).ok_or(ActionError::StaleNode(node))?;
            if !is_shown(&controls, node) {
                return Err(ActionError::Hidden);
            }
            let is_enabled = !inherits_off(&controls, node, PropertyId::Enabled);
            if !is_enabled && !matches!(action, Action::ScrollTo | Action::ScrollToRow(_)) {
                return Err(ActionError::Disabled);
            }
            let checked = control.properties.get(&PropertyId::Checked);
            (
                control.kind,
                checked == Some(&Value::Bool(true)),
                control.frame,
            )
        };
        headless.outdate(node);
        let push = |event| headless.0.sink.push(event);
        match (action, kind) {
            (Action::Click, WidgetKind::Button | WidgetKind::TableColumn) => {
                push(InputEvent::Click { node })
            }
            (Action::Click, WidgetKind::MenuItem) => headless.choose_item(node)?,
            (Action::Click | Action::Toggle, WidgetKind::Checkbox | WidgetKind::Toggle) => {
                headless.write(node, PropertyId::Checked, Value::Bool(!checked));
            }
            (Action::SetValue(value), WidgetKind::TextInput | WidgetKind::TextArea) => {
                let checked = PropertyId::Value.check(value);
                checked.map_err(|error| ActionError::Failed(error.to_string()))?;
                headless.write(node, PropertyId::Value, value.clone());
            }
            (Action::SetValue(value), WidgetKind::Select | WidgetKind::RadioGroup) => {
                if !headless.has_option(node, value) {
                    return Err(ActionError::Failed("there is no such option".into()));
                }
                // Whoever chooses what is chosen already changes nothing.
                headless.write(node, PropertyId::Value, value.clone());
            }
            (Action::SetValue(value), WidgetKind::Slider) => headless.choose(node, value)?,
            (&Action::ShowPage(page), WidgetKind::Tabs) => headless.choose_page(node, page),
            (Action::SelectRows(rows), WidgetKind::Table) => headless.select_rows(node, rows),
            (&Action::ScrollToRow(row), WidgetKind::Table | WidgetKind::List) => {
                headless.scroll_to_row(node, row)
            }
            (Action::Submit, WidgetKind::TextInput) => push(InputEvent::Submit { node }),
            (Action::Submit, WidgetKind::Table) => push(InputEvent::Enter { node }),
            (
                Action::Focus,
                WidgetKind::Button
                | WidgetKind::TextInput
                | WidgetKind::TextArea
                | WidgetKind::Checkbox
                | WidgetKind::Toggle
                | WidgetKind::Slider
                | WidgetKind::Select
                | WidgetKind::Table
                | WidgetKind::List,
            ) => headless.0.focus.set(Some(node)),
            (Action::Focus, WidgetKind::Tabs) => {
                if headless
                    .control(node)
                    .is_none_or(|tabs| tabs.page.is_none())
                {
                    return Err(ActionError::Failed("the Tabs have no page".into()));
                }
                headless.0.focus.set(Some(node));
            }
            (Action::Focus, WidgetKind::RadioGroup) => {
                if !headless.has_options(node) {
                    return Err(ActionError::Failed("the RadioGroup has no options".into()));
                }
                headless.0.focus.set(Some(node));
            }
            (Action::Focus, WidgetKind::NativeHost) => {
                let contents = headless.0.contents.borrow();
                let reason = match contents.get(&node) {
                    None => "the NativeHost is empty",
                    Some(content) if !content.takes_focus => {
                        "nothing in the NativeHost takes the focus"
                    }
                    Some(_) => {
                        headless.0.focus.set(Some(node));
                        return Ok(());
                    }
                };
                return Err(ActionError::Failed(reason.into()));
            }
            (&Action::Answer(answer), WidgetKind::Message) => {
                // The core has asked its tree, and this is what the user sees.
                let is_there = headless.control(node).is_some_and(|message| {
                    message.value(answer.property()) != Some(&Value::String(String::new()))
                });
                if !is_there {
                    let reason = format!("the button {} is not shown", answer.name());
                    return Err(ActionError::Failed(reason));
                }
                push(InputEvent::Answer { node, answer });
            }
            (Action::ScrollTo, _) => headless.scroll_to(node),
            (Action::Close, _) if kind.is_window() => push(InputEvent::CloseRequested { node }),
            (&Action::Resize { width, height }, _) if kind.is_window() => {
                let wanted = |length: Option<f64>, current| {
                    length.map_or(current, |length| length.min(MAX_LENGTH))
                };
                let size = Size {
                    width: wanted(width, frame.width),
                    height: wanted(height, frame.height),
                };
                let resized = headless.resize(node, size);
                resized.map_err(|error| ActionError::Failed(error.to_string()))?;
            }
            _ => return Err(ActionError::Unsupported),
        }
        Ok(())
    }

    fn input(&mut self, node: NodeId, request: InputRequest) {
        self.0.outdate(node);
        match self.0.0.is_input_late.get() {
            true => self.0.0.inputs_asked.borrow_mut().push((node, request)),
            false => self.0.give_input(node, request),
        }
    }

    fn copy_text(&mut self, request: CopyRequest) {
        let reason = self.0.0.clipboard_refused.borrow().clone();
        match reason {
            Some(reason) => request.fail(reason),
            None => self.0.set_clipboard(request.text()),
        }
    }

    fn paste_text(&mut self, request: PasteRequest) {
        match self.0.0.is_clipboard_late.get() {
            true => self.0.0.clipboard_asked.borrow_mut().push(request),
            false => self.0.answer_paste(request),
        }
    }

    fn capture(&mut self, _: NodeId) -> Result<Image, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}
