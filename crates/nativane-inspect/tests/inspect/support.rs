//! An application on the headless backend that can be made to show other
//! frames than the core has asked for, and to take pictures.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

use nativane_core::{
    Action, ActionError, Application, Backend, BackendError, BackendInfo, Capability, CaptureError,
    CopyRequest, Image, ImageFileError, InputRequest, Insets, MeasureRequest, NodeId, Observed, Op,
    PasteRequest, PropertyId, Size, TurnError, Value, WidgetKind,
};
use nativane_headless::{Headless, HeadlessBackend};
use nativane_inspect::protocol::{Error, MethodResult, Outcome, Request, Response};
use nativane_inspect::{Handled, Handling, Progress, Waiting};

#[derive(Default)]
pub struct Tamper {
    pub shows: RefCell<HashMap<NodeId, Observed>>,
    pub picture: Cell<Option<&'static [u8]>>,
    /// Why the platform has no picture of any Image.
    pub decode_error: Cell<Option<ImageFileError>>,
    /// Without `multiple_windows`, as in a page, which refuses `resize`.
    pub in_a_page: Cell<bool>,
    /// Refuses `resize` as a backend does for an embedded Window.
    pub embedded: Cell<bool>,
    /// Takes `resize` and keeps the size, as GNOME does after the user has dragged the
    /// border of a Window.
    pub keeps_its_size: Cell<bool>,
}

struct Tampered(HeadlessBackend, Rc<Tamper>);

impl Backend for Tampered {
    fn info(&self) -> BackendInfo {
        let mut info = self.0.info();
        if self.1.picture.get().is_some() {
            info.capabilities = &[Capability::MultipleWindows, Capability::Screenshot];
        }
        if self.1.in_a_page.get() {
            info.capabilities = &[];
        }
        info
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        self.0.turn_requester()
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        self.0.apply(ops)
    }

    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size {
        self.0.measure(node, request)
    }

    fn insets(&self, node: NodeId) -> Insets {
        self.0.insets(node)
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        let shown = self.1.shows.borrow().get(&node).copied();
        shown.or_else(|| self.0.observe(node))
    }

    fn decode_error(&self, node: NodeId) -> Option<ImageFileError> {
        let error = self.1.decode_error.get();
        error.or_else(|| self.0.decode_error(node))
    }

    fn is_current(&self, root: NodeId) -> bool {
        self.0.is_current(root)
    }

    fn request_drawing(&mut self, root: NodeId) {
        self.0.request_drawing(root);
    }

    fn content_type(&self, node: NodeId) -> Option<String> {
        self.0.content_type(node)
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        let is_sized_around = self.1.in_a_page.get() || self.1.embedded.get();
        if is_sized_around && matches!(action, Action::Resize { .. }) {
            return Err(ActionError::Unsupported);
        }
        if self.1.keeps_its_size.get() && matches!(action, Action::Resize { .. }) {
            return Ok(());
        }
        self.0.perform(node, action)
    }

    fn input(&mut self, node: NodeId, request: InputRequest) {
        self.0.input(node, request);
    }

    fn copy_text(&mut self, request: CopyRequest) {
        self.0.copy_text(request);
    }

    fn paste_text(&mut self, request: PasteRequest) {
        self.0.paste_text(request);
    }

    fn capture(&mut self, _: NodeId) -> Result<Image, CaptureError> {
        let png = self.1.picture.get().ok_or(CaptureError::Unsupported)?;
        Ok(Image { png: png.to_vec() })
    }
}

/// The message of a request.
pub fn request(method: &str, params: &str) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#)
}

fn parse(method: &str, params: &str) -> Request {
    Request::parse(request(method, params).as_bytes()).unwrap()
}

/// A request that has been begun, with or without an answer yet.
pub struct Asked {
    handling: Handling,
    pub handled: Handled,
    pub responses: Receiver<Response>,
}

impl Asked {
    /// Whether it waits for the application to settle.
    pub fn is_settling(&self) -> bool {
        matches!(self.handled.progress, Progress::Settling)
    }

    /// What it waits for the platform with.
    pub fn waiting(&self) -> Option<&Waiting> {
        match &self.handled.progress {
            Progress::Drawing(waiting) => Some(waiting),
            _ => None,
        }
    }

    /// The loop of the platform runs a turn, and the request goes on.
    pub fn turn(&mut self, app: &Application) {
        let turn = app.run_turn();
        self.go_on(app, &turn);
    }

    /// The request goes on after a turn with this result.
    pub fn go_on(&mut self, app: &Application, turn: &Result<(), TurnError>) {
        self.handled = self.handling.go_on(app, turn);
    }

