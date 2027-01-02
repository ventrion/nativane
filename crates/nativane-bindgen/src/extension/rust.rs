//! What an extension needs in Rust: its enums, the trait for each kind, the binding, and
//! the exported functions of a library that is written in Rust.

use std::fmt::Write as _;
use std::io;

use super::files::DO_NOT_EDIT;
use super::shapes::{self, Spelling, Step};
use super::text;
use super::{Call, DRAW, Extension, ExtensionKind, Field, NEW, ShapeType, c_header};
use crate::rust::{pascal, rustfmt, snake};
use crate::{KindEvent, Property, Type};

/// Generates `src/generated.rs`.
pub(super) fn generate(extension: &Extension) -> io::Result<String> {
    let mut out = format!(
        "// {}\n// {DO_NOT_EDIT}\n\n//! {}\n//!\n\
         //! The crate has a module `platform`, with a type for each kind that implements the\n\
         //! trait of the same name in [`library`].\n\n\
         // Not every description needs all of the imports, and how many fields a shape has is up to it.\n#![allow(unused_imports, clippy::too_many_arguments)]\n\n",
        extension.is_generated(),
        text::line(&extension.doc)
    );
    enums(&mut out, extension);
    out.push_str(&library(extension));
    out.push_str(&binding(extension));
    out.push_str(&c_abi(extension));
    rustfmt(&out)
}

fn enums(out: &mut String, extension: &Extension) {
    for one in &extension.enums {
        let name = &one.name;
        let _ = writeln!(
            out,
            "/// {}\n#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]\npub enum {name} {{",
            text::line(&one.doc)
        );
        for (at, value) in one.values.iter().enumerate() {
            let default = if at == 0 { "#[default]\n" } else { "" };
            let _ = writeln!(
                out,
                "/// {}\n{default}{},",
                text::line(&value.doc),
                pascal(&value.name)
            );
        }
        let list = |line: &dyn Fn(&str, &str, i32) -> String| {
            let values = one.values.iter();
            values
                .map(|v| line(&pascal(&v.name), &v.name, v.code))
                .collect::<String>()
        };
        let _ = write!(
            out,
            "}}\n\nimpl {name} {{\n\
             /// Its number in C.\n\
             pub fn code(self) -> i32 {{ match self {{ {} }} }}\n\n\
             /// The value with this number in C, if there is one.\n\
             pub fn from_code(code: i32) -> Option<{name}> {{ match code {{ {} _ => None }} }}\n}}\n\n\
             impl std::fmt::Display for {name} {{\n\
             fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{\n\
             f.write_str(match self {{ {} }})\n}}\n}}\n\n",
            list(&|variant, _, code| format!("{name}::{variant} => {code},\n")),
            list(&|variant, _, code| format!("{code} => Some({name}::{variant}),\n")),
            list(&|variant, value, _| format!("{name}::{variant} => {value:?},\n")),
        );
    }
}

/// The type of a value that a function is given.
fn taken(ty: &Type) -> &str {
    match ty {
        Type::Bool => "bool",
        Type::F64 => "f64",
        Type::Enum(name) => name,
        _ => "&str",
    }
}

/// The type of a value that somebody keeps.
fn kept(ty: &Type) -> &str {
    match ty {
        Type::String => "String",
        ty => taken(ty),
    }
}

fn payload(event: &KindEvent) -> Option<&Type> {
    event.payload.as_ref().map(|payload| &payload.ty)
}

/// The parameters of a call, with a comma before each.
fn parameters(call: &Call) -> String {
    let one = |p: &Field| format!(", {}: {}", p.name, taken(&p.ty));
    call.parameters.iter().map(one).collect()
}

/// The type of what a call returns: nothing, a value, or several.
fn results(call: &Call) -> String {
    let types: Vec<_> = call.returns.iter().map(|one| taken(&one.ty)).collect();
    match types.as_slice() {
        [one] => (*one).to_owned(),
        _ => format!("({})", types.join(", ")),
    }
}

/// `pub`, or for what only the package itself uses `pub(crate)`.
fn visible(kind: &ExtensionKind, name: &str) -> &'static str {
    match kind.is_internal(name) {
        true => "pub(crate)",
        false => "pub",
    }
}

/// What reads the drawings, for all kinds.
const READER: &str = r#"
/// A colour for one look.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShapeColor {
    /// `0xRRGGBBAA`.
    Rgba(u32),
    /// The number of a role, above zero.
    Role(u32),
}

/// Reads the list of numbers and the text of a drawing, whoever has written them.
struct ShapeReader<'a> {
    numbers: &'a [f64],
    text: &'a str,
    /// How many shapes were begun, and the name of the last one.
    count: usize,
    shape: &'static str,
}

