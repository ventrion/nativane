//! The binding of an extension for TypeScript.

use std::fmt::Write as _;

use super::files::DO_NOT_EDIT;
use super::shapes::{self, Spelling, Step};
use super::text;
use super::{DRAW, Extension, ExtensionKind, NEW, Shape, ShapeType};
use crate::Type;
use crate::typescript::{comment, default_value, handler_name, kebab, name};

/// Generates `src/generated.ts` of the package, whose name on npm is `npm`.
pub(super) fn generate(extension: &Extension, npm: &str) -> String {
    let mut out = header(extension);
    comment(&mut out, "", &text::plain(&extension.doc));
    let signals = extension.kinds.iter().any(|k| !k.properties.is_empty());
    let events = extension.kinds.iter().any(|k| !k.events.is_empty());
    let types = [
        events.then_some("Handler"),
        signals.then_some("Property"),
        Some("Ui"),
    ];
    let types: Vec<_> = types.into_iter().flatten().collect();
    // Under names that no type or function of a description has.
    let _ = write!(
        out,
        "\nimport type {{ {} }} from \"nativane\";\n\
         import * as extension_ from \"nativane/extension\";\n\n\
         import {{ ffi as ffi_ }} from \"./ffi.ts\";\n",
        types.join(", ")
    );
    let version = extension.version;
    let _ = write!(
        out,
        "\n/** The library, whose `missing` the package may fill. */\n\
         export const library_ = new extension_.Library({{\n  \
         module: import.meta.url,\n  package: \"{npm}\",\n  name: \"{}\",\n  \
         version: [{}, {}],\n  ffi: ffi_,\n}});\n",
        extension.prefix(),
        version.major,
        version.minor
    );
    for one in &extension.enums {
        let ty = &one.name;
        let mut doc = format!("{}\n", text::plain(&one.doc));
        for value in &one.values {
            let _ = write!(
                doc,
                "\n`\"{}\"`: {}",
                kebab(&value.name),
                text::plain(&value.doc)
            );
        }
        comment(&mut out, "", &doc);
        let values: Vec<_> = one
            .values
            .iter()
            .map(|v| format!("\"{}\"", kebab(&v.name)))
            .collect();
        let _ = writeln!(out, "export type {ty} = {};", values.join(" | "));
        let _ = writeln!(
            out,
            "\nconst {} = extension_.enumeration<{ty}>({{",
            constant(ty)
        );
        for value in &one.values {
            let _ = writeln!(out, "  \"{}\": {},", kebab(&value.name), value.code);
        }
        out.push_str("});\n");
    }
    for kind in &extension.kinds {
        if kind.draws() {
            writer(&mut out, extension, kind);
        }
        class(&mut out, extension, kind);
    }
    out
}

/// Generates `src/ffi.ts` of the package: the one file that names the package with which C is
/// called.
pub(super) fn ffi(extension: &Extension) -> String {
    header(extension) + FFI
}

const FFI: &str = r#"
// How C is called, with the package koffi. Nothing else names it.

import koffi from "koffi";
import type { Ffi, ForeignResult, ForeignType } from "nativane/extension";

const TYPES: Record<ForeignType | ForeignResult, string> = {
  void: "void",
  i32: "int32_t",
  u32: "uint32_t",
  f64: "double",
  address: "void *",
  size: "size_t",
  // As a result, which ends with a byte 0. A parameter is two.
  text: "str",
  numbers: "void *",
  "i32*": "void *",
  "f64*": "void *",
};

/** The parameters of C for one of ours. */
function parametersOf(type: ForeignType): string[] {
  return type === "text" || type === "numbers" ? ["void *", "size_t"] : [TYPES[type]];
}

/** koffi has `null` for an address of 0. */
const address = (value: unknown): unknown => value === null ? 0n : value;