    /// The result, if the answer has been given.
    pub fn result(&self) -> Option<Result<MethodResult, Error>> {
        match self.responses.try_recv().ok()?.outcome {
            Outcome::Result(result) => Some(Ok(result)),
            Outcome::Error(error) => Some(Err(error)),
        }
    }
}

/// A request that was answered at once.
pub struct Answer {
    pub response: Response,
    pub turn: Result<(), TurnError>,
    pub turn_after_action: Option<TurnError>,
}

pub struct Ui {
    pub app: Application,
    pub headless: Headless,
    pub tamper: Rc<Tamper>,
    /// Whether requests no longer wait for the application to settle.
    pub is_late: Arc<AtomicBool>,
}

impl Ui {
    pub fn new() -> Ui {
        Ui::with_picture(None)
    }

    pub fn with_picture(picture: Option<&'static [u8]>) -> Ui {
        let tamper = Rc::new(Tamper::default());
        tamper.picture.set(picture);
        Ui::tampered(tamper)
    }

    /// Like the web backend, which shows one window inside a page.
    pub fn in_a_page() -> Ui {
        let tamper = Rc::new(Tamper::default());
        tamper.in_a_page.set(true);
        Ui::tampered(tamper)
    }

    fn tampered(tamper: Rc<Tamper>) -> Ui {
        let mut handle = None;
        let app = Application::new(|sink| {
            let (backend, headless) = HeadlessBackend::new(sink);
            handle = Some(headless);
            Ok(Tampered(backend, Rc::clone(&tamper)))
        });
        Ui {
            app: app.unwrap(),
            headless: handle.unwrap(),
            tamper,
            is_late: Arc::default(),
        }
    }

    /// A window with a column.
    pub fn window(&self, id: &str) -> (NodeId, NodeId) {
        let window = self.app.create(WidgetKind::Window).unwrap();
        self.set(window, PropertyId::Id, id);
        (window, self.add(window, WidgetKind::Column, "", ""))
    }

    /// A child with an id and, if it is not empty, a text.
    pub fn add(&self, parent: NodeId, kind: WidgetKind, id: &str, text: &str) -> NodeId {
        let node = self.app.create(kind).unwrap();
        self.set(node, PropertyId::Id, id);
        if !text.is_empty() {
            self.set(node, PropertyId::Text, text);
        }
        self.app.append(parent, node).unwrap();
        node
    }

    pub fn set(&self, node: NodeId, property: PropertyId, value: impl Into<Value>) {
        self.app.set(node, property, value).unwrap();
    }

    pub fn answer(&self, method: &str, params: &str) -> Answer {
        self.answer_to(parse(method, params))
    }

    pub fn answer_to(&self, request: Request) -> Answer {
        let mut asked = self.ask_for(request);
        let mut turn = std::mem::replace(&mut asked.handled.turn, Ok(()));
        while asked.is_settling() {
            asked.turn(&self.app);
            turn = turn.and(std::mem::replace(&mut asked.handled.turn, Ok(())));
        }
        assert!(asked.waiting().is_none());
        Answer {
            response: asked.responses.try_recv().unwrap(),
            turn,
            turn_after_action: asked.handled.turn_after_action,
        }
    }

    /// Like `answer`, but the answer may take until the application has settled and
    /// the platform has drawn.
    pub fn ask(&self, method: &str, params: &str) -> Asked {
        self.ask_for(parse(method, params))
    }

    fn ask_for(&self, request: Request) -> Asked {
        let (sender, responses) = channel();
        let is_late = Arc::clone(&self.is_late);
        let is_late = move || is_late.load(Ordering::Relaxed);
        let mut handling = Handling::new(request, is_late, move |response| {
            // Fails if the test has stopped listening, as a client may.
            let _ = sender.send(response);
        });
        let handled = handling.go_on(&self.app, &Ok(()));
        Asked {
            handling,
            handled,
            responses,
        }
    }

    pub fn call(&self, method: &str, params: &str) -> Result<MethodResult, Error> {
        let answer = self.answer(method, params);
        assert_eq!(answer.turn, Ok(()));
        match answer.response.outcome {
            Outcome::Result(result) => Ok(result),
            Outcome::Error(error) => Err(error),
        }
    }

    /// The path of each node that has a type of issue.
    pub fn issues(&self) -> Vec<(String, serde_json::Value)> {
        let Ok(MethodResult::Issues(found)) = self.call("issues", "{}") else {
            panic!("no issues");
        };
        let issues = found.issues.into_iter();
        issues
            .map(|found| {
                assert!(found.issue.message.ends_with('.'));
                let defect = serde_json::to_value(&found.issue.defect).unwrap();
                (found.path, defect)
            })
            .collect()
    }
}
