//! A backend that keeps its controls in memory and checks what the core sends
//! as strictly as the documentation of `Backend` and `Op` allows.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nativane_core::{
    Action, ActionError, Application, Backend, BackendError, BackendInfo, Capability, CaptureError,
    Children, CopyRequest, Event, EventKind, Image, ImageFileError, InputEvent, InputRequest,
    InputSink, Insets, LayoutMode, MeasureRequest, NodeId, Observed, Op, PasteRequest, PropertyId,
    Rect, Size, TurnError, Value, WidgetKind,
};

/// An application on a recording backend.
pub struct Harness {
    pub app: Application,
    pub platform: Rc<Platform>,
}

/// The imitated platform: what the user sees and operates.
pub struct Platform {
    pub sink: InputSink,
    capabilities: &'static [Capability],
    controls: RefCell<HashMap<NodeId, Control>>,
    batches: RefCell<Vec<Vec<Op>>>,
    turn_requests: Arc<AtomicUsize>,
    /// Set while the backend changes controls, to tell its signals from the
    /// user's.
    applying: Cell<bool>,
    /// Whether the backend obeys rule 4.
    pub filters_echo: Cell<bool>,
    /// Makes the next `apply` fail.
    pub fails: Cell<bool>,
    /// Runs at the start of the next `apply` or `perform`.
    pub during_call: RefCell<Option<Box<dyn FnOnce()>>>,
    pub is_backend_dropped: Cell<bool>,
    pub focus: Cell<Option<NodeId>>,
    /// The nodes that were scrolled into view.
    pub shown: RefCell<Vec<NodeId>>,
    /// What it says when it is asked whether it has drawn.
    pub is_current: Cell<bool>,
    /// The roots that somebody has asked it to draw.
    pub wanted: RefCell<Vec<NodeId>>,
}

pub struct Control {
    pub kind: WidgetKind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub context_menu: Option<NodeId>,
    /// The Label whose `names` it is, and whether the name comes from it.
    pub named_by: Option<(NodeId, bool)>,
    pub properties: HashMap<PropertyId, Value>,
    /// Of a text control: the position of the caret in bytes.
    pub caret: usize,
    /// Of a text control: whether an input method is composing.
    pub composing: bool,
    /// Of Tabs: the page that they show.
    pub page: Option<NodeId>,
    /// Of a MenuItem: its `checked` was set.
    pub has_mark: bool,
}

impl Control {
    fn gets_box(&self, property: PropertyId) -> bool {
        self.kind == WidgetKind::MenuItem && property == PropertyId::Checked && !self.has_mark
    }
}

struct RecordingBackend(Rc<Platform>);

/// Tearing down controls may still run platform callbacks.
impl Drop for RecordingBackend {
    fn drop(&mut self) {
        let node = NodeId::new(0, 1).unwrap();
        self.0.sink.push(InputEvent::CloseRequested { node });
        assert_eq!(self.0.sink.run_turn(), Ok(()));
        assert!(self.0.sink.is_finished());
        self.0.is_backend_dropped.set(true);
    }
}

impl Harness {
    pub fn new() -> Harness {
        Harness::with_capabilities(&[Capability::MultipleWindows])
    }

    pub fn with_capabilities(capabilities: &'static [Capability]) -> Harness {
        let mut platform = None;
        let app = Application::new(|sink| {
            let shared = Rc::new(Platform::new(sink, capabilities));
            platform = Some(Rc::clone(&shared));
            Ok(RecordingBackend(shared))
        });
        Harness {
            app: app.unwrap(),
            platform: platform.unwrap(),
        }
    }

    /// Runs a turn that must succeed, checks that the mirror equals the tree,
    /// and returns the ops.
    pub fn turn(&self) -> Vec<Op> {
        self.app.run_turn().unwrap();
        self.check_mirror();
        self.platform.take_ops()
    }