export const ffi: Ffi = {
  open(path) {
    const library = koffi.load(path);
    return {
      function(name, result, parameters) {
        let found: ReturnType<typeof library.func>;
        try {
          found = library.func(name, TYPES[result], parameters.flatMap(parametersOf));
        } catch (error) {
          if ((error as Error).message.startsWith("Cannot find function")) return undefined;
          throw error;
        }
        return (...values) => {
          const given = values.flatMap<unknown>((value, at) => {
            if (parameters[at] === "numbers") return [value, (value as Float64Array).length];
            if (parameters[at] !== "text") return [value];
            // With a byte 0 behind it, which is not part of its length.
            const bytes = Buffer.from(`${value}\0`);
            return [bytes, bytes.length - 1];
          });
          const returned: unknown = found(...given);
          if (result === "address") return address(returned);
          return result === "text" ? returned ?? "" : returned;
        };
      },
    };
  },
  callback(result, parameters, function_) {
    const type = koffi.pointer(koffi.proto(TYPES[result], parameters.flatMap(parametersOf)));
    const given = (...values: unknown[]) => function_(...(values.map(address) as never[]));
    const made = koffi.register(given, type);
    return { address: made, release: () => koffi.unregister(made) };
  },
  text(at, length) {
    return length === 0 ? "" : Buffer.from(koffi.view(at, length)).toString("utf8");
  },
};
"#;

fn header(extension: &Extension) -> String {
    format!("// {}\n// {DO_NOT_EDIT}\n", extension.is_generated())
}

/// The constant with what a value of an enum is to the runtime. No name ends in `_`.
fn constant(ty: &str) -> String {
    format!("{}_", name(ty))
}

/// The type of a value.
fn ts_type(ty: &Type) -> &str {
    match ty {
        Type::F64 => "number",
        Type::Bool => "boolean",
        Type::Enum(of) => of,
        _ => "string",
    }
}

/// What a value is to the runtime.
fn foreign(ty: &Type) -> String {
    match ty {
        Type::F64 => "extension_.number".to_owned(),
        Type::Bool => "extension_.boolean".to_owned(),
        Type::Enum(of) => constant(of),
        _ => "extension_.text".to_owned(),
    }
}

/// The name of a method. One that only the package uses has a `_` at the end.
fn seen(kind: &ExtensionKind, own: &str, method: String) -> String {
    match kind.is_internal(own) {
        true => format!("{method}_"),
        false => method,
    }
}

/// What writes a drawing of a kind.
fn writer(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let doc = format!(
        "A drawing of a `{}`: each method adds a shape on top of those before.",
        kind.name
    );
    comment(out, "", &doc);
    let _ = writeln!(
        out,
        "export class {}Drawing extends extension_.Drawing {{",
        kind.name
    );
    for shape in extension.kind_shapes(kind) {
        add_shape(out, shape);
    }
    out.push_str("}\n");
}

