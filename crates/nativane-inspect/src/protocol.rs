//! The messages: JSON-RPC 2.0, one message per line, as section 7 of the
//! architecture document describes them.
//!
//! Every request has an id and gets exactly one response. There are no
//! notifications and no batches.

use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value as Json, json};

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
    /// A whole number that fits into 64 bits, without a fraction or an
    /// exponent.
    Number(#[schemars(schema_with = "integer_schema")] serde_json::Number),
    /// A string.
    String(String),
}

fn integer_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({ "type": "integer", "minimum": i64::MIN, "maximum": u64::MAX })
}

/// What a client sends.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[schemars(extend("unevaluatedProperties" = false))]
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
#[schemars(transform = optional_params)]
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

/// Says in the schema of [`Call`] what [`Request::parse`] accepts: `params`
/// may be left out if the method needs no parameter, and the methods without
/// parameters take only an empty object.
fn optional_params(schema: &mut Schema) {
    let calls = schema.get_mut("oneOf").and_then(Json::as_array_mut);
    for call in calls.into_iter().flatten() {
        let Some(call) = call.as_object_mut() else {
            continue;
        };
        let method = call.get("properties").map(|p| &p["method"]["const"]);
        match method.and_then(Json::as_str) {
            Some("tree" | "issues") => {
                let empty = json!({ "type": "object", "additionalProperties": false });
                if let Some(Json::Object(properties)) = call.get_mut("properties") {
                    properties.insert("params".into(), empty);
                }
            }
            Some("screenshot") => {
                call.insert("required".into(), json!(["method"]));
            }
            _ => {}
        }
    }
}

/// Parameters of `node`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NodeParams {
    /// The id or the path of a node.
    pub target: String,
    /// For a Table or a List: tell of these rows, and not of those in view, without
    /// scrolling. The first and the last one, counted from 0, such as `500-599`, or one alone;
    /// at most 1000.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<String>,
}

/// Parameters of `action`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(transform = value_for_set_value)]
pub struct ActionParams {
    /// The id or the path of a node.
    pub target: String,
    /// What to do.
    pub action: ActionKind,
    /// The new value for `set_value`, the size for `resize`: `400x300`,
    /// `400x` (keeps the height) or `x300` (keeps the width). `scroll_to` may have
    /// one for a Table or a List: the key of the record to scroll to. For a Message,
    /// `click` needs the button: `confirm`, `reject` or `cancel`. No other action takes one.
    /// For an OpenDialog, `set_value` takes the full path that the user is to have chosen, or
    /// a list of them, and for a SaveDialog one path. Whether it exists is not checked.
    ///
    /// The actions for the widget in a NativeHost need one. A place is `x,y` in logical pixels
    /// from the top left corner of the host, or the name of a part, whose middle it is then:
    /// `hover` and `press` take one place, `drag` a list of two or more, and `wheel` a list of a
    /// place and the notches to turn, such as `3`, or `-3` for up. `key` takes a key or a list
    /// of them, such as `Right` or `Ctrl+Shift+End`, and `type` the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Argument>,
    /// For `press` and `drag`, the keys that are held: `Shift`, `Ctrl` or `Alt`, joined with
    /// `+`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<String>,
    /// For `press` and `drag`, the button of the pointer. Left out, it is the left one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<Button>,
    /// For `press`: whether it is a double click.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double: Option<bool>,
}

impl ActionParams {
    /// An action without the members that only `press` and `drag` have.
    pub fn new(target: impl Into<String>, action: ActionKind, value: Option<Argument>) -> Self {
        ActionParams {
            target: target.into(),
            action,
            value,
            with: None,
            button: None,
            double: None,
        }
    }
}

/// A button of the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    /// The left one.
    Left,
    /// The right one.
    Right,
}