impl ShapeReader<'_> {
    fn new<'a>(numbers: &'a [f64], text: &'a str) -> ShapeReader<'a> {
        ShapeReader { numbers, text, count: 0, shape: "" }
    }

    fn wrong(&self, what: std::fmt::Arguments<'_>) -> Error {
        let ShapeReader { count, shape, .. } = self;
        Error::Value(format!("shape {count} of the drawing{shape}: {what}"))
    }

    /// The code of the next shape, unless that was the last one.
    fn next(&mut self) -> Result<Option<i32>, Error> {
        if self.numbers.is_empty() {
            return match self.text.len() {
                0 => Ok(None),
                more => Err(Error::Value(format!("the text of the drawing has {more} bytes too many"))),
            };
        }
        self.count += 1;
        self.shape = "";
        let [code] = self.take("code")?;
        self.whole("code", code, f64::from(i32::MAX)).map(|code| Some(code as i32))
    }

    fn take<const N: usize>(&mut self, field: &str) -> Result<[f64; N], Error> {
        let Some((found, rest)) = self.numbers.split_first_chunk::<N>() else {
            return Err(self.wrong(format_args!("the list ends within `{field}`")));
        };
        if let Some(odd) = found.iter().find(|one| !one.is_finite()) {
            return Err(self.wrong(format_args!("`{field}` has the number {odd}")));
        }
        self.numbers = rest;
        Ok(*found)
    }

    /// A number that counts something, from 0 on.
    fn whole(&self, field: &str, number: f64, most: f64) -> Result<u32, Error> {
        match number.fract() == 0.0 && (0.0..=most).contains(&number) {
            true => Ok(number as u32),
            false => Err(self.wrong(format_args!("`{field}` cannot be {number}"))),
        }
    }

    #[allow(dead_code)]
    fn flag(&mut self, field: &str) -> Result<bool, Error> {
        let [number] = self.take(field)?;
        self.whole(field, number, 1.0).map(|number| number == 1)
    }

    #[allow(dead_code)]
    fn code<T>(&mut self, field: &str, known: fn(i32) -> Option<T>) -> Result<T, Error> {
        let [number] = self.take(field)?;
        let is_whole = number.fract() == 0.0 && number.abs() <= f64::from(i32::MAX);
        let value = is_whole.then(|| known(number as i32)).flatten();
        value.ok_or_else(|| self.wrong(format_args!("`{field}` cannot be {number}")))
    }

    #[allow(dead_code)]
    fn color(&mut self, field: &str) -> Result<[ShapeColor; 2], Error> {
        let [light, dark] = self.take(field)?;
        let one = |number: f64| match number < 0.0 {
            true => self.whole(field, -number, f64::from(i32::MAX)).map(ShapeColor::Role),
            false => self.whole(field, number, f64::from(u32::MAX)).map(ShapeColor::Rgba),
        };
        Ok([one(light)?, one(dark)?])
    }

    #[allow(dead_code)]
    fn points(&mut self, field: &str) -> Result<Vec<[f64; 2]>, Error> {
        let [count] = self.take(field)?;
        let count = self.whole(field, count, f64::from(u32::MAX))? as usize;
        // Before anything is kept for them, as the number may be anything.
        if count > self.numbers.len() / 2 {
            return Err(self.wrong(format_args!("the list ends within `{field}`")));
        }
        (0..count).map(|_| self.take(field)).collect()
    }

    #[allow(dead_code)]
    fn text(&mut self, field: &str) -> Result<String, Error> {
        let [len] = self.take(field)?;
        let len = self.whole(field, len, f64::from(u32::MAX))? as usize;
        let Some((found, rest)) = self.text.split_at_checked(len) else {
            return Err(self.wrong(format_args!("the text has no {len} bytes for `{field}`")));
        };
        self.text = rest;
        Ok(found.to_owned())
    }
}

"#;

/// The shapes of a kind, as its library gets them.
fn shapes_of(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let name = &kind.name;
    let _ = writeln!(
        out,
        "/// A shape of a drawing of a [`{name}`].\n#[derive(Clone, Debug, PartialEq)]\n\
         pub enum {name}Shape {{"
    );
    let mut arms = String::new();
    for shape in extension.kind_shapes(kind) {
        let variant = pascal(&shape.name);
        let doc = text::line(&shape.doc);
        let mut fields = String::new();
        let mut read = String::new();
        for field in &shape.fields {
            let own = &field.name;
            let (ty, how) = match &field.ty {
                ShapeType::Value(Type::Bool) => ("bool", format!("flag({own:?})?")),
                ShapeType::Value(Type::Enum(of)) => {
                    (of.as_str(), format!("code({own:?}, {of}::from_code)?"))
                }
                ShapeType::Value(_) => ("f64", format!("take::<1>({own:?})?[0]")),
                ShapeType::Text => ("String", format!("text({own:?})?")),
                ShapeType::Point => ("[f64; 2]", format!("take({own:?})?")),
                ShapeType::Rect => ("[f64; 4]", format!("take({own:?})?")),
                ShapeType::Points => ("Vec<[f64; 2]>", format!("points({own:?})?")),
                ShapeType::Color => ("[ShapeColor; 2]", format!("color({own:?})?")),
            };
            let doc = text::line(&format!("{}{}", field.doc, shapes::note(&field.ty)));
            let _ = writeln!(fields, "/// {doc}\n{own}: {ty},");
            let _ = writeln!(read, "{own}: reader.{how},");
        }
        let (fields, read) = match fields.is_empty() {
            true => (String::new(), String::new()),
            false => (format!("{{ {fields} }}"), format!("{{ {read} }}")),
        };
        let _ = writeln!(out, "/// {doc}\n{variant} {fields},");
        let _ = writeln!(
            arms,
            "Some({}) => {{ reader.shape = \" (`{}`)\"; {name}Shape::{variant} {read} }}",
            shape.code, shape.name
        );
    }
    let _ = write!(
        out,
        "}}\n\nimpl {name}Shape {{\n\
         /// Reads a drawing, and refuses one that is not whole or has a shape that is unknown.\n\
         pub fn read(numbers: &[f64], text: &str) -> Result<Vec<{name}Shape>, Error> {{\n\
         let mut reader = ShapeReader::new(numbers, text);\nlet mut shapes = Vec::new();\nloop {{\n\
         shapes.push(match reader.next()? {{\nNone => return Ok(shapes),\n{arms}\
         Some(code) => return Err(reader.wrong(format_args!(\"no shape has the code {{code}}\"))),\n\
         }});\n}}\n}}\n}}\n\n"
    );
}

