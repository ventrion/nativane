//! The C ABI as data: everything that `nativane.h` and the headers for one
//! platform, `nativane_gtk.h`, `nativane_win32.h` and `nativane_appkit.h`, declare and
//! the crate `nativane-ffi` exports, in the order of the headers.
//!
//! [`c_header`](crate::c_header) and [`rust_ffi`](crate::rust_ffi) are rendered
//! from the same list, so a declaration and its definition cannot differ. The
//! generator of a binding reads the list for the declarations of its language.
//! Section 8 of the architecture document is the contract.

use crate::rust::{article, snake};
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
    /// `nva_signal`
    Signal,
    /// `nva_effect`
    Effect,
    /// `nva_value`
    Value,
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
    /// `const char *`, always followed by its length
    Text,
    /// `const char *const *`, always followed by their lengths and their number
    Texts,
    /// `const void *`, always followed by its size
    Data,
    /// `const size_t *`, for the lengths of texts
    Lengths,
    /// `int64_t *`, for the places of texts
    Places,
    /// `int32_t *`, where the function puts a number, or NULL
    Number,
    /// `double *`, the same for a length
    Length,
    /// `const nva_signal *`, always followed by their number
    Signals,
    /// `GtkWidget *`, only in `nativane_gtk.h`
    GtkWidget,
    /// `HWND`, only in `nativane_win32.h`
    Window,
    /// `NSView *`, only in `nativane_appkit.h`
    NsView,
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
    /// Has a property follow signals.
    Bind(&'a Kind, &'a Property),
    /// Sets the handler of an event.
    Handle(&'a Kind, &'a KindEvent),
    /// Written by hand for GTK, under the name without the prefix `nva_gtk_`.
    Gtk,
    /// The same for Win32 and `nva_win32_`.
    Win32,
    /// The same for AppKit and `nva_appkit_`.
    AppKit,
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
#[derive(Clone, Debug)]
pub struct FunctionType {
    /// The name of the typedef.
    pub name: &'static str,
    /// The documentation, one paragraph.
    pub doc: &'static str,
    /// The parameters after the user data.
    pub parameters: &'static [(&'static str, CType)],
    /// The result, if there is one.
    pub returns: Option<CType>,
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

/// `NVA_AUTO`, the number that stands for the length `auto`. `nativane-ffi` has it
/// too, and its tests in C compare the two.
pub const AUTO: f64 = -1e300;

const RELEASE: &str = "nva_release_fn";
const TASK: &str = "nva_task_fn";
const ERROR: &str = "nva_error_fn";
const RECOMPUTE: &str = "nva_recompute_fn";
const VALUE: &str = "nva_value_fn";
const TEXT: &str = "nva_text_fn";
const EVENT: &str = "nva_event_fn";
const STRING_EVENT: &str = "nva_string_event_fn";
const BOOL_EVENT: &str = "nva_bool_event_fn";
const F64_EVENT: &str = "nva_f64_event_fn";
const STRINGS_EVENT: &str = "nva_strings_event_fn";
const CELLS: &str = "nva_cells_fn";
const KEYS: &str = "nva_keys_fn";
const FIND: &str = "nva_find_fn";
/// Tells the parts of the widget in a NativeHost.
const PARTS: &str = "nva_parts_fn";
/// Builds a row of a List.
const LIST_ROW: &str = "nva_list_row_fn";