/// Says in the schema that `set_value`, `resize` and the actions for the widget in a
/// NativeHost need a `value` and that no other action but `scroll_to` and `click` takes one. A
/// null value is none.
fn value_for_set_value(schema: &mut Schema) {
    let of_actions = |names: &[&str]| json!({ "properties": { "action": { "enum": names } }, "required": ["action"] });
    let needed = json!({
        "properties": { "value": { "not": { "type": "null" } } },
        "required": ["value"]
    });
    let none = json!({ "properties": { "value": { "type": "null" } } });
    schema.insert(
        "if".into(),
        of_actions(&[
            "set_value",
            "resize",
            "hover",
            "press",
            "drag",
            "wheel",
            "key",
            "type",
        ]),
    );
    schema.insert("then".into(), needed);
    let otherwise = json!({ "if": { "not": of_actions(&["scroll_to", "click"]) }, "then": none });
    schema.insert("else".into(), otherwise);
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
    /// Activate it, like a click with the pointer. For a Message, press the button that
    /// `value` names.
    Click,
    /// Replace the content of a control, as typing would.
    SetValue,
    /// Change a check mark to the other state.
    Toggle,
    /// Confirm the input or the selected rows, like the Enter key.
    Submit,
    /// Give it the keyboard focus.
    Focus,
    /// Scroll the ScrollViews that it is in until it is in view, or a Table or a
    /// List until the record with the key in `value` is.
    ScrollTo,
    /// Ask to close a window, like its close button.
    Close,
    /// Change the size of the content area of a window, like dragging its
    /// border.
    Resize,
    /// Move the pointer over the widget in a NativeHost, where it stays. This and the
    /// following ones give the widget what a user would, and call no handler themselves.
    Hover,
    /// Press and release a button of the pointer in the widget in a NativeHost. `click` with a
    /// part asks the application instead, and not the widget.
    Press,
    /// Press a button in the widget in a NativeHost, move and release it.
    Drag,
    /// Turn the wheel over the widget in a NativeHost.
    Wheel,
    /// Press keys, one after the other, while the focus is in a NativeHost.
    Key,
    /// Type a text, while the focus is in a NativeHost.
    Type,
}

impl ActionKind {
    /// Whether it is pointer or key input for the widget in a NativeHost.
    pub const fn is_input(self) -> bool {
        matches!(
            self,
            ActionKind::Hover
                | ActionKind::Press
                | ActionKind::Drag
                | ActionKind::Wheel
                | ActionKind::Key
                | ActionKind::Type
        )
    }

    /// How the protocol calls it.
    pub const fn name(self) -> &'static str {
        match self {
            ActionKind::Click => "click",
            ActionKind::SetValue => "set_value",
            ActionKind::Toggle => "toggle",
            ActionKind::Submit => "submit",
            ActionKind::Focus => "focus",
            ActionKind::ScrollTo => "scroll_to",
            ActionKind::Close => "close",
            ActionKind::Resize => "resize",
            ActionKind::Hover => "hover",
            ActionKind::Press => "press",
            ActionKind::Drag => "drag",
            ActionKind::Wheel => "wheel",
            ActionKind::Key => "key",
            ActionKind::Type => "type",
        }
    }
}

/// The most rows that `node` tells of at once.
pub const MAX_ROWS: usize = 1000;

/// The rows in the `rows` of `node`: `500-599`, both included, or `500`.
pub fn parse_rows(value: &str) -> Option<std::ops::Range<usize>> {
    let (first, last) = value.split_once('-').unwrap_or((value, value));
    let number = |text: &str| {
        let is_number = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        text.parse::<usize>().ok().filter(|_| is_number)
    };
    let (first, last) = (number(first)?, number(last)?);
    let count = last.checked_sub(first)?.checked_add(1)?;
    (count <= MAX_ROWS).then(|| first..first + count)
}

/// What rows have to look like, for those who have sent something else.
pub const ROWS_FORMAT: &str = "\"rows\" must be the first and the last row, counted from 0, such as \
                               \"500-599\", and at most 1000 of them";