/// What writes a drawing of a kind.
fn writer(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let name = format!("{}Drawing", kind.name);
    let visible = visible(kind, DRAW);
    let _ = write!(
        out,
        "/// A drawing of a [`{}`]: each method adds a shape on top of those before.\n\
         #[derive(Clone, Debug, Default)]\n{visible} struct {name} {{\nnumbers: Vec<f64>,\n\
         text: String,\n}}\n\nimpl {name} {{\n",
        kind.name
    );
    let spelling = Spelling {
        flag: |of| format!("f64::from(u8::from({of}))"),
        code: |of| format!("f64::from({of}.code())"),
        text_len: |of| format!("{of}.len() as f64"),
        points_len: |of| format!("{of}.len() as f64"),
        item: |of, _, at| format!("{of}[{at}]"),
    };
    for shape in extension.kind_shapes(kind) {
        let mut parameters = String::new();
        for field in &shape.fields {
            let ty = match &field.ty {
                ShapeType::Value(ty) => taken(ty),
                ShapeType::Text => "&str",
                ShapeType::Point | ShapeType::Color => "[f64; 2]",
                ShapeType::Rect => "[f64; 4]",
                ShapeType::Points => "&[[f64; 2]]",
            };
            let _ = write!(parameters, ", {}: {ty}", field.name);
        }
        let mut body = String::new();
        for step in shapes::steps(shape, str::to_owned, &spelling) {
            let _ = match step {
                Step::Numbers(all) => {
                    // The code is a whole number.
                    let all = all.into_iter().map(|n| match n.parse::<i32>() {
                        Ok(code) => format!("{code}.0"),
                        Err(_) => n,
                    });
                    let all = all.collect::<Vec<_>>().join(", ");
                    writeln!(body, "self.numbers.extend([{all}]);")
                }
                Step::Points(of) => {
                    writeln!(body, "self.numbers.extend_from_slice({of}.as_flattened());")
                }
                Step::Text(of) => writeln!(body, "self.text.push_str({of});"),
            };
        }
        let _ = write!(
            out,
            "{}{visible} fn {}(&mut self{parameters}) -> &mut {name} {{\n{body}self\n}}\n\n",
            text::shape(shape, "///", text::line),
            shape.name
        );
    }
    out.push_str("}\n\n");
}

/// Whether a method of the library may say that a widget keeps what it shows.
fn keeps(extension: &Extension) -> bool {
    let mut kinds = extension.kinds.iter();
    kinds.any(|kind| extension.kind_properties(kind).any(|one| one.keeps))
}