    pub fn check_mirror(&self) {
        let app = &self.app;
        let controls = self.platform.controls.borrow();
        for (&node, control) in controls.iter() {
            assert_eq!(app.kind(node), Ok(control.kind));
            assert_eq!(app.parent(node), Ok(control.parent));
            assert_eq!(app.children(node).as_ref(), Ok(&control.children));
            if control.kind == WidgetKind::Tabs {
                assert_eq!(app.shown_page(node), Ok(control.page));
            }
            assert_eq!(app.context_menu(node), Ok(control.context_menu));
            if let Some((label, gives_name)) = control.named_by {
                let names = app.property(label, PropertyId::Names);
                assert_eq!(names, Ok(node.into()), "{label:?}");
                let has_own = self.value(node, PropertyId::AccessibleLabel) != "".into();
                let has_name = app.name(node).is_ok_and(|name| !name.is_empty());
                assert_eq!(gives_name, has_name && !has_own, "{node:?}");
            }
            for (&property, value) in &control.properties {
                // The backend is sent the page instead.
                if control.kind == WidgetKind::Tabs && property == PropertyId::Value {
                    continue;
                }
                // For the inspection alone.
                if matches!(property, PropertyId::HostedValue | PropertyId::KindName) {
                    continue;
                }
                // It holds keys, and the backend is sent the places of these.
                if matches!(property, PropertyId::Selection | PropertyId::RowHeight) {
                    continue;
                }
                if property == PropertyId::AccessibleLabel {
                    let name = app.name(node).map(Value::String);
                    assert_eq!(name.as_ref(), Ok(value));
                    continue;
                }
                // The backend is told of the node that has the name.
                if let Value::Node(None) = value {
                    let named = match app.property(node, property) {
                        Ok(Value::Node(named)) => named,
                        other => panic!("{other:?}"),
                    };
                    let told = |named| {
                        let by = controls[&named].named_by;
                        by.is_some_and(|(label, _)| label == node)
                    };
                    assert!(named.is_none_or(told), "{node:?} names {named:?}");
                    continue;
                }
                assert_eq!(app.property(node, property).as_ref(), Ok(value));
            }
        }
        for root in app.roots() {
            assert!(controls.contains_key(&root), "{root:?} was not sent");
        }
    }

    pub fn create(&self, kind: WidgetKind) -> NodeId {
        self.app.create(kind).unwrap()
    }

    /// A new node at the end of a parent.
    pub fn child(&self, parent: NodeId, kind: WidgetKind) -> NodeId {
        let node = self.create(kind);
        self.app.append(parent, node).unwrap();
        node
    }

    /// A window with a column, already sent to the backend.
    pub fn window(&self) -> (NodeId, NodeId) {
        let window = self.create(WidgetKind::Window);
        let column = self.child(window, WidgetKind::Column);
        self.turn();
        (window, column)
    }

    pub fn on(&self, node: NodeId, event: EventKind, handler: impl FnMut(&Event) + 'static) {
        self.app.set_handler(node, event, handler).unwrap();
    }

    /// Collects the events of a node.
    pub fn record(&self, node: NodeId, event: EventKind) -> Rc<RefCell<Vec<Option<Value>>>> {
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        self.on(node, event, move |event| {
            log.borrow_mut().push(event.value.clone());
        });
        events
    }

    pub fn is_alive(&self, node: NodeId) -> bool {
        self.app.kind(node).is_ok()
    }

    pub fn value(&self, node: NodeId, property: PropertyId) -> Value {
        self.app.property(node, property).unwrap()
    }
}

impl Platform {
    fn new(sink: InputSink, capabilities: &'static [Capability]) -> Platform {
        Platform {
            sink,
            capabilities,
            controls: RefCell::default(),
            batches: RefCell::default(),
            turn_requests: Arc::default(),
            applying: Cell::new(false),
            filters_echo: Cell::new(true),
            fails: Cell::new(false),
            during_call: RefCell::default(),
            is_backend_dropped: Cell::new(false),
            focus: Cell::new(None),
            shown: RefCell::default(),
            is_current: Cell::new(true),
            wanted: RefCell::default(),
        }
    }

    fn run_hook(&self) {
        let hook = self.during_call.take();
        if let Some(hook) = hook {
            hook();
        }
    }

    /// The batches since the last call.
    pub fn take_batches(&self) -> Vec<Vec<Op>> {
        self.batches.take()
    }

    pub fn take_ops(&self) -> Vec<Op> {
        self.take_batches().concat()
    }

    /// How often the core has requested a turn since the last call.
    pub fn take_turn_requests(&self) -> usize {
        self.turn_requests.swap(0, Ordering::SeqCst)
    }

