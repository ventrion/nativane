//! Generator for the exported functions of the crate `nativane-ffi`.
//!
//! Each of them only names itself and hands its arguments on: what they do is
//! written by hand in that crate, once for each type of value.

use std::fmt::Write as _;
use std::io;

use crate::c_abi::{self, Body, CType, Constant, Function, Parameter, Section};
use crate::rust::{HEADER, pascal, rustfmt};
use crate::{Payload, Spec, Type};

/// Generates the Rust source of the exported functions, formatted by `rustfmt`.
pub fn generate(spec: &Spec) -> io::Result<String> {
    rustfmt(&source(spec))
}

fn source(spec: &Spec) -> String {
    let mut out = format!(
        "{HEADER}\n//! The exported functions, and the numbers that stand for something.\n\n\
         use std::ffi::{{c_char, c_void}};\n\n\
         use nativane_core::{{Capability, EventKind, PropertyId, Value, WidgetKind}};\n\
         use nativane_core::{{{}}};\n\n\
         use crate::callback::{{self, Callback, Origin}};\nuse crate::error::export;\n\
         use crate::{{by_hand, node}};\n\n\
         /// The version of the C ABI: the major and the minor part.\n\
         pub(crate) const ABI_VERSION: (u16, u16) = ({}, {});\n\n\
         /// The numbers of the statuses.\n#[allow(missing_docs)]\npub(crate) mod status {{\n",
        spec.enums
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        spec.abi.major,
        spec.abi.minor,
    );
    for Constant { name, code, .. } in c_abi::statuses() {
        let name = name.trim_start_matches("NVA_").trim_start_matches("ERROR_");
        let _ = writeln!(out, "pub const {name}: i32 = {code};");
    }
    out.push_str(
        "}\n\n/// The capability of a number.\n\
         pub(crate) fn capability(code: i32) -> Option<Capability> {\nmatch code {\n",
    );
    for capability in &spec.capabilities {
        let _ = writeln!(
            out,
            "{} => Some(Capability::{}),",
            capability.code,
            pascal(&capability.name)
        );
    }
    out.push_str(
        "_ => None }\n}\n\n/// The value of an enum that a number stands for.\n\
         pub(crate) fn enum_value(code: i32) -> Option<Value> {\nlet value = match code {\n",
    );
    for of in &spec.enums {
        for value in &of.values {
            let (code, name, value) = (value.code, &of.name, pascal(&value.name));
            let _ = writeln!(out, "{code} => {name}::{value}.into(),");
        }
    }
    out.push_str("_ => return None };\nSome(value)\n}\n\n");
    for section in c_abi::sections(spec) {
        section.functions.iter().for_each(|f| function(&mut out, f));
    }
    for gtk in functions(c_abi::gtk_sections()) {
        out.push_str("#[cfg(all(target_os = \"linux\", feature = \"gtk\"))]\n");
        function(&mut out, &gtk);
    }
    for win32 in functions(c_abi::win32_sections()) {
        out.push_str("#[cfg(all(windows, feature = \"win32\"))]\n");
        function(&mut out, &win32);
    }
    for appkit in functions(c_abi::appkit_sections()) {
        out.push_str("#[cfg(all(target_os = \"macos\", feature = \"appkit\"))]\n");
        function(&mut out, &appkit);
    }
    out
}