fn library(extension: &Extension) -> String {
    let mut out = String::from(
        "/// What the widgets do. The type `platform::X` of this crate implements the trait `X`\n\
         /// for each platform that it is for, and its end is that of the widget.\n\
         ///\n\
         /// Everything happens on one thread. A function that a widget is given for an event is\n\
         /// called after that, at any time but within a function of the widget that sets a\n\
         /// property, and may not lead back into the widget.\n\
         pub mod library {\nuse super::*;\n\n\
         /// Why a widget does not do something. The text is what the application reads.\n\
         #[derive(Clone, Debug)]\npub enum Error {\n\
         /// What it was given is not allowed, such as a number that is too large.\nValue(String),\n\
         /// It is not possible at this moment.\nState(String),\n\
         /// The platform has failed.\nPlatform(String),\n\
         /// The widget cannot do this on this platform.\nUnsupported(String),\n\
         /// A bug.\nInternal(String),\n}\n\n\
         impl std::fmt::Display for Error {\n\
         fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {\n\
         let (Error::Value(text) | Error::State(text) | Error::Platform(text)\n\
         | Error::Unsupported(text) | Error::Internal(text)) = self;\nf.write_str(text)\n}\n}\n\n\
         impl std::error::Error for Error {}\n\n",
    );
    if keeps(extension) {
        out.push_str(
            "/// What a widget has done with a value of a property that it has understood.\n\
             #[derive(Clone, Copy, Debug, Eq, PartialEq)]\npub enum Given {\n\
             /// It has the value now.\nTaken,\n\
             /// It keeps what it shows, the other value that its last event for this property\n\
             /// has told, and which an agent goes on to read.\nKept,\n}\n\n",
        );
    }
    if extension.kinds.iter().any(|kind| kind.parts) {
        out.push_str(
            "/// A part of a widget, for an agent. The frame is in logical pixels from the top\n\
             /// left corner of the widget.\n\
             #[derive(Clone, Debug, PartialEq)]\npub struct Part {\n\
             /// With which it is found, unique in the widget.\npub name: String,\n\
             /// What the user reads there.\npub text: String,\n\
             /// Its left edge.\npub x: f64,\n/// Its upper edge.\npub y: f64,\n\
             /// Its width.\npub width: f64,\n/// Its height.\npub height: f64,\n}\n\n",
        );
    }
    if extension.kinds.iter().any(ExtensionKind::draws) {
        out.push_str(READER);
    }
    for kind in &extension.kinds {
        if kind.draws() {
            shapes_of(&mut out, extension, kind);
        }
        let _ = write!(
            out,
            "/// {}\npub trait {}: Sized + 'static {{\n\
             /// What the Rust binding shows: `gtk4::Widget`, `HWND`, `Retained<NSView>`, or `()`\n\
             /// for a stand-in without a screen.\ntype Widget;\n\n\
             /// Makes one, also if something that it needs is not there yet.\n\
             fn new() -> Result<Self, Error>;\n\n\
             /// The widget, always the same one.\nfn widget(&self) -> Self::Widget;\n\n\
             /// Its address for the other languages, `GtkWidget`, `HWND` or `NSView`, or null for\n\
             /// a stand-in.\nfn widget_address(&self) -> *mut std::ffi::c_void;\n\n",
            text::line(&kind.doc),
            kind.name
        );
        for property in extension.kind_properties(kind) {
            let Property { name, doc, ty, .. } = property;
            let doc = text::line(doc);
            let done = if property.keeps { "Given" } else { "()" };
            let _ = writeln!(
                out,
                "/// {doc}\nfn set_{name}(&self, {name}: {}) -> Result<{done}, Error>;\n",
                taken(ty)
            );
        }
        for event in &kind.events {
            let _ = writeln!(
                out,
                "{}fn on_{}(&self, tell: Box<dyn Fn({})>) -> Result<(), Error>;\n",
                text::documented(extension, event, "///", text::line),
                event.name,
                payload(event).map_or("", kept),
            );
            if event.heard {
                let _ = writeln!(
                    out,
                    "/// Called once for each event that `on_{0}` has told, in their order, when the\n\
                     /// application has handled it.\n\
                     fn {0}_heard(&self) -> Result<(), Error>;\n",
                    event.name
                );
            }
        }
        for call in extension.kind_calls(kind) {
            let _ = writeln!(
                out,
                "{}fn {}(&self{}) -> Result<{}, Error>;\n",
                text::parameters(call, "///", text::line),
                call.name,
                parameters(call),
                results(call)
            );
        }
        if kind.draws() {
            let _ = writeln!(
                out,
                "/// Shows these shapes instead of the drawing before, each on top of those before \
                 it.\nfn draw(&self, shapes: Vec<{}Shape>) -> Result<(), Error>;\n",
                kind.name
            );
        }
        if kind.value.is_some() {
            out.push_str(
                "/// Does what the user does to choose this value.\n\
                 fn enter(&self, text: &str) -> Result<(), Error>;\n\n",
            );
        }
        if kind.parts {
            out.push_str(
                "/// The parts that it has now.\nfn parts(&self) -> Vec<Part>;\n\n\
                 /// Does what a click on the part of this name does.\n\
                 fn click_part(&self, name: &str) -> Result<(), Error>;\n\n",
            );
        }
        out.push_str("}\n\n");
    }
    out.push_str("}\n\n");
    out
}

fn binding(extension: &Extension) -> String {
    let mut out = String::from(
        "#[cfg(feature = \"nativane\")]\npub use binding::*;\n\n\
         /// What an application in Rust uses.\n#[cfg(feature = \"nativane\")]\nmod binding {\n\
         use super::*;\n\n",
    );
    for one in &extension.enums {
        let value = |v: &crate::EnumValue| format!("{} = {:?}", pascal(&v.name), v.name);
        let values: Vec<_> = one.values.iter().map(value).collect();
        let _ = writeln!(
            out,
            "nativane::extension_enum!({} {{ {} }});\n",
            one.name,
            values.join(", ")
        );
    }
    if keeps(extension) {
        out.push_str(
            "impl From<library::Given> for nativane::extension::Given {\n\
             fn from(given: library::Given) -> Self {\nmatch given {\n\
             library::Given::Taken => Self::Taken,\nlibrary::Given::Kept => Self::Kept,\n\
             }\n}\n}\n\n",
        );
    }
    for kind in &extension.kinds {
        handle(&mut out, extension, kind);
    }
    out.push_str("}\n\n");
    out
}