/// The width and height in the `value` of `resize`, in logical pixels:
/// `400x300`, `400x` or `x300`, where `None` keeps what there is. Numbers are
/// digits, with or without a fraction, and greater than 0.
pub fn parse_size(value: &str) -> Option<(Option<f64>, Option<f64>)> {
    let number = |text: &str| {
        let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
        let number: f64 = text.parse().ok()?;
        let is_size = is_digits(whole) && is_digits(fraction) && number.is_finite();
        (is_size && number > 0.0).then_some(number)
    };
    let side = |text: &str| match text {
        "" => Some(None),
        text => number(text).map(Some),
    };
    let (width, height) = value.split_once('x')?;
    let size = (side(width)?, side(height)?);
    (size != (None, None)).then_some(size)
}

/// What a size has to look like, for those who have sent something else.
pub const SIZE_FORMAT: &str = "\"resize\" needs a size as its \"value\": \"400x300\", \"400x\" \
     (keeps the height) or \"x300\" (keeps the width), in logical pixels above 0";

/// A value to set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Argument {
    /// A truth value.
    Bool(bool),
    /// A number.
    Number(f64),
    /// A text, for a Table the key of a record.
    String(String),
    /// Keys of the records to select in a Table.
    Strings(Vec<String>),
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
    Node(Box<Node>),
    /// Of `issues`.
    Issues(Issues),
    /// Of `action`.
    Action(Box<ActionResult>),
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
    /// With input for a NativeHost that was refused on the way: how many of the keys, notches,
    /// clicks or places the widget has got before. Who asks again should leave them out. 0 if
    /// the pointer has only moved there. Left out if it has got nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<u32>,
}

/// Why the application cannot do something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The node or an ancestor is invisible.
    Hidden,
    /// A Dialog, a Message or a dialog for files is in front of the window of the node, and
    /// has to be closed or answered first. For input to a NativeHost also: something else is on
    /// top of it at the place.
    Covered,
    /// The node or an ancestor is disabled.
    Disabled,
    /// The control has no such operation, or the backend no such capability.
    Unsupported,
    /// The application did not settle, so that the control is not up to date.
    NotReady,
    /// The request asks for what cannot be done, such as a key that no record has, or the
    /// platform failed. The message says which.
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
    /// What the backend can do that not every backend can, such as
    /// `native_host`.
    #[serde(default)]
    pub capabilities: Vec<String>,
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
    /// What names the node for assistive technology if that is a Label, whose property
    /// `names` it is: the text of the Label. Left out if there is none, and if the node has
    /// an `accessible_label`, which wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// For a NativeHost, the type of the platform widget in it, as the platform
    /// names it: `GtkDrawingArea`, or the tag of an element. Left out if there
    /// is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// For a NativeHost whose application tells them, the parts of the widget, at most
    /// 1000 of them. Left out if there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// How many more parts there are. Left out if there are none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more_parts: usize,
    /// For a root that was opened over another one, such as a Dialog or a Message, the path of
    /// that one. Left out for any other node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Whether the node and all its ancestors are visible, and for a Dialog and what
    /// is in it the windows that it is over.
    pub visible: bool,
    /// Whether the node and all its ancestors are enabled.
    pub enabled: bool,
    /// Whether it has the keyboard focus.
    pub focused: bool,
    /// Where the platform really shows the node, relative to its parent; null
    /// if it does not show it. In a ScrollView it does not change by scrolling.
    pub frame: Option<Frame>,
    /// The same relative to the content area of its window, as it is scrolled
    /// now. In a ScrollView it may lie outside of the window.
    pub window_frame: Option<Frame>,
    /// True if the user has to scroll to see anything of the node, as all of it
    /// is outside of the view of a ScrollView around it. Any action scrolls there
    /// first. Left out if it is false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub out_of_view: bool,
    /// The node's own properties that differ from the default, and always the
    /// one that the user edits (`value`, `checked`).
    pub properties: BTreeMap<String, PropertyValue>,
    /// The rows of a Table or a List: those in view, or those that `node` was asked for.
    /// Those of a Table are no nodes, and those of a List are among `children`, with
    /// some around them that are not in view. Left out for every other kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<Rows>,
    /// What is wrong with the node.
    pub issues: Vec<Issue>,
    /// The Menu that opens at the node when the user asks for it there, as with the right
    /// button. It is none of the `children`. Left out if there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_menu: Option<Box<Node>>,
    /// The nodes in it, in order.
    pub children: Vec<Node>,
    /// True if the platform has not drawn the window of the node since the last
    /// change, because it is minimized or on another workspace for example. The
    /// frames, the focus and the issues of the node and all those in it may be
    /// from before. Only at a node of `roots` and at the node of `node` and
    /// `action`; left out if it is false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub outdated: bool,
}

