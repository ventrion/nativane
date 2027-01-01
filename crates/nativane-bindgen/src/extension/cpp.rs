//! The binding of an extension for C++.

use std::fmt::Write as _;

use super::files::DO_NOT_EDIT;
use super::shapes::{self, Spelling, Step};
use super::text;
use super::{Call, DRAW, Extension, ExtensionKind, NEW, ShapeType};
use crate::cpp::name;
use crate::rust::snake;
use crate::{Property, Type};

/// The last parameter of every method.
const WHERE: &str = "std::source_location where = std::source_location::current()";

/// Generates `include/<prefix>.hpp`.
pub(super) fn generate(extension: &Extension) -> String {
    let prefix = extension.prefix();
    let guard = format!("{}_HPP", prefix.to_uppercase());
    let draws = extension.kinds.iter().any(ExtensionKind::draws);
    let returns = extension.calls.iter().any(|call| call.returns.len() > 1);
    let mut out = format!(
        "// {}\n// {DO_NOT_EDIT}\n//\n// {}\n//\n\
         // An application includes the header of its platform before this one, in every file:\n\
         // <nativane/gtk.hpp>, <nativane/win32.hpp> or <nativane/appkit.hpp>.\n\
         #ifndef {guard}\n#define {guard}\n\n\
         {}#include <cstddef>\n#include <cstdint>\n#include <source_location>\n#include <string>\n\
         #include <string_view>\n{}#include <utility>\n{}\n\
         #include <nativane.hpp>\n#include <nativane/extension.hpp>\n\n#include \"{prefix}.h\"\n\n\
         namespace {prefix} {{\n\n",
        extension.is_generated(),
        text::line(&extension.doc),
        if draws { "#include <array>\n" } else { "" },
        if returns { "#include <tuple>\n" } else { "" },
        if draws { "#include <vector>\n" } else { "" },
    );
    for one in &extension.enums {
        let own = name(&one.name);
        let _ = writeln!(
            out,
            "/// {}\nenum class {own} : std::int32_t {{",
            text::line(&one.doc)
        );
        for value in &one.values {
            let _ = writeln!(
                out,
                "    /// {}\n    {} = {},",
                text::line(&value.doc),
                name(&value.name),
                value.code
            );
        }
        let _ = write!(
            out,
            "}};\n\n/// Its name for an agent, and null for a value that it does not have.\n\
             inline const char* name_of({own} value)\n{{\n    switch (value) {{\n"
        );
        for value in &one.values {
            let _ = writeln!(
                out,
                "    case {own}::{}:\n        return {:?};",
                name(&value.name),
                value.name
            );
        }
        out.push_str("    }\n    return nullptr;\n}\n\n");
    }
    for kind in &extension.kinds {
        class(&mut out, extension, kind);
    }
    let _ = write!(out, "}} // namespace {prefix}\n\n");
    if extension.kinds.iter().any(|kind| kind.is_internal(NEW)) {
        let _ = write!(
            out,
            "// How an application makes one of those in `detail`, which is written by hand.\n\
             #include \"{prefix}_by_hand.hpp\"\n\n"
        );
    }
    out.push_str("#endif\n");
    out
}

/// The type of a value, `kept` by somebody or only given to a call.
fn value(extension: &Extension, ty: &Type, kept: bool) -> String {
    match ty {
        Type::F64 => "double".to_owned(),
        Type::Bool => "bool".to_owned(),
        // Its method may have the same name as an enum.
        Type::Enum(of) => format!("::{}::{}", extension.prefix(), name(of)),
        _ if kept => "std::string".to_owned(),
        _ => "std::string_view".to_owned(),
    }
}

/// The type of what a call returns: a value, or several.
fn results(call: &Call) -> String {
    let types = call.returns.iter().map(|one| match one.ty {
        Type::Bool => "bool",
        _ => "double",
    });
    let types: Vec<_> = types.collect();
    match types.as_slice() {
        [one] => (*one).to_owned(),
        _ => format!("std::tuple<{}>", types.join(", ")),
    }
}

