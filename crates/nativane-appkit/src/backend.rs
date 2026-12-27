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
    Action, ActionError, Application, Backend, BackendError, BackendInfo, Capability, CaptureError,
    Image, InputEvent, InputSink, LayoutMode, MeasureRequest, NodeId, Observed, Op, PropertyId,
    Rect, Size, TurnError, Value, WidgetKind,
};
use objc2::MainThreadMarker;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSAccessibility, NSResponder, NSView, NSWindow};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString};

use crate::controls::{self, Control, Look, Native, Rulers, area};
use crate::event_loop::{self, Requests};
use crate::scale::Scale;
use crate::sys::{self, Listener, Observer, TURNS};
use crate::window::Window;

thread_local! {
    /// The backends of this thread, for the menu.
    static BACKENDS: RefCell<Vec<Weak<Shared>>> = const { RefCell::new(Vec::new()) };
}

/// What the user does with a control or a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Click,
    Close,
}

pub(crate) struct Node {
    pub kind: WidgetKind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    /// As the core has sent it, but for a Window the size that it has.
    pub frame: Rect,
    pub has_frame: bool,
    pub visible: bool,
    enabled: bool,
    text: String,
    wraps: bool,
    label: String,
    description: String,
    padding: [f64; 4],
    /// Of a Label or Button that is or was in a window.
    control: Option<Control>,
    /// Of a Window.
    pub window: Option<Window>,
}

pub(crate) struct Shared {
    pub main: MainThreadMarker,
    pub sink: InputSink,
    pub requests: Arc<Requests>,
    pub nodes: RefCell<HashMap<NodeId, Node>>,
    /// The nodes of the controls and windows, by the address of the object.
    objects: RefCell<HashMap<usize, NodeId>>,
    listener: Retained<Listener>,
    rulers: Rulers,
    /// How many methods of [`Backend`] are running, `perform` not counted.
    pub busy: Cell<u32>,
    /// Whether `perform` is running.
    pub is_acting: Cell<bool>,
    /// How many times the core is being told a size.
    pub resizing: Cell<u32>,
    /// Real input that arrived during one of the methods.
    held: RefCell<Vec<(NodeId, Signal)>>,
    /// Controls and windows of nodes that are gone. AppKit may be in the middle of
    /// one of their methods, as when it follows the mouse on a button.
    dead: RefCell<Vec<Retained<NSResponder>>>,
    errors: RefCell<Vec<TurnError>>,
    on_error: RefCell<Option<ErrorHandler>>,
    has_failed: Cell<bool>,
    /// How many windows were made.
    pub windows_made: Cell<u64>,
    /// Where the next window goes. `None` before the first.
    pub next_place: Cell<Option<NSPoint>>,
}

type ErrorHandler = Rc<dyn Fn(&TurnError)>;

/// The backend to give to [`Application::new`], on the main thread.
pub struct AppKitBackend {
    shared: Rc<Shared>,
    /// Run the turns.
    _observers: [Observer; 2],
}

/// The handle to the side of AppKit of a backend: the windows, the controls and the
/// errors of the turns. It does not keep the backend alive.
#[derive(Clone)]
pub struct AppKit(Weak<Shared>);

impl AppKit {
    /// The window of a Window.
    pub fn window(&self, node: NodeId) -> Option<Retained<NSWindow>> {
        self.0.upgrade()?.window(node)
    }

    /// The control of a Label or Button. `None` for a Column or Row, which has none,
    /// and for a control that was in no window yet.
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

    /// Whether the loop for this application has to end.
    pub(crate) fn is_over(&self, app: &Application) -> bool {
        let shared = self.0.upgrade();
        shared.is_none_or(|shared| shared.has_failed.get()) || app.is_finished()
    }
}

