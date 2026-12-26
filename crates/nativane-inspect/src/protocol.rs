//! The messages: JSON-RPC 2.0, one message per line, as section 7 of the
//! architecture document describes them.
//!
//! Every request has an id and gets exactly one response. There are no
//! notifications and no batches.

use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value as Json;

/// What an error's `code` can be, apart from the standard ones of JSON-RPC.
pub mod codes {
    /// The message is not JSON.
    pub const PARSE_ERROR: i32 = -32700;
    /// The message is JSON but no request.
    pub const INVALID_REQUEST: i32 = -32600;
    /// There is no such method.
    pub const METHOD_NOT_FOUND: i32 = -32601;
    /// The method does not take these parameters.
    pub const INVALID_PARAMS: i32 = -32602;
    /// The request was made from inside a turn.
    pub const INTERNAL_ERROR: i32 = -32603;
    /// No node has the id or path.
    pub const TARGET_NOT_FOUND: i32 = -32001;
    /// The target fits several nodes; `data.paths` lists them.
    pub const TARGET_AMBIGUOUS: i32 = -32002;
    /// The application cannot do this; `data.reason` says why.
    pub const REFUSED: i32 = -32003;
    /// The application did not answer in time.
    pub const TIMED_OUT: i32 = -32004;
    /// The application is ending.
    pub const APPLICATION_ENDED: i32 = -32005;
    /// The message is longer than the limit.
    pub const MESSAGE_TOO_LONG: i32 = -32006;
    /// Too many clients are connected.
    pub const TOO_MANY_CONNECTIONS: i32 = -32007;
}

/// The version of JSON-RPC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Version {
    /// The only one.
    #[default]
    #[serde(rename = "2.0")]
    V2,
}

/// Chosen by the client; the response repeats it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Id {
    /// A number.
    Number(serde_json::Number),
    /// A string.
    String(String),
}

/// What a client sends.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Request {
    /// Always "2.0".
    pub jsonrpc: Version,
    /// Required, there are no notifications.
    pub id: Id,
    /// The method with its parameters.
    #[serde(flatten)]
    pub call: Call,
}

/// The method with its parameters.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum Call {
    /// All roots with their nodes. The result is a `Tree`.
    Tree,
    /// One node with its subtree. The result is a `Node`.
    Node(NodeParams),
    /// All issues in the application. The result is an `Issues`.
    Issues,
    /// Does what a user would do, and returns after the application has
    /// settled. The result is an `ActionResult`.
    Action(ActionParams),
    /// A picture of a node. The result is a `Screenshot`.
    Screenshot(ScreenshotParams),
}

/// Parameters of `node`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NodeParams {
    /// The id or the path of a node.
    pub target: String,
}

/// Parameters of `action`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActionParams {
    /// The id or the path of a node.
    pub target: String,
    /// What to do.
    pub action: ActionKind,
    /// The new value, for `set_value` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Scalar>,
}

/// Parameters of `screenshot`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotParams {
    /// The id or the path of a node. Not needed if there is only one root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// What a user can do to a control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// Activate it, like a click with the pointer.
    Click,
    /// Replace the content of a control, as typing would.
    SetValue,
    /// Change a check mark to the other state.
    Toggle,
    /// Confirm the input, like the Enter key.
    Submit,
    /// Give it the keyboard focus.
    Focus,
    /// Ask to close a window, like its close button.
    Close,
}

/// A value to set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Scalar {
    /// A truth value.
    Bool(bool),
    /// A number.
    Number(f64),
    /// A text.
    String(String),
}

/// What the application answers.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Response {
    /// Always "2.0".
    pub jsonrpc: Version,
    /// The id of the request; null if it could not be read.
    pub id: Option<Id>,
    /// Either `result` or `error`.
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// Either `result` or `error`.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// What the method returns.
    Result(MethodResult),
    /// Why it did not succeed.
    Error(Error),
}

/// What a method returns.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum MethodResult {
    /// Of `tree`.
    Tree(Tree),
    /// Of `node`.
    Node(Node),
    /// Of `issues`.
    Issues(Issues),
    /// Of `action`.
    Action(ActionResult),
    /// Of `screenshot`.
    Screenshot(Screenshot),
}

/// Why a request did not succeed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    /// The kind of error. -32700, -32600, -32601, -32602 and -32603 are those
    /// of JSON-RPC. -32001: no node has the target. -32002: the target fits
    /// several nodes, which `data.paths` lists. -32003: the application cannot
    /// do this, for the reason in `data.reason`. -32004: it did not answer in
    /// time. -32005: it is ending. -32006: the message is too long. -32007:
    /// too many clients are connected.
    pub code: i32,
    /// What is wrong, for a person or an agent.
    pub message: String,
    /// Details for a program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<ErrorData>,
}

/// Details of an error for a program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorData {
    /// With code -32003.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Refusal>,
    /// The nodes the target fits, with code -32002.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
}