    pub fn len(&self) -> usize {
        self.controls.borrow().len()
    }

    pub fn has(&self, node: NodeId) -> bool {
        self.controls.borrow().contains_key(&node)
    }

    pub fn control<T>(&self, node: NodeId, read: impl FnOnce(&mut Control) -> T) -> T {
        read(self.controls.borrow_mut().get_mut(&node).unwrap())
    }

    pub fn click(&self, node: NodeId) {
        self.sink.push(InputEvent::Click { node });
    }

    /// The user edits a control.
    pub fn edit(&self, node: NodeId, value: impl Into<Value>) {
        let property = self.edited_property(node).unwrap();
        self.control(node, |control| {
            self.write(node, control, property, value.into());
        });
    }

    /// The user chooses one of the pages of Tabs, if this is what the node is.
    pub fn choose_page(&self, node: NodeId, choice: usize) {
        let mut controls = self.controls.borrow_mut();
        let tabs = controls.get_mut(&node);
        if let Some(tabs) = tabs.filter(|tabs| tabs.kind == WidgetKind::Tabs)
            && let Some(&page) = tabs.children.get(choice)
        {
            tabs.page = Some(page);
            self.sink.push(InputEvent::ShowPage { node, page });
        }
    }

    /// The property the user can edit in a control, if it exists.
    pub fn edited_property(&self, node: NodeId) -> Option<PropertyId> {
        edited_property(self.controls.borrow().get(&node)?.kind)
    }

    /// What the toolkit does when a control gets a new value, from whomever:
    /// it changes the content and fires the change signal, to which the
    /// backend has connected its callback.
    fn write(&self, node: NodeId, control: &mut Control, property: PropertyId, value: Value) {
        control.properties.insert(property, value.clone());
        let is_echo = self.applying.get();
        if edited_property(control.kind) == Some(property) && !(is_echo && self.filters_echo.get())
        {
            self.sink.push(InputEvent::Edit { node, value });
        }
    }

    /// Applies a `Set` without the check that the core avoids needless ones.
    pub fn apply_value(&self, op: &Op) {
        if let Op::Set {
            node,
            property,
            value,
        } = op
        {
            self.applying.set(true);
            self.control(*node, |control| self.set(*node, control, *property, value));
            self.applying.set(false);
        }
    }

