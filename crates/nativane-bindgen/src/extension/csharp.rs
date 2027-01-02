//! The binding of an extension for C#, and the names that it cannot have there.

use std::collections::HashSet;
use std::fmt::Write as _;

use super::files::DO_NOT_EDIT;
use super::shapes::{self, Spelling, Step};
use super::{DRAW, Extension, ExtensionKind, NEW, SHARED_PROPERTIES, ShapeType, text};
use crate::csharp::{PLACE, doc, handler_name, name};
use crate::parse::check_name;
use crate::rust::{article, snake};
use crate::{KindEvent, Property, SpecError, Type};

/// The words of C# that a name in lower case can be.
const KEYWORDS: &[&str] = &[
    "abstract",
    "as",
    "base",
    "bool",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "checked",
    "class",
    "const",
    "continue",
    "decimal",
    "default",
    "delegate",
    "do",
    "double",
    "else",
    "enum",
    "event",
    "explicit",
    "extern",
    "false",
    "finally",
    "fixed",
    "float",
    "for",
    "foreach",
    "goto",
    "if",
    "implicit",
    "in",
    "int",
    "interface",
    "internal",
    "is",
    "lock",
    "long",
    "namespace",
    "new",
    "null",
    "object",
    "operator",
    "out",
    "override",
    "params",
    "private",
    "protected",
    "public",
    "readonly",
    "ref",
    "return",
    "sbyte",
    "sealed",
    "short",
    "sizeof",
    "stackalloc",
    "static",
    "string",
    "struct",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "uint",
    "ulong",
    "unchecked",
    "unsafe",
    "ushort",
    "using",
    "virtual",
    "void",
    "volatile",
    "while",
];

/// The types that the generated code names. One of the same name in the namespace of the
/// extension, or a part of that, would hide them.
const TYPES: &[&str] = &[
    "Action",
    "CallerFilePath",
    "CallerFilePathAttribute",
    "CallerLineNumber",
    "CallerLineNumberAttribute",
    "Extension",
    "ExtensionDrawing",
    "ExtensionEvent",
    "ExtensionInstance",
    "ExtensionKind",
    "ExtensionLibrary",
    "ExtensionProperty",
    "Func",
    "LibraryImport",
    "LibraryImportAttribute",
    "MemoryMarshal",
    "Native",
    "ReadOnlySpan",
    "Rect",
    "Signal",
    "Task",
    "Ui",
];

/// What every object of .NET has.
const OF_OBJECTS: &[&str] = &[
    "Equals",
    "Finalize",
    "GetHashCode",
    "GetType",
    "MemberwiseClone",
    "ReferenceEquals",
    "ToString",
];

/// What the class that each handle comes from has besides the shared properties.
const MEMBERS: &[&str] = &[
    "ContextMenu",
    "Destroy",
    "Detach",
    "Focus",
    "Follow",
    "Handle",
    "Instance",
    "RemoveContextMenu",
    "ScrollIntoView",
];

/// Names that a tuple has already.
const OF_TUPLES: &[&str] = &["CompareTo", "Deconstruct", "Rest"];

const WORD: &str = "a word of the namespace for C#, which an application would find for it: change \
                    the key `csharp`, or leave it out";

const USES: &str = "a name that the code for C# uses";

