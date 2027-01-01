//! The C header of the library of an extension.

use std::fmt::Write as _;

use super::files::DO_NOT_EDIT;
use super::text;
use super::{DRAW, Extension, ExtensionKind, Field, Shape, ShapeType};
use crate::Type;
use crate::cpp::name;
use crate::rust::snake;

/// The statuses that a library has, with the numbers of `nva_status`.
pub(super) const STATUSES: &[(&str, i32, &str)] = &[
    ("INTERNAL", -1, "A bug in the library."),
    ("PLATFORM", -3, "The platform has failed."),
    (
        "HANDLE",
        -6,
        "There is no such instance: it is NULL, was freed, or belongs to another thread.",
    ),
    (
        "VALUE",
        -9,
        "What it was given is not allowed, such as a number that is too large.",
    ),
    (
        "UNSUPPORTED",
        -11,
        "The widget cannot do this on this platform.",
    ),
    ("STATE", -12, "It is not possible at this moment."),
];

/// What a function that sets a property returns if the widget keeps what it shows.
pub(super) const KEPT: i32 = 1;

/// Generates `include/<prefix>.h`.
pub(super) fn generate(extension: &Extension) -> String {
    let prefix = extension.prefix();
    let upper = prefix.to_uppercase();
    let version = extension.version;
    let number = u32::from(version.major) << 16 | u32::from(version.minor);
    let mut out = format!(
        "/* {} */\n/* {DO_NOT_EDIT} */\n\n\
         /*\n * {}\n *\n\
         * What holds for every function: it is called on one thread, which is also where the\n\
         * library calls its functions. A status is 0 or negative, or that of a property that\n\
         * keeps what it shows, and a call that fails changes nothing. Texts are UTF-8 with their\n\
         * length in bytes, and only valid until the call returns. The whole contract is section\n\
         * 11 of docs/architecture.md of Nativane.\n */\n\
         #ifndef {upper}_H\n#define {upper}_H\n\n\
         #include <stddef.h>\n#include <stdint.h>\n\n\
         #ifdef __cplusplus\nextern \"C\" {{\n#endif\n\n\
         /* The version of this header, {}.{}: the major part in the upper 16 bits. */\n\
         #define {upper}_VERSION {number:#010x}\n\n\
         /* What the library exports. */\n\
         #ifndef {upper}_API\n#ifdef _WIN32\n#define {upper}_API __declspec(dllexport)\n#else\n\
         #define {upper}_API __attribute__((visibility(\"default\")))\n#endif\n#endif\n\n",
        extension.is_generated(),
        text::block(&extension.doc),
        version.major,
        version.minor,
    )
    .replace("\n*", "\n *");
    for (name, code, doc) in STATUSES {
        let _ = writeln!(out, "/* {doc} */\n#define {upper}_ERROR_{name} ({code})");
    }
    let _ = writeln!(
        out,
        "/* No error, but what a function that sets a property may return: the widget has understood\n\
         \x20* the value and keeps what it shows, the other value that its last event for this\n\
         \x20* property has told. */\n#define {upper}_KEPT {KEPT}"
    );
    for one in &extension.enums {
        let ty = format!("{prefix}_{}", snake(&one.name));
        let _ = writeln!(
            out,
            "\n/* {} */\ntypedef enum {ty} {{",
            text::block(&one.doc)
        );
        let last = one.values.len().saturating_sub(1);
        for (at, value) in one.values.iter().enumerate() {
            let comma = if at < last { "," } else { "" };
            let constant = format!("{ty}_{}", value.name).to_uppercase();
            let _ = writeln!(
                out,
                "    /* {} */\n    {constant} = {}{comma}",
                text::block(&value.doc),
                value.code
            );
        }
        let _ = writeln!(out, "}} {ty};");
    }
    if !extension.shapes.is_empty() {
        out.push_str(
            "\n/* The shapes of a drawing. In its list of numbers each is this number and then its\n\
             \x20* fields in their order, and the texts follow each other in its text. */\n",
        );
    }
    for shape in &extension.shapes {
        let _ = writeln!(
            out,
            "/* {}{} */\n#define {upper}_SHAPE_{} {}",
            text::block(&shape.doc),
            fields(shape),
            shape.name.to_uppercase(),
            shape.code
        );
    }
    let _ = write!(
        out,
        "\n/* An event without a value, and one with a truth value or an enum, a number or a\n\
         \x20* text. */\n\
         typedef void (*{prefix}_fn)(void *user_data);\n\
         typedef void (*{prefix}_i32_fn)(void *user_data, int32_t value);\n\
         typedef void (*{prefix}_f64_fn)(void *user_data, double value);\n\
         typedef void (*{prefix}_string_fn)(void *user_data, const char *text, size_t text_len);\n\n\
         /* A part of a widget, with its frame in logical pixels from the top left corner. */\n\
         typedef void (*{prefix}_part_fn)(void *user_data, const char *name, size_t name_len,\n\
         \x20       const char *text, size_t text_len, double x, double y, double width, double height);\n\n\
         /* The version that the library was built with. */\n\
         {upper}_API uint32_t {prefix}_version(void);\n\n\
         /* What was wrong with the last call that has failed on this thread. */\n\
         {upper}_API const char *{prefix}_last_error(void);\n"
    );
    for kind in &extension.kinds {
        functions(&mut out, extension, kind);
    }
    let _ = write!(out, "\n#ifdef __cplusplus\n}}\n#endif\n\n#endif\n");
    out
}