fn retain(view: &NSView) -> Retained<NSView> {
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
                main,
                sink,
                requests: Arc::default(),
                nodes: RefCell::default(),
                objects: RefCell::default(),
                listener: Listener::new(main, Weak::clone(shared)),
                rulers: Rulers::new(main),
                busy: Cell::new(0),
                is_acting: Cell::new(false),
                resizing: Cell::new(0),
                held: RefCell::default(),
                dead: RefCell::default(),
                errors: RefCell::default(),
                on_error: RefCell::default(),
                has_failed: Cell::new(false),
                windows_made: Cell::new(0),
                next_place: Cell::new(None),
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
            let nodes = self.shared.nodes.take();
            for node in nodes.into_values() {
                self.shared.bury(node);
            }
            self.shared.dead.take();
        });
    }
}

/// Where a node is: in which window, and what is around it says of it.
struct Surroundings {
    /// The content view of the window.
    inside: Option<Retained<NSView>>,
    scale: Scale,
    /// The corner of the parent in the content area of the window.
    corner: (f64, f64),
    is_visible: bool,
    is_enabled: bool,
}

/// What a control has to follow.
struct Wanted {
    node: NodeId,
    look: Look,
    place: NSRect,
    is_visible: bool,
}

/// What a batch leaves to do once the state is that after it.
#[derive(Default)]
struct Batch {
    /// Nodes whose controls, or those in them, have to follow.
    changed: HashSet<NodeId>,
    /// Nodes that were put somewhere.
    inserted: Vec<NodeId>,
    /// Windows that something was taken out of.
    left: HashSet<NodeId>,
    /// Windows that get the size of their frame.
    sized: Vec<(NodeId, bool)>,
    /// Windows that are shown or hidden.
    toggled: Vec<NodeId>,
    destroyed: Vec<Node>,
}

impl Shared {
    // ----------------------------------------------------- the tree -----

    /// The root that a node is in.
    pub fn top(nodes: &HashMap<NodeId, Node>, node: NodeId) -> Option<NodeId> {
        nodes.get(&node)?;
        let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
        std::iter::successors(Some(node), parent).last()
    }

    pub fn window(&self, node: NodeId) -> Option<Retained<NSWindow>> {
        let nodes = self.nodes.borrow();
        Some(nodes.get(&node)?.window.as_ref()?.native.clone())
    }

    /// The node of a window or a control.
    pub fn node_of(&self, object: &AnyObject) -> Option<NodeId> {
        self.objects.borrow().get(&sys::number(object)).copied()
    }

    /// All Windows, the oldest first.
    pub fn windows(&self) -> Vec<(NodeId, Retained<NSWindow>)> {
        let nodes = self.nodes.borrow();
        let windows = nodes.iter();
        let mut windows: Vec<_> = windows
            .filter_map(|(node, entry)| Some((*node, entry.window.as_ref()?)))
            .collect();
        windows.sort_by_key(|(_, window)| window.number);
        let windows = windows.into_iter();
        windows
            .map(|(node, window)| (node, window.native.clone()))
            .collect()
    }

    fn surroundings(nodes: &HashMap<NodeId, Node>, node: NodeId) -> Surroundings {
        let mut around = Surroundings {
            inside: None,
            scale: Scale(1.0),
            corner: (0.0, 0.0),
            is_visible: true,
            is_enabled: true,
        };
        // A Window is around itself.
        let is_window = nodes.get(&node).is_some_and(|entry| entry.window.is_some());
        let mut above = if is_window {
            Some(node)
        } else {
            nodes.get(&node).and_then(|entry| entry.parent)
        };
        while let Some(entry) = above.and_then(|above| nodes.get(&above)) {
            if let Some(window) = &entry.window {
                around.inside = Some(window.content.clone());
                around.scale = window.scale;
                return around;
            }
            around.corner.0 += entry.frame.x;
            around.corner.1 += entry.frame.y;
            around.is_visible &= entry.visible;
            around.is_enabled &= entry.enabled;
            above = entry.parent;
        }
        // It is in no window.
        around.is_visible = false;
        around
    }