/// Refuses what only a description with a name for C# cannot have.
pub(super) fn check(extension: &Extension) -> Result<(), SpecError> {
    let Some(namespace) = &extension.csharp else {
        return Ok(());
    };
    let taken = |entry: String, name: &str, by| {
        Err(SpecError::TakenName {
            entry,
            name: name.to_owned(),
            by,
        })
    };
    let entry = format!("extension \"{}\"", extension.name);
    let is_word = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_uppercase())
            && part.chars().all(|c| c.is_ascii_alphanumeric())
    };
    let expected = (!namespace.split('.').all(is_word)).then_some(
        "a namespace for C#: words with a `.` between them, each of letters and digits \
         and with a capital first",
    );
    check_name(&entry, expected)?;
    let ours = ["AppKit", "Extensions", "Gtk", "Win32"];
    let within = namespace.strip_prefix("Nativane.");
    if namespace == "Nativane" || within.is_some_and(|name| ours.contains(&name)) {
        return taken(entry, namespace, "a namespace of Nativane itself");
    }
    if namespace == "System" || namespace.starts_with("System.") {
        return taken(entry, namespace, "a namespace of .NET itself");
    }
    if let Some(part) = namespace.split('.').find(|part| TYPES.contains(part)) {
        return taken(entry, part, USES);
    }

    let enums = extension.enums.iter().map(|one| ("enum", &one.name));
    let kinds = extension.kinds.iter().map(|one| ("kind", &one.name));
    for (what, name) in enums.chain(kinds) {
        let entry = format!("{what} \"{name}\"");
        if TYPES.contains(&name.as_str()) {
            return taken(entry, name, USES);
        }
        // Code in `Acme.Dashboard` would find the namespace `Acme.Gauge` for `Gauge`, and all code
        // the first word.
        if namespace.split('.').any(|part| part == name) {
            return taken(entry, name, WORD);
        }
    }
    for call in &extension.calls {
        let entry = format!("call \"{}\"", call.name);
        let own = call.parameters.iter().map(|one| one.name.as_str());
        for one in own {
            let entry = format!("{entry}, parameter \"{one}\"");
            if KEYWORDS.contains(&parameter(one).as_str()) {
                return taken(entry, one, "a word of C#");
            }
            if ["file", "line"].contains(&one) {
                return taken(entry, one, USES);
            }
        }
        if call.returns.len() > 1 {
            for one in &call.returns {
                let own = name(&one.name);
                let is_place = own
                    .strip_prefix("Item")
                    .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
                let all = OF_TUPLES.iter().chain(OF_OBJECTS);
                if is_place || all.into_iter().any(|name| *name == own) {
                    return taken(format!("{entry}, result \"{}\"", one.name), &one.name, USES);
                }
            }
        }
    }
    for shape in &extension.shapes {
        let entry = format!("shape \"{}\"", shape.name);
        for one in &shape.fields {
            if KEYWORDS.contains(&parameter(&one.name).as_str()) {
                let entry = format!("{entry}, field \"{}\"", one.name);
                return taken(entry, &one.name, "a word of C#");
            }
        }
        let own = name(&shape.name);
        if own == "Drawing" || OF_OBJECTS.contains(&own.as_str()) {
            return taken(entry, &shape.name, USES);
        }
    }
    for kind in &extension.kinds {
        members(extension, kind)?;
    }
    Ok(())
}

/// Refuses two members of one name in the class of a kind, or in that of its drawings.
fn members(extension: &Extension, kind: &ExtensionKind) -> Result<(), SpecError> {
    let entry = format!("kind \"{}\"", kind.name);
    let mut seen: HashSet<String> = MEMBERS
        .iter()
        .chain(OF_OBJECTS)
        // What the methods use of a type of this name would be the method then.
        .chain(TYPES)
        .map(|name| (*name).to_owned())
        .chain(SHARED_PROPERTIES.iter().map(|one| name(one)))
        .chain(kind.draws().then(|| name(DRAW)))
        // A class of C# has no member with its own name.
        .chain([kind.name.clone()])
        .collect();
    let properties = extension.kind_properties(kind);
    let properties = properties.map(|one| (&one.name, name(&one.name)));
    let events = kind.events.iter().map(|one| &one.name);
    let events = events.map(|one| (one, handler_name(one)));
    let calls = extension.kind_calls(kind);
    let calls = calls.map(|one| (&one.name, name(&one.name)));
    for (of, member) in properties.chain(events).chain(calls) {
        if !seen.insert(member) {
            return Err(SpecError::TakenName {
                entry: format!("{entry}, method \"{of}\""),
                name: of.clone(),
                by: USES,
            });
        }
    }
    let ty = format!("{}Drawing", kind.name);
    let mut seen = HashSet::from([ty]);
    for shape in &kind.shapes {
        if !seen.insert(name(shape)) {
            return Err(SpecError::TakenName {
                entry: format!("{entry}, shape \"{shape}\""),
                name: shape.clone(),
                by: USES,
            });
        }
    }
    Ok(())
}