fn functions(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let prefix = extension.prefix();
    let ty = format!("{prefix}_{}", snake(&kind.name));
    let _ = writeln!(
        out,
        "\n/* ---- {} ---- */\n\n/* {} */\ntypedef struct {ty} {ty};",
        kind.name,
        text::block(&kind.doc)
    );
    let mut function = |returns: &str, method: &str, rest: &str, doc: &str| {
        let space = if returns.ends_with('*') { "" } else { " " };
        let head = format!(
            "{}_API {returns}{space}{ty}_{method}(",
            prefix.to_uppercase()
        );
        let parameters = match (method, rest) {
            ("new", _) => "void".to_owned(),
            // No description can give this name to anything.
            (_, "") => format!("{ty} *self"),
            _ => format!("{ty} *self, {rest}"),
        };
        let line = if head.len() + parameters.len() > 96 {
            "\n        "
        } else {
            ""
        };
        let _ = writeln!(out, "\n/* {doc} */\n{head}{line}{parameters});");
    };
    let to = |ty: &str| format!("{prefix}_{ty} function, void *user_data");
    function(&format!("{ty} *"), "new", "", "Makes one, or returns NULL.");
    function(
        "void *",
        "widget",
        "",
        "Its GtkWidget, HWND or NSView, always the same one.",
    );
    for property in extension.kind_properties(kind) {
        let method = format!("set_{}", property.name);
        let mut doc = text::block(&property.doc);
        if kind.tells_of(&property.key) {
            let _ = write!(
                doc,
                "\n * Returns {}_KEPT if it keeps what it shows.",
                prefix.to_uppercase()
            );
        }
        let given = parameter(&property.name, &property.ty);
        function("int32_t", &method, &given, &doc);
    }
    for event in &kind.events {
        let ty = match event.payload.as_ref().map(|payload| &payload.ty) {
            None => "fn",
            Some(Type::F64) => "f64_fn",
            Some(Type::String) => "string_fn",
            Some(_) => "i32_fn",
        };
        let method = format!("on_{}", event.name);
        let mut doc = text::block(extension.event_doc(&event.name));
        if let Some((name, of)) = text::payload(event) {
            let _ = write!(doc, "\n * {name}: {}", text::block(of));
        }
        function("int32_t", &method, &to(ty), &doc);
        if event.heard {
            let doc = format!(
                "Called once for each event that on_{} has told, in their order, when the\n\
                 \x20* application has handled it.",
                event.name
            );
            function("int32_t", &format!("{}_heard", event.name), "", &doc);
        }
    }
    for call in extension.kind_calls(kind) {
        let given = call.parameters.iter();
        let given = given.map(|Field { name, ty, .. }| parameter(name, ty));
        let results = call.returns.iter().map(|one| match one.ty {
            Type::F64 => format!("double *{}", name(&one.name)),
            _ => format!("int32_t *{}", name(&one.name)),
        });
        let parameters: Vec<_> = given.chain(results).collect();
        let mut doc = text::block(&call.doc);
        for (name, of) in text::fields(call) {
            let _ = write!(doc, "\n * {name}: {}", text::block(&of));
        }
        function("int32_t", &call.name, &parameters.join(", "), &doc);
    }
    if kind.draws() {
        function(
            "int32_t",
            DRAW,
            "const double *numbers, size_t count, const char *text, size_t text_len",
            "Shows this drawing instead of the one before.",
        );
    }
    if kind.value.is_some() {
        let doc = "Does what the user does to choose this value.";
        function("int32_t", "enter", &parameter("text", &Type::String), doc);
    }
    if kind.parts {
        let doc = "Calls the function for each part, before it returns.";
        function("int32_t", "parts", &to("part_fn"), doc);
        let doc = "Does what a click on this part does.";
        function(
            "int32_t",
            "click_part",
            &parameter("name", &Type::String),
            doc,
        );
    }
    function(
        "void",
        "free",
        "",
        "The end of it. Afterwards it calls nobody any more.",
    );
}

/// A parameter with a value, and with its length if it is a text.
fn parameter(of: &str, ty: &Type) -> String {
    let own = name(of);
    match ty {
        Type::F64 => format!("double {own}"),
        Type::String => format!("const char *{own}, size_t {of}_len"),
        _ => format!("int32_t {own}"),
    }
}

/// The fields of a shape, each with its numbers.
fn fields(shape: &Shape) -> String {
    let one = |field: &super::ShapeField| {
        let numbers = match &field.ty {
            ShapeType::Value(Type::Bool) => ", 0 or 1",
            ShapeType::Value(Type::Enum(_)) => ", a value of its enum",
            ShapeType::Value(_) => "",
            ShapeType::Text => ", how many bytes of the text",
            ShapeType::Point => ", x and y",
            ShapeType::Rect => ", x, y, width and height",
            ShapeType::Points => ", how many, and x and y of each",
            ShapeType::Color => ", for a light and a dark look, each 0xRRGGBBAA or a role below 0",
        };
        format!("\n * {}{numbers}: {}", field.name, text::block(&field.doc))
    };
    shape.fields.iter().map(one).collect()
}