fn add_shape(out: &mut String, shape: &Shape) {
    let spelling = Spelling {
        flag: |of| format!("Number({of})"),
        // Written over below, as it takes the name of the enum.
        code: str::to_owned,
        text_len: |of| format!("this._length({of})"),
        points_len: |of| format!("{of}.length"),
        item: |of, _, at| match at {
            0 => format!("...{of}"),
            _ => String::new(),
        },
    };
    let mut shape_ = shape.clone();
    // The number of an enum is known to the writer of this one only with the type.
    for field in &mut shape_.fields {
        if let ShapeType::Value(Type::Enum(of)) = &field.ty {
            field.name = format!("this._code({}, {})", constant(of), name(&field.name));
            field.ty = ShapeType::Value(Type::F64);
        }
    }
    let point = "readonly [x: number, y: number]";
    let parameters: Vec<_> = shape
        .fields
        .iter()
        .map(|field| {
            let ty = match &field.ty {
                ShapeType::Value(ty) => ts_type(ty).to_owned(),
                ShapeType::Text => "string".to_owned(),
                ShapeType::Point => point.to_owned(),
                ShapeType::Color => "readonly [light: number, dark: number]".to_owned(),
                ShapeType::Rect => {
                    "readonly [x: number, y: number, width: number, height: number]".to_owned()
                }
                ShapeType::Points => format!("readonly ({point})[]"),
            };
            format!("{}: {ty}", name(&field.name))
        })
        .collect();
    let mut doc = format!("{}\n", text::plain(&shape.doc));
    for field in &shape.fields {
        let note = shapes::note(&field.ty);
        let _ = write!(
            doc,
            "\n`{}`: {}{note}",
            name(&field.name),
            text::plain(&field.doc)
        );
    }
    comment(out, "  ", &doc);
    head(out, &name(&shape.name), &parameters, "this");
    let spelled = |field: &str| match field.starts_with("this.") {
        true => field.to_owned(),
        false => name(field),
    };
    for step in shapes::steps(&shape_, spelled, &spelling) {
        let _ = match step {
            Step::Numbers(mut all) => {
                all.retain(|one| !one.is_empty());
                writeln!(out, "    this._numbers.push({});", all.join(", "))
            }
            Step::Points(of) => writeln!(
                out,
                "    for (const [x_, y_] of {of}) this._numbers.push(x_, y_);"
            ),
            Step::Text(of) => writeln!(out, "    this._text += {of};"),
        };
    }
    out.push_str("    return this;\n  }\n");
}

/// The head of a method, with a line for each parameter if one line is too short for all.
fn head(out: &mut String, method: &str, parameters: &[String], returns: &str) {
    let line = format!("  {method}({}): {returns} {{", parameters.join(", "));
    if line.chars().count() <= 100 {
        let _ = writeln!(out, "{line}");
        return;
    }
    let _ = writeln!(out, "  {method}(");
    for parameter in parameters {
        let _ = writeln!(out, "    {parameter},");
    }
    let _ = writeln!(out, "  ): {returns} {{");
}

fn method(out: &mut String, doc: &str, method: &str, parameters: &[String], body: &str) {
    comment(out, "  ", doc);
    head(out, method, parameters, "this");
    let _ = writeln!(out, "    return {body};\n  }}");
}

