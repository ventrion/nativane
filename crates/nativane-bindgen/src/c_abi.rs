//! The C ABI as data: everything that `nativane.h` declares and the crate
//! `nativane-ffi` exports, in the order of the header.
//!
//! [`c_header`](crate::c_header) and [`rust_ffi`](crate::rust_ffi) are rendered
//! from the same list, so a declaration and its definition cannot differ. The
//! generator of a binding reads the list for the declarations of its language.
//! Section 8 of the architecture document is the contract.

use crate::rust::snake;
use crate::{Default, Kind, KindEvent, Payload, Property, Spec, Type};

/// The type of a parameter or a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CType {
    /// `nva_status`
    Status,
    /// `nva_app`
    App,
    /// `nva_node`
    Node,
    /// `nva_bool`
    Bool,
    /// `double`
    F64,
    /// `int32_t`
    I32,
    /// `uint32_t`
    U32,
    /// `size_t`
    Size,
    /// `const char *`
    Text,
    /// `void *`
    UserData,
    /// The capability or enum of this name in snake_case, which has a typedef
    /// of `int32_t`.
    Code(String),
    /// The function type of this name, in [`FUNCTION_TYPES`].
    Function(&'static str),
}

/// A parameter of a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    /// Its name, which is no keyword in C, C++ or Rust.
    pub name: &'static str,
    /// Its type.
    pub ty: CType,
}

/// What a function does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body<'a> {
    /// Written by hand in `nativane-ffi`, under the name without the prefix.
    ByHand,
    /// Makes a node.
    Create(&'a Kind),
    /// Sets a property.
    Set(&'a Kind, &'a Property),
    /// Sets the handler of an event.
    Handle(&'a Kind, &'a KindEvent),
}

/// An exported function.
#[derive(Clone, Debug, PartialEq)]
pub struct Function<'a> {
    /// The symbol.
    pub name: String,
    /// The documentation, one paragraph.
    pub doc: String,
    /// The parameters.
    pub parameters: Vec<Parameter>,
    /// The result.
    pub returns: CType,
    /// What it does.
    pub body: Body<'a>,
}

/// The type of a callback. Its first parameter is always the user data.
#[derive(Clone, Copy, Debug)]
pub struct FunctionType {
    /// The name of the typedef.
    pub name: &'static str,
    /// The documentation, one paragraph.
    pub doc: &'static str,
    /// The parameters after the user data. None returns anything.
    pub parameters: &'static [(&'static str, CType)],
}

/// A constant of the type `int32_t`.
#[derive(Clone, Debug)]
pub struct Constant {
    /// The name of the macro.
    pub name: String,
    /// The number.
    pub code: i32,
    /// The documentation, one paragraph.
    pub doc: String,
}

/// The functions that belong together.
#[derive(Clone, Debug)]
pub struct Section<'a> {
    /// The title.
    pub title: String,
    /// What it is about, one paragraph.
    pub doc: String,
    /// The functions.
    pub functions: Vec<Function<'a>>,
}

const RELEASE: &str = "nva_release_fn";
const TASK: &str = "nva_task_fn";
const ERROR: &str = "nva_error_fn";
const EVENT: &str = "nva_event_fn";
const STRING_EVENT: &str = "nva_string_event_fn";
const BOOL_EVENT: &str = "nva_bool_event_fn";

/// The types of the callbacks.
pub const FUNCTION_TYPES: &[FunctionType] = &[
    FunctionType {
        name: RELEASE,
        doc: "Releases the user data of a callback, which is not called again.",
        parameters: &[],
    },
    FunctionType {
        name: TASK,
        doc: "Work for the UI thread.",
        parameters: &[],
    },
    FunctionType {
        name: ERROR,
        doc: "Is told of an error. The functions nva_last_error... have the details. \
              `is_returned` says whether the call that failed also returns the status; \
              if not, nobody else learns of it.",
        parameters: &[("status", CType::Status), ("is_returned", CType::Bool)],
    },
    FunctionType {
        name: EVENT,
        doc: "Handles an event of a node.",
        parameters: &[("node", CType::Node)],
    },
    FunctionType {
        name: STRING_EVENT,
        doc: "Handles an event that carries a text. The text is there until the handler \
              returns, and a NUL that value_len does not count follows it.",
        parameters: &[
            ("node", CType::Node),
            ("value", CType::Text),
            ("value_len", CType::Size),
        ],
    },
    FunctionType {
        name: BOOL_EVENT,
        doc: "Handles an event that carries a truth value, 0 or 1.",
        parameters: &[("node", CType::Node), ("value", CType::Bool)],
    },
];