/// The types of the callbacks.
pub const FUNCTION_TYPES: &[FunctionType] = &[
    FunctionType {
        name: RELEASE,
        doc: "Releases the user data of a callback, which is not called again.",
        parameters: &[],
        returns: None,
    },
    FunctionType {
        name: TASK,
        doc: "Work for the UI thread: a task, or an effect.",
        parameters: &[],
        returns: None,
    },
    FunctionType {
        name: ERROR,
        doc: "Is told of an error. The functions nva_last_error... have the details. \
              `is_returned` says whether the call that failed also returns the status; \
              if not, nobody else learns of it.",
        parameters: &[("status", CType::Status), ("is_returned", CType::Bool)],
        returns: None,
    },
    FunctionType {
        name: RECOMPUTE,
        doc: "Computes the value of a derived signal from those of its signals, stores it in the \
              memory of the program, and returns whether it has changed: 0 if not. It may not \
              call nva_source_changed, and not use the clipboard.",
        parameters: &[],
        returns: Some(CType::Bool),
    },
    FunctionType {
        name: VALUE,
        doc: "Passes the value for a bound property to the nva_value_set_... of its type. The \
              last call counts; without one, the property stays as it is.",
        parameters: &[("out", CType::Value)],
        returns: None,
    },
    FunctionType {
        name: TEXT,
        doc: "Gets the text that nva_app_paste_text has asked for. The text is there until the \
              function returns, and a NUL that text_len does not count follows it.",
        parameters: &[("text", CType::Text), ("text_len", CType::Size)],
        returns: None,
    },
    FunctionType {
        name: EVENT,
        doc: "Handles an event of a node.",
        parameters: &[("node", CType::Node)],
        returns: None,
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
        returns: None,
    },
    FunctionType {
        name: BOOL_EVENT,
        doc: "Handles an event that carries a truth value, 0 or 1.",
        parameters: &[("node", CType::Node), ("value", CType::Bool)],
        returns: None,
    },
    FunctionType {
        name: F64_EVENT,
        doc: "Handles an event that carries a number.",
        parameters: &[("node", CType::Node), ("value", CType::F64)],
        returns: None,
    },
    FunctionType {
        name: STRINGS_EVENT,
        doc: "Handles an event that carries a list of texts. The list is there until the handler \
              returns, and a NUL that its length does not count follows each text.",
        parameters: &[
            ("node", CType::Node),
            ("texts", CType::Texts),
            ("lengths", CType::Lengths),
            ("count", CType::Size),
        ],
        returns: None,
    },
    FunctionType {
        name: CELLS,
        doc: "Passes the texts of `count` records, from the one at `first` on, to one call of \
              nva_value_set_strings: record by record, `columns` for each, which is the number of \
              children of the Table. Without that call the rows stay empty.",
        parameters: &[
            ("first", CType::Size),
            ("count", CType::Size),
            ("columns", CType::Size),
            ("out", CType::Value),
        ],
        returns: None,
    },
    FunctionType {
        name: KEYS,
        doc: "Passes the keys of `count` records, from the one at `first` on, to one call of \
              nva_value_set_strings.",
        parameters: &[
            ("first", CType::Size),
            ("count", CType::Size),
            ("out", CType::Value),
        ],
        returns: None,
    },
    FunctionType {
        name: FIND,
        doc: "Writes to `places` where the record with each of these keys is, counted from 0. A \
              place that is not written stays -1, for a key that no record has. The keys are \
              there until the function returns, and a NUL that its length does not count follows \
              each.",
        parameters: &[
            ("keys", CType::Texts),
            ("lengths", CType::Lengths),
            ("count", CType::Size),
            ("places", CType::Places),
        ],
        returns: None,
    },
    FunctionType {
        name: PARTS,
        doc: "Tells the parts of the widget in a NativeHost, with one call of nva_value_add_part \
              for each. Without one there are none.",
        parameters: &[("out", CType::Value)],
        returns: None,
    },
    FunctionType {
        name: LIST_ROW,
        doc: "Builds the row of the record at `index`, counted from 0, and puts it into `parent`, \
              the List, with nva_node_append: one node, which may have others in it, but no List. \
              Without one the row stays empty, and so it does if the function fails: then all \
              that it has made is destroyed. `index` counts only until the function returns, as \
              the row moves with its record. So remember the key, and read the record by that in \
              the functions that are called later. `record` is a signal that changes with the \
              record, as nva_node_update_record and nva_node_reset_records say: bind the \
              properties of the row to it, or make derived signals of it, and release those as \
              usual. It belongs to the library, which releases it with the row, so \
              nva_signal_release and nva_source_changed refuse it.",
        parameters: &[
            ("index", CType::Size),
            ("record", CType::Signal),
            ("parent", CType::Node),
        ],
        returns: None,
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
        "The handle is 0, never was one, or what it stood for is gone: the node was \
         destroyed, the signal or effect released, the callback with the value has returned.",
    ),
    (
        "ERROR_KIND",
        -7,
        "The node, the signal or the value is of a kind that the function is not for.",
    ),
    (
        "ERROR_OTHER_APPLICATION",
        -8,
        "The nodes or signals belong to different applications.",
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
        "The call is not allowed at this moment, such as nva_app_run in a callback or \
         nva_source_changed or nva_app_copy_text while a derived signal is computed.",
    ),
    ("ERROR_LIMIT", -13, "There are too many of these."),
    (
        "ERROR_INTERFACE",
        -14,
        "The application was not started, because a call that builds its interface or a \
         callback has failed, or because it has no window.",
    ),
    (
        "ERROR_TURN",
        -15,
        "The application has run, but a turn has failed.",
    ),
    (
        "ERROR_CALLBACK",
        -16,
        "A callback of the program has failed, as it has said with nva_callback_fail.",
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

/// The functions of `nativane_gtk.h`, which only the library with GTK exports. For a
/// NativeHost first, as for each platform.
pub fn gtk_sections() -> Vec<Section<'static>> {
    let function = |name: &str, others: Vec<Parameter>, doc: &str| Function {
        name: format!("nva_gtk_{name}"),
        doc: doc.to_owned(),
        parameters: with_node(others),
        returns: CType::Status,
        body: Body::Gtk,
    };
    let host = Section {
        title: "NativeHost".to_owned(),
        doc: "A NativeHost shows one widget of the program, in the frame of its node. The events \
              of the widget, its focus and its looks are those of the program."
            .to_owned(),
        functions: vec![
            function(
                "native_host_set_content",
                vec![parameter("widget", CType::GtkWidget)],
                "Shows a widget in a NativeHost, in place of the one it has. The host takes a reference of its own, as \
                 gtk_box_append does: it sinks a floating one, so a new widget needs no other \
                 owner, and a caller that owns one keeps it. If the call is refused, the widget \
                 is as before, floating or not. A widget that has a parent, that contains the \
                 host or is the control of a node, a window and a popover are refused with \
                 NVA_ERROR_VALUE. The widget gets its parent with the next iteration of the main \
                 loop.",
            ),
            function(
                "native_host_remove_content",
                vec![],
                "Takes the widget out of a NativeHost, if there is one. The host gives its \
                 reference back, as it does when it gets another widget, when the node is \
                 destroyed and when the application ends: a caller that wants to keep the widget \
                 needs a reference of its own. The widget loses its parent with the next \
                 iteration of the main loop, but can be given to another host before that.",
            ),
        ],
    };
    let embedded = Section {
        title: "Embedded Window".to_owned(),
        doc:
            "A Window whose content is in a widget that the program puts into a window of its own. \
              The application is one of nva_app_new_within, and the loop is that of the program."
                .to_owned(),
        functions: vec![Function {
            returns: CType::GtkWidget,
            ..function(
                "window_widget",
                vec![],
                "The widget that shows the content of a Window, in place of a window that the \
                 library makes. Every call returns the same one. The program puts it into one of \
                 its own, and owns no reference (transfer none): the library keeps the widget until \
                 it has a parent for the first time, or the Window has gone, and from then on the \
                 container keeps it, as any other widget. It asks for the size of its content, or \
                 the `width` and `height` of the Window. When nobody holds it any more, as after \
                 the window around it was destroyed, the Window closes: the handlers for `closed` \
                 run in the next turn. When the Window goes first, or the application, the widget \
                 stays where it is, empty. Call this before the turn that shows the Window, best \
                 before nva_app_start. Returns NULL if that is over, if the node is no Window, or if \
                 its widget has gone, with NVA_ERROR_VALUE.",
            )
        }],
    };
    vec![host, embedded]
}

/// The functions of `nativane_win32.h`, which only the library with Win32 exports.
pub fn win32_sections() -> Vec<Section<'static>> {
    let function = |name: &str, parameters, returns, doc: &str| Function {
        name: format!("nva_win32_{name}"),
        doc: doc.to_owned(),
        parameters,
        returns,
        body: Body::Win32,
    };
    let host = Section {
        title: "NativeHost".to_owned(),
        doc: "A NativeHost shows one window of the program, in the frame of its node. The window \
              belongs to the program, and so do its messages, its focus and its looks."
            .to_owned(),
        functions: vec![
            function(
                "control",
                vec![
                    parameter("app", CType::App),
                    parameter("class_name", CType::Text),
                    parameter("class_name_len", CType::Size),
                    parameter("text", CType::Text),
                    parameter("text_len", CType::Size),
                    parameter("style", CType::U32),
                    parameter("width", CType::F64),
                    parameter("height", CType::F64),
                ],
                CType::Window,
                "Makes a control of Windows for a NativeHost: a window of a class that is \
                 registered, such as \"SysMonthCal32\", with the styles of the class that are \
                 given here, such as WS_TABSTOP. It has the current look without a manifest of \
                 the program, and this size in logical pixels, which is its natural size in a \
                 host. What it tells its parent, such as WM_NOTIFY and WM_COMMAND, comes back to \
                 it with OCM__BASE added to the number of the message, where a procedure of \
                 SetWindowSubclass gets it. The class is one of Windows or of comctl32, or one that \
                 the program has registered with its own module, GetModuleHandle(NULL); one that \
                 another DLL registers has to be CS_GLOBALCLASS. It is a child of HWND_MESSAGE \
                 and belongs to the \
                 program, which destroys it with DestroyWindow. Returns NULL if that fails.",
            ),
            function(
                "native_host_set_content",
                with_node(vec![parameter("window", CType::Window)]),
                CType::Status,
                "Shows a window in a NativeHost, in place of the one it has. It has to be a child \
                 window (WS_CHILD) of this thread whose parent is HWND_MESSAGE, as \
                 nva_win32_control makes it. Its natural size is the one that it has now, and \
                 later each that the program gives it with SetWindowPos. One that has another \
                 parent, belongs to another thread, is no child window or is the control of a \
                 node is refused with NVA_ERROR_VALUE, and stays as it is. When the host gets \
                 another window, when the node is destroyed and when the application ends, the \
                 window is a child of HWND_MESSAGE again, and the program destroys it or uses it \
                 elsewhere.",
            ),
            function(
                "native_host_remove_content",
                with_node(vec![]),
                CType::Status,
                "Takes the window out of a NativeHost, if there is one. It is a child of \
                 HWND_MESSAGE again when the call returns.",
            ),
        ],
    };
    let embedded = Section {
        title: "Embedded Window".to_owned(),
        doc: "A Window whose content is in a window of the program. The application is one of \
              nva_app_new_within, and the loop is that of the program, which gets and dispatches \
              the messages of the whole thread."
            .to_owned(),
        functions: vec![
            function(
                "window_widget",
                with_node(vec![]),
                CType::Window,
                "The window that shows the content of a Window, in place of one that the library \
                 makes. Every call returns the same one. It is a child window whose parent is \
                 HWND_MESSAGE. The program puts it into one of its own with SetParent, and gives it \
                 its place in WM_SIZE; it ends with that one, or with DestroyWindow. Then the \
                 Window closes: the handlers for `closed` run in the next turn. When the Window \
                 goes first, or the application, the window stays, empty, and the program destroys \
                 it. Tab goes into it and out again if the loop calls IsDialogMessage for the \
                 window around it. Call this before the turn that shows the Window, best before \
                 nva_app_start. Returns NULL if that is over, if the node is no Window, or if its \
                 window has gone, with NVA_ERROR_VALUE. The widget has the awareness of the \
                 scale that the thread has at nva_app_start, and SetParent fails for a window \
                 with another one, so the window around is made with the same.",
            ),
            function(
                "sizes",
                vec![
                    parameter("widget", CType::Window),
                    parameter("width", CType::I32),
                    parameter("least_width", CType::Number),
                    parameter("least_height", CType::Number),
                    parameter("natural_width", CType::Number),
                    parameter("natural_height", CType::Number),
                ],
                CType::Status,
                "What size the content of an embedded Window needs, whose window is that of \
                 nva_win32_window_widget, in physical pixels. In less than the least one the \
                 content is cut off. The heights are for a window that is `width` wide, or for the \
                 natural width if that is negative. All are 0 once the Window has closed, while it \
                 is not `visible`, and for any other window. A pointer may be NULL. When an \
                 answer has changed, the window around gets a WM_NOTIFY with the code \
                 NVA_WIN32_SIZE_CHANGED, from which the program may ask again and give the window \
                 another size. It is called on the thread of the window.",
            ),
        ],
    };
    vec![host, embedded]
}