/// What writes a drawing of a kind.
fn writer(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let own = format!("{}_drawing", name(&kind.name));
    let _ = write!(
        out,
        "/// A drawing of a `{}`: each method adds a shape on top of those before.\n\
         class {own} {{\npublic:\n",
        name(&kind.name)
    );
    let spelling = Spelling {
        flag: |of| format!("{of} ? 1.0 : 0.0"),
        code: |of| format!("static_cast<double>({of})"),
        text_len: |of| format!("static_cast<double>({of}.size())"),
        points_len: |of| format!("static_cast<double>({of}.size())"),
        item: |of, _, at| format!("{of}[{at}]"),
    };
    for shape in extension.kind_shapes(kind) {
        let parameters = shape.fields.iter().map(|field| {
            let ty = match &field.ty {
                ShapeType::Value(ty) => value(extension, ty, false),
                ShapeType::Text => "std::string_view".to_owned(),
                ShapeType::Point | ShapeType::Color => "std::array<double, 2>".to_owned(),
                ShapeType::Rect => "std::array<double, 4>".to_owned(),
                ShapeType::Points => "const std::vector<std::array<double, 2>>&".to_owned(),
            };
            format!("{ty} {}", name(&field.name))
        });
        let parameters: Vec<_> = parameters.collect();
        let mut body = String::new();
        for step in shapes::steps(shape, name, &spelling) {
            let _ = match step {
                Step::Numbers(all) => writeln!(
                    body,
                    "        numbers_.insert(numbers_.end(), {{{}}});",
                    all.join(", ")
                ),
                Step::Points(of) => writeln!(
                    body,
                    "        for (const auto& point_ : {of})\n\
                     \x20           numbers_.insert(numbers_.end(), point_.begin(), point_.end());"
                ),
                Step::Text(of) => writeln!(body, "        text_.append({of});"),
            };
        }
        let _ = write!(
            out,
            "{}    {own}& {}({})\n    {{\n{body}        return *this;\n    }}\n\n",
            text::shape(shape, "    ///", text::line),
            name(&shape.name),
            parameters.join(", ")
        );
    }
    let _ = write!(
        out,
        "private:\n    friend class {};\n    std::vector<double> numbers_{{}};\n    \
         std::string text_{{}};\n}};\n\n",
        name(&kind.name)
    );
}