/// Every status: name without the prefix, number, documentation. A number that
/// was released stays with its status for good.
const STATUSES: &[(&str, i32, &str)] = &[
    ("OK", 0, "The call has done what it says."),
    (
        "ERROR_INTERNAL",
        -1,
        "A bug in Nativane. The call may have done a part of its work.",
    ),
    (
        "ERROR_VERSION",
        -2,
        "The program was built with the header of a version that this library cannot serve.",
    ),
    (
        "ERROR_PLATFORM",
        -3,
        "The platform cannot run the application, for lack of a display for example, or has failed.",
    ),
    (
        "ERROR_THREAD",
        -4,
        "The application belongs to another thread.",
    ),
    ("ERROR_ENDED", -5, "The application has ended."),
    (
        "ERROR_HANDLE",
        -6,
        "The handle is 0, its node was destroyed, or it never was one.",
    ),
    (
        "ERROR_KIND",
        -7,
        "The node is of a kind that the function is not for.",
    ),
    (
        "ERROR_OTHER_APPLICATION",
        -8,
        "The two nodes belong to different applications.",
    ),
    (
        "ERROR_VALUE",
        -9,
        "An argument is not allowed: NULL, text that is not UTF-8, a number out of range or \
         not finite, an unknown code.",
    ),
    (
        "ERROR_TREE",
        -10,
        "The tree cannot have this shape: no such child or position, a second child of a \
         Window, a node inside itself, too many levels.",
    ),
    (
        "ERROR_CAPABILITY",
        -11,
        "The platform does not have the capability that the call needs.",
    ),
    (
        "ERROR_STATE",
        -12,
        "The call is not allowed at this moment, such as nva_app_run in a callback.",
    ),
    ("ERROR_LIMIT", -13, "There are too many of these."),
    (
        "ERROR_INTERFACE",
        -14,
        "The application was not started, because a call that builds its interface has \
         failed, or because it has no window.",
    ),
    (
        "ERROR_TURN",
        -15,
        "The application has run, but a turn has failed.",
    ),
];

/// The status codes.
pub fn statuses() -> Vec<Constant> {
    let status = |&(name, code, doc): &(&str, i32, &str)| Constant {
        name: format!("NVA_{name}"),
        code,
        doc: doc.to_owned(),
    };
    STATUSES.iter().map(status).collect()
}

/// The capabilities and the values of the enums: for each its name in
/// snake_case, the documentation and the constants.
pub fn codes(spec: &Spec) -> Vec<(String, &str, Vec<Constant>)> {
    let constant = |prefix: &str, name: &str, code, doc: &str| Constant {
        name: format!("NVA_{prefix}_{name}").to_uppercase(),
        code,
        doc: doc.to_owned(),
    };
    let capabilities = spec.capabilities.iter();
    let capabilities = capabilities.map(|c| constant(CAPABILITY, &c.name, c.code, &c.doc));
    let capabilities = (
        CAPABILITY.to_owned(),
        "What a platform may or may not have.",
        capabilities.collect(),
    );
    let enums = spec.enums.iter().map(|e| {
        let name = snake(&e.name);
        let values = e.values.iter();
        let values = values.map(|v| constant(&name, &v.name, v.code, &v.doc));
        let values = values.collect();
        (name, e.doc.as_str(), values)
    });
    std::iter::once(capabilities).chain(enums).collect()
}

const CAPABILITY: &str = "capability";

/// Every exported function.
pub fn sections(spec: &Spec) -> Vec<Section<'_>> {
    let mut sections = by_hand();
    sections.extend(spec.kinds.iter().map(|kind| of_kind(spec, kind)));
    sections
}

fn parameter(name: &'static str, ty: CType) -> Parameter {
    Parameter { name, ty }
}

/// A callback always comes with its user data and release function.
fn callback(name: &'static str, function: &'static str) -> [Parameter; 3] {
    [
        parameter(name, CType::Function(function)),
        parameter("user_data", CType::UserData),
        parameter("release", CType::Function(RELEASE)),
    ]
}