/// Rows of a Table or a List.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rows {
    /// How many there are.
    pub count: usize,
    /// The place of the first one in `shown`, counted from 0.
    pub first: usize,
    /// These rows.
    pub shown: Vec<Row>,
}

/// A row of a Table or a List.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Row {
    /// The key of the record, by which `selection` and actions name it.
    pub key: String,
    /// The texts, one for each TableColumn, also for those that are hidden. Empty if
    /// they are missing, and for a List.
    pub cells: Vec<String>,
    /// The path of the node that is the row of a List. Left out if there is none, and for
    /// a Table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// Whether it is selected. Left out if it is not.
    #[serde(default, skip_serializing_if = "is_false")]
    pub selected: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

fn is_zero(value: &usize) -> bool {
    *value == 0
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
/// bottom and left, texts to choose from are a list, and of a file only the number
/// of its `bytes` is told.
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
    /// A list of texts.
    Strings(Vec<String>),
    /// The content of a file, of which only the length is told.
    Bytes {
        /// How many bytes it has.
        bytes: usize,
    },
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
        /// The width the text needs. A text that wraps can do with that of its
        /// longest word, so this may be less than the actual width.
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
    /// Several items in the Menus of a window that the user can operate have the same
    /// shortcut. Reported once, at the first one.
    DuplicateShortcut {
        /// All these items.
        paths: Vec<String>,
    },
    /// The application tells of parts of a NativeHost that cannot be used. The others can.
    WrongParts,
    /// The `data` of an Image is no picture that the platform can show.
    BrokenImage,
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

/// A place in the widget of a NativeHost that has a name, such as a bar of a chart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Part {
    /// The `value` of a `click` on it.
    pub name: String,
    /// What it shows or means, such as `Jan: 40`.
    pub text: String,
    /// Where it is in the host.
    pub frame: Frame,
    /// The same relative to the content area of the window; null if the host is not
    /// shown.
    pub window_frame: Option<Frame>,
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
    /// The paths of the windows that the platform has not drawn since the last
    /// change, because they are minimized or on another workspace for example.
    /// What is said about the frames in them may be wrong. Left out if there is
    /// none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outdated: Vec<String>,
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
    /// A turn that the request has run has failed, before or after the action,
    /// or the application did not settle. The action was performed
    /// nevertheless.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_error: Option<String>,
    /// For `set_value` on a NativeHost whose value is neither another one than before
    /// nor the one asked for: the value that it still has. The application may take
    /// the new one later or not at all. Left out otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_unchanged: Option<String>,
    /// For `resize`, if the Window or Dialog has not got the size asked for: the one that
    /// it has, as `640x420`. The platform decides, such as by what the content needs, or
    /// as GNOME does after the user has dragged the border. Left out otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_instead: Option<String>,
}

/// The result of `screenshot`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Screenshot {
    /// A PNG file in Base64.
    #[serde(with = "base64_bytes")]
    #[schemars(with = "String", extend("contentEncoding" = "base64", "contentMediaType" = "image/png"))]
    pub png: Vec<u8>,
    /// True if the platform has not drawn the window since the last change, so
    /// that the picture is from before. Left out if it is false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub outdated: bool,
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

