//! An application on the GTK backend, with a tap on what passes between the
//! core and it, and waiting for conditions.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

use gtk4::glib;
use gtk4::prelude::*;
use nativane_core::{
    Action, ActionError, Application, Backend, BackendError, BackendInfo, CaptureError,
    CopyRequest, Event, EventKind, Image, ImageFileError, InputRequest, Insets, Length,
    MeasureRequest, NodeId, Observed, Op, PasteRequest, PropertyId, Rect, Size, Value, WidgetKind,
};
use nativane_gtk::{Gtk, GtkBackend};

const PATIENCE: Duration = Duration::from_secs(10);

static WARNINGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Runs a test on the GTK thread and fails it if GTK complains.
pub fn gtk_test(body: impl FnOnce() + Send + std::panic::UnwindSafe + 'static) {
    static LOG: Once = Once::new();
    gtk4::test_synced(move || {
        LOG.call_once(|| {
            glib::log_set_writer_func(|level, fields| {
                use glib::LogLevel::{Critical, Error, Warning};
                if matches!(level, Error | Critical | Warning) {
                    let message = fields.iter().find(|field| field.key() == "MESSAGE");
                    let message = message.and_then(|field| field.value_str());
                    let message = message.unwrap_or("(no message)").to_owned();
                    eprintln!("{level:?}: {message}");
                    WARNINGS.lock().unwrap().push(message);
                }
                glib::LogWriterOutput::Handled
            });
        });
        take_warnings();
        body();
        drain();
        assert_eq!(take_warnings(), Vec::<String>::new(), "GTK warnings");
    });
}

pub fn take_warnings() -> Vec<String> {
    std::mem::take(&mut *WARNINGS.lock().unwrap())
}

/// Handles what is waiting in the main context, without waiting for more.
fn drain() {
    let context = glib::MainContext::default();
    for _ in 0..1000 {
        if !context.iteration(false) {
            break;
        }
    }
}

/// Runs the main loop until `condition` holds.
#[track_caller]
pub fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let context = glib::MainContext::default();
    let start = Instant::now();
    let tick = glib::timeout_add_local(Duration::from_millis(5), || glib::ControlFlow::Continue);
    while !condition() {
        if start.elapsed() > PATIENCE {
            tick.remove();
            panic!("timed out waiting for {what}");
        }
        context.iteration(true);
    }
    tick.remove();
}

/// Changes something before each drawing of a window during the first half of the
/// animations of GTK's theme that have begun just now, and waits for their end. They take
/// 300 ms.
#[track_caller]
pub fn change_while_animated(window: &gtk4::Window, mut change: impl FnMut()) {
    const HALF: i64 = 200_000;
    let clock = window.frame_clock().unwrap();
    let now = Rc::new(Cell::new(None));
    let seen = Rc::clone(&now);
    let handler = clock.connect_after_paint(move |clock| seen.set(Some(clock.frame_time())));
    let mut first = None;
    loop {
        let last = now.get();
        first = first.or(last);
        let since = last.zip(first).map_or(0, |(last, first)| last - first);
        if since > 2 * HALF {
            break;
        }
        if since < HALF {
            change();
        }
        window.queue_draw();
        wait_until("the next frame", || now.get() != last);
    }
    clock.disconnect(handler);
}