fn by_hand() -> Vec<Section<'static>> {
    use CType::{App, Code, I32, Node, Size, Status, Text, U32};

    let function = |name: &str, returns, parameters: Vec<Parameter>, doc: &str| Function {
        name: format!("nva_{name}"),
        doc: doc.to_owned(),
        parameters,
        returns,
        body: Body::ByHand,
    };
    let app = || parameter("app", App);
    let node = || parameter("node", Node);
    let with_callback = |name, ty| [app()].into_iter().chain(callback(name, ty)).collect();
    vec![
        Section {
            title: "Errors".to_owned(),
            doc: "These may be called on any thread and never fail.".to_owned(),
            functions: vec![
                function(
                    "last_error",
                    Status,
                    vec![],
                    "The status of the last call that has failed on this thread, or NVA_OK. A call \
                     that succeeds changes neither this nor the message.",
                ),
                function(
                    "last_error_message",
                    Text,
                    vec![],
                    "What was wrong, in English and ending with a NUL; empty if nothing was. The \
                     text is there until the next call fails on this thread. It is for people and \
                     may change with every version.",
                ),
                function(
                    "last_error_function",
                    Text,
                    vec![],
                    "The function that has failed, in the same way. Empty if it was a turn.",
                ),
                function(
                    "abi_version",
                    U32,
                    vec![],
                    "The NVA_ABI_VERSION of the library. nva_app_new compares it by itself.",
                ),
            ],
        },
        Section {
            title: "Application".to_owned(),
            doc: "Make an application, build its interface with the functions below, and run it."
                .to_owned(),
            functions: vec![
                function(
                    "app_new",
                    App,
                    vec![
                        parameter("abi_version", U32),
                        parameter("id", Text),
                        parameter("id_len", Size),
                    ],
                    "Makes an application, which belongs to the calling thread. The first argument \
                     is always NVA_ABI_VERSION. The id is one such as \"org.example.Notes\", by \
                     which the platform knows the application: at least two parts with a \".\" \
                     between them, of ASCII letters, digits, \"_\" and \"-\", none beginning with a \
                     digit. Returns 0 if it fails.",
                ),
                function(
                    "app_run",
                    Status,
                    vec![app()],
                    "Shows the interface, runs until the last window has closed, and ends the \
                     application, also if it returns an error. If a call has failed since \
                     nva_app_new, or if there is no window, nothing is shown and the first error is \
                     returned. The error of a turn does not end it unless the platform has failed; \
                     the first one is returned at the end. A program quits by closing each of its \
                     windows with nva_node_close, in one callback or task. Not allowed in a callback, \
                     nor in a function that the platform calls while the application runs. That error \
                     and all others are only returned, and nva_app_on_error does not learn of them.",
                ),
                function(
                    "app_destroy",
                    Status,
                    vec![app()],
                    "Ends an application that is not to run. Not allowed in a callback, nor in a function \
                     that the platform calls while the application runs.",
                ),
                function(
                    "app_post",
                    Status,
                    with_callback("task", TASK),
                    "Runs a task in the next turn, on the thread of the application. The only \
                     function of an application that may be called on any thread. Tasks run in the \
                     order in which they were posted. If the application ends before that, the task \
                     is only released. It must not be called in a signal handler: a program that ends \
                     with Ctrl-C receives the signal on a thread, for example with sigwait, and posts \
                     from there.",
                ),
                function(
                    "app_on_error",
                    Status,
                    with_callback("handler", ERROR),
                    "Sets the function that is told of every failed call with a handle of this \
                     application, while the call is still under way, and of every failed turn. It \
                     replaces the one set before. With NULL, as at the beginning, errors are \
                     printed to stderr, and so are those of calls that the function itself makes.",
                ),
                function(
                    "app_has",
                    I32,
                    vec![app(), parameter("capability", Code(CAPABILITY.to_owned()))],
                    "Whether the platform has a capability: 1 or 0, or a negative status.",
                ),
            ],
        },
        Section {
            title: "Nodes of every kind".to_owned(),
            doc:
                "A node is made by the function for its kind, such as nva_button_new. It is shown \
                  once it is in a Window, and lives until it, a node around it or the application \
                  is destroyed."
                    .to_owned(),
            functions: vec![
                function(
                    "node_append",
                    Status,
                    vec![parameter("parent", Node), parameter("child", Node)],
                    "Puts a node into another one, after its other children. A child of another \
                     node is moved. A Window takes one child, a Column or Row any number.",
                ),
                function(
                    "node_insert",
                    Status,
                    vec![
                        parameter("parent", Node),
                        parameter("child", Node),
                        parameter("index", Size),
                    ],
                    "The same, but the child is at `index` afterwards, counted from 0.",
                ),
                function(
                    "node_detach",
                    Status,
                    vec![node()],
                    "Takes a node out of its parent. It keeps its state and its handlers, and can \
                     be put into a node again.",
                ),
                function(
                    "node_destroy",
                    Status,
                    vec![node()],
                    "Destroys a node with all that is in it. No event tells of it.",
                ),
                function(
                    "node_clear",
                    Status,
                    vec![node()],
                    "Destroys everything in a node.",
                ),
                function(
                    "node_focus",
                    Status,
                    vec![node()],
                    "Gives a node the keyboard focus when all changes made so far are shown. The \
                     last call before that counts. Without effect if it is not shown or not \
                     enabled by then.",
                ),
                function(
                    "node_close",
                    Status,
                    vec![node()],
                    "Closes a Window: its handler for `closed` runs, and then it is destroyed with \
                     all that is in it.",
                ),
            ],
        },
    ]
}