/// The functions of `nativane_appkit.h`, which only the library with AppKit exports.
pub fn appkit_sections() -> Vec<Section<'static>> {
    let function = |name: &str, others: Vec<Parameter>, doc: &str| Function {
        name: format!("nva_appkit_{name}"),
        doc: doc.to_owned(),
        parameters: with_node(others),
        returns: CType::Status,
        body: Body::AppKit,
    };
    let host = Section {
        title: "NativeHost".to_owned(),
        doc: "A NativeHost shows one view of the program, in the frame of its node. The events \
              of the view, its focus and its looks are those of the program."
            .to_owned(),
        functions: vec![
            function(
                "native_host_set_content",
                vec![parameter("view", CType::NsView)],
                "Shows a view in a NativeHost, in place of the one it has. The host retains it, \
                 as addSubview: does, so with ARC there is nothing to do, and without it a caller \
                 that owns the view keeps its reference and may release it after the call. The \
                 natural size of the view is that of its constraints or its \
                 intrinsicContentSize, and in a direction in which it has none the size that it \
                 has now. A view that is in another one, one that contains the host and the \
                 control of a node are refused with NVA_ERROR_VALUE, and so is an object that is \
                 no NSView; a refused object is not retained. The view is in the host when the \
                 call returns, or as soon as the node is in a Window.",
            ),
            function(
                "native_host_remove_content",
                vec![],
                "Takes the view out of a NativeHost, if there is one. It is in no other view \
                 again when the call returns. The host releases it, as it does when it gets \
                 another view, when the node is destroyed and when the application ends: a \
                 caller that wants to keep the view needs a reference of its own. The release \
                 may come a little later, once AppKit is done with the event in which this was \
                 called.",
            ),
        ],
    };
    let embedded = Section {
        title: "Embedded Window".to_owned(),
        doc: "A Window whose content is in a view that the program puts into a window of its own. \
              The application is one of nva_app_new_within, and the loop is that of the program."
            .to_owned(),
        functions: vec![Function {
            returns: CType::NsView,
            ..function(
                "window_widget",
                vec![],
                "The view that shows the content of a Window, in place of a window that the library \
                 makes. Every call returns the same one. The program puts it into one of its own, \
                 with a frame or with constraints, and owns no reference: the library retains the \
                 view until it is in another one for the first time, or the Window has gone, and \
                 from then on its superview does, as for any other. That is still to come for \
                 a view that is only in an NSTabViewItem that has never been selected, which has \
                 no superview: the library keeps it, and `closed` waits, also after the end of the \
                 window around, until the application ends, as with nva_app_quit_now or with \
                 terminate. Call this, and place the view, in an @autoreleasepool: with ARC too, \
                 a returned view may go into the pool, which holds it until it is emptied, in \
                 main only after the loop. With constraints it takes the size of its content where there is room. When \
                 nobody holds it any more, as after the end of the window around it, the Window \
                 closes: the handlers for `closed` run in the next turn. So they do when \
                 NSApplication ends the process. When the Window goes first, or the application, the \
                 view stays where it is, empty. Call this before the turn that shows the Window, \
                 best before nva_app_start. Returns NULL if that is over, if the node is no \
                 Window, or if its view has gone, with NVA_ERROR_VALUE.",
            )
        }],
    };
    vec![host, embedded]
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
    use CType::{
        App, Bool, Code, Effect, F64, I32, Node, Signal, Signals, Size, Status, Text, U32, Value,
    };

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
    let signal = || parameter("signal", Signal);
    let set_value = |name: &str, others: Vec<Parameter>, doc: &str| {
        let value = parameter("out", Value);
        let parameters = std::iter::once(value).chain(others).collect();
        function(&format!("value_set_{name}"), Status, parameters, doc)
    };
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
            title: "Callbacks".to_owned(),
            doc: "What a callback cannot return.".to_owned(),
            functions: vec![function(
                "callback_fail",
                Status,
                vec![parameter("message", Text), parameter("message_len", Size)],
                "Says that the callback that is running has failed, for example with an exception \
                 that must not leave it. The callback still has to return; what it returns, or has \
                 passed to nva_value_set_..., does not count then. After that the message goes to \
                 the function of nva_app_on_error as NVA_ERROR_CALLBACK. The first message counts. \
                 The call fails only if no callback is running on this thread: what is not UTF-8 \
                 is replaced, and an empty message gets a general one.",
            )],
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
                    "app_new_within",
                    App,
                    vec![
                        parameter("abi_version", U32),
                        parameter("id", Text),
                        parameter("id_len", Size),
                    ],
                    "The same for a part of a program that has windows and a loop of its own on \
                     this thread: nva_app_start starts it, and not nva_app_run. The program puts \
                     the widgets of its Windows into its own, see the header for the platform. The \
                     library leaves alone what belongs to the program: the default GApplication, \
                     the awareness of the scale that the thread has on Windows, NSApplication. \
                     Without a screen (the headless library) it fails with NVA_ERROR_CAPABILITY.",
                ),
                function(
                    "app_run",
                    Status,
                    vec![app()],
                    "Shows the interface, runs until the last window has closed, and ends the \
                     application, also if it returns an error. If a call or a callback has \
                     failed since nva_app_new, or if there is no window, nothing is shown and the first error is \
                     returned. The error of a turn does not end it unless the platform has failed; \
                     the first one is returned at the end. If the environment variable \
                     NATIVANE_INSPECT is 1, other programs of the same user can inspect and operate \
                     the application while it runs. Not allowed in a callback, nor in a function that the platform calls while the application runs, \
                     and refused with NVA_ERROR_STATE for an application of \
                     nva_app_new_within, which nva_app_start starts. That error \
                     and all others are only returned, and nva_app_on_error does not learn of them.",
                ),
                function(
                    "app_step",
                    I32,
                    vec![app(), parameter("timeout_ms", F64)],
                    "Does what nva_app_run does, but in steps, for a program that has a loop of its \
                     own and calls this in it again and again. Returns 1 as long as the application \
                     goes on, 0 when it has ended, and a negative status as nva_app_run does: the \
                     application has ended then, too, unless the call itself is refused. The first \
                     call shows the interface. Each one handles what waits, and if nothing does, \
                     waits for it, at most for `timeout_ms` milliseconds, or without an end if that \
                     is negative. It does not wait again after a turn, so that the loop of the \
                     program goes on, and may return earlier. nva_app_post ends the wait, from any \
                     thread. While the platform runs a loop of its own, as for an open menu, this \
                     returns only after that. On a platform, a step also runs the turns of other \
                     applications of the thread. Not allowed where nva_app_run is not, nor for an application of \
                     nva_app_new_within.",
                ),
                function(
                    "app_start",
                    Status,
                    vec![app()],
                    "Shows the interface of an application of nva_app_new_within, and returns after \
                     the first turn, so its widgets know their sizes. The loop of the program runs \
                     the turns from then on. The errors are those of nva_app_run, also only \
                     returned, and end the application too, unless the call itself is refused; the \
                     function of nva_app_on_error alone is told of those of turns. The application \
                     ends when its last window has closed, as after the end of the window around \
                     it, with nva_app_quit, nva_app_quit_now or nva_app_destroy. Everything of it is \
                     released then and its handles are errors, and the program goes on. Allowed in \
                     a callback of another application, but not in one of its own, and only once.",
                ),
                function(
                    "app_quit_now",
                    Status,
                    vec![app()],
                    "Ends an application of nva_app_start as nva_app_quit does, and at once: when \
                     this returns, the handlers for `closed` have run and everything is released. In \
                     a callback or a turn of the application that happens after it instead, and \
                     this returns before. A program that ends its loop itself calls it before that, \
                     as no turn comes any more. Not for an event of a widget in one of its \
                     NativeHosts, which would go within its own event: call nva_app_quit there. On the thread of the application only. Refused with \
                     NVA_ERROR_STATE for an application that was not started with nva_app_start; \
                     after the end it fails with NVA_ERROR_ENDED, which a program may ignore.",
                ),
                function(
                    "app_destroy",
                    Status,
                    vec![app()],
                    "Ends an application that is not to run, or one of nva_app_start at once: no \
                     handler runs any more, so none for `closed` either, for which there is \
                     nva_app_quit_now. Everything is released when this returns; its widgets stay \
                     where the program has put them, empty. Not allowed in a callback of the application, \
                     nor in a function that the platform calls in one of its turns or in nva_app_run. \
                     Not for an event of a widget in one of its NativeHosts, which would go within \
                     its own event, though the call is not refused there: call nva_app_quit.",
                ),
                function(
                    "app_post",
                    Status,
                    with_callback("task", TASK),
                    "Runs a task in the next turn, on the thread of the application. It may be \
                     called on any thread, but not in a signal handler. Tasks run in the order in \
                     which they were posted. A turn has 8 ms for them, and what is left has the \
                     next one, so that the window goes on to react. Nothing tells a thread that it \
                     posts faster than that: report no more often than the screen changes. If the \
                     application ends before that, the task is only released.",
                ),
                function(
                    "app_quit",
                    Status,
                    vec![app()],
                    "Ends an application from inside, for a Quit in a menu or Ctrl-C: when the \
                     callback that is running has returned, or else in the next turn, all its \
                     windows close and nva_app_run returns, or the application of nva_app_start ends. What the user has done before is \
                     handled first. It overtakes the tasks that wait: they \
                     are released without having run. To end after them, post a task that calls \
                     this. The handlers for `closed` \
                     run, those for `close_requested` do not. A window that is opened then is not \
                     shown and changes nothing. It may be called in callbacks and on any thread, \
                     but not in a signal handler: a program receives the signal of Ctrl-C on a \
                     thread, for example with sigwait, and calls this there.",
                ),
                function(
                    "app_copy_text",
                    Status,
                    vec![app(), parameter("text", Text), parameter("text_len", Size)],
                    "Puts a text on the clipboard, in place of what is there, when the callback \
                     that is running has returned, or else in the next turn. Text fields copy by \
                     themselves. Line breaks may be of any kind, and a NUL is left out. If the \
                     platform refuses the text, as one does while another program keeps the \
                     clipboard, the function of nva_app_on_error is told of a failed turn.",
                ),
                function(
                    "app_paste_text",
                    Status,
                    with_callback("handler", TEXT),
                    "Reads the text on the clipboard and gives it to `handler`, with \"\\n\" for each \
                     line break. The handler runs once, in a later turn: a platform may answer \
                     later, and ask the user first. It gets an empty text if there is none on the \
                     clipboard, or if it is refused; if the platform says why, the function of \
                     nva_app_on_error is told of a failed turn. It gets what an \
                     nva_app_copy_text before this call has put there. If the application ends \
                     before the answer, the handler is only released.",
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
                     node is moved. A Window or Dialog takes one child, a Column or Row any number.",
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
                    "Takes a node out of its parent, or a Menu from the node whose context menu it is. It keeps its state and its handlers, and can \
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
                    "node_computed_size",
                    Status,
                    vec![
                        node(),
                        parameter("width", CType::Length),
                        parameter("height", CType::Length),
                    ],
                    "The width and the height that the layout of Nativane has given a node, for \
                     the binding of an extension that needs them before the platform has laid \
                     its widget out. Both are 0 before the first layout.",
                ),
                function(
                    "node_scroll_into_view",
                    Status,
                    vec![node()],
                    "Scrolls every ScrollView that a node is in, as far as needed to show the node, \
                     when all changes made so far are shown. In each ScrollView the last call before \
                     that counts. Without effect if the node is not shown by then. One with \
                     a window of its own, which is never in one, is NVA_ERROR_TREE.",
                ),
                function(
                    "node_set_context_menu",
                    Status,
                    vec![node(), parameter("menu", Node)],
                    "Opens a Menu when the user asks for one at the node, as with the right button. \
                     The Menu is no child of the node, but is destroyed with it. The one that the \
                     node had so far is destroyed. A node with a window of its own, a TableColumn, \
                     a Menu and a MenuItem have none, and nothing but a Menu can be one: \
                     NVA_ERROR_KIND. NVA_ERROR_TREE if the Menu has a parent or belongs to \
                     another node.",
                ),
                function(
                    "node_remove_context_menu",
                    Status,
                    vec![node()],
                    "Destroys the context menu of a node, if it has one.",
                ),
                function(
                    "node_close",
                    Status,
                    vec![node()],
                    "Closes a Window or Dialog: its handler for `closed` runs, and then it is \
                     destroyed with all that is in it. What is open over it goes before it: a Dialog \
                     is closed, and a Message has no answer.",
                ),
                function(
                    "node_open",
                    Status,
                    vec![node(), parameter("owner", Node)],
                    "Shows a Dialog or Message over a Window or a Dialog, and does not wait for it to \
                     be closed or answered. While it is shown, the user cannot operate the windows that it is in \
                     front of, and everything else goes on. Opening one that is open already, or \
                     over a Dialog that is not, is NVA_ERROR_TREE. A Message is destroyed by the \
                     first answer, after its handler.",
                ),
            ],
        },
        Section {
            title: "Records".to_owned(),
            doc: "A Table and a List show records, which stay with the program. The library knows \
                  how many there are, and asks for the texts of those that are in view and some \
                  around them, or for their rows. Each record has a key: a text that no other one has, and that is not \
                  empty. The user selects keys, so what is selected stays so when the order \
                  changes. The library asks in a turn, never while the platform draws. These functions only compute: like the \
                  function of a derived signal they may not call nva_source_changed or use the \
                  clipboard, and not call nva_node_reset_records or nva_node_update_record."
                .to_owned(),
            functions: vec![
                function(
                    "table_set_records",
                    Status,
                    vec![
                        parameter("table", Node),
                        parameter("count", Size),
                        parameter("cells", CType::Function(CELLS)),
                        parameter("keys", CType::Function(KEYS)),
                        parameter("find", CType::Function(FIND)),
                        parameter("user_data", CType::UserData),
                        parameter("release", CType::Function(RELEASE)),
                    ],
                    "Shows `count` records in a Table, at most 100000000, in place of those that it \
                     has. Selection and position stay. The three functions share the user data. \
                     `find` may be NULL: the library then asks for all keys whenever it looks for \
                     one. If one of them fails, what it was asked for is missing until something \
                     changes.",
                ),
                function(
                    "list_set_records",
                    Status,
                    vec![
                        parameter("list", Node),
                        parameter("count", Size),
                        parameter("row", CType::Function(LIST_ROW)),
                        parameter("keys", CType::Function(KEYS)),
                        parameter("find", CType::Function(FIND)),
                        parameter("user_data", CType::UserData),
                        parameter("release", CType::Function(RELEASE)),
                    ],
                    "Shows `count` records in a List, in place of those that it has, with a row for \
                     each that `row` builds: for those in view and some around them. A row that is \
                     far from the view is destroyed with all that belongs to it, and built again \
                     when it comes back; only the one that has the focus stays. So what has to \
                     last belongs into the record, and nva_source_new is refused in `row`. The \
                     position stays. The three functions share the user data, and `find` may be \
                     NULL, as for a Table. All rows together are at most 33554432 pixels high, so \
                     more records are refused with NVA_ERROR_LIMIT. If the height of a row is \
                     known only later, or nva_node_reset_records names more, the List shows as \
                     many as it can, and the error handler is told.",
                ),
                function(
                    "node_reset_records",
                    Status,
                    vec![node(), parameter("count", Size)],
                    "Says that a Table or a List has other records, `count` of them now, or that their order \
                     has changed. Change them first, and call this before the function returns to \
                     the library: it goes on to ask by place. NVA_ERROR_STATE in a function that \
                     only computes, so nothing may be changed there.",
                ),
                function(
                    "node_update_record",
                    Status,
                    vec![node(), parameter("index", Size)],
                    "Says that the record at this place has another content and the same key. Costs \
                     next to nothing if it is not in view.",
                ),
                function(
                    "node_scroll_to",
                    Status,
                    vec![
                        node(),
                        parameter("key", Text),
                        parameter("key_len", Size),
                    ],
                    "Scrolls a Table or a List, as far as needed to show the record with this key, when all \
                     changes made so far are shown. The last call before that counts. Without \
                     effect if there is no such record then, or the node is not shown. A \
                     platform that has not laid it out scrolls with its next picture.",
                ),
            ],
        },
        Section {
            title: "Parts of a widget".to_owned(),
            doc: "What is in the widget of a NativeHost only the program knows. An agent sees the \
                  parts that it tells, such as the bars of a chart, and clicks on them with \
                  nva_native_host_on_click_part."
                .to_owned(),
            functions: vec![
                function(
                    "native_host_set_parts",
                    Status,
                    [parameter("host", Node)]
                        .into_iter()
                        .chain(callback("parts", PARTS))
                        .collect(),
                    "Has a function tell the parts of the widget in a NativeHost, in place of the \
                     one before; NULL takes that away. It is asked whenever the inspection shows \
                     the node, and only then, so nothing has to be said when the parts change. It \
                     only computes, like the functions of records. If it fails, there are none.",
                ),
                function(
                    "value_add_part",
                    Status,
                    vec![
                        parameter("out", Value),
                        parameter("name", Text),
                        parameter("name_len", Size),
                        parameter("text", Text),
                        parameter("text_len", Size),
                        parameter("x", F64),
                        parameter("y", F64),
                        parameter("width", F64),
                        parameter("height", F64),
                    ],
                    "Adds a part, with the `out` that the function got: a name that no other one \
                     has, a text for people such as \"Jan: 40\", and where it is in the host, in \
                     logical pixels. One with an empty name, one that is there already or a frame \
                     that is none is left out, and the inspection says so.",
                ),
            ],
        },
        Section {
            title: "Signals".to_owned(),
            doc: "A signal stands for a value that changes and that the program keeps. The library \
                  only knows what depends on what: it asks for a value when it is needed, once and \
                  in the right order. A property is bound to signals with the function for its \
                  kind, such as nva_label_bind_text. Wherever a function takes signals, NULL with \
                  the count 0 is an empty list, and the list is copied."
                .to_owned(),
            functions: vec![
                function(
                    "source_new",
                    Signal,
                    vec![app()],
                    "Makes a signal for a value that the program sets. Returns 0 if it fails.",
                ),
                function(
                    "source_changed",
                    Status,
                    vec![parameter("source", Signal)],
                    "Says that the value of a source changes. Call it first, and store the value if \
                     it succeeds: no callback runs before it returns. What depends on the source \
                     follows in the current or next turn. Not allowed while a derived signal is computed.",
                ),
                function(
                    "derived_new",
                    Signal,
                    [app(), parameter("signals", Signals), parameter("count", Size)]
                        .into_iter()
                        .chain(callback("recompute", RECOMPUTE))
                        .collect(),
                    "Makes a signal whose value is computed from those of other signals: at once, \
                     and when one of them has changed. The library keeps these signals for as long \
                     as it needs them, also if they are released, but the values that `recompute` \
                     reads are the program's to keep until `release` runs. Returns 0 if it fails, \
                     also if the first computation says that it has failed. A later one that fails \
                     leaves the signal unchanged.",
                ),
                function(
                    "signal_refresh",
                    Status,
                    vec![signal()],
                    "Computes a derived signal now if one of its signals has changed. Call it \
                     before the program reads the value outside of the callbacks that depend on the \
                     signal. Does nothing for a source.",
                ),
                function(
                    "signal_release",
                    Status,
                    vec![signal()],
                    "Gives the handle of a signal up. The signal itself stays for as long as a \
                     derived signal, an effect or a bound property depends on it.",
                ),
                function(
                    "effect_new",
                    Effect,
                    [node(), parameter("signals", Signals), parameter("count", Size)]
                        .into_iter()
                        .chain(callback("run", TASK))
                        .collect(),
                    "Runs a function in the current or next turn, and again whenever one of the \
                     signals has changed. The effect belongs to the node and ends with it. Returns 0 if it \
                     fails.",
                ),
                function(
                    "effect_release",
                    Status,
                    vec![parameter("effect", Effect)],
                    "Ends an effect before its node.",
                ),
            ],
        },
        Section {
            title: "Values of bound properties".to_owned(),
            doc: "The functions such as nva_label_bind_text have a property follow signals. They \
                  ask their callback for the value at once, and in a turn after one of the signals \
                  has changed or the user has edited the property. The callback passes the value \
                  to the function here that is for the type of the property, with the `out` that it \
                  was given. That is a number like a handle, and an error once the callback has \
                  returned. A value that the property does not allow is an error, and leaves what \
                  was passed before."
                .to_owned(),
            functions: vec![
                set_value("bool", vec![parameter("value", Bool)], "The value is a truth value."),
                set_value("f64", vec![parameter("value", F64)], "The value is a number."),
                set_value(
                    "string",
                    vec![parameter("value", Text), parameter("value_len", Size)],
                    "The value is a text, which is copied.",
                ),
                set_value(
                    "length",
                    vec![parameter("value", F64)],
                    "The value is a width or height in logical pixels, or NVA_AUTO.",
                ),
                set_value(
                    "insets",
                    ["top", "right", "bottom", "left"]
                        .map(|side| parameter(side, F64))
                        .to_vec(),
                    "The value is a distance for each side.",
                ),
                set_value(
                    "strings",
                    vec![
                        parameter("texts", CType::Texts),
                        parameter("lengths", CType::Lengths),
                        parameter("count", Size),
                    ],
                    "The value is a list of texts, which are copied.",
                ),
                set_value(
                    "bytes",
                    vec![parameter("data", CType::Data), parameter("size", Size)],
                    "The value is the content of a file, which is copied.",
                ),
                set_value(
                    "enum",
                    vec![parameter("value", I32)],
                    "The value is one of the enum of the property, such as NVA_ALIGN_CENTER.",
                ),
            ],
        },
    ]
}

