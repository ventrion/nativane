//! An application on the headless backend, with a tap on what passes between
//! the core and it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, Application, Backend, BackendError, BackendInfo, CaptureError,
    CopyRequest, Image, ImageFileError, InputRequest, InputSink, Insets, MeasureRequest, NodeId,
    Observed, Op, PasteRequest, PropertyId, Rect, Size, Value, WidgetKind,
};
use nativane_headless::{Headless, HeadlessBackend};

/// What a test watches and tampers with.
#[derive(Default)]
pub struct Tap {
    /// The nodes of the `measure` calls since the test last took them.
    pub measured: RefCell<Vec<NodeId>>,
    /// Replaces the answers for a node.
    pub answer: Cell<Option<(NodeId, Size)>>,
    /// Every batch since the test last took them.
    pub batches: RefCell<Vec<Vec<Op>>>,
    /// Changes a batch on its way to the backend, to imitate a broken core.
    pub sabotage: Cell<Option<Sabotage>>,
}

#[derive(Clone, Copy)]
pub enum Sabotage {
    /// Loses the frame of a node.
    Forget(NodeId),
    /// Sends the last frame of a batch twice, in a batch of its own.
    Repeat,
}

/// Passes everything on to the headless backend, and refuses a frame or a
/// minimum size that the backend has already.
struct Tapped {
    backend: HeadlessBackend,
    tap: Rc<Tap>,
    frames: HashMap<NodeId, Rect>,
    min_sizes: HashMap<NodeId, Size>,
    headless: Headless,
}

impl Tapped {
    fn check(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        for op in ops {
            let is_unchanged = match *op {
                Op::SetFrame { node, frame } => self.frames.insert(node, frame) == Some(frame),
                Op::SetMinSize { node, size } => self.min_sizes.insert(node, size) == Some(size),
                Op::Destroy { node } => {
                    self.frames.remove(&node);
                    self.min_sizes.remove(&node);
                    false
                }
                _ => false,
            };
            if is_unchanged {
                return Err(BackendError::new(format!("unchanged: {op:?}")));
            }
        }
        Ok(())
    }

    /// A size that the backend reports is the frame it has.
    fn take_reported_sizes(&mut self) {
        for (&node, frame) in &mut self.frames {
            if let Some(control) = self.headless.control(node)
                && control.parent.is_none()
            {
                *frame = control.frame;
            }
        }
    }
}

impl Backend for Tapped {
    fn info(&self) -> BackendInfo {
        self.backend.info()
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        self.backend.turn_requester()
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        self.tap.batches.borrow_mut().push(ops.to_vec());
        let mut ops = ops.to_vec();
        let mut again = None;
        match self.tap.sabotage.get() {
            Some(Sabotage::Forget(lost)) => {
                ops.retain(|op| !matches!(op, Op::SetFrame { node, .. } if *node == lost));
            }
            Some(Sabotage::Repeat) => {
                again = ops
                    .iter()
                    .rfind(|op| matches!(op, Op::SetFrame { .. }))
                    .cloned();
            }
            None => {}
        }
        self.take_reported_sizes();
        self.check(&ops)?;
        self.backend.apply(&ops)?;
        if let Some(again) = again {
            self.check(&[again])?;
        }
        Ok(())
    }

    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        self.tap.measured.borrow_mut().push(node);
        match self.tap.answer.get() {
            Some((of, size)) if of == node => size,
            _ => self.backend.measure(node, request),
        }
    }

    fn insets(&self, node: NodeId) -> Insets {
        self.backend.insets(node)
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        self.backend.observe(node)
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
    pub headless: Headless,
    pub tap: Rc<Tap>,
    /// For input that the headless platform would not cause.
    pub sink: InputSink,
}

pub type Set<'a> = &'a [(PropertyId, Value)];

impl Ui {
    pub fn new() -> Ui {
        let tap = Rc::new(Tap::default());
        let mut handle = None;
        let app = Application::new(|sink| {
            let (backend, headless) = HeadlessBackend::new(sink.clone());
            handle = Some((headless.clone(), sink));
            Ok(Tapped {
                backend,
                tap: Rc::clone(&tap),
                frames: HashMap::new(),
                min_sizes: HashMap::new(),
                headless,
            })
        });
        let (headless, sink) = handle.unwrap();
        Ui {
            app: app.unwrap(),
            headless,
            tap,
            sink,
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

    pub fn run(&self) {
        self.headless.run().unwrap();
    }

    /// x, y, width and height, as the control has them.
    pub fn frame(&self, node: NodeId) -> [f64; 4] {
        let frame = self.headless.control(node).unwrap().frame;
        [frame.x, frame.y, frame.width, frame.height]
    }

    pub fn size(&self, node: NodeId) -> [f64; 2] {
        let [_, _, width, height] = self.frame(node);
        [width, height]
    }
}

pub fn px(pixels: f64) -> nativane_core::Length {
    nativane_core::Length::px(pixels).unwrap()
}

pub fn text(text: &str) -> (PropertyId, Value) {
    (PropertyId::Text, text.into())
}

pub fn number(property: PropertyId, number: f64) -> (PropertyId, Value) {
    (property, number.into())
}

pub fn length(property: PropertyId, pixels: f64) -> (PropertyId, Value) {
    (property, px(pixels).into())
}

pub fn size(width: f64, height: f64) -> Size {
    Size { width, height }
}