/// A function of the library as the frame of the binding gives it the value of a property:
/// a text is one that the frame keeps.
fn set(name: &str, ty: &Type) -> String {
    match ty {
        Type::String => {
            format!("|control_: &Control_, {name}: String| Library_::set_{name}(control_, &{name})")
        }
        _ => format!("Library_::set_{name}"),
    }
}

/// The function that gives the library one for an event.
fn tell(event: &KindEvent) -> String {
    let name = &event.name;
    match event.payload {
        Some(_) => format!("Library_::on_{name}"),
        None => {
            let tell = "Box::new(move || tell(()))";
            format!("|control_: &Control_, tell| Library_::on_{name}(control_, {tell})")
        }
    }
}

fn handle(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let ExtensionKind { name, .. } = kind;
    let doc = text::line(&kind.doc);
    let function = snake(name);
    let make = visible(kind, NEW);
    let _ = write!(
        out,
        "pub use of_{function}::*;\n\nmod of_{function} {{\n\
         use nativane::extension::Extension;\nuse nativane::{{IntoProperty, Ui}};\n\n\
         use super::library::{name} as Library_;\nuse super::*;\n\n\
         type Control_ = crate::platform::{name};\n\n\
         nativane::extension! {{\n/// {doc}\npub struct {name}(Control_);\n}}\n\n\
         /// Makes {} [`{name}`].\n#[track_caller]\n{make} fn {function}(ui: Ui) -> {name} {{\n\
         {name}(Extension::new(ui, {name:?}, <Control_ as Library_>::new, Library_::widget)",
        crate::rust::article(name)
    );
    if let Some(value) = kind.value.as_ref().and_then(|key| extension.property(key)) {
        let _ = write!(out, "\n.value({:?}, Library_::enter)", value.name);
    }
    for event in &kind.events {
        let of = event.payload.as_ref().and_then(|p| p.property.as_ref());
        if let Some(property) = of.and_then(|key| extension.property(key)) {
            let method = format!("on_{}", event.name);
            let _ = write!(
                out,
                "\n.edits({:?}, {method:?}, {})",
                property.name,
                tell(event)
            );
        }
        if event.heard {
            let _ = write!(
                out,
                "\n.heard(\"on_{0}\", {1}, \"{0}_heard\", Library_::{0}_heard)",
                event.name,
                tell(event)
            );
        }
    }
    if kind.parts {
        out.push_str(
            "\n.parts(|control_: &Control_| {\n\
             let parts = Library_::parts(control_).into_iter();\n\
             parts.map(|one| nativane::Part {\nname: one.name,\ntext: one.text,\n\
             frame: nativane::Rect { x: one.x, y: one.y, width: one.width, height: one.height },\n\
             }).collect()\n}, Library_::click_part)",
        );
    }
    let _ = writeln!(out, ")\n}}\n\nimpl {name} {{");
    for property in extension.kind_properties(kind) {
        let Property {
            name: own, doc, ty, ..
        } = property;
        let _ = write!(
            out,
            "/// {}\n///\n/// Default: `{}`.\n#[track_caller]\n\
             pub fn {own}(&self, {own}: impl IntoProperty<{}>) -> {name} {{\n\
             self.0.set({own:?}, {own}, {});\n*self\n}}\n\n",
            text::line(doc),
            text::line(&default(property)),
            kept(ty),
            set(own, ty)
        );
    }
    for event in &kind.events {
        let method = format!("on_{}", event.name);
        let handler = match event.payload {
            Some(_) => "handler",
            None => "move |()| handler()",
        };
        let mutable = if event.payload.is_none() { "mut " } else { "" };
        let on = match kind.is_answered(event) {
            true => "hear",
            false => "on",
        };
        let _ = write!(
            out,
            "{}#[track_caller]\n\
             {} fn {method}(&self, {mutable}handler: impl FnMut({}) + 'static) -> {name} {{\n\
             self.0.{on}({method:?}, {handler}, {});\n*self\n}}\n\n",
            text::documented(extension, event, "///", text::line),
            visible(kind, &event.name),
            payload(event).map_or("", kept),
            tell(event)
        );
    }
    for call in extension.kind_calls(kind) {
        let given: String = call
            .parameters
            .iter()
            .map(|p| format!(", {}", p.name))
            .collect();
        let run = match given.is_empty() {
            true => format!("Library_::{}", call.name),
            false => format!("|control_| Library_::{}(control_{given})", call.name),
        };
        let _ = write!(
            out,
            "{}#[track_caller]\n{} fn {}(&self{}) -> ",
            text::parameters(call, "///", text::line),
            visible(kind, &call.name),
            call.name,
            parameters(call),
        );
        let _ = match call.returns.is_empty() {
            true => write!(
                out,
                "{name} {{\nself.0.call({:?}, {run});\n*self\n}}\n\n",
                call.name
            ),
            false => write!(
                out,
                "{} {{\nself.0.ask({:?}, {run})\n}}\n\n",
                results(call),
                call.name
            ),
        };
    }
    if kind.draws() {
        let _ = write!(
            out,
            "/// Shows this drawing instead of the one before.\n#[track_caller]\n\
             {} fn draw(&self, drawing: &{name}Drawing) -> {name} {{\n\
             self.0.call(\"draw\", |control_| {{\n\
             let shapes = library::{name}Shape::read(&drawing.numbers, &drawing.text)?;\n\
             Library_::draw(control_, shapes)\n}});\n*self\n}}\n\n",
            visible(kind, DRAW)
        );
    }
    out.push_str("}\n\n");
    if kind.draws() {
        writer(out, extension, kind);
    }
    out.push_str("}\n\n");
}