/// Generates `Generated.g.cs` of the assembly with this namespace.
pub(super) fn generate(extension: &Extension, namespace: &str) -> String {
    let mut code = String::new();
    for one in &extension.enums {
        code.push('\n');
        doc(&mut code, "", &xml(&one.doc), "");
        let _ = write!(code, "public enum {}\n{{", one.name);
        for (at, value) in one.values.iter().enumerate() {
            code.push_str(if at == 0 { "\n" } else { "\n\n" });
            doc(&mut code, "    ", &xml(&value.doc), "");
            let _ = write!(code, "    {} = {},", name(&value.name), value.code);
        }
        code.push_str("\n}\n");
    }
    for kind in &extension.kinds {
        if kind.draws() {
            writer(&mut code, extension, kind);
        }
        handle(&mut code, extension, kind);
    }
    native(&mut code, extension);
    // An unused one is a remark of the compiler.
    let uses = [
        ("System", ["Action", "Func<", "ReadOnlySpan<"].as_slice()),
        ("System.Runtime.CompilerServices", &["[CallerFilePath]"]),
        ("System.Runtime.InteropServices", &["[LibraryImport("]),
        ("System.Threading.Tasks", &["Task>"]),
        ("Nativane", &["Ui ", "Signal<", "Rect "]),
        ("Nativane.Extensions", &["Extension"]),
    ];
    let mut usings = String::new();
    for (of, names) in uses {
        if names.iter().any(|name| code.contains(name)) {
            let _ = writeln!(usings, "using {of};");
        }
    }
    format!(
        "// <auto-generated/>\n// {}\n// {DO_NOT_EDIT}\n#nullable enable\n\n\
         {usings}\nnamespace {namespace};\n{code}",
        extension.is_generated()
    )
}

/// A text of the description in XML.
fn xml(doc: &str) -> String {
    let doc = text::plain(doc);
    let doc = doc.trim();
    match doc.matches('`').count() % 2 {
        0 => crate::csharp::xml(doc),
        // One backtick begins no code.
        _ => crate::csharp::xml(&doc.replace('`', "'")),
    }
}

/// Remarks: what is said about each value, and then the rest.
fn remarks(values: impl Iterator<Item = (String, String)>, rest: &str) -> String {
    let mut out = String::new();
    for (name, doc) in values {
        let _ = writeln!(out, "<para><c>{name}</c>: {}</para>", xml(&doc));
    }
    out.push_str(rest);
    out.trim_end().to_owned()
}

/// A name for a parameter, such as `isOpen`.
fn parameter(of: &str) -> String {
    lower_first(&name(of))
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|c| c.to_ascii_lowercase());
    first.into_iter().chain(chars).collect()
}

fn type_of(ty: &Type) -> &str {
    match ty {
        Type::F64 => "double",
        Type::Bool => "bool",
        Type::Enum(of) => of,
        // The others are refused before.
        _ => "string",
    }
}

/// The name of what describes a property or an event with a value of this type.
fn factory(ty: &Type) -> String {
    match ty {
        Type::F64 => "Number".to_owned(),
        Type::Bool => "Flag".to_owned(),
        Type::Enum(of) => format!("Choice<{of}>"),
        _ => "Text".to_owned(),
    }
}

/// What it takes after the function.
fn names_of(ty: &Type) -> &'static str {
    match ty {
        Type::Enum(_) => ", Native.nameOf",
        _ => "",
    }
}

/// `public`, or `internal` for what only the package uses.
fn seen(kind: &ExtensionKind, of: &str) -> &'static str {
    match kind.is_internal(of) {
        true => "internal",
        false => "public",
    }
}

/// The default of a property as C# writes it.
fn default(property: &Property) -> String {
    use crate::Default as D;
    match (&property.default, &property.ty) {
        (D::Bool(value), _) => format!("`{value}`"),
        (D::F64(value), _) => value.to_string(),
        (D::String(text), _) => format!("`{text:?}`"),
        (D::Enum(value), Type::Enum(of)) => format!("`{of}.{}`", name(value)),
        // Not among the types that are generated.
        _ => String::new(),
    }
}

