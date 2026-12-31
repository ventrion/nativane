//! The binding of an extension for Go.

use std::fmt::Write as _;

use super::files::DO_NOT_EDIT;
use super::{Extension, ExtensionKind, go_package};
use crate::go::{constant, lower_first, name};
use crate::rust::{article, snake};
use crate::{Property, Type};

/// Generates `generated.go` of the module with this path.
pub(super) fn generate(extension: &Extension, module: &str) -> String {
    let prefix = extension.prefix();
    let upper = prefix.to_uppercase();
    let package = go_package(module);
    let mut out = format!(
        "// {}\n// {DO_NOT_EDIT}\n\n\
         // Package {package} is an extension of Nativane: {}\n\
         package {package}\n\n/*\n#cgo CFLAGS: -D{upper}_API=\n#cgo LDFLAGS: -l{prefix}\n\
         #include \"{prefix}.h\"\n*/\nimport \"C\"\n\nimport (\n\t\"unsafe\"\n\n\
         \tnativane \"github.com/ventrion/nativane/bindings/go\"\n)\n\n\
         var library = &nativane.ExtensionLibrary{{\n\
         \tVersion:   func() uint32 {{ return uint32(C.{prefix}_version()) }},\n\
         \tNeeds:     C.{upper}_VERSION,\n\
         \tLastError: func() string {{ return C.GoString(C.{prefix}_last_error()) }},\n}}\n",
        extension.is_generated(),
        lower_first(&extension.doc),
    );
    for one in &extension.enums {
        let ty = name(&one.name);
        let of_c = format!("{upper}_{}", snake(&one.name).to_uppercase());
        let _ = write!(
            out,
            "\n// {ty} is an enum: {}\ntype {ty} int32\n\nconst (\n",
            lower_first(&one.doc)
        );
        for value in &one.values {
            let _ = writeln!(
                out,
                "\t// {}\n\t{} {ty} = C.{of_c}_{}",
                value.doc,
                constant(&one.name, &value.name),
                value.name.to_uppercase()
            );
        }
        let _ = write!(
            out,
            ")\n\n// String returns the name in the description, and \"\" for a value that there is not.\n\
             func (value {ty}) String() string {{\n\tswitch value {{\n"
        );
        for value in &one.values {
            let _ = writeln!(
                out,
                "\tcase {}:\n\t\treturn {:?}",
                constant(&one.name, &value.name),
                value.name
            );
        }
        out.push_str("\t}\n\treturn \"\"\n}\n");
    }
    for kind in &extension.kinds {
        handle(&mut out, extension, kind, package);
    }
    // A function that nothing uses is no error in Go, but looks like one.
    if out.contains("start(") {
        out.push_str(
            "\n// start is that of a text for the library, which copies it.\n\
             func start(text string) *C.char {\n\
             \treturn (*C.char)(unsafe.Pointer(unsafe.StringData(text)))\n}\n",
        );
    }
    if out.contains("flag(") {
        out.push_str(
            "\nfunc flag(is bool) C.int32_t {\n\tif is {\n\t\treturn 1\n\t}\n\treturn 0\n}\n",
        );
    }
    out
}

fn go_type(ty: &Type) -> String {
    match ty {
        Type::F64 => "float64".to_owned(),
        Type::Bool => "bool".to_owned(),
        Type::Enum(of) => name(of),
        _ => "string".to_owned(),
    }
}

/// How a value goes to the library.
fn to_c(of: &str, ty: &Type) -> String {
    match ty {
        Type::F64 => format!("C.double({of})"),
        Type::Bool => format!("flag({of})"),
        Type::Enum(_) => format!("C.int32_t({of})"),
        _ => format!("start({of}), C.size_t(len({of}))"),
    }
}

/// A name for a parameter, such as `isOpen`, which nothing else in the function has.
fn parameter(of: &str) -> String {
    let own = lower_first(&name(of));
    match own.as_str() {
        "s" | "nativane" | "unsafe" | "start" | "flag" | "library" => own + "_",
        _ => own,
    }
}