/// Why the application cannot do something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The node or an ancestor is invisible.
    Hidden,
    /// The node or an ancestor is disabled.
    Disabled,
    /// The control has no such operation, or the backend no such capability.
    Unsupported,
    /// The application did not settle, so that the control is not up to date.
    NotReady,
    /// The platform failed.
    Failed,
}

/// The result of `tree`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Tree {
    /// The name of the program, where the platform has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The backend, such as `gtk4`.
    pub backend: String,
    /// The windows, and other nodes without a parent that are shown.
    pub roots: Vec<Node>,
}

/// A node as it is now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Node {
    /// The id the application has given it; empty if none. Not necessarily
    /// unique.
    pub id: String,
    /// Names exactly this node, as long as the tree does not change.
    pub path: String,
    /// The widget kind, such as `Button`.
    pub kind: String,
    /// Whether the node and all its ancestors are visible.
    pub visible: bool,
    /// Whether the node and all its ancestors are enabled.
    pub enabled: bool,
    /// Whether it has the keyboard focus.
    pub focused: bool,
    /// Where the platform really shows the node, relative to its parent; null
    /// if it does not show it.
    pub frame: Option<Frame>,
    /// The same relative to the content area of its window.
    pub window_frame: Option<Frame>,
    /// The node's own properties that differ from the default, and always the
    /// one that the user edits (`value`, `checked`).
    pub properties: BTreeMap<String, PropertyValue>,
    /// What is wrong with the node.
    pub issues: Vec<Issue>,
    /// The nodes in it, in order.
    pub children: Vec<Node>,
}

/// A rectangle in logical pixels: x, y, width, height. Rounded to hundredths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(from = "[Pixels; 4]", into = "[Pixels; 4]")]
pub struct Frame {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

impl From<[Pixels; 4]> for Frame {
    fn from([x, y, width, height]: [Pixels; 4]) -> Self {
        Frame {
            x: x.0,
            y: y.0,
            width: width.0,
            height: height.0,
        }
    }
}

impl From<Frame> for [Pixels; 4] {
    fn from(frame: Frame) -> Self {
        [frame.x, frame.y, frame.width, frame.height].map(Pixels)
    }
}

/// A length in logical pixels, which is written rounded to hundredths and
/// without a fraction if it is whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct Pixels(pub f64);

impl Pixels {
    /// The number that is written. One that is not finite, which only a broken
    /// backend reports, has no JSON and counts as zero.
    fn rounded(self) -> f64 {
        let rounded = (self.0 * 100.0).round() / 100.0;
        if rounded.is_finite() { rounded } else { 0.0 }
    }
}

impl std::fmt::Display for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.rounded().fmt(f)
    }
}

impl Serialize for Pixels {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_number(&self.rounded(), serializer)
    }
}

impl JsonSchema for Pixels {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Pixels".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        schemars::json_schema!({ "type": "number" })
    }
}

/// Writes 20 and not 20.0.
fn serialize_number<S: Serializer>(number: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    const EXACT: f64 = (1_u64 << 53) as f64;
    if number.fract() == 0.0 && number.abs() < EXACT {
        serializer.serialize_i64(*number as i64)
    } else {
        serializer.serialize_f64(*number)
    }
}

/// The value of a property. An enum value is a string, insets are top, right,
/// bottom and left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PropertyValue {
    /// A truth value.
    Bool(bool),
    /// A number.
    Number(#[serde(serialize_with = "serialize_number")] f64),
    /// A text or the name of an enum value.
    String(String),
    /// Distances from the four edges.
    Insets([Pixels; 4]),
}

/// A defect that the inspection has found by itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Issue {
    /// The defect with its numbers.
    #[serde(flatten)]
    pub defect: Defect,
    /// What is wrong and what to change, in one sentence.
    pub message: String,
}

/// The type of an issue, with its numbers in logical pixels. Geometry has a
/// tolerance of one pixel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Defect {
    /// The text does not fit into its control.
    TextClipped {
        /// The width the text needs.
        required_width: Pixels,
        /// The height the text needs at the actual width.
        required_height: Pixels,
        /// The width of the control.
        actual_width: Pixels,
        /// The height of the control.
        actual_height: Pixels,
    },
    /// A node sticks out of its parent. Reported once for each parent and
    /// side, at the child that sticks out furthest.
    Overflow {
        /// On which side.
        side: Side,
        /// How far.
        amount: Pixels,
        /// How many children of the parent stick out on this side.
        children: usize,
    },
    /// A control, or a leaf with content, is less than one pixel wide or high.
    ZeroSize {
        /// Its width.
        width: Pixels,
        /// Its height.
        height: Pixels,
    },
    /// Several nodes have the same id. Reported once, at the first one shown.
    DuplicateId {
        /// All nodes with the id, also invisible ones.
        paths: Vec<String>,
    },
    /// A control has neither a text nor an accessible label.
    MissingAccessibleName,
    /// The platform shows the node elsewhere than the layout has put it.
    FrameMismatch {
        /// The frame that the layout has computed.
        expected: Frame,
        /// The frame that the platform shows.
        actual: Frame,
    },
}