/// The class of a kind. One that only the package makes is in `detail`, and its methods that
/// only the package uses are for a struct with the name of the class and `_internals`.
fn class(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let own = name(&kind.name);
    let is_internal = kind.is_internal(NEW);
    let has_internals = kind.internal.iter().any(|one| one != NEW);
    let internals = format!("{own}_internals");
    let prefix = extension.prefix();
    let upper = prefix.to_uppercase();
    let library = format!("{}_library", snake(&kind.name));
    let function = |of: &str| format!("&{prefix}_{}_{of}", snake(&kind.name));
    let mut before = String::new();
    if has_internals && !is_internal {
        let _ = write!(before, "struct {internals};\n\n");
    }
    if !is_internal {
        before.push_str("} // namespace detail\n\n");
    }
    if kind.draws() {
        // Next to the class, whatever of it an application sees.
        writer(&mut before, extension, kind);
    }
    let _ = write!(
        out,
        "namespace detail {{\n\nstruct {library} {{\n\
         \x20   static constexpr auto version = &{prefix}_version;\n\
         \x20   static constexpr std::uint32_t needs = {upper}_VERSION;\n\
         \x20   static constexpr auto last_error = &{prefix}_last_error;\n\
         \x20   static constexpr auto make = {};\n\
         \x20   static constexpr auto widget = {};\n\
         \x20   static constexpr auto free = {};\n\
         #if defined(NATIVANE_GTK_HPP) || defined(NATIVANE_WIN32_HPP) || defined(NATIVANE_APPKIT_HPP)\n\
         \x20   static constexpr nva_status (*show)(nva_node, void*) = &nativane::show_widget<>;\n\
         #else\n\
         \x20   static constexpr nva_status (*show)(nva_node, void*) = nullptr;\n\
         #endif\n}};\n\n{}/// {}\nclass {own} : public nativane::extension<{own}, detail::{library}> {{\npublic:\n\
         \x20   static constexpr const char* kind_name = \"{own}\";\n\
         \x20   static constexpr const char* described_name = \"{}\";\n\n\
         \x20   explicit {own}(const nativane::ui& ui,\n        {WHERE})\n\
         \x20       : extension(ui, where)\n    {{\n",
        function("new"),
        function("widget"),
        function("free"),
        before,
        text::line(&kind.doc),
        kind.name
    );
    // Each function of the frame is called as one of `extension`, as a property may have its name.
    if let Some(value) = kind.value.as_ref().and_then(|key| extension.property(key)) {
        let _ = writeln!(
            out,
            "        extension::value({:?}, {});",
            value.name,
            function("enter")
        );
    }
    for event in &kind.events {
        let method = format!("on_{}", event.name);
        let payload = event.payload.as_ref();
        let ty = payload.map_or("nativane::nothing".to_owned(), |payload| {
            value(extension, &payload.ty, true)
        });
        let property = payload.and_then(|payload| payload.property.as_ref());
        if let Some(property) = property.and_then(|key| extension.property(key)) {
            let _ = writeln!(
                out,
                "        extension::template edits<{ty}>(\n            {:?}, {method:?}, {});",
                property.name,
                function(&method)
            );
        }
        if event.heard {
            let heard = format!("{}_heard", event.name);
            let _ = writeln!(
                out,
                "        extension::template heard<{ty}>({method:?}, {},\n            {heard:?}, {});",
                function(&method),
                function(&heard)
            );
        }
    }
    if kind.parts {
        let _ = writeln!(
            out,
            "        extension::parts({}, {});",
            function("parts"),
            function("click_part")
        );
    }
    out.push_str("    }\n");
    for property in extension.kind_properties(kind) {
        let Property {
            name: key, doc, ty, ..
        } = property;
        let (method, doc) = (name(key), text::line(doc));
        let _ = write!(
            out,
            "\n    /// {doc}\n    ///\n    /// Default: `{}`.\n\
             \x20   {own} {method}(const nativane::property<{}>& {method},\n        {WHERE}) const\n    {{\n\
             \x20       return extension::set({key:?}, {method}, {}, where);\n    }}\n",
            text::line(&default(extension, property)),
            value(extension, ty, true),
            function(&format!("set_{key}")),
        );
    }
    let mut hidden = String::new();
    for event in &kind.events {
        let out = if kind.is_internal(&event.name) {
            &mut hidden
        } else {
            &mut *out
        };
        let method = format!("on_{}", event.name);
        let ty = event.payload.as_ref().map(|payload| &payload.ty);
        let kept = ty.map_or("nativane::nothing".to_owned(), |ty| {
            value(extension, ty, true)
        });
        let given = match ty {
            None => String::new(),
            Some(Type::String) => ", const std::string&".to_owned(),
            Some(_) => format!(", {kept}"),
        };
        let on = match kind.is_answered(event) {
            true => "hear",
            false => "on",
        };
        let _ = write!(
            out,
            "\n{}    template <class F>\n        requires nativane::detail::handler_of<F{given}>\n\
             \x20   {own} {method}(\n        F&& handler, {WHERE}) const\n    {{\n\
             \x20       return extension::template {on}<{kept}>({method:?}, std::forward<F>(handler),\n\
             \x20           {}, where);\n    }}\n",
            text::documented(extension, event, "///", text::line),
            function(&method),
        );
    }
    for call in extension.kind_calls(kind) {
        let out = if kind.is_internal(&call.name) {
            &mut hidden
        } else {
            &mut *out
        };
        let mut parameters = String::new();
        let mut arguments = String::new();
        for one in &call.parameters {
            let own = name(&one.name);
            let _ = write!(parameters, "{} {own}, ", value(extension, &one.ty, false));
            let _ = match one.ty {
                Type::String => write!(arguments, ", {own}.data(), {own}.size()"),
                Type::Bool => write!(arguments, ", {own} ? 1 : 0"),
                Type::Enum(_) => write!(arguments, ", static_cast<std::int32_t>({own})"),
                _ => write!(arguments, ", {own}"),
            };
        }
        if !call.returns.is_empty() {
            let mut places = String::new();
            let mut values = Vec::new();
            for one in &call.returns {
                let own = format!("{}_", one.name);
                let (ty, value) = match one.ty {
                    Type::Bool => ("std::int32_t", format!("{own} != 0")),
                    _ => ("double", own.clone()),
                };
                let _ = writeln!(places, "        {ty} {own} = 0;");
                let _ = write!(arguments, ", &{own}");
                values.push(value);
            }
            // Clang warns of braces around a single number.
            let result = match &values[..] {
                [one] => one.clone(),
                several => format!("{{{}}}", several.join(", ")),
            };
            let _ = write!(
                out,
                "\n{}    {} {}(\n        {parameters}{WHERE}) const\n    {{\n{places}\
                 \x20       extension::call({:?}, {}, where{arguments});\n\
                 \x20       return {result};\n    }}\n",
                text::parameters(call, "///", text::line),
                results(call),
                name(&call.name),
                call.name,
                function(&call.name),
            );
            continue;
        }
        let _ = write!(
            out,
            "\n{}    {own} {}(\n        {parameters}{WHERE}) const\n    {{\n\
             \x20       return extension::call({:?}, {}, where{arguments});\n    }}\n",
            text::parameters(call, "///", text::line),
            name(&call.name),
            call.name,
            function(&call.name),
        );
    }
    if kind.draws() {
        let out = if kind.is_internal(DRAW) {
            &mut hidden
        } else {
            &mut *out
        };
        let _ = write!(
            out,
            "\n    /// Shows this drawing instead of the one before.\n    {own} draw(\n\
             \x20       const {own}_drawing& drawing, {WHERE}) const\n    {{\n\
             \x20       return extension::call(\"draw\", {}, where, drawing.numbers_.data(),\n\
             \x20           drawing.numbers_.size(), drawing.text_.data(), drawing.text_.size());\n    }}\n",
            function(DRAW)
        );
    }
    if has_internals {
        let space = if is_internal { "" } else { "detail::" };
        let _ = write!(
            out,
            "\nprivate:\n    friend struct {space}{internals};\n{hidden}"
        );
    }
    out.push_str("};\n\n");
    if is_internal {
        out.push_str("} // namespace detail\n\n");
    }
}

/// The default of a property as C++ writes it.
fn default(extension: &Extension, property: &Property) -> String {
    use crate::Default as D;
    match (&property.default, &property.ty) {
        (D::Bool(value), _) => value.to_string(),
        (D::F64(value), _) => value.to_string(),
        (D::String(text), _) => format!("{text:?}"),
        (D::Enum(value), Type::Enum(of)) => {
            format!("::{}::{}::{}", extension.prefix(), name(of), name(value))
        }
        // Not among the types that are generated.
        _ => String::new(),
    }
}