fn class(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let ty = &kind.name;
    comment(out, "", &text::plain(&kind.doc));
    let _ = write!(
        out,
        "export class {ty} extends extension_.Extension {{\n  \
         constructor(ui: Ui) {{\n    super(ui, library_, \"{}\");\n",
        crate::rust::snake(ty)
    );
    if let Some(value) = kind.value.as_ref().and_then(|key| extension.property(key)) {
        let _ = writeln!(out, "    this._valueForAgent(\"{}\");", value.name);
    }
    for event in &kind.events {
        let (own, function) = (handler_name(&event.name), format!("on_{}", event.name));
        let payload = event.payload.as_ref();
        let of = payload.map_or("null".to_owned(), |payload| foreign(&payload.ty));
        let property = payload.and_then(|payload| payload.property.as_ref());
        if let Some(property) = property.and_then(|key| extension.property(key)) {
            let _ = writeln!(
                out,
                "    this._edits(\"{}\", \"{own}\", \"{function}\", {of});",
                property.name
            );
        }
        if event.heard {
            let _ = writeln!(
                out,
                "    this._heard(\"{own}\", \"{function}\", {of}, \"{}_heard\");",
                event.name
            );
        }
    }
    if kind.parts {
        out.push_str("    this._parts();\n");
    }
    out.push_str("  }\n");
    for property in extension.kind_properties(kind) {
        let own = name(&property.name);
        let doc = format!(
            "{}\n\nDefault: {}.",
            text::plain(&property.doc),
            text::plain(&default_value(property))
        );
        method(
            out,
            &doc,
            &own,
            &[format!("value: Property<{}>", ts_type(&property.ty))],
            &format!(
                "this._set(\"{own}\", \"{}\", {}, value)",
                property.name,
                foreign(&property.ty)
            ),
        );
    }
    for event in &kind.events {
        let own = handler_name(&event.name);
        let payload = event.payload.as_ref();
        let handler = match payload {
            Some(payload) => format!("Handler<{}>", ts_type(&payload.ty)),
            None => "Handler".to_owned(),
        };
        let mut doc = text::plain(extension.event_doc(&event.name));
        if let Some((value, of)) = text::payload(event) {
            let _ = write!(
                doc,
                "\n\nThe handler gets `{}`: {}",
                name(value),
                text::plain(of)
            );
        }
        let on = match kind.is_answered(event) {
            true => "_hear",
            false => "_on",
        };
        let of = payload.map_or("null".to_owned(), |payload| foreign(&payload.ty));
        method(
            out,
            &doc,
            &seen(kind, &event.name, own.clone()),
            &[format!("handler: {handler}")],
            &format!("this.{on}(\"{own}\", \"on_{}\", {of}, handler)", event.name),
        );
    }
    for one in extension.kind_calls(kind) {
        call(out, kind, one);
    }
    if kind.draws() {
        method(
            out,
            "Shows this drawing instead of the one before.",
            &seen(kind, DRAW, DRAW.to_owned()),
            &[format!("drawing: {ty}Drawing")],
            "this._show(drawing)",
        );
    }
    out.push_str("}\n");
    if !kind.is_internal(NEW) {
        let function = name(ty);
        comment(
            out,
            "",
            &format!("Makes {} `{ty}`.", crate::rust::article(ty)),
        );
        let _ = writeln!(
            out,
            "export function {function}(ui: Ui): {ty} {{\n  return new {ty}(ui);\n}}"
        );
    }
}

/// The method of a call.
fn call(out: &mut String, kind: &ExtensionKind, one: &super::Call) {
    let own = name(&one.name);
    let mut doc = text::plain(&one.doc);
    let described = text::fields(one);
    for (at, (field, of)) in described.enumerate() {
        let before = if at == 0 { "\n\n" } else { "\n" };
        let _ = write!(doc, "{before}`{}`: {}", name(field), text::plain(&of));
    }
    let parameters: Vec<_> = one
        .parameters
        .iter()
        .map(|p| format!("{}: {}", name(&p.name), ts_type(&p.ty)))
        .collect();
    let given: String = one
        .parameters
        .iter()
        .map(|p| format!(", [{}, {}]", foreign(&p.ty), name(&p.name)))
        .collect();
    let method_name = seen(kind, &one.name, own.clone());
    let names = format!("\"{own}\", \"{}\"", one.name);
    if one.returns.is_empty() {
        let body = format!("this._invoke({names}{given})");
        method(out, &doc, &method_name, &parameters, &body);
        return;
    }
    let returns: Vec<_> = one.returns.iter().map(|r| foreign(&r.ty)).collect();
    let returns = returns.join(", ");
    let (ty, body) = match one.returns.as_slice() {
        [only] => (
            ts_type(&only.ty).to_owned(),
            format!(
                "    const [{0}] = this._ask({names}, [{returns}]{given});\n    return {0};",
                name(&only.name)
            ),
        ),
        all => {
            let fields: Vec<_> = all
                .iter()
                .map(|r| format!("{}: {}", name(&r.name), ts_type(&r.ty)))
                .collect();
            let values: Vec<_> = all.iter().map(|r| name(&r.name)).collect();
            let values = values.join(", ");
            (
                format!("{{ {} }}", fields.join("; ")),
                format!(
                    "    const [{values}] = this._ask({names}, [{returns}]{given});\n    \
                     return {{ {values} }};"
                ),
            )
        }
    };
    comment(out, "  ", &doc);
    head(out, &method_name, &parameters, &ty);
    let _ = writeln!(out, "{body}\n  }}");
}