/// Counts the keys that go down in a window or a popover, repeats as well. While a menu
/// is open, GTK gives them to its popover, and not to the window.
pub fn key_presses(window: &impl IsA<gtk4::Widget>) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let counted = Rc::clone(&count);
    keys.connect_key_pressed(move |_, _, _, _| {
        counted.set(counted.get() + 1);
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    count
}

/// What a test watches and tampers with.
#[derive(Default)]
pub struct Tap {
    /// The last frame of each node.
    pub frames: RefCell<HashMap<NodeId, Rect>>,
    pub parents: RefCell<HashMap<NodeId, NodeId>>,
    pub min_sizes: RefCell<HashMap<NodeId, Size>>,
    /// Ops to add to the next batch.
    pub extra: RefCell<Vec<Op>>,
    /// How many batches had frames.
    pub layouts: Cell<usize>,
}

struct Tapped {
    backend: GtkBackend,
    tap: Rc<Tap>,
}

impl Backend for Tapped {
    fn info(&self) -> BackendInfo {
        self.backend.info()
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        self.backend.turn_requester()
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        for op in ops {
            match *op {
                Op::SetFrame { node, frame } => {
                    self.tap.frames.borrow_mut().insert(node, frame);
                }
                Op::SetMinSize { node, size } => {
                    self.tap.min_sizes.borrow_mut().insert(node, size);
                }
                Op::Insert { parent, child, .. } => {
                    self.tap.parents.borrow_mut().insert(child, parent);
                }
                Op::Remove { child, .. } => {
                    self.tap.parents.borrow_mut().remove(&child);
                }
                _ => {}
            }
        }
        if ops.iter().any(|op| matches!(op, Op::SetFrame { .. })) {
            self.tap.layouts.set(self.tap.layouts.get() + 1);
        }
        let mut ops = ops.to_vec();
        ops.append(&mut self.tap.extra.borrow_mut());
        self.backend.apply(&ops)
    }

    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        self.backend.measure(node, request)
    }

    fn insets(&self, node: NodeId) -> Insets {
        self.backend.insets(node)
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        let observed = self.backend.observe(node);
        // The core asks the shorter question for what is in a row of a List.
        let focused = observed.as_ref().is_some_and(|observed| observed.focused);
        assert_eq!(
            self.backend.has_focus(node),
            focused,
            "has_focus of {node:?}"
        );
        observed
    }

    fn has_focus(&self, node: NodeId) -> bool {
        self.backend.has_focus(node)
    }

    fn focused(&self, root: NodeId) -> Option<NodeId> {
        self.backend.focused(root)
    }

    fn decode_error(&self, node: NodeId) -> Option<ImageFileError> {
        self.backend.decode_error(node)
    }

    fn is_current(&self, root: NodeId) -> bool {
        self.backend.is_current(root)
    }

    fn request_drawing(&mut self, root: NodeId) {
        self.backend.request_drawing(root);
    }

    fn content_type(&self, node: NodeId) -> Option<String> {
        self.backend.content_type(node)
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        self.backend.perform(node, action)
    }

    fn copy_text(&mut self, request: CopyRequest) {
        self.backend.copy_text(request);
    }

    fn input(&mut self, node: NodeId, request: InputRequest) {
        self.backend.input(node, request);
    }

    fn paste_text(&mut self, request: PasteRequest) {
        self.backend.paste_text(request);
    }

    fn capture(&mut self, node: NodeId) -> Result<Image, CaptureError> {
        self.backend.capture(node)
    }
}

pub struct Ui {
    pub app: Application,
    pub gtk: Gtk,
    pub tap: Rc<Tap>,
    /// The events of the nodes given to [`Ui::listen`], in order.
    pub events: Rc<RefCell<Vec<Event>>>,
}

pub type Set<'a> = &'a [(PropertyId, Value)];

impl Ui {
    pub fn new() -> Ui {
        let tap = Rc::new(Tap::default());
        let mut handle = None;
        let app = Application::new(|sink| {
            let backend = GtkBackend::new(sink)?;
            handle = Some(backend.handle());
            Ok(Tapped {
                backend,
                tap: Rc::clone(&tap),
            })
        });
        Ui {
            app: app.unwrap(),
            gtk: handle.unwrap(),
            tap,
            events: Rc::default(),
        }
    }

    /// A window of a fixed size.
    pub fn window(&self, width: f64, height: f64) -> NodeId {
        let window = self.app.create(WidgetKind::Window).unwrap();
        self.set(window, PropertyId::Width, px(width));
        self.set(window, PropertyId::Height, px(height));
        window
    }

    pub fn add(&self, parent: NodeId, kind: WidgetKind, set: Set) -> NodeId {
        let node = self.app.create(kind).unwrap();
        for (property, value) in set {
            self.set(node, *property, value.clone());
        }
        self.app.append(parent, node).unwrap();
        node
    }

    pub fn set(&self, node: NodeId, property: PropertyId, value: impl Into<Value>) {
        self.app.set(node, property, value).unwrap();
    }

    pub fn listen(&self, node: NodeId, kind: EventKind) {
        let events = Rc::clone(&self.events);
        self.app
            .set_handler(node, kind, move |event| {
                events.borrow_mut().push(event.clone());
            })
            .unwrap();
    }