fn handle(out: &mut String, extension: &Extension, kind: &ExtensionKind, package: &str) {
    let ty = name(&kind.name);
    let of_c = format!("{}_{}", extension.prefix(), snake(&kind.name));
    let new = match ty.to_lowercase() == package {
        true => "New".to_owned(),
        false => format!("New{ty}"),
    };
    let _ = write!(
        out,
        "\n// {ty} is a kind: {}\ntype {ty} struct {{\n\tnativane.Extension[{ty}]\n\tof *C.{of_c}\n}}\n\n\
         // {new} makes {} {ty}.\nfunc {new}(ui nativane.UI) {ty} {{\n\
         \ts := nativane.NewExtension(ui, library, func() (*C.{of_c}, nativane.ExtensionInstance, bool) {{\n\
         \t\tof := C.{of_c}_new()\n\t\tif of == nil {{\n\
         \t\t\treturn nil, nativane.ExtensionInstance{{}}, false\n\t\t}}\n\
         \t\treturn of, nativane.ExtensionInstance{{\n\
         \t\t\tWidget: uintptr(C.{of_c}_widget(of)),\n\
         \t\t\tFree:   func() {{ C.{of_c}_free(of) }},\n\t\t}}, true\n\
         \t}}, func(e nativane.Extension[{ty}], of *C.{of_c}) {ty} {{\n\t\treturn {ty}{{e, of}}\n\t}})\n",
        lower_first(&kind.doc),
        article(&ty)
    );
    let text = |of: &str| format!("start({of}), C.size_t(len({of}))");
    if let Some(value) = kind.value.as_ref().and_then(|key| extension.property(key)) {
        let _ = write!(
            out,
            "\tnativane.ExtensionValueForAgent(s, {:?}, func(text string) int32 {{\n\
             \t\treturn int32(C.{of_c}_enter(s.of, {}))\n\t}})\n",
            value.name,
            text("text")
        );
    }
    for event in &kind.events {
        let Some(payload) = &event.payload else {
            continue;
        };
        let property = payload.property.as_ref();
        if let Some(property) = property.and_then(|key| extension.property(key)) {
            let _ = writeln!(
                out,
                "\tnativane.ExtensionEdits[{}](s, {:?}, \"On{}\", s.tell{})",
                go_type(&payload.ty),
                property.name,
                name(&event.name),
                name(&event.name)
            );
        }
    }
    if kind.parts {
        let _ = write!(
            out,
            "\tnativane.ExtensionParts(s, func(function, data unsafe.Pointer) int32 {{\n\
             \t\treturn int32(C.{of_c}_parts(s.of, C.{}_part_fn(function), data))\n\
             \t}}, func(name string) int32 {{\n\
             \t\treturn int32(C.{of_c}_click_part(s.of, {}))\n\t}})\n",
            extension.prefix(),
            text("name")
        );
    }
    out.push_str("\treturn s\n}\n");
    for property in extension.kind_properties(kind) {
        let own = name(&property.name);
        let key = &property.name;
        let given = go_type(&property.ty);
        let doc = lower_first(&property.doc);
        let _ = write!(
            out,
            "\n// {own} sets a property: {doc}\n//\n// Default: {}.\n\
             func (s {ty}) {own}(value {given}) {ty} {{\n\
             \treturn nativane.ExtensionSet(s, \"{own}\", {key:?}, value, s.set{own})\n}}\n\n\
             // Bind{own} has the property of [{ty}.{own}] follow a signal, until that is called or\n\
             // another signal is bound.\n\
             func (s {ty}) Bind{own}(value nativane.Signal[{given}]) {ty} {{\n\
             \treturn nativane.ExtensionBind(s, \"Bind{own}\", {key:?}, value, s.set{own})\n}}\n\n\
             func (s {ty}) set{own}(value {given}) int32 {{\n\
             \treturn int32(C.{of_c}_set_{key}(s.of, {}))\n}}\n",
            default(property),
            to_c("value", &property.ty)
        );
    }
    for event in &kind.events {
        let own = name(&event.name);
        let (function, handler, of) = match &event.payload {
            None => ("ExtensionOnEvent", String::new(), "fn"),
            Some(payload) => {
                let of = match payload.ty {
                    Type::F64 => "f64_fn",
                    Type::String => "string_fn",
                    _ => "i32_fn",
                };
                let value = parameter(&payload.name);
                let handler = format!("{value} {}", go_type(&payload.ty));
                ("ExtensionOn", handler, of)
            }
        };
        let _ = write!(
            out,
            "\n// On{own} sets the handler of an event: {}\n//\n// It replaces the handler set before.\n\
             func (s {ty}) On{own}(handler func({handler})) {ty} {{\n\
             \treturn nativane.{function}(s, \"On{own}\", handler, s.tell{own})\n}}\n\n\
             func (s {ty}) tell{own}(function, data unsafe.Pointer) int32 {{\n\
             \treturn int32(C.{of_c}_on_{}(s.of, C.{}_{of}(function), data))\n}}\n",
            lower_first(extension.event_doc(&event.name)),
            event.name,
            extension.prefix()
        );
    }
    for call in extension.kind_calls(kind) {
        let own = name(&call.name);
        let mut parameters = Vec::new();
        let mut arguments = String::new();
        for one in &call.parameters {
            let value = parameter(&one.name);
            parameters.push(format!("{value} {}", go_type(&one.ty)));
            let _ = write!(arguments, ", {}", to_c(&value, &one.ty));
        }
        let _ = write!(
            out,
            "\n// {own} calls the widget: {}\n\
             func (s {ty}) {own}({}) {ty} {{\n\
             \treturn nativane.ExtensionCall(s, \"{own}\", func() int32 {{\n\
             \t\treturn int32(C.{of_c}_{}(s.of{arguments}))\n\t}})\n}}\n",
            lower_first(&call.doc),
            parameters.join(", "),
            call.name
        );
    }
}

/// The default of a property as Go writes it.
fn default(property: &Property) -> String {
    use crate::Default as D;
    match (&property.default, &property.ty) {
        (D::Bool(value), _) => value.to_string(),
        (D::F64(value), _) => value.to_string(),
        (D::String(text), _) => format!("{text:?}"),
        (D::Enum(value), Type::Enum(of)) => constant(of, value),
        // Not among the types that are generated.
        _ => String::new(),
    }
}
