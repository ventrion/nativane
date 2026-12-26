//! An application on the headless backend that can be made to show other
//! frames than the core has asked for, and to take pictures.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use nativane_core::{
    Action, ActionError, Application, Backend, BackendError, BackendInfo, Capability, CaptureError,
    Image, MeasureRequest, NodeId, Observed, Op, PropertyId, Size, Value, WidgetKind,
};
use nativane_headless::{Headless, HeadlessBackend};
use nativane_inspect::protocol::{Error, MethodResult, Outcome, Request};
use nativane_inspect::{Answer, handle};

#[derive(Default)]
pub struct Tamper {
    pub shows: RefCell<HashMap<NodeId, Observed>>,
    pub picture: Cell<Option<&'static [u8]>>,
}

struct Tampered(HeadlessBackend, Rc<Tamper>);

impl Backend for Tampered {
    fn info(&self) -> BackendInfo {
        let mut info = self.0.info();
        if self.1.picture.get().is_some() {
            info.capabilities = &[Capability::MultipleWindows, Capability::Screenshot];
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

    fn observe(&self, node: NodeId) -> Option<Observed> {
        let shown = self.1.shows.borrow().get(&node).copied();
        shown.or_else(|| self.0.observe(node))
    }

    fn content_type(&self, node: NodeId) -> Option<String> {
        self.0.content_type(node)
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        self.0.perform(node, action)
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

pub struct Ui {
    pub app: Application,
    pub headless: Headless,
    pub tamper: Rc<Tamper>,
}

impl Ui {
    pub fn new() -> Ui {
        Ui::with_picture(None)
    }

    pub fn with_picture(picture: Option<&'static [u8]>) -> Ui {
        let tamper = Rc::new(Tamper::default());
        tamper.picture.set(picture);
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
        let request = request(method, params);
        handle(&self.app, Request::parse(request.as_bytes()).unwrap())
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