    pub fn take_events(&self) -> Vec<(NodeId, EventKind, Option<Value>)> {
        let events = self.events.take().into_iter();
        events.map(|e| (e.node, e.kind, e.value)).collect()
    }

    pub fn value(&self, node: NodeId, property: PropertyId) -> Value {
        self.app.property(node, property).unwrap()
    }

    pub fn widget<W: IsA<gtk4::Widget>>(&self, node: NodeId) -> W {
        let widget = self.gtk.widget(node).unwrap();
        widget.downcast::<W>().expect("the control of another kind")
    }

    pub fn gtk_window(&self, window: NodeId) -> gtk4::Window {
        self.widget(window)
    }

    pub fn content(&self, window: NodeId) -> gtk4::Widget {
        let child = self.gtk_window(window).child().unwrap();
        // Below the menu bar of a Window.
        match child.downcast_ref::<gtk4::Box>() {
            Some(place) => place.last_child().unwrap(),
            None => child,
        }
    }

    /// Runs turns, and GTK until it has laid out and drawn every window.
    #[track_caller]
    pub fn settle(&self) {
        for _ in 0..3 {
            drain();
            for root in self.app.roots() {
                // A dialog for files has a window that is GTK's own business.
                let window = self.gtk.widget(root).unwrap().downcast::<gtk4::Window>();
                let Some(window) = window.ok().filter(|window| window.is_mapped()) else {
                    continue;
                };
                let clock = window.frame_clock().unwrap();
                let painted = Rc::new(Cell::new(false));
                let paint = Rc::clone(&painted);
                let handler = clock.connect_after_paint(move |_| paint.set(true));
                window.queue_draw();
                clock.request_phase(gtk4::gdk::FrameClockPhase::PAINT);
                wait_until("a frame", || painted.get());
                clock.disconnect(handler);
            }
        }
        assert_eq!(self.gtk.take_errors(), Vec::new(), "turn errors");
    }

    /// x, y, width and height in the window's content area, as GTK has them.
    pub fn place(&self, window: NodeId, node: NodeId) -> [f64; 4] {
        let widget: gtk4::Widget = self.widget(node);
        let bounds = widget.compute_bounds(&self.content(window)).unwrap();
        [bounds.x(), bounds.y(), bounds.width(), bounds.height()].map(f64::from)
    }

    /// The same, as the core computed them.
    pub fn core_place(&self, node: NodeId) -> [f64; 4] {
        let frames = self.tap.frames.borrow();
        let parents = self.tap.parents.borrow();
        let own = frames[&node];
        let (mut x, mut y) = (own.x, own.y);
        let mut above = parents.get(&node);
        while let Some(parent) = above {
            x += frames[parent].x;
            y += frames[parent].y;
            above = parents.get(parent);
        }
        [x, y, own.width, own.height]
    }

    /// Every given node is where the core put it, within a pixel.
    #[track_caller]
    pub fn assert_placed(&self, window: NodeId, nodes: &[NodeId]) {
        for &node in nodes {
            let (real, core) = (self.place(window, node), self.core_place(node));
            let is_near = real.iter().zip(core).all(|(a, b)| (a - b).abs() < 1.0);
            let kind = self.app.kind(node).unwrap();
            assert!(is_near, "{kind:?} is at {real:?}, not at {core:?}");
        }
    }

    /// The node begins this far below the top of the window.
    #[track_caller]
    pub fn assert_shown(&self, window: NodeId, node: NodeId, top: f64) {
        assert_eq!(self.place(window, node)[1], top);
    }

    pub fn content_size(&self, window: NodeId) -> [i32; 2] {
        let content = self.content(window);
        [content.width(), content.height()]
    }

    /// Resizes a window as the user does, as far as GTK lets them.
    pub fn resize(&self, window: NodeId, width: i32, height: i32) {
        self.gtk_window(window).set_default_size(width, height);
    }
}

impl Drop for Ui {
    /// Destroys what is left, so that no window outlives its test.
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        for root in self.app.roots() {
            let _ = self.app.destroy(root);
        }
        // GTK does not bear a loop inside its signals. The test has one later.
        if glib::main_depth() == 0 {
            drain();
        }
    }
}

pub fn px(pixels: f64) -> Value {
    Length::px(pixels).unwrap().into()
}

pub fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}
