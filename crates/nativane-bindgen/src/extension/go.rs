//! The binding of an extension for Go.

use std::fmt::Write as _;

use super::files::DO_NOT_EDIT;
use super::shapes::{self, Spelling, Step};
use super::text;
use super::{DRAW, Extension, ExtensionKind, NEW, ShapeType, go_package};
use crate::go::{constant, lower_first, name};
use crate::rust::{article, snake};
use crate::{Property, Type};

/// Generates `generated.go` of the module with this path.
pub(super) fn generate(extension: &Extension, module: &str) -> String {
    let prefix = extension.prefix();
    let upper = prefix.to_uppercase();
    let package = go_package(module);
    let mut out = format!(
        "\nvar library = &nativane.ExtensionLibrary{{\n\
         \tVersion:   func() uint32 {{ return uint32(C.{prefix}_version()) }},\n\
         \tNeeds:     C.{upper}_VERSION,\n\
         \tLastError: func() string {{ return C.GoString(C.{prefix}_last_error()) }},\n}}\n",
    );
    for one in &extension.enums {
        let ty = name(&one.name);
        let of_c = format!("{upper}_{}", snake(&one.name).to_uppercase());
        let _ = write!(
            out,
            "\n// {ty} is an enum: {}\ntype {ty} int32\n\nconst (\n",
            lower(&one.doc)
        );
        for value in &one.values {
            let _ = writeln!(
                out,
                "\t// {}\n\t{} {ty} = C.{of_c}_{}",
                text::go(&value.doc),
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
        if kind.draws() {
            writer(&mut out, extension, kind);
        }
        handle(&mut out, extension, kind, package);
    }
    // A function that nothing uses is no error in Go, but looks like one.
    if out.contains("start_(") {
        out.push_str(
            "\n// start_ is that of a text for the library, which copies it.\n\
             func start_(text string) *C.char {\n\
             \treturn (*C.char)(unsafe.Pointer(unsafe.StringData(text)))\n}\n",
        );
    }
    if out.contains("flag_(") {
        out.push_str(
            "\nfunc flag_(is bool) C.int32_t {\n\tif is {\n\t\treturn 1\n\t}\n\treturn 0\n}\n",
        );
    }
    if out.contains("number_(") {
        out.push_str(
            "\nfunc number_(is bool) float64 {\n\tif is {\n\t\treturn 1\n\t}\n\treturn 0\n}\n",
        );
    }
    // Go refuses an import that nothing uses.
    let uses_unsafe = out
        .lines()
        .any(|line| !line.trim_start().starts_with("//") && line.contains("unsafe."));
    let pointers = if uses_unsafe { "\t\"unsafe\"\n\n" } else { "" };
    format!(
        "// {}\n// {DO_NOT_EDIT}\n\n\
         // Package {package} is an extension of Nativane: {}\n\
         package {package}\n\n/*\n#cgo CFLAGS: -D{upper}_API=\n#cgo LDFLAGS: -l{prefix}\n\
         #include \"{prefix}.h\"\n*/\nimport \"C\"\n\nimport (\n{pointers}\
         \tnativane \"github.com/ventrion/nativane/bindings/go\"\n)\n{out}",
        extension.is_generated(),
        lower(&extension.doc),
    )
}

/// A text after a colon: it begins in lower case, unless it begins with a word in
/// capitals such as `URL`.
fn lower(doc: &str) -> String {
    let doc = text::go(doc);
    match doc.chars().nth(1).is_some_and(|c| c.is_ascii_uppercase()) {
        true => doc,
        false => lower_first(&doc),
    }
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
        Type::Bool => format!("flag_({of})"),
        Type::Enum(_) => format!("C.int32_t({of})"),
        _ => format!("start_({of}), C.size_t(len({of}))"),
    }
}

/// A name for a parameter, such as `isOpen`.
fn parameter(of: &str) -> String {
    // The first word stays as it is, so that `url_bar` is `urlBar` and not `uRLBar`.
    let of = snake(of);
    match of.split_once('_') {
        Some((first, rest)) => format!("{first}{}", name(rest)),
        None => of,
    }
}

/// A name as other packages see it, or for what only the package uses in lower case.
fn seen(kind: &ExtensionKind, of: &str, name: String) -> String {
    match kind.is_internal(of) {
        true => lower_first(&name),
        false => name,
    }
}

fn drawing_type(kind: &ExtensionKind) -> String {
    seen(kind, DRAW, format!("{}Drawing", name(&kind.name)))
}

/// What writes a drawing of a kind.
fn writer(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let ty = drawing_type(kind);
    let _ = write!(
        out,
        "\n// {ty} is a drawing of a [{}]: each method adds a shape on top of those before. Its\n\
         // zero value is an empty one.\n\
         type {ty} struct {{\n\tnumbers []float64\n\ttext    []byte\n}}\n",
        name(&kind.name)
    );
    let spelling = Spelling {
        flag: |of| format!("number_({of})"),
        code: |of| format!("float64({of})"),
        text_len: |of| format!("float64(len({of}))"),
        points_len: |of| format!("float64(len({of}))"),
        item: |of, _, at| format!("{of}[{at}]"),
    };
    for shape in extension.kind_shapes(kind) {
        let parameters = shape.fields.iter().map(|field| {
            let ty = match &field.ty {
                ShapeType::Value(ty) => go_type(ty),
                ShapeType::Text => "string".to_owned(),
                ShapeType::Point | ShapeType::Color => "[2]float64".to_owned(),
                ShapeType::Rect => "[4]float64".to_owned(),
                ShapeType::Points => "[][2]float64".to_owned(),
            };
            format!("{} {ty}", parameter(&field.name))
        });
        let parameters: Vec<_> = parameters.collect();
        let mut body = String::new();
        for step in shapes::steps(shape, parameter, &spelling) {
            let _ = match step {
                Step::Numbers(all) => {
                    writeln!(body, "\ts.numbers = append(s.numbers, {})", all.join(", "))
                }
                Step::Points(of) => writeln!(
                    body,
                    "\tfor _, point_ := range {of} {{\n\
                     \t\ts.numbers = append(s.numbers, point_[0], point_[1])\n\t}}"
                ),
                Step::Text(of) => writeln!(body, "\ts.text = append(s.text, {of}...)"),
            };
        }
        let own = name(&shape.name);
        let fields = shape.fields.iter();
        let _ = write!(
            out,
            "\n// {own} adds a shape: {}\
             func (s *{ty}) {own}({}) *{ty} {{\n{body}\treturn s\n}}\n",
            text::documented_go(
                &lower(&shape.doc),
                fields.map(|f| {
                    (
                        parameter(&f.name),
                        format!("{}{}", f.doc, shapes::note(&f.ty)),
                    )
                }),
            ),
            parameters.join(", ")
        );
    }
}

fn handle(out: &mut String, extension: &Extension, kind: &ExtensionKind, package: &str) {
    let ty = name(&kind.name);
    let of_c = format!("{}_{}", extension.prefix(), snake(&kind.name));
    let new = match ty.to_lowercase() == package {
        true => "New".to_owned(),
        false => format!("New{ty}"),
    };
    let new = match kind.is_internal(NEW) {
        true => format!("new{ty}"),
        false => new,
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
        lower(&kind.doc),
        article(&ty)
    );
    let text = |of: &str| format!("start_({of}), C.size_t(len({of}))");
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
        let own = name(&event.name);
        let payload = event.payload.as_ref();
        let of = payload.map_or("struct{}".to_owned(), |payload| go_type(&payload.ty));
        let property = payload.and_then(|payload| payload.property.as_ref());
        if let Some(property) = property.and_then(|key| extension.property(key)) {
            let _ = writeln!(
                out,
                "\tnativane.ExtensionEdits[{of}](s, {:?}, \"On{own}\", s.tell{own})",
                property.name
            );
        }
        if event.heard {
            let _ = write!(
                out,
                "\tnativane.ExtensionHeard[{of}](s, \"On{own}\", s.tell{own}, \"{own}Heard\", \
                 func() int32 {{\n\t\treturn int32(C.{of_c}_{}_heard(s.of))\n\t}})\n",
                event.name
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
        let doc = lower(&property.doc);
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
            text::go(&default(property)),
            to_c("value", &property.ty)
        );
    }
    for event in &kind.events {
        let own = name(&event.name);
        // One that only the package hears runs at once, within the library.
        let is_answered = kind.is_answered(event);
        let (function, handler, of) = match &event.payload {
            None if is_answered => ("ExtensionHearEvent", String::new(), "fn"),
            None => ("ExtensionOnEvent", String::new(), "fn"),
            Some(payload) => {
                let of = match payload.ty {
                    Type::F64 => "f64_fn",
                    Type::String => "string_fn",
                    _ => "i32_fn",
                };
                let value = parameter(&payload.name);
                let handler = format!("{value} {}", go_type(&payload.ty));
                let function = match is_answered {
                    true => "ExtensionHear",
                    false => "ExtensionOn",
                };
                (function, handler, of)
            }
        };
        let on = seen(kind, &event.name, format!("On{own}"));
        let _ = write!(
            out,
            "\n// {on} sets the handler of an event: {}//\n// It replaces the handler set before.\n\
             func (s {ty}) {on}(handler func({handler})) {ty} {{\n\
             \treturn nativane.{function}(s, \"On{own}\", handler, s.tell{own})\n}}\n\n\
             func (s {ty}) tell{own}(function, data unsafe.Pointer) int32 {{\n\
             \treturn int32(C.{of_c}_on_{}(s.of, C.{}_{of}(function), data))\n}}\n",
            text::documented_go(
                &lower(extension.event_doc(&event.name)),
                text::payload(event).into_iter(),
            ),
            event.name,
            extension.prefix()
        );
    }
    for call in extension.kind_calls(kind) {
        let own = name(&call.name);
        let method = seen(kind, &call.name, own.clone());
        let mut parameters = Vec::new();
        let mut arguments = String::new();
        for one in &call.parameters {
            let value = parameter(&one.name);
            parameters.push(format!("{value} {}", go_type(&one.ty)));
            let _ = write!(arguments, ", {}", to_c(&value, &one.ty));
        }
        let doc = text::documented_go(
            &lower(&call.doc),
            text::fields(call).map(|(name, doc)| (parameter(name), doc)),
        );
        if !call.returns.is_empty() {
            let mut places = String::new();
            let (mut types, mut values) = (Vec::new(), Vec::new());
            for one in &call.returns {
                let own = format!("{}_", parameter(&one.name));
                let (of_c, value) = match one.ty {
                    Type::Bool => ("int32_t", format!("{own} != 0")),
                    _ => ("double", format!("float64({own})")),
                };
                let _ = writeln!(places, "\tvar {own} C.{of_c}");
                let _ = write!(arguments, ", &{own}");
                types.push(go_type(&one.ty));
                values.push(value);
            }
            let results = match types.as_slice() {
                [one] => one.clone(),
                _ => format!("({})", types.join(", ")),
            };
            let _ = write!(
                out,
                "\n// {method} calls the widget: {doc}\
                 func (s {ty}) {method}({}) {results} {{\n{places}\
                 \tnativane.ExtensionCall(s, \"{own}\", func() int32 {{\n\
                 \t\treturn int32(C.{of_c}_{}(s.of{arguments}))\n\t}})\n\treturn {}\n}}\n",
                parameters.join(", "),
                call.name,
                values.join(", ")
            );
            continue;
        }
        let _ = write!(
            out,
            "\n// {method} calls the widget: {doc}\
             func (s {ty}) {method}({}) {ty} {{\n\
             \treturn nativane.ExtensionCall(s, \"{own}\", func() int32 {{\n\
             \t\treturn int32(C.{of_c}_{}(s.of{arguments}))\n\t}})\n}}\n",
            parameters.join(", "),
            call.name
        );
    }
    if kind.draws() {
        let (method, drawing) = (seen(kind, DRAW, "Draw".to_owned()), drawing_type(kind));
        let _ = write!(
            out,
            "\n// {method} shows this drawing instead of the one before. Nil is an empty one.\n\
             func (s {ty}) {method}(drawing *{drawing}) {ty} {{\n\
             \tif drawing == nil {{\n\t\tdrawing = &{drawing}{{}}\n\t}}\n\
             \treturn nativane.ExtensionCall(s, \"Draw\", func() int32 {{\n\
             \t\tnumbers := (*C.double)(unsafe.Pointer(unsafe.SliceData(drawing.numbers)))\n\
             \t\ttext := (*C.char)(unsafe.Pointer(unsafe.SliceData(drawing.text)))\n\
             \t\treturn int32(C.{of_c}_draw(s.of, numbers, C.size_t(len(drawing.numbers)), text,\n\
             \t\t\tC.size_t(len(drawing.text))))\n\t}})\n}}\n"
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