pub(crate) const VALUE_FOR_SET_VALUE: &str = "\"set_value\" and \"resize\" need a \"value\", \"scroll_to\" may have one for a Table or a List \
     and \"click\" for a Message or a NativeHost, and no other action takes one";

fn parse_call(message: &[u8], id: &mut Option<Id>) -> Result<Call, Error> {
    let invalid = |message: &str| Error::new(codes::INVALID_REQUEST, message);
    let message: Json = serde_json::from_slice(message)
        .map_err(|error| Error::new(codes::PARSE_ERROR, format!("this is no JSON: {error}")))?;
    let Json::Object(mut message) = message else {
        return Err(invalid(
            "a request is one JSON object; there are no batches",
        ));
    };
    *id = match message.remove("id") {
        // Without one, unless something else is wrong too.
        None | Some(Json::Null) => None,
        Some(Json::String(id)) => Some(Id::String(id)),
        // A larger one is read as a float, which would not come back as it is.
        Some(Json::Number(id)) if id.is_i64() || id.is_u64() => Some(Id::Number(id)),
        Some(_) => {
            return Err(invalid(
                "\"id\" must be a string or a whole number of at most 64 bits, without a \
                 fraction or an exponent",
            ));
        }
    };
    if message.remove("jsonrpc").as_ref().and_then(Json::as_str) != Some("2.0") {
        return Err(invalid("the request needs \"jsonrpc\": \"2.0\""));
    }
    let Some(Json::String(method)) = message.remove("method") else {
        return Err(invalid("the request needs a \"method\", a string"));
    };
    let params = message
        .remove("params")
        .unwrap_or_else(|| Json::Object(Default::default()));
    if let Some(name) = message.keys().next() {
        return Err(invalid(&format!(
            "a request has no member {name:?}, only \"jsonrpc\", \"id\", \"method\" and \"params\""
        )));
    }

    match method.as_str() {
        "tree" => Params::read("tree", &[], params).map(|_| Call::Tree),
        "issues" => Params::read("issues", &[], params).map(|_| Call::Issues),
        "node" => {
            let mut params = Params::read("node", &["target", "rows"], params)?;
            let target = params.string("target")?;
            let rows = params.optional("rows").map(|rows| string("rows", rows));
            let rows = rows.transpose()?;
            Ok(Call::Node(NodeParams { target, rows }))
        }
        "action" => action_params(params).map(Call::Action),
        "screenshot" => {
            let mut params = Params::read("screenshot", &["target"], params)?;
            let target = params.optional("target").map(|v| string("target", v));
            let target = target.transpose()?;
            Ok(Call::Screenshot(ScreenshotParams { target }))
        }
        _ => Err(Error::new(
            codes::METHOD_NOT_FOUND,
            format!(
                "there is no method {method:?}, only tree, node, issues, action and screenshot"
            ),
        )),
    }
}