    /// Whether the user can reach a node: it is in a Window, and neither it nor
    /// what it is in is invisible or disabled. The Window itself may be hidden.
    fn is_reachable(&self, node: NodeId) -> bool {
        let nodes = self.nodes.borrow();
        let around = Self::surroundings(&nodes, node);
        let own = nodes.get(&node).map(|e| e.visible && e.enabled);
        around.is_visible && around.is_enabled && own == Some(true)
    }

    // -------------------------------------------------- the controls -----

    /// What the controls of a node and all in it have to follow, and the content view
    /// that they belong in.
    fn wanted(&self, node: NodeId) -> (Vec<Wanted>, Option<Retained<NSView>>) {
        let nodes = self.nodes.borrow();
        let around = Self::surroundings(&nodes, node);
        let mut all = Vec::new();
        let mut waiting = vec![(node, around.corner, around.is_visible, around.is_enabled)];
        while let Some((node, (x, y), is_visible, is_enabled)) = waiting.pop() {
            let Some(entry) = nodes.get(&node) else {
                continue;
            };
            // AppKit itself hides what is in a window that is hidden.
            let is_visible = is_visible && (entry.visible || entry.window.is_some());
            let is_enabled = is_enabled && entry.enabled;
            let corner = match entry.window {
                Some(_) => (0.0, 0.0),
                None => (x + entry.frame.x, y + entry.frame.y),
            };
            let children = entry.children.iter();
            waiting.extend(children.map(|child| (*child, corner, is_visible, is_enabled)));
            if matches!(entry.kind, WidgetKind::Label | WidgetKind::Button) {
                all.push(Wanted {
                    node,
                    look: Look {
                        text: entry.text.clone(),
                        wraps: entry.wraps,
                        is_enabled,
                        label: entry.label.clone(),
                        description: entry.description.clone(),
                    },
                    place: area(around.scale, corner, entry.frame),
                    is_visible,
                });
            }
        }
        (all, around.inside)
    }

    /// Has the controls of a node and all in it follow the state. A control is
    /// made when it is needed first.
    pub fn sync(&self, node: NodeId) {
        let (all, inside) = self.wanted(node);
        // What a control is told here calls nobody back.
        let mut nodes = self.nodes.borrow_mut();
        for wanted in all {
            let Some(entry) = nodes.get_mut(&wanted.node) else {
                continue;
            };
            if entry.control.is_none() && inside.is_none() {
                continue;
            }
            let look = wanted.look;
            let is_new = entry.control.is_none();
            let control = entry.control.get_or_insert_with(|| {
                let control = Control::new(self.main, entry.kind, look.clone(), &self.listener);
                let number = sys::number(control.native.view());
                self.objects.borrow_mut().insert(number, wanted.node);
                control
            });
            let is_same_text = control.look.text == look.text && control.look.wraps == look.wraps;
            control.update(look);
            if control.inside != inside {
                control.native.view().removeFromSuperview();
                sys::chain(control.native.view(), None);
                control.inside.clone_from(&inside);
            }
            if is_new || control.place != wanted.place || !is_same_text {
                control.place(wanted.place, &self.rulers);
            }
            if control.is_visible != wanted.is_visible {
                control.native.view().setHidden(!wanted.is_visible);
                control.is_visible = wanted.is_visible;
            }
        }
    }

    /// Puts the controls of a window into the order of the tree. It is the order in
    /// which they are drawn, in which Tab goes and in which a screen reader finds
    /// them.
    fn arrange(&self, window: NodeId) {
        let nodes = self.nodes.borrow();
        let Some(content) = nodes.get(&window).and_then(|e| e.window.as_ref()) else {
            return;
        };
        let content = &content.content;
        let mut views: Vec<&NSView> = Vec::new();
        let mut waiting = vec![window];
        while let Some(entry) = waiting.pop().and_then(|node| nodes.get(&node)) {
            views.extend(entry.control.as_ref().map(|control| control.native.view()));
            waiting.extend(entry.children.iter().rev());
        }
        let current = content.subviews().to_vec();
        let is_same = current.len() == views.len()
            && current
                .iter()
                .zip(&views)
                .all(|(a, b)| std::ptr::eq(&**a, *b));
        if !is_same {
            // It leaves alone what is there already, with the focus.
            content.setSubviews(&NSArray::from_slice(&views));
        }
        // In any case, as the view before one that is gone still leads to that.
        // The content view does not take the focus. It stands for the place before
        // the first control and after the last, where Tab begins.
        let mut last: &NSView = content;
        for view in views {
            sys::chain(last, Some(view));
            last = view;
        }
        sys::chain(last, Some(content));
    }