/// What writes a drawing of a kind.
fn writer(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let ty = format!("{}Drawing", kind.name);
    let access = seen(kind, DRAW);
    out.push('\n');
    doc(
        out,
        "",
        &format!("A drawing of a <c>{}</c>.", kind.name),
        "Each method adds a shape on top of those before. A new one is empty.",
    );
    let _ = write!(
        out,
        "{access} sealed class {ty}\n{{\n    internal ExtensionDrawing Drawing {{ get; }} = new();\n"
    );
    let spelling = Spelling {
        flag: |of| format!("{of} ? 1 : 0"),
        code: |of| format!("(int){of}"),
        // It adds the bytes too.
        text_len: |of| format!("Drawing.Text({of})"),
        points_len: |of| format!("{of}.Length"),
        item: |of, ty, at| {
            let parts: &[&str] = match ty {
                ShapeType::Rect => &["X", "Y", "Width", "Height"],
                ShapeType::Color => &["Light", "Dark"],
                _ => &["X", "Y"],
            };
            format!("{of}.{}", parts.get(at).copied().unwrap_or_default())
        },
    };
    for shape in extension.kind_shapes(kind) {
        let parameters = shape.fields.iter().map(|field| {
            let ty = match &field.ty {
                ShapeType::Value(ty) => type_of(ty),
                ShapeType::Text => "string",
                ShapeType::Point => "(double X, double Y)",
                ShapeType::Color => "(double Light, double Dark)",
                ShapeType::Rect => "Rect",
                ShapeType::Points => "ReadOnlySpan<(double X, double Y)>",
            };
            format!("{ty} {}", parameter(&field.name))
        });
        let parameters: Vec<_> = parameters.collect();
        out.push('\n');
        let fields = shape.fields.iter().map(|f| {
            let doc = format!("{}{}", f.doc, shapes::note(&f.ty));
            (parameter(&f.name), doc)
        });
        doc(out, "    ", &xml(&shape.doc), &remarks(fields, ""));
        let _ = write!(
            out,
            "    public {ty} {}({})\n    {{\n",
            name(&shape.name),
            parameters.join(", ")
        );
        for step in shapes::steps(shape, parameter, &spelling) {
            let _ = match step {
                Step::Numbers(all) => writeln!(out, "        Drawing.Add({});", all.join(", ")),
                Step::Points(of) => writeln!(out, "        Drawing.Add({of});"),
                Step::Text(_) => Ok(()),
            };
        }
        out.push_str("        return this;\n    }\n");
    }
    out.push_str("}\n");
}

fn handle(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let ty = &kind.name;
    let of_c = format!("Native.{}_{}", extension.prefix(), snake(ty));
    out.push('\n');
    doc(
        out,
        "",
        &xml(&kind.doc),
        "It is not shown until it is the child of another node. One that never is stays, with\n\
         its handlers, until it is destroyed or the application ends.",
    );
    // Partial, for what is written by hand.
    let _ = write!(
        out,
        // Public also if only the package makes one: what is written by hand gives it out.
        "public sealed unsafe partial class {ty} : Extension<{ty}>\n{{"
    );
    descriptions(out, extension, kind, &of_c);
    out.push('\n');
    doc(
        out,
        "    ",
        &format!("Makes {} <c>{ty}</c>.", article(ty)),
        "",
    );
    let _ = write!(
        out,
        "    {} {ty}(Ui ui, {PLACE})\n        : base(ui, ExtensionLibrary.Frame, static () => kind, file, line)\n    {{\n    }}\n",
        seen(kind, NEW)
    );
    for property in extension.kind_properties(kind) {
        let own = name(&property.name);
        let field = format!("{}Property", lower_first(&own));
        let given = type_of(&property.ty);
        let default = format!("Default: {}.", xml(&default(property)));
        let values = [
            (given.to_owned(), "value", "Set", default.clone()),
            (
                format!("Signal<{given}>"),
                "signal",
                "Bind",
                format!("It follows the signal. {default}"),
            ),
        ];
        for (takes, value, method, remarks) in values {
            out.push('\n');
            doc(out, "    ", &xml(&property.doc), &remarks);
            let call = format!("Instance.{method}({field}, {value}, file, line);");
            chained(
                out,
                "public",
                ty,
                &own,
                &format!("{takes} {value}, "),
                &call,
            );
        }
    }
    for event in &kind.events {
        on(out, extension, kind, event);
    }
    for call in extension.kind_calls(kind) {
        out.push('\n');
        let values = text::fields(call).map(|(of, doc)| (shown(call, of), doc));
        doc(out, "    ", &xml(&call.doc), &remarks(values, ""));
        calls(out, kind, call, &of_c);
    }
    if kind.draws() {
        out.push('\n');
        doc(
            out,
            "    ",
            "Shows this drawing instead of the one before.",
            "Null is an empty one.",
        );
        let call = format!("Instance.Draw(drawing?.Drawing ?? new(), &{of_c}_draw, file, line);");
        let takes = format!("{ty}Drawing? drawing, ");
        chained(out, seen(kind, DRAW), ty, "Draw", &takes, &call);
    }
    out.push_str("}\n");
}