/// The default of a property as Rust writes it.
fn default(property: &Property) -> String {
    use crate::Default as D;
    match (&property.default, &property.ty) {
        (D::Bool(value), _) => value.to_string(),
        (D::F64(value), _) => value.to_string(),
        (D::String(text), _) => format!("{text:?}"),
        (D::Enum(value), Type::Enum(name)) => format!("{name}::{}", pascal(value)),
        // Not among the types of an extension that are generated.
        _ => String::new(),
    }
}

/// What the exported functions need, for all kinds.
const C_ABI: &str = r#"
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CString, c_char, c_void};
use std::mem::ManuallyDrop;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use super::library::{self, Error};
use super::*;
use crate::platform;

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::default();
    /// All instances by their addresses, which are only looked up and never followed. So one
    /// that was freed, or belongs to another thread, is an error. What is left at the end of
    /// the program is not dropped, as the platform may have ended before it.
    static INSTANCES: RefCell<ManuallyDrop<HashMap<usize, Rc<dyn Any>>>> = RefCell::default();
}

fn fail(status: i32, text: &str) -> i32 {
    // Without a NUL, it cannot fail.
    let text = CString::new(text.replace('\0', " ")).unwrap_or_default();
    LAST_ERROR.set(text);
    status
}

/// Runs a function of the library, which does not take the program with it.
fn run<R>(function: impl FnOnce() -> Result<R, Error>) -> Result<R, i32> {
    match catch_unwind(AssertUnwindSafe(function)) {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(error)) => {
            let status = match error {
                Error::Value(_) => VALUE,
                Error::State(_) => STATE,
                Error::Platform(_) => PLATFORM,
                Error::Unsupported(_) => UNSUPPORTED,
                Error::Internal(_) => INTERNAL,
            };
            Err(fail(status, &error.to_string()))
        }
        Err(panic) => {
            let text = panic.downcast_ref::<&str>().copied();
            let text = text.or_else(|| panic.downcast_ref::<String>().map(String::as_str));
            Err(fail(INTERNAL, text.unwrap_or("the library has failed")))
        }
    }
}

fn make<T: 'static>(new: fn() -> Result<T, Error>) -> *mut T {
    let Ok(made) = run(new) else {
        return std::ptr::null_mut();
    };
    let made = Rc::new(made);
    let address = Rc::as_ptr(&made).cast_mut();
    INSTANCES.with_borrow_mut(|all| all.insert(address as usize, made));
    address
}

fn find<T: 'static>(of: *mut T) -> Result<Rc<T>, i32> {
    let known = INSTANCES.with_borrow(|all| all.get(&(of as usize)).cloned());
    let found = known.and_then(|one| one.downcast().ok());
    found.ok_or_else(|| {
        let why = "it is NULL, was freed, or belongs to another thread";
        fail(HANDLE, &format!("there is no such instance: {why}"))
    })
}

fn call<T: 'static>(of: *mut T, function: impl FnOnce(&T) -> Result<(), Error>) -> i32 {
    let done = find(of).and_then(|one| run(|| function(&one)));
    done.err().unwrap_or(0)
}

fn free<T: 'static>(of: *mut T) {
    if of.is_null() || find(of).is_err() {
        return;
    }
    let gone = INSTANCES.with_borrow_mut(|all| all.remove(&(of as usize)));
    let _ = run(|| {
        drop(gone);
        Ok(())
    });
}

"#;

/// What it needs only for texts.
const TEXTS: &str = r#"
/// # Safety
///
/// `text` is NULL or points to `len` bytes, for as long as the result is used.
unsafe fn utf8<'a>(text: *const c_char, len: usize) -> Result<&'a str, Error> {
    let bytes = match (text.is_null(), len) {
        (_, 0) => &[],
        (true, _) => return Err(Error::Value("the text is NULL".into())),
        // SAFETY: as the caller promises.
        (false, _) => unsafe { std::slice::from_raw_parts(text.cast(), len) },
    };
    std::str::from_utf8(bytes).map_err(|_| Error::Value("the text is not UTF-8".into()))
}
"#;