    /// Takes the control or the window of a node that is gone off the screen.
    fn bury(&self, node: Node) {
        let mut objects = self.objects.borrow_mut();
        let mut dead = self.dead.borrow_mut();
        if let Some(control) = node.control {
            let view = control.native.view();
            objects.remove(&sys::number(view));
            view.removeFromSuperview();
            sys::chain(view, None);
            dead.push(match control.native {
                Native::Label(label) => label.into_super().into_super().into_super(),
                Native::Button(button) => {
                    sys::silence(&button);
                    button.into_super().into_super().into_super()
                }
            });
        }
        if let Some(window) = node.window {
            objects.remove(&sys::number(&window.native));
            window.native.setDelegate(None);
            window.native.close();
            dead.push(window.native.into_super());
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
        for entry in self.nodes.borrow_mut().values_mut() {
            if let Some(control) = &mut entry.control {
                control.measure_again(&self.rulers);
            }
        }
        self.sink.invalidate_measurements();
    }

    // ------------------------------------------------------- the ops -----

    /// Changes the state, and notes what is to be done for it.
    fn change(&self, op: &Op, batch: &mut Batch) -> Result<(), BackendError> {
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
            Op::Remove { child, .. } => {
                self.unlink(child, batch);
                batch.changed.insert(child);
            }
            Op::Destroy { node } => {
                self.unlink(node, batch);
                batch
                    .destroyed
                    .extend(self.nodes.borrow_mut().remove(&node));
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
                    window.set_min_size(size);
                }
            }
        }
        Ok(())
    }

    fn create(&self, node: NodeId, kind: WidgetKind) -> Result<(), BackendError> {
        controls::check(kind)?;
        let window = (kind == WidgetKind::Window).then(|| {
            let window = Window::new(self.main, &self.listener, self.windows_made.get());
            self.windows_made.set(self.windows_made.get() + 1);
            let number = sys::number(&window.native);
            self.objects.borrow_mut().insert(number, node);
            window
        });
        let entry = Node {
            kind,
            parent: None,
            children: Vec::new(),
            frame: Rect::default(),
            has_frame: false,
            visible: true,
            enabled: true,
            text: String::new(),
            wraps: true,
            label: String::new(),
            description: String::new(),
            padding: [0.0; 4],
            control: None,
            window,
        };
        self.nodes.borrow_mut().insert(node, entry);
        Ok(())
    }

    fn set(&self, node: NodeId, property: PropertyId, value: &Value, batch: &mut Batch) {
        let is_on = *value == Value::Bool(true);
        let text = match value {
            Value::String(text) => text.as_str(),
            _ => "",
        };
        let mut nodes = self.nodes.borrow_mut();
        let Some(entry) = nodes.get_mut(&node) else {
            return;
        };
        match (property, value) {
            (PropertyId::Visible, _) => entry.visible = is_on,
            (PropertyId::Enabled, _) => entry.enabled = is_on,
            (PropertyId::Text, _) => entry.text = text.to_owned(),
            (PropertyId::Wrap, _) => entry.wraps = is_on,
            (PropertyId::AccessibleLabel, _) => entry.label = text.to_owned(),
            (PropertyId::AccessibleDescription, _) => entry.description = text.to_owned(),
            (PropertyId::Padding, Value::Insets(p)) => {
                // Only the inspection asks for it.
                entry.padding = [p.top(), p.right(), p.bottom(), p.left()];
                return;
            }
            (PropertyId::Title, _) => {}
            // The others are the business of the core.
            _ => return,
        }
        let Some(window) = &entry.window else {
            batch.changed.insert(node);
            return;
        };
        let string = NSString::from_str(text);
        let name = (!text.is_empty()).then_some(&*string);
        match property {
            PropertyId::Title => window.native.setTitle(&string),
            PropertyId::AccessibleLabel => window.native.setAccessibilityLabel(name),
            PropertyId::AccessibleDescription => window.native.setAccessibilityHelp(name),
            _ => batch.toggled.push(node),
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
            self.change(op, &mut batch)?;
        }
        self.drop_lost_focus();
        let topmost: Vec<NodeId> = {
            let nodes = self.nodes.borrow();
            let parent = |node: &NodeId| nodes.get(node).and_then(|entry| entry.parent);
            let is_covered = |node: &NodeId| {
                let mut above = std::iter::successors(parent(node), parent);
                above.any(|above| batch.changed.contains(&above))
            };
            let changed = batch.changed.iter();
            let changed = changed.filter(|node| nodes.contains_key(node) && !is_covered(node));
            changed.copied().collect()
        };
        topmost.into_iter().for_each(|node| self.sync(node));
        // Before a window is chained anew, which leaves out what is gone.
        batch.destroyed.into_iter().for_each(|node| self.bury(node));
        let mut windows = batch.left;
        {
            let nodes = self.nodes.borrow();
            let inserted = batch.inserted.iter();
            windows.extend(inserted.filter_map(|node| Self::top(&nodes, *node)));
        }
        windows.into_iter().for_each(|window| self.arrange(window));
        // At last, so that nobody sees a window that is not complete.
        for node in batch.toggled {
            self.toggle(node);
        }
        for (node, is_first) in batch.sized {
            self.size_window(node, is_first);
        }
        // Not while the core is being told a size: whoever does that sees to it.
        if self.resizing.get() == 0 {
            self.keep_minimum_sizes();
        }
        Ok(())
    }

    // ----------------------------------------------------- the focus -----

    /// The node of the control that has the focus in a window, or gets the keys once
    /// the user turns to the window. AppKit remembers it for each window.
    fn focus_in(&self, window: &NSWindow) -> Option<NodeId> {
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
            let is_kept =
                self.is_reachable(owner) && Self::top(&self.nodes.borrow(), owner) == Some(window);
            if !is_kept {
                native.makeFirstResponder(None);
            }
        }
    }

    fn give_focus(&self, node: NodeId) -> Result<(), ActionError> {
        let (window, view) = {
            let nodes = self.nodes.borrow();
            let window = Self::top(&nodes, node).and_then(|window| nodes.get(&window));
            let window = window.and_then(|window| Some(window.window.as_ref()?.native.clone()));
            let control = nodes.get(&node).and_then(|entry| entry.control.as_ref());
            let view = control.map(|control| retain(control.native.view()));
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
        if self.busy.get() > 0 {
            self.held.borrow_mut().push((node, signal));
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
        }
    }

    fn push(&self, node: NodeId, signal: Signal) {
        if self.nodes.borrow().contains_key(&node) {
            self.sink.push(match signal {
                Signal::Click => InputEvent::Click { node },
                Signal::Close => InputEvent::CloseRequested { node },
            });
        }
    }

    /// Runs a method of [`Backend`]. What the user does during it is pushed once
    /// it has returned.
    pub fn busy<T>(&self, work: impl FnOnce() -> T) -> T {
        self.busy.set(self.busy.get() + 1);
        let result = autoreleasepool(|_| work());
        self.busy.set(self.busy.get() - 1);
        if self.busy.get() == 0 && !self.held.borrow().is_empty() {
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

    fn place_in(nodes: &HashMap<NodeId, Node>, node: NodeId) -> Option<NSRect> {
        let entry = nodes.get(&node)?;
        if let Some(window) = &entry.window {
            return Some(NSRect::new(NSPoint::ZERO, window.size()));
        }
        // A control is where AppKit has it.
        if let Some(control) = &entry.control {
            return Some(control.seen());
        }
        let around = Self::surroundings(nodes, node);
        let (x, y) = around.corner;
        let corner = (x + entry.frame.x, y + entry.frame.y);
        Some(area(around.scale, corner, entry.frame))
    }

    fn observed(&self, node: NodeId) -> Option<Observed> {
        let nodes = self.nodes.borrow();
        let entry = nodes.get(&node)?;
        let top = nodes.get(&Self::top(&nodes, node)?)?;
        let window = top.window.as_ref()?;
        let around = Self::surroundings(&nodes, node);
        let is_shown = top.visible && top.has_frame && entry.visible && around.is_visible;
        if !is_shown {
            return None;
        }
        let place = Self::place_in(&nodes, node)?;
        let parent = NSPoint::new(
            around.scale.edge(around.corner.0),
            around.scale.edge(around.corner.1),
        );
        let frame = |x: f64, y: f64| Rect {
            x,
            y,
            width: place.size.width,
            height: place.size.height,
        };
        let content_size = match &entry.control {
            Some(control) => control.content_size(&self.rulers),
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
        let is_focused = entry.control.is_some() && self.focus_in(&window.native) == Some(node);
        Some(Observed {
            frame: frame(place.origin.x - parent.x, place.origin.y - parent.y),
            window_frame: frame(place.origin.x, place.origin.y),
            content_size,
            focused: is_focused,
        })
    }

    fn act(&self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        let (kind, button) = {
            let nodes = self.nodes.borrow();
            let entry = nodes.get(&node).ok_or(ActionError::StaleNode(node))?;
            let button = match entry.control.as_ref().map(|control| &control.native) {
                Some(Native::Button(button)) => Some(button.clone()),
                _ => None,
            };
            (entry.kind, button)
        };
        match (action, kind) {
            // Not `performClick`, which draws the button pressed first and lets time
            // pass.
            (Action::Click, WidgetKind::Button) => {
                let is_done = button.is_some_and(|button| sys::send_action(&button));
                if !is_done {
                    return Err(ActionError::Failed("the button has told nobody".into()));
                }
            }
            (Action::Focus, WidgetKind::Button) => self.give_focus(node)?,
            (Action::Close, WidgetKind::Window) => {
                if let Some(window) = self.window(node) {
                    window.performClose(None);
                }
            }
            (&Action::Resize { width, height }, WidgetKind::Window) => {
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
            name: "appkit",
            capabilities: &[Capability::MultipleWindows, Capability::Screenshot],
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
            let nodes = shared.nodes.borrow();
            let scale = Shared::surroundings(&nodes, node).scale;
            let control = nodes.get(&node).and_then(|entry| entry.control.as_ref());
            control.map_or_else(Size::default, |control| {
                control.measure(request, scale, &shared.rulers)
            })
        })
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        self.shared.busy(|| self.shared.observed(node))
    }

    fn is_current(&self, root: NodeId) -> bool {
        self.shared.is_drawn(root)
    }

    fn request_drawing(&mut self, root: NodeId) {
        self.shared.busy(|| self.shared.draw(root));
    }

    fn content_type(&self, _: NodeId) -> Option<String> {
        None
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        // Not busy: what the control says now is what the user would say.
        self.shared.flush();
        self.shared.is_acting.set(true);
        let result = autoreleasepool(|_| self.shared.act(node, action));
        self.shared.is_acting.set(false);
        result
    }

    fn capture(&mut self, node: NodeId) -> Result<Image, CaptureError> {
        self.shared.busy(|| self.shared.picture(node))
    }
}

/// A size of the core as AppKit has them.
pub(crate) fn logical(size: NSSize) -> Size {
    Size {
        width: size.width,
        height: size.height,
    }
}