/// A side of a rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// The left one.
    Left,
    /// The top one.
    Top,
    /// The right one.
    Right,
    /// The bottom one.
    Bottom,
}

/// The result of `issues`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Issues {
    /// In the order of the tree.
    pub issues: Vec<FoundIssue>,
}

/// An issue and the node that has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FoundIssue {
    /// The id of the node; empty if none.
    pub id: String,
    /// The path of the node.
    pub path: String,
    /// The kind of the node.
    pub kind: String,
    /// The issue.
    #[serde(flatten)]
    pub issue: Issue,
}

/// The result of `action`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ActionResult {
    /// The node as it is now that the application has settled; null if it is
    /// gone.
    pub node: Option<Node>,
    /// The action was performed, but handling it failed or did not come to an
    /// end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_error: Option<String>,
}

/// The result of `screenshot`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Screenshot {
    /// A PNG file in Base64.
    #[serde(with = "base64_bytes")]
    #[schemars(with = "String", extend("contentEncoding" = "base64", "contentMediaType" = "image/png"))]
    pub png: Vec<u8>,
}

mod base64_bytes {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize as _, Deserializer, Serializer, de::Error as _};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD.decode(text).map_err(D::Error::custom)
    }
}

/// The published JSON Schema of all messages.
pub fn schema() -> Schema {
    /// A message of the Nativane inspection protocol. The transport carries one
    /// message per line.
    #[derive(JsonSchema)]
    #[serde(untagged)]
    #[allow(dead_code)]
    enum Message {
        Request(Request),
        Response(Response),
    }
    // Describes what is written, so a member that is always there is required.
    let settings = schemars::generate::SchemaSettings::draft2020_12().for_serialize();
    settings.into_generator().into_root_schema_for::<Message>()
}

impl Error {
    /// An error without details.
    pub fn new(code: i32, message: impl Into<String>) -> Error {
        Error {
            code,
            message: message.into(),
            data: None,
        }
    }
}

impl Response {
    /// The answer to the request with this id.
    pub fn new(id: Option<Id>, result: Result<MethodResult, Error>) -> Response {
        Response {
            jsonrpc: Version::V2,
            id,
            outcome: match result {
                Ok(result) => Outcome::Result(result),
                Err(error) => Outcome::Error(error),
            },
        }
    }

    /// The message, without a line break.
    pub fn to_json(&self) -> String {
        // Nothing here fails to serialize: keys are strings, numbers finite.
        serde_json::to_string(self).unwrap_or_default()
    }
}

impl Request {
    /// Reads a message. The error is the response to one that is no valid
    /// request.
    pub fn parse(message: &[u8]) -> Result<Request, Box<Response>> {
        let mut id = None;
        let call = parse_call(message, &mut id);
        match (call, id) {
            (Ok(call), Some(id)) => Ok(Request {
                jsonrpc: Version::V2,
                id,
                call,
            }),
            (Err(error), id) => Err(Box::new(Response::new(id, Err(error)))),
            (Ok(_), None) => {
                let message = "the request needs an \"id\", a number or a string";
                let error = Error::new(codes::INVALID_REQUEST, message);
                Err(Box::new(Response::new(None, Err(error))))
            }
        }
    }
}

fn parse_call(message: &[u8], id: &mut Option<Id>) -> Result<Call, Error> {
    let invalid = |message| Error::new(codes::INVALID_REQUEST, message);
    let message: Json = serde_json::from_slice(message)
        .map_err(|error| Error::new(codes::PARSE_ERROR, format!("this is no JSON: {error}")))?;
    let Json::Object(mut message) = message else {
        return Err(invalid(
            "a request is one JSON object; there are no batches",
        ));
    };
    *id = message
        .remove("id")
        .and_then(|id| serde_json::from_value(id).ok());
    if message.get("jsonrpc").and_then(Json::as_str) != Some("2.0") {
        return Err(invalid("the request needs \"jsonrpc\": \"2.0\""));
    }
    let Some(Json::String(method)) = message.remove("method") else {
        return Err(invalid("the request needs a \"method\", a string"));
    };
    let params = message
        .remove("params")
        .unwrap_or_else(|| Json::Object(Default::default()));

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct NoParams {}
    match method.as_str() {
        "tree" => read(params).map(|NoParams {}| Call::Tree),
        "issues" => read(params).map(|NoParams {}| Call::Issues),
        "node" => read(params).map(Call::Node),
        "action" => read(params).map(Call::Action),
        "screenshot" => read(params).map(Call::Screenshot),
        _ => Err(Error::new(
            codes::METHOD_NOT_FOUND,
            format!(
                "there is no method {method:?}, only tree, node, issues, action and screenshot"
            ),
        )),
    }
}

fn read<T: serde::de::DeserializeOwned>(params: Json) -> Result<T, Error> {
    let invalid = |message: String| Error::new(codes::INVALID_PARAMS, message);
    if !params.is_object() {
        return Err(invalid("\"params\" must be an object".into()));
    }
    serde_json::from_value(params).map_err(|error| invalid(error.to_string()))
}