    fn apply_op(&self, op: &Op) -> Result<(), String> {
        let mut controls = self.controls.borrow_mut();
        let known = |controls: &HashMap<NodeId, Control>, node: NodeId| {
            let known = controls.contains_key(&node);
            known.then_some(()).ok_or(format!("{node:?} is unknown"))
        };
        match *op {
            Op::SetRows { node, .. }
            | Op::SetListRows { node, .. }
            | Op::SetClickable { node, .. } => {
                known(&controls, node)?;
            }
            Op::ShowPage { node, page } => {
                known(&controls, node)?;
                if let Some(control) = controls.get_mut(&node) {
                    let is_there = page.is_none_or(|page| control.children.contains(&page));
                    is_there
                        .then_some(())
                        .ok_or("it is no page of these Tabs")?;
                    control.page = page;
                }
            }
            Op::Create { node, kind } => {
                let properties = kind.properties().iter();
                let control = Control {
                    kind,
                    parent: None,
                    children: Vec::new(),
                    context_menu: None,
                    named_by: None,
                    properties: properties.map(|p| (*p, p.default_value())).collect(),
                    caret: 0,
                    composing: false,
                    page: None,
                    has_mark: false,
                };
                if controls.insert(node, control).is_some() {
                    return Err(format!("{node:?} is created twice"));
                }
            }
            Op::Set {
                node,
                property,
                ref value,
            } => {
                known(&controls, node)?;
                let control = controls.get_mut(&node).unwrap();
                match control.properties.get(&property) {
                    None => return Err(format!("{node:?} has no {property:?}")),
                    // The first `checked` of a MenuItem also tells that it has a box.
                    Some(old) if old == value && !control.gets_box(property) => {
                        return Err(format!("{node:?} has {property:?} = {value:?} already"));
                    }
                    Some(_) => {}
                }
                property.check(value).map_err(|error| error.to_string())?;
                control.has_mark |= control.gets_box(property);
                self.set(node, control, property, value);
            }
            Op::Insert {
                parent,
                child,
                index,
            } => {
                known(&controls, parent)?;
                known(&controls, child)?;
                if controls[&child].parent.is_some() {
                    return Err(format!("{child:?} already has a parent"));
                }
                let mut above = Some(parent);
                while let Some(node) = above {
                    if node == child {
                        return Err(format!("{child:?} would be its own ancestor"));
                    }
                    above = controls[&node].parent;
                }
                let is_item = |node: &NodeId| controls[node].kind.is_item();
                let above = &controls[&parent];
                let has_place = match above.kind.children() {
                    // The rows, which only the core puts into it.
                    Children::None => above.kind == WidgetKind::List,
                    // Its Menus come besides.
                    Children::One => !is_item(&child) || !above.children.iter().any(is_item),
                    Children::Any => true,
                };
                let control = controls.get_mut(&parent).unwrap();
                if index > control.children.len() || !has_place {
                    return Err(format!("{parent:?} takes no child at {index}"));
                }
                control.children.insert(index, child);
                controls.get_mut(&child).unwrap().parent = Some(parent);
            }
            Op::SetContextMenu { node, menu } => {
                known(&controls, node)?;
                let has_menu = controls[&node].context_menu.is_some();
                if let Some(menu) = menu {
                    known(&controls, menu)?;
                    let is_placed = controls.values().any(|c| c.context_menu == Some(menu));
                    if has_menu || is_placed || controls[&menu].parent.is_some() {
                        return Err(format!("{menu:?} cannot become the menu of {node:?}"));
                    }
                } else if !has_menu {
                    return Err(format!("{node:?} has no context menu"));
                }
                controls.get_mut(&node).unwrap().context_menu = menu;
            }
            Op::SetNamedBy {
                node,
                label,
                gives_name,
            } => {
                known(&controls, node)?;
                label.map_or(Ok(()), |label| known(&controls, label))?;
                let new = label.map(|label| (label, gives_name));
                let by = |of: Option<(NodeId, bool)>| of.map(|(label, _)| label);
                let old = controls[&node].named_by;
                let is_free = controls
                    .iter()
                    .all(|(of, c)| *of == node || label.is_none() || by(c.named_by) != label);
                let is_next = old != new && (by(old) == label || old.is_none() || label.is_none());
                if !is_free || !is_next || (label.is_none() && gives_name) {
                    return Err(format!("{node:?} cannot get the name of {label:?} now"));
                }
                controls.get_mut(&node).unwrap().named_by = new;
            }
            Op::Open { node, owner } => {
                known(&controls, node)?;
                known(&controls, owner)?;
            }
            Op::Remove { parent, child } => {
                known(&controls, parent)?;
                known(&controls, child)?;
                if controls[&child].parent != Some(parent) {
                    return Err(format!("{child:?} is not a child of {parent:?}"));
                }
                unlink(&mut controls, child);
            }
            Op::Destroy { node } => {
                known(&controls, node)?;
                if !controls[&node].children.is_empty() {
                    return Err(format!("{node:?} is destroyed before its children"));
                }
                let has_node = |c: &Control| c.context_menu == Some(node);
                if controls[&node].context_menu.is_some() || controls.values().any(has_node) {
                    return Err(format!("{node:?} is destroyed with a context menu"));
                }
                let is_named = |c: &Control| c.named_by.is_some_and(|(label, _)| label == node);
                if controls[&node].named_by.is_some() || controls.values().any(is_named) {
                    return Err(format!("{node:?} is destroyed with a name"));
                }
                unlink(&mut controls, node);
                controls.remove(&node);
            }
            Op::SetFrame { node, .. } | Op::SetMinSize { node, .. } => known(&controls, node)?,
        }
        Ok(())
    }

    /// The backend's half of rule 5: leave a text control alone that has the
    /// content already.
    fn set(&self, node: NodeId, control: &mut Control, property: PropertyId, value: &Value) {
        if control.properties.get(&property) == Some(value) {
            return;
        }
        if let (PropertyId::Value, Value::String(text)) = (property, value) {
            control.caret = text.len();
            control.composing = false;
        }
        self.write(node, control, property, value.clone());
    }
}