fn functions(sections: Vec<Section<'static>>) -> impl Iterator<Item = Function<'static>> {
    sections.into_iter().flat_map(|section| section.functions)
}

fn function(out: &mut String, function: &Function) {
    let Function { name, returns, .. } = function;
    let parameters = function.parameters.iter();
    let declared = parameters.map(|p| format!("{}: {}", p.name, rust_type(&p.ty)));
    let declared: Vec<_> = declared.collect();
    // The handle whose application is told of an error. There is none yet when
    // one is made.
    let first = function.parameters.first();
    let handle = first.filter(|first| {
        use CType::{App, Effect, Node, Signal, Value};
        matches!(first.ty, App | Node | Signal | Effect | Value)
    });
    let handle = handle.map_or("0", |handle| handle.name);
    let (passed, prepared, is_unsafe) = arguments(function, handle);
    let call = match function.body {
        Body::ByHand => format!("by_hand::{}({passed})", name.trim_start_matches("nva_")),
        Body::Create(kind) => format!("node::create({passed}, WidgetKind::{})", kind.name),
        Body::Set(kind, property) => format!(
            "node::{}(WidgetKind::{}, PropertyId::{}, {passed})",
            setter(&property.ty),
            kind.name,
            pascal(&property.key),
        ),
        Body::Bind(kind, property) => format!(
            "node::bind(WidgetKind::{}, PropertyId::{}, {passed})",
            kind.name,
            pascal(&property.key),
        ),
        Body::Gtk => format!(
            "crate::gtk::{}({passed})",
            name.trim_start_matches("nva_gtk_")
        ),
        Body::Win32 => format!(
            "crate::win32::{}({passed})",
            name.trim_start_matches("nva_win32_")
        ),
        Body::AppKit => format!(
            "crate::appkit::{}({passed})",
            name.trim_start_matches("nva_appkit_")
        ),
        Body::Handle(kind, event) => format!(
            "node::{}(WidgetKind::{}, EventKind::{}, {passed})",
            handler(event.payload.as_ref()),
            kind.name,
            pascal(&event.name),
        ),
    };
    // The functions about the last error must not change it.
    let is_plain = matches!(returns, CType::Text | CType::U32) || name == "nva_last_error";
    let (call, prepared) = match is_plain {
        true => (call, prepared),
        false => {
            let call = format!("export(c\"{name}\", {handle}, move || {call})");
            (call, prepared)
        }
    };
    let _ = writeln!(
        out,
        "#[unsafe(no_mangle)]\n{}extern \"C\" fn {name}({}) -> {} {{\n{prepared}{call}\n}}\n",
        if is_unsafe { "unsafe " } else { "" },
        declared.join(", "),
        rust_type(returns),
    );
}

/// The arguments as the functions written by hand take them, what has to be done
/// before, and whether the caller has to promise something about them.
fn arguments(function: &Function, handle: &str) -> (String, String, bool) {
    let mut passed = Vec::new();
    let mut prepared = String::new();
    let mut parameters = function.parameters.iter().peekable();
    while let Some(parameter) = parameters.next() {
        let name = parameter.name;
        match parameter.ty {
            // Together with its length.
            CType::Text => {
                parameters.next();
                let _ = writeln!(
                    prepared,
                    "// SAFETY: the caller passes a string as section 8 defines it.\n\
                     let {name} = unsafe {{ crate::text::Text::new({name}, {name}_len) }};"
                );
            }
            // Together with their lengths and their number.
            CType::Texts => {
                parameters.next();
                parameters.next();
                let _ = writeln!(
                    prepared,
                    "// SAFETY: the caller passes a list of texts as section 8 defines it.\n\
                     let {name} = unsafe {{ crate::text::Texts::new({name}, lengths, count) }};"
                );
            }
            // Together with their number.
            CType::Data => {
                parameters.next();
                let _ = writeln!(
                    prepared,
                    "// SAFETY: the caller passes bytes as section 8 defines them.\n\
                     let {name} = unsafe {{ crate::text::Data::new({name}, size) }};"
                );
            }
            // Together with their number.
            CType::Signals => {
                parameters.next();
                let _ = writeln!(
                    prepared,
                    "// SAFETY: the caller passes a list as section 8 defines it.\n\
                     let {name} = unsafe {{ crate::signal::Signals::new({name}, count) }};"
                );
            }
            CType::GtkWidget => {
                let _ = writeln!(
                    prepared,
                    "// SAFETY: the caller passes a widget as section 8 defines it.\n\
                     let {name} = unsafe {{ crate::gtk::Widget::new({name}) }};"
                );
            }
            CType::Number | CType::Length => {
                let _ = writeln!(
                    prepared,
                    "// SAFETY: the caller passes the place of a number, or NULL.\n\
                     let {name} = unsafe {{ {name}.as_mut() }};"
                );
            }
            CType::NsView => {
                let _ = writeln!(
                    prepared,
                    "// SAFETY: the caller passes a view as section 8 defines it.\n\
                     let {name} = unsafe {{ crate::appkit::View::new({name}) }};"
                );
            }
            // Together with its user data and release function. Before anything
            // else, so that a call that is refused releases it.
            // Those of records share theirs, so they are one callback.
            CType::Function(_) => {
                let mut all = vec![name];
                let is_function = |p: &&Parameter| matches!(p.ty, CType::Function(_));
                while let Some(other) = parameters.next_if(is_function) {
                    all.push(other.name);
                }
                parameters.next();
                parameters.next();
                let (name, functions) = match &all[..] {
                    [_] => (name, name.to_owned()),
                    all => {
                        let functions = all.join(", ");
                        let group = match all {
                            ["row", ..] => "RowFns",
                            _ => "RecordFns",
                        };
                        let functions = format!("Some(callback::{group} {{ {functions} }})");
                        ("records", functions)
                    }
                };
                let _ = writeln!(
                    prepared,
                    "// SAFETY: the caller passes a callback as section 8 defines it.\n\
                     let {name} = unsafe {{ Callback::new({functions}, user_data, release, \
                     Origin {{ function: c\"{}\", handle: {handle} }}) }};",
                    function.name
                );
                passed.push(name);
                continue;
            }
            _ => {}
        }
        passed.push(name);
    }
    let is_unsafe = !prepared.is_empty();
    (passed.join(", "), prepared, is_unsafe)
}

/// The function for the properties of a type.
fn setter(ty: &Type) -> &'static str {
    match ty {
        Type::Bool => "set_bool",
        Type::F64 => "set_f64",
        Type::String => "set_string",
        Type::Length => "set_length",
        Type::Insets => "set_insets",
        Type::Strings => "set_strings",
        Type::Bytes => "set_bytes",
        Type::Node => "set_node",
        Type::Enum(_) => "set_enum",
    }
}

