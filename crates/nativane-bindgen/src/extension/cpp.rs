//! The binding of an extension for C++.

use std::fmt::Write as _;

use super::files::DO_NOT_EDIT;
use super::text;
use super::{Extension, ExtensionKind};
use crate::cpp::name;
use crate::rust::snake;
use crate::{Property, Type};

/// The last parameter of every method.
const WHERE: &str = "std::source_location where = std::source_location::current()";

/// Generates `include/<prefix>.hpp`.
pub(super) fn generate(extension: &Extension) -> String {
    let prefix = extension.prefix();
    let guard = format!("{}_HPP", prefix.to_uppercase());
    let mut out = format!(
        "// {}\n// {DO_NOT_EDIT}\n//\n// {}\n//\n\
         // An application includes the header of its platform before this one, in every file:\n\
         // <nativane/gtk.hpp>, <nativane/win32.hpp> or <nativane/appkit.hpp>.\n\
         #ifndef {guard}\n#define {guard}\n\n\
         #include <cstddef>\n#include <cstdint>\n#include <source_location>\n#include <string>\n\
         #include <string_view>\n#include <utility>\n\n\
         #include <nativane.hpp>\n#include <nativane/extension.hpp>\n\n#include \"{prefix}.h\"\n\n\
         namespace {prefix} {{\n\n",
        extension.is_generated(),
        text::line(&extension.doc)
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
    let _ = write!(out, "}} // namespace {prefix}\n\n#endif\n");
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

fn class(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let own = name(&kind.name);
    let prefix = extension.prefix();
    let upper = prefix.to_uppercase();
    let library = format!("{}_library", snake(&kind.name));
    let function = |of: &str| format!("&{prefix}_{}_{of}", snake(&kind.name));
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
         #endif\n}};\n\n}} // namespace detail\n\n\
         /// {}\nclass {own} : public nativane::extension<{own}, detail::{library}> {{\npublic:\n\
         \x20   static constexpr const char* kind_name = \"{own}\";\n\
         \x20   static constexpr const char* described_name = \"{}\";\n\n\
         \x20   explicit {own}(const nativane::ui& ui,\n        {WHERE})\n\
         \x20       : extension(ui, where)\n    {{\n",
        function("new"),
        function("widget"),
        function("free"),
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
        let Some(payload) = &event.payload else {
            continue;
        };
        let property = payload.property.as_ref();
        if let Some(property) = property.and_then(|key| extension.property(key)) {
            let method = format!("on_{}", event.name);
            let _ = writeln!(
                out,
                "        extension::template edits<{}>(\n            {:?}, {method:?}, {});",
                value(extension, &payload.ty, true),
                property.name,
                function(&method)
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
    for event in &kind.events {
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
        let _ = write!(
            out,
            "\n{}    template <class F>\n        requires nativane::detail::handler_of<F{given}>\n\
             \x20   {own} {method}(\n        F&& handler, {WHERE}) const\n    {{\n\
             \x20       return extension::template on<{kept}>({method:?}, std::forward<F>(handler),\n\
             \x20           {}, where);\n    }}\n",
            text::documented(extension, event, "///", text::line),
            function(&method),
        );
    }
    for call in extension.kind_calls(kind) {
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
    out.push_str("};\n\n");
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