/// The property the user can edit in a control of this kind.
fn edited_property(kind: WidgetKind) -> Option<PropertyId> {
    // The user chooses a page of Tabs, and the core finds its name.
    let mut events = kind.events().iter().filter(|_| kind != WidgetKind::Tabs);
    events.find_map(|event| event.property)
}

fn unlink(controls: &mut HashMap<NodeId, Control>, child: NodeId) {
    if let Some(parent) = controls.get_mut(&child).and_then(|c| c.parent.take()) {
        let siblings = &mut controls.get_mut(&parent).unwrap().children;
        siblings.retain(|sibling| *sibling != child);
    }
}

impl Backend for RecordingBackend {
    fn info(&self) -> BackendInfo {
        BackendInfo {
            name: "recording",
            capabilities: self.0.capabilities,
            // The layout has its tests with the headless backend.
            layout: LayoutMode::Platform,
        }
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        let requests = Arc::clone(&self.0.turn_requests);
        Box::new(move || {
            requests.fetch_add(1, Ordering::SeqCst);
        })
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        if ops.is_empty() {
            return Err(BackendError::new("the batch is empty"));
        }
        self.0.run_hook();
        self.0.batches.borrow_mut().push(ops.to_vec());
        if self.0.fails.take() {
            return Err(BackendError::new("out of controls"));
        }
        self.0.applying.set(true);
        let result = ops.iter().try_for_each(|op| self.0.apply_op(op));
        self.0.applying.set(false);
        result.map_err(BackendError::new)
    }

    fn measure(&mut self, _: NodeId, _: MeasureRequest) -> Size {
        Size::default()
    }

    fn insets(&self, _: NodeId) -> Insets {
        Insets::default()
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        let controls = self.0.controls.borrow();
        controls.contains_key(&node).then(|| Observed {
            frame: Rect::default(),
            window_frame: Rect::default(),
            content_size: Size::default(),
            focused: self.0.focus.get() == Some(node),
        })
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        self.0.run_hook();
        match action {
            Action::Click => self.0.click(node),
            Action::SetValue(value) => self.0.edit(node, value.clone()),
            Action::Focus => self.0.focus.set(Some(node)),
            Action::ScrollTo => self.0.shown.borrow_mut().push(node),
            _ => return Err(ActionError::Unsupported),
        }
        Ok(())
    }

    fn decode_error(&self, _: NodeId) -> Option<ImageFileError> {
        None
    }

    fn is_current(&self, _: NodeId) -> bool {
        self.0.is_current.get()
    }

    fn request_drawing(&mut self, root: NodeId) {
        self.0.wanted.borrow_mut().push(root);
    }

    fn content_type(&self, _: NodeId) -> Option<String> {
        None
    }

    fn copy_text(&mut self, _: CopyRequest) {}

    /// Forgets to answer.
    fn input(&mut self, _: NodeId, _: InputRequest) {}

    fn paste_text(&mut self, _: PasteRequest) {}

    fn capture(&mut self, _: NodeId) -> Result<Image, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}

/// The test backend must not accept what the core must not send.
#[test]
fn the_recording_backend_checks_the_order_of_ops() {
    let harness = Harness::new();
    let (window, column) = harness.window();
    let new = NodeId::new(99, 1).unwrap();
    let kind = WidgetKind::Label;
    let property = PropertyId::Text;
    let refused = [
        vec![Op::Insert {
            parent: column,
            child: new,
            index: 0,
        }],
        vec![Op::Set {
            node: new,
            property,
            value: "x".into(),
        }],
        vec![Op::Destroy { node: window }],
        vec![Op::Destroy { node: new }],
        vec![Op::Create { node: column, kind }],
        vec![Op::Remove {
            parent: column,
            child: window,
        }],
        vec![
            Op::Create { node: new, kind },
            Op::Insert {
                parent: window,
                child: new,
                index: 1,
            },
        ],
    ];
    for ops in refused {
        let result = ops.iter().try_for_each(|op| harness.platform.apply_op(op));
        assert!(result.is_err(), "{ops:?}");
    }
}

/// The error of a turn that must fail because of the backend.
pub fn apply_error(result: Result<(), TurnError>) -> BackendError {
    match result {
        Err(TurnError::Apply(error)) => error,
        other => panic!("expected a failed apply, not {other:?}"),
    }
}