/// A method that returns the handle.
fn chained(out: &mut String, access: &str, ty: &str, method: &str, takes: &str, call: &str) {
    let _ = write!(
        out,
        "    {access} {ty} {method}({takes}{PLACE})\n    {{\n        {call}\n        \
         return this;\n    }}\n"
    );
}

/// What the library has for the kind, in fields.
fn descriptions(out: &mut String, extension: &Extension, kind: &ExtensionKind, of_c: &str) {
    out.push('\n');
    for property in extension.kind_properties(kind) {
        let own = name(&property.name);
        let _ = writeln!(
            out,
            "    private static readonly ExtensionProperty<{}> {}Property =\n        \
             ExtensionProperty.{}({:?}, \"{own}\", &{of_c}_set_{}{});\n",
            type_of(&property.ty),
            lower_first(&own),
            factory(&property.ty),
            property.name,
            property.name,
            names_of(&property.ty),
        );
    }
    // Those that the library is listened to for from the beginning.
    let mut always = Vec::new();
    for event in &kind.events {
        let field = format!("{}Event", lower_first(&name(&event.name)));
        let (value, factory, names) = match &event.payload {
            None => ("ValueTuple", "Plain".to_owned(), ""),
            Some(payload) => (
                type_of(&payload.ty),
                factory(&payload.ty),
                names_of(&payload.ty),
            ),
        };
        let property = event.payload.as_ref().and_then(|p| p.property.as_ref());
        let property = property.and_then(|key| extension.property(key));
        let mut more = String::new();
        if let Some(property) = property {
            let _ = write!(more, ", property: {:?}", property.name);
        }
        if event.heard {
            let _ = write!(more, ", heard: &{of_c}_{}_heard", event.name);
        }
        if !more.is_empty() {
            always.push(field.clone());
        }
        let _ = writeln!(
            out,
            "    private static readonly ExtensionEvent<{value}> {field} =\n        \
             ExtensionEvent.{factory}(\"{}\", &{of_c}_on_{}{names}{more});\n",
            handler_name(&event.name),
            event.name
        );
    }
    let mut more = Vec::new();
    if let Some(value) = kind.value.as_ref().and_then(|key| extension.property(key)) {
        more.push(format!("Value = {:?}", value.name));
        more.push(format!("Enter = &{of_c}_enter"));
    }
    if kind.parts {
        more.push(format!("Parts = &{of_c}_parts"));
        more.push(format!("ClickPart = &{of_c}_click_part"));
    }
    if !always.is_empty() {
        more.push(format!("Events = [{}]", always.join(", ")));
    }
    // After the others, as they are made in this order.
    let _ = write!(
        out,
        "    private static readonly ExtensionKind kind = new(\n        \
         Native.library, {:?}, &{of_c}_new, &{of_c}_widget, &{of_c}_free)",
        kind.name
    );
    if !more.is_empty() {
        out.push_str("\n    {\n");
        for one in more {
            let _ = writeln!(out, "        {one},");
        }
        out.push_str("    }");
    }
    out.push_str(";\n");
}