fn of_kind<'a>(spec: &'a Spec, kind: &'a Kind) -> Section<'a> {
    let prefix = format!("nva_{}", snake(&kind.name));
    let mut functions = vec![Function {
        name: format!("{prefix}_new"),
        doc: format!("Makes a {}. Returns 0 if it fails.", kind.name),
        parameters: vec![parameter("app", CType::App)],
        returns: CType::Node,
        body: Body::Create(kind),
    }];
    let properties = spec.kind_properties(kind);
    // `Spec::parse` only accepts names of properties and events that exist.
    let properties = properties.filter_map(|name| spec.properties.iter().find(|p| p.name == name));
    functions.extend(properties.map(|property| Function {
        name: format!("{prefix}_set_{}", property.name),
        doc: property_doc(property),
        parameters: with_node(value(&property.ty)),
        returns: CType::Status,
        body: Body::Set(kind, property),
    }));
    functions.extend(kind.events.iter().map(|event| {
        let doc = spec.events.iter().find(|e| e.name == event.name);
        let doc = doc.map_or("", |event| event.doc.as_str());
        let payload = event.payload.as_ref();
        Function {
            name: format!("{prefix}_on_{}", event.name),
            doc: match payload {
                Some(Payload { name, doc: of, .. }) => format!("{doc} Gets `{name}`: {of}"),
                None => doc.to_owned(),
            },
            parameters: with_node(callback("handler", handler(payload)).to_vec()),
            returns: CType::Status,
            body: Body::Handle(kind, event),
        }
    }));
    Section {
        title: kind.name.clone(),
        doc: kind.doc.clone(),
        functions,
    }
}

fn with_node(others: Vec<Parameter>) -> Vec<Parameter> {
    let node = parameter("node", CType::Node);
    std::iter::once(node).chain(others).collect()
}

/// What a value is passed as. A value has no struct, because not every language
/// can pass one.
fn value(ty: &Type) -> Vec<Parameter> {
    match ty {
        Type::Bool => vec![parameter("value", CType::Bool)],
        Type::F64 | Type::Length => vec![parameter("value", CType::F64)],
        Type::String => vec![
            parameter("value", CType::Text),
            parameter("value_len", CType::Size),
        ],
        Type::Insets => ["top", "right", "bottom", "left"]
            .map(|side| parameter(side, CType::F64))
            .to_vec(),
        Type::Enum(name) => vec![parameter("value", CType::Code(snake(name)))],
    }
}

/// The type of the handler. A payload of a type that no event has had so far
/// needs a new one here and in `nativane-ffi`, which does not compile without.
fn handler(payload: Option<&Payload>) -> &'static str {
    match payload.map(|payload| &payload.ty) {
        None => EVENT,
        Some(Type::String) => STRING_EVENT,
        Some(Type::Bool) => BOOL_EVENT,
        Some(Type::F64) => "nva_f64_event_fn",
        Some(Type::Length) => "nva_length_event_fn",
        Some(Type::Insets) => "nva_insets_event_fn",
        Some(Type::Enum(_)) => "nva_code_event_fn",
    }
}

fn property_doc(property: &Property) -> String {
    let default = match &property.default {
        Default::Bool(value) => i32::from(*value).to_string(),
        Default::F64(value) => value.to_string(),
        Default::String(value) => format!("{value:?}"),
        Default::Length(None) => "NVA_AUTO".to_owned(),
        Default::Length(Some(value)) => value.to_string(),
        Default::Insets([t, r, b, l]) if [r, b, l] == [t, t, t] => format!("{t} on all sides"),
        Default::Insets([t, r, b, l]) => format!("{t}, {r}, {b}, {l}"),
        Default::Enum(value) => match &property.ty {
            Type::Enum(name) => format!("NVA_{}_{value}", snake(name)).to_uppercase(),
            _ => value.clone(),
        },
    };
    let min = property.min.map(|min| format!(" Smallest: {min}."));
    format!(
        "{} Default: {default}.{}",
        property.doc,
        min.unwrap_or_default()
    )
}