fn of_kind<'a>(spec: &'a Spec, kind: &'a Kind) -> Section<'a> {
    let prefix = format!("nva_{}", snake(&kind.name));
    let mut functions = vec![Function {
        name: format!("{prefix}_new"),
        doc: format!(
            "Makes {} {}. Returns 0 if it fails.",
            article(&kind.name),
            kind.name
        ),
        parameters: vec![parameter("app", CType::App)],
        returns: CType::Node,
        body: Body::Create(kind),
    }];
    // `Spec::parse` only accepts names of properties and events that exist.
    let properties = spec.properties_of(kind);
    functions.extend(properties.flat_map(|property| {
        let set = Function {
            name: format!("{prefix}_set_{}", property.name),
            doc: property_doc(property),
            parameters: with_node(value(&property.ty)),
            returns: CType::Status,
            body: Body::Set(kind, property),
        };
        let signals = vec![
            parameter("signals", CType::Signals),
            parameter("count", CType::Size),
        ];
        if !property.ty.can_be_bound() {
            return vec![set];
        }
        let bind = Function {
            name: format!("{prefix}_bind_{}", property.name),
            doc: format!(
                "Has `{}` follow signals, through {}, until it is set or bound again.",
                property.name,
                value_setter(&property.ty),
            ),
            parameters: with_node(
                signals
                    .into_iter()
                    .chain(callback("value", VALUE))
                    .collect(),
            ),
            returns: CType::Status,
            body: Body::Bind(kind, property),
        };
        vec![set, bind]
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
        Type::Strings => vec![
            parameter("texts", CType::Texts),
            parameter("lengths", CType::Lengths),
            parameter("count", CType::Size),
        ],
        Type::Bytes => vec![
            parameter("data", CType::Data),
            parameter("size", CType::Size),
        ],
        Type::Node => vec![parameter("other", CType::Node)],
        Type::Enum(name) => vec![parameter("value", CType::Code(snake(name)))],
    }
}

/// The function with which a callback passes a value on.
fn value_setter(ty: &Type) -> &'static str {
    match ty {
        Type::Bool => "nva_value_set_bool",
        Type::F64 => "nva_value_set_f64",
        Type::String => "nva_value_set_string",
        Type::Length => "nva_value_set_length",
        Type::Insets => "nva_value_set_insets",
        Type::Strings => "nva_value_set_strings",
        Type::Bytes => "nva_value_set_bytes",
        // No signal has one, see `Type::can_be_bound`.
        Type::Node => "none",
        Type::Enum(_) => "nva_value_set_enum",
    }
}

/// The type of the handler. A payload of a type that no event has had so far
/// needs a new one here and in `nativane-ffi`, which does not compile without.
fn handler(payload: Option<&Payload>) -> &'static str {
    match payload.map(|payload| &payload.ty) {
        None => EVENT,
        Some(Type::String) => STRING_EVENT,
        Some(Type::Bool) => BOOL_EVENT,
        Some(Type::F64) => F64_EVENT,
        Some(Type::Length) => "nva_length_event_fn",
        Some(Type::Insets) => "nva_insets_event_fn",
        Some(Type::Strings) => STRINGS_EVENT,
        Some(Type::Bytes) => "nva_bytes_event_fn",
        Some(Type::Node) => "nva_node_event_fn",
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
        Default::Strings(texts) if texts.is_empty() => "none".to_owned(),
        Default::Strings(texts) => format!("{texts:?}"),
        Default::Bytes | Default::Node => "none".to_owned(),
        Default::Enum(value) => match &property.ty {
            Type::Enum(name) => format!("NVA_{}_{value}", snake(name)).to_uppercase(),
            _ => value.clone(),
        },
    };
    let text = format!("{} {}", property.doc, property.limits(&default, ""));
    text.trim_end().to_owned()
}