/// What it needs only for enums.
const CODES: &str = r#"
fn known<T>(value: Option<T>, code: i32) -> Result<T, Error> {
    value.ok_or_else(|| Error::Value(format!("there is no value with the number {code}")))
}
"#;

/// What it needs only for properties whose widget may keep what it shows.
const GIVEN: &str = r#"
fn give<T: 'static>(
    of: *mut T,
    function: impl FnOnce(&T) -> Result<library::Given, Error>,
) -> i32 {
    match find(of).and_then(|one| run(|| function(&one))) {
        Ok(library::Given::Taken) => 0,
        Ok(library::Given::Kept) => KEPT,
        Err(status) => status,
    }
}
"#;

fn c_abi(extension: &Extension) -> String {
    let prefix = extension.prefix();
    let version = extension.version;
    let number = u32::from(version.major) << 16 | u32::from(version.minor);
    let mut out = format!(
        "/// The functions of `{prefix}.h`, for the shared library.\n\
         #[cfg(feature = \"c-abi\")]\n#[allow(unsafe_code)]\nmod c_abi {{{C_ABI}"
    );
    let kinds = || extension.kinds.iter();
    let of_enum = |ty: &Type| matches!(ty, Type::Enum(_));
    let is_given = |kind: &ExtensionKind| {
        let mut given = extension.kind_calls(kind).flat_map(|c| &c.parameters);
        extension.kind_properties(kind).any(|p| of_enum(&p.ty)) || given.any(|p| of_enum(&p.ty))
    };
    if kinds().any(is_given) {
        out.push_str(CODES);
    }
    let of_text = |ty: &Type| matches!(ty, Type::String);
    let is_text = |kind: &ExtensionKind| {
        let mut given = extension.kind_calls(kind).flat_map(|c| &c.parameters);
        let mut properties = extension.kind_properties(kind);
        let is_named = kind.parts || kind.value.is_some() || kind.draws();
        is_named || properties.any(|p| of_text(&p.ty)) || given.any(|p| of_text(&p.ty))
    };
    if kinds().any(is_text) {
        out.push_str(TEXTS);
    }
    if keeps(extension) {
        out.push_str(GIVEN);
        let _ = writeln!(out, "\nconst KEPT: i32 = {};", c_header::KEPT);
    }
    for (name, code, _) in c_header::STATUSES {
        let _ = writeln!(out, "const {name}: i32 = {code};");
    }
    if kinds().any(|kind| kind.parts) {
        out.push_str(
            "type PartFn = unsafe extern \"C\" fn(*mut c_void, *const c_char, usize, *const c_char, \
             usize, f64, f64, f64, f64);\n",
        );
    }
    let _ = write!(
        out,
        "\n#[unsafe(no_mangle)]\nextern \"C\" fn {prefix}_version() -> u32 {{ {number:#010x} }}\n\n\
         #[unsafe(no_mangle)]\nextern \"C\" fn {prefix}_last_error() -> *const c_char {{\n\
         LAST_ERROR.with_borrow(|text| text.as_ptr())\n}}\n\n"
    );
    for kind in kinds() {
        exports(&mut out, extension, kind);
    }
    out.push_str("}\n");
    out
}

/// A parameter with a value in C, and how the library is given it. Its name is one that no
/// function here has.
fn from_c(name: &str, ty: &Type) -> (String, String) {
    let of = format!("given_{name}");
    match ty {
        Type::F64 => (format!("{of}: f64"), of),
        Type::Bool => (format!("{of}: i32"), format!("{of} != 0")),
        Type::Enum(name) => (
            format!("{of}: i32"),
            format!("known({name}::from_code({of}), {of})?"),
        ),
        _ => (
            format!("{of}: *const c_char, {of}_len: usize"),
            format!("unsafe {{ utf8({of}, {of}_len) }}?"),
        ),
    }
}