/// The methods of an event: for a handler that returns at once, and for an `async` one. Only
/// the package answers at once.
fn on(out: &mut String, extension: &Extension, kind: &ExtensionKind, event: &KindEvent) {
    let value = event.payload.as_ref().map(|payload| type_of(&payload.ty));
    let action = value.map_or("Action".to_owned(), |value| format!("Action<{value}>"));
    let task = value.map_or("Func<Task>".to_owned(), |value| {
        format!("Func<{value}, Task>")
    });
    let (method, handlers) = match kind.is_answered(event) {
        true => ("Hear", vec![action]),
        false => ("On", vec![action, task]),
    };
    let about = text::payload(event).into_iter();
    let about = about.map(|(name, doc)| (parameter(name), doc.to_owned()));
    let remarks = remarks(about, "It replaces the handler set before.");
    for handler in handlers {
        out.push('\n');
        doc(
            out,
            "    ",
            &xml(extension.event_doc(&event.name)),
            &remarks,
        );
        let field = format!("{}Event", lower_first(&name(&event.name)));
        chained(
            out,
            seen(kind, &event.name),
            &kind.name,
            &handler_name(&event.name),
            &format!("{handler} handler, "),
            &format!("Instance.{method}({field}, handler, file, line);"),
        );
    }
}

/// How the documentation names a value of a call: several results are parts of a tuple.
fn shown(call: &super::Call, of: &str) -> String {
    match call.returns.iter().any(|one| one.name == of) {
        true => name(of),
        false => parameter(of),
    }
}

fn calls(out: &mut String, kind: &ExtensionKind, call: &super::Call, of_c: &str) {
    let access = seen(kind, &call.name);
    let (ty, own) = (&kind.name, name(&call.name));
    let (mut takes, mut before) = (String::new(), String::new());
    let mut arguments = String::new();
    let mut pinned = false;
    for one in &call.parameters {
        let value = parameter(&one.name);
        let _ = write!(takes, "{} {value}, ", type_of(&one.ty));
        let argument = match one.ty {
            Type::F64 => value,
            Type::Bool => format!("{value} ? 1 : 0"),
            Type::Enum(_) => format!("(int){value}"),
            _ => {
                let _ = writeln!(
                    before,
                    "                var {value}_ = ExtensionInstance.Encode({value});"
                );
                pinned = true;
                format!("{value}__, (nuint){value}_.Length")
            }
        };
        let _ = write!(arguments, ", {argument}");
    }
    // An empty text has an address too.
    if pinned {
        for one in call.parameters.iter().filter(|one| one.ty == Type::String) {
            let value = parameter(&one.name);
            let _ = writeln!(
                before,
                "                fixed (byte* {value}__ = &MemoryMarshal.GetArrayDataReference({value}_))"
            );
        }
    }
    let results: Vec<_> = call
        .returns
        .iter()
        .map(|one| {
            let place = format!("{}_", parameter(&one.name));
            let _ = write!(arguments, ", &{place}");
            match one.ty {
                Type::Bool => (
                    "bool",
                    "int",
                    format!("{place} != 0"),
                    place,
                    name(&one.name),
                ),
                _ => ("double", "double", place.clone(), place, name(&one.name)),
            }
        })
        .collect();
    let function = format!("{of_c}_{}(_of{arguments})", call.name);
    if results.is_empty() {
        let body = match pinned {
            false => format!("Instance.Call(\"{own}\", _of => {function}, file, line);"),
            true => format!(
                "Instance.Call(\n            \"{own}\",\n            _of =>\n            {{\n{before}                \
                 {{\n                    return {function};\n                }}\n            }},\n            \
                 file, line);"
            ),
        };
        chained(out, access, ty, &own, &takes, &body);
        return;
    }
    let returned = match results.as_slice() {
        [(ty, ..)] => (*ty).to_owned(),
        all => {
            let all = all.iter().map(|(ty, _, _, _, name)| format!("{ty} {name}"));
            format!("({})", all.collect::<Vec<_>>().join(", "))
        }
    };
    let values: Vec<_> = results
        .iter()
        .map(|(_, _, value, ..)| value.as_str())
        .collect();
    let values = match values.as_slice() {
        [one] => (*one).to_owned(),
        all => format!("({})", all.join(", ")),
    };
    let mut places = String::new();
    for (_, ty, _, place, _) in &results {
        let _ = writeln!(places, "                {ty} {place} = 0;");
    }
    let _ = write!(
        out,
        "    {access} {returned} {own}({takes}{PLACE})\n    {{\n        \
         {returned} _result = default;\n        \
         Instance.Call(\n            \"{own}\",\n            _of =>\n            {{\n\
         {places}{before}                {{\n                    \
         var _status = {function};\n                    \
         _result = {values};\n                    \
         return _status;\n                }}\n            }},\n            \
         file, line);\n        return _result;\n    }}\n"
    );
}