/// The function for the events with a payload.
fn handler(payload: Option<&Payload>) -> &'static str {
    match payload.map(|payload| &payload.ty) {
        None => "on_event",
        Some(Type::Bool) => "on_bool",
        Some(Type::F64) => "on_f64",
        Some(Type::String) => "on_string",
        Some(Type::Length) => "on_length",
        Some(Type::Insets) => "on_insets",
        Some(Type::Strings) => "on_strings",
        Some(Type::Bytes) => "on_bytes",
        Some(Type::Node) => "on_node",
        Some(Type::Enum(_)) => "on_enum",
    }
}

fn rust_type(ty: &CType) -> String {
    let ty = match ty {
        CType::Status | CType::Bool | CType::I32 | CType::Code(_) => "i32",
        CType::App | CType::Node | CType::Signal | CType::Effect | CType::Value => "u64",
        CType::F64 => "f64",
        CType::U32 => "u32",
        CType::Size => "usize",
        CType::Text => "*const c_char",
        CType::Signals => "*const u64",
        CType::Texts => "*const *const c_char",
        CType::Data => "*const c_void",
        CType::Lengths => "*const usize",
        CType::Places => "*mut i64",
        CType::Number => "*mut i32",
        CType::Length => "*mut f64",
        CType::GtkWidget => "*mut crate::gtk::GtkWidget",
        CType::Window => "crate::win32::Window",
        CType::NsView => "*mut c_void",
        CType::UserData => "*mut c_void",
        CType::Function(name) => {
            // `nva_string_event_fn` is `callback::StringEventFn`.
            let name = pascal(name.trim_start_matches("nva_"));
            return format!("Option<callback::{name}>");
        }
    };
    ty.to_owned()
}