fn action_params(params: Json) -> Result<ActionParams, Error> {
    let members = ["target", "action", "value", "with", "button", "double"];
    let mut params = Params::read("action", &members, params)?;
    let target = params.string("target")?;
    let name = Json::String(params.string("action")?);
    let action: ActionKind = serde_json::from_value(name.clone()).map_err(|_| {
        invalid_params(format!(
            "\"action\" must be \"click\", \"set_value\", \"toggle\", \"submit\", \"focus\", \
             \"scroll_to\", \"close\", \"resize\", \"hover\", \"press\", \"drag\", \"wheel\", \"key\" or \
             \"type\", not {name}"
        ))
    })?;
    let value = match params.optional("value") {
        None => None,
        Some(Json::Bool(value)) => Some(Argument::Bool(value)),
        Some(Json::Number(value)) => value.as_f64().map(Argument::Number),
        Some(Json::String(value)) => Some(Argument::String(value)),
        Some(Json::Array(values)) if values.iter().all(Json::is_string) => {
            let texts = values.iter().filter_map(Json::as_str).map(Into::into);
            Some(Argument::Strings(texts.collect()))
        }
        Some(other) => {
            return Err(invalid_params(format!(
                "\"value\" must be a string, a number, a boolean or a list of strings (a TextInput \
                 takes a string), not {}",
                json_type(&other)
            )));
        }
    };
    let is_needed = matches!(action, ActionKind::SetValue | ActionKind::Resize);
    let is_allowed = is_needed || matches!(action, ActionKind::ScrollTo | ActionKind::Click);
    // What is missing for input, `host_input` says with an example.
    let is_wrong = is_needed && value.is_none() || !is_allowed && value.is_some();
    if is_wrong && !action.is_input() {
        return Err(invalid_params(VALUE_FOR_SET_VALUE.into()));
    }
    let with = match params.optional("with") {
        None => None,
        Some(Json::String(with)) => Some(with),
        Some(other) => {
            let other = json_type(&other);
            let message = format!("\"with\" must be a string such as \"Shift\", not {other}");
            return Err(invalid_params(message));
        }
    };
    let button = match params.optional("button") {
        None => None,
        Some(name) => Some(serde_json::from_value(name.clone()).map_err(|_| {
            invalid_params(format!(
                "\"button\" must be \"left\" or \"right\", not {name}"
            ))
        })?),
    };
    let double = match params.optional("double") {
        None => None,
        Some(Json::Bool(double)) => Some(double),
        Some(other) => {
            let other = json_type(&other);
            let message = format!("\"double\" must be true or false, not {other}");
            return Err(invalid_params(message));
        }
    };
    Ok(ActionParams {
        target,
        action,
        value,
        with,
        button,
        double,
    })
}

fn invalid_params(message: String) -> Error {
    Error::new(codes::INVALID_PARAMS, message)
}

/// The members of `params`. They are read one by one, so that a message names
/// the parameter and says what to send, not what a parser has expected.
struct Params {
    method: &'static str,
    members: Map<String, Json>,
}

impl Params {
    /// `names` are all the parameters that the method has.
    fn read(method: &'static str, names: &[&str], params: Json) -> Result<Params, Error> {
        let Json::Object(members) = params else {
            return Err(invalid_params("\"params\" must be an object".into()));
        };
        if let Some(unknown) = members.keys().find(|name| !names.contains(&name.as_str())) {
            let names: Vec<_> = names.iter().map(|name| format!("{name:?}")).collect();
            let takes = match names.is_empty() {
                true => "none".into(),
                false => names.join(", "),
            };
            return Err(invalid_params(format!(
                "{method:?} has no parameter {unknown:?}; it takes {takes}"
            )));
        }
        Ok(Params { method, members })
    }

    /// A parameter that may be left out, or be null.
    fn optional(&mut self, name: &str) -> Option<Json> {
        self.members.remove(name).filter(|value| !value.is_null())
    }

    /// A parameter that has to be there and is a string.
    fn string(&mut self, name: &str) -> Result<String, Error> {
        let method = self.method;
        let value = self.members.remove(name).ok_or_else(|| {
            invalid_params(format!("{method:?} needs the parameter {name:?}, a string"))
        })?;
        string(name, value)
    }
}

fn string(name: &str, value: Json) -> Result<String, Error> {
    match value {
        Json::String(value) => Ok(value),
        other => Err(invalid_params(format!(
            "{name:?} must be a string, not {}",
            json_type(&other)
        ))),
    }
}

/// What a value is, in the words of JSON.
fn json_type(value: &Json) -> &'static str {
    match value {
        Json::Null => "null",
        Json::Bool(_) => "a boolean",
        Json::Number(_) => "a number",
        Json::String(_) => "a string",
        Json::Array(_) => "an array",
        Json::Object(_) => "an object",
    }
}