/// The functions of the library, and the names of the values of its enums.
fn native(out: &mut String, extension: &Extension) {
    let prefix = extension.prefix();
    let version = extension.version;
    let _ = write!(
        out,
        "\ninternal static unsafe partial class Native\n{{\n    \
         internal static readonly ExtensionLibrary library = new(\n        \
         {prefix:?}, 0x{:04X}{:04X},\n        \
         &{prefix}_version, &{prefix}_last_error);\n",
        version.major, version.minor
    );
    for one in &extension.enums {
        let _ = write!(
            out,
            "\n    internal static string? nameOf({0} value) => value switch\n    {{\n",
            one.name
        );
        for value in &one.values {
            let _ = writeln!(
                out,
                "        {}.{} => {:?},",
                one.name,
                name(&value.name),
                value.name
            );
        }
        out.push_str("        _ => null,\n    };\n");
    }
    let mut function = |returns: &str, own: &str, takes: &str| {
        let _ = write!(
            out,
            "\n    [LibraryImport({prefix:?})]\n    \
             internal static partial {returns} {prefix}_{own}({takes});\n"
        );
    };
    function("uint", "version", "");
    function("byte*", "last_error", "");
    let given = |ty: &Type, name: &str| match ty {
        Type::F64 => format!("double {name}"),
        Type::Bool | Type::Enum(_) => format!("int {name}"),
        _ => format!("byte* {name}, nuint {name}_len"),
    };
    for kind in &extension.kinds {
        let of = snake(&kind.name);
        function("nint", &format!("{of}_new"), "");
        function("nint", &format!("{of}_widget"), "nint of");
        function("void", &format!("{of}_free"), "nint of");
        for property in extension.kind_properties(kind) {
            function(
                "int",
                &format!("{of}_set_{}", property.name),
                &format!("nint of, {}", given(&property.ty, "value")),
            );
        }
        for event in &kind.events {
            let value = match event.payload.as_ref().map(|payload| &payload.ty) {
                None => "",
                Some(Type::F64) => " double,",
                Some(Type::Bool | Type::Enum(_)) => " int,",
                Some(_) => " byte*, nuint,",
            };
            function(
                "int",
                &format!("{of}_on_{}", event.name),
                &format!("nint of, delegate* unmanaged<void*,{value} void> handler, void* data"),
            );
            if event.heard {
                function("int", &format!("{of}_{}_heard", event.name), "nint of");
            }
        }
        for call in extension.kind_calls(kind) {
            let mut takes = "nint _of".to_owned();
            for one in &call.parameters {
                let _ = write!(takes, ", {}", given(&one.ty, &format!("@{}", one.name)));
            }
            for one in &call.returns {
                let ty = match one.ty {
                    Type::Bool => "int*",
                    _ => "double*",
                };
                let _ = write!(takes, ", {ty} @{}", one.name);
            }
            function("int", &format!("{of}_{}", call.name), &takes);
        }
        if kind.value.is_some() {
            function(
                "int",
                &format!("{of}_enter"),
                "nint of, byte* text, nuint text_len",
            );
        }
        if kind.parts {
            function(
                "int",
                &format!("{of}_parts"),
                "nint of, delegate* unmanaged<void*, byte*, nuint, byte*, nuint, double, double, \
                 double, double, void> tell, void* data",
            );
            function(
                "int",
                &format!("{of}_click_part"),
                "nint of, byte* name, nuint name_len",
            );
        }
        if kind.draws() {
            function(
                "int",
                &format!("{of}_draw"),
                "nint of, double* numbers, nuint count, byte* text, nuint text_len",
            );
        }
    }
    out.push_str("}\n");
}