fn exports(out: &mut String, extension: &Extension, kind: &ExtensionKind) {
    let name = &kind.name;
    let own = format!("{}_{}", extension.prefix(), snake(name));
    let mut function = |method: &str, rest: &str, returns: &str, body: &str| {
        // SAFETY comments belong to the block that they are about.
        let (is_unsafe, body) = match body.contains("unsafe {") {
            true => (
                "unsafe ",
                format!(
                    "// SAFETY: the header demands texts and functions as they are used here.\n{body}"
                ),
            ),
            false => ("", body.to_owned()),
        };
        let given = match method {
            "new" => String::new(),
            _ => format!("of: *mut platform::{name}{rest}"),
        };
        let _ = write!(
            out,
            "#[unsafe(no_mangle)]\n{is_unsafe}extern \"C\" fn {own}_{method}({given}){returns} {{\n{body}\n}}\n\n"
        );
    };
    let status = " -> i32";
    let call = |method: &str, given: &str| match given {
        "" => format!("call(of, library::{name}::{method})"),
        _ => format!("call(of, |control| library::{name}::{method}(control{given}))"),
    };
    function(
        "new",
        "",
        &format!(" -> *mut platform::{name}"),
        &format!("make(<platform::{name} as library::{name}>::new)"),
    );
    function(
        "widget",
        "",
        " -> *mut c_void",
        &format!(
            "let address = |one: &platform::{name}| run(|| Ok(library::{name}::widget_address(one)));\n\
             find(of).and_then(|one| address(&one)).unwrap_or(std::ptr::null_mut())"
        ),
    );
    for property in extension.kind_properties(kind) {
        let (parameter, value) = from_c(&property.name, &property.ty);
        let method = format!("set_{}", property.name);
        let body = match property.keeps {
            true => format!("give(of, |control| library::{name}::{method}(control, {value}))"),
            false => call(&method, &format!(", {value}")),
        };
        function(&method, &format!(", {parameter}"), status, &body);
    }
    for event in &kind.events {
        let (more, value, given) = match payload(event) {
            None => ("", "", ""),
            Some(Type::F64) => (", f64", "value", ", value"),
            Some(Type::Bool) => (", i32", "value", ", i32::from(value)"),
            Some(Type::Enum(_)) => (", i32", "value", ", value.code()"),
            Some(_) => (
                ", *const c_char, usize",
                "value: String",
                ", value.as_ptr().cast(), value.len()",
            ),
        };
        let method = format!("on_{}", event.name);
        let parameter = format!(
            ", function: Option<unsafe extern \"C\" fn(*mut c_void{more})>, user_data: *mut c_void"
        );
        let body = call(
            &method,
            &format!(
                ", Box::new(move |{value}| if let Some(function) = function {{\n\
                 unsafe {{ function(user_data{given}) }};\n}})"
            ),
        );
        function(&method, &parameter, status, &body);
        if event.heard {
            let method = format!("{}_heard", event.name);
            function(&method, "", status, &call(&method, ""));
        }
    }
    for one in extension.kind_calls(kind) {
        let given = one.parameters.iter().map(|p| from_c(&p.name, &p.ty));
        let (parameters, values): (String, String) = given
            .map(|(parameter, value)| (format!(", {parameter}"), format!(", {value}")))
            .unzip();
        if one.returns.is_empty() {
            function(&one.name, &parameters, status, &call(&one.name, &values));
            continue;
        }
        let mut places = String::new();
        let (mut results, mut nulls, mut writes) = (Vec::new(), Vec::new(), String::new());
        for Field { name, ty, .. } in &one.returns {
            let (ty, value) = match ty {
                Type::Bool => ("i32", format!("i32::from(is_{name})")),
                _ => ("f64", format!("is_{name}")),
            };
            let _ = write!(places, ", to_{name}: *mut {ty}");
            results.push(format!("is_{name}"));
            nulls.push(format!("to_{name}.is_null()"));
            let _ = writeln!(writes, "to_{name}.write({value});");
        }
        let results = match results.as_slice() {
            [one] => one.clone(),
            _ => format!("({})", results.join(", ")),
        };
        let body = format!(
            "call(of, |control| {{\nif {} {{\n\
             return Err(Error::Value(\"the place for a result is NULL\".into()));\n}}\n\
             let {results} = library::{name}::{}(control{values})?;\n\
             unsafe {{ {writes} }};\nOk(())\n}})",
            nulls.join(" || "),
            one.name
        );
        function(&one.name, &format!("{parameters}{places}"), status, &body);
    }
    if kind.draws() {
        let (text, value) = from_c("text", &Type::String);
        let body = format!(
            "call(of, |control| {{\n\
             let numbers = match (numbers.is_null(), count) {{\n(_, 0) => &[],\n\
             (true, _) => return Err(Error::Value(\"the list of numbers is NULL\".into())),\n\
             (false, _) => unsafe {{ std::slice::from_raw_parts(numbers, count) }},\n}};\n\
             let shapes = library::{name}Shape::read(numbers, {value})?;\n\
             library::{name}::draw(control, shapes)\n}})"
        );
        let given = format!(", numbers: *const f64, count: usize, {text}");
        function(DRAW, &given, status, &body);
    }
    if kind.value.is_some() {
        let (parameter, value) = from_c("text", &Type::String);
        let body = call("enter", &format!(", {value}"));
        function("enter", &format!(", {parameter}"), status, &body);
    }
    if kind.parts {
        let body = format!(
            "let Some(function) = function else {{\n\
             return fail(VALUE, \"the function is NULL\");\n}};\n\
             call(of, |control| {{\nfor one in library::{name}::parts(control) {{\n\
             let (name, text) = (&one.name, &one.text);\n\
             unsafe {{ function(user_data, name.as_ptr().cast(), name.len(), text.as_ptr().cast(),\n\
             text.len(), one.x, one.y, one.width, one.height) }};\n}}\nOk(())\n}})"
        );
        let parameter = ", function: Option<PartFn>, user_data: *mut c_void";
        function("parts", parameter, status, &body);
        let (parameter, value) = from_c("name", &Type::String);
        let body = call("click_part", &format!(", {value}"));
        function("click_part", &format!(", {parameter}"), status, &body);
    }
    function("free", "", "", "free(of)");
}
