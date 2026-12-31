//! Generator for the typed API of the `nativane` crate: one handle type for
//! each widget kind, which builds and changes a node.

use std::fmt::Write as _;
use std::io;

use crate::rust::{HEADER, article, pascal, rustfmt, snake};
use crate::{Children, Default, Kind, KindEvent, Property, Spec, Type};

/// Types that the binding exports, or that the generated code uses.
const TYPES: &[&str] = &[
    "App",
    "ApplicationGone",
    "BuildResult",
    "Child",
    "Owner",
    "Clone",
    "Copy",
    "Error",
    "EventKind",
    "FnMut",
    "Insets",
    "IntoIterator",
    "Bytes",
    "IntoProperty",
    "IntoValue",
    "InvalidValue",
    "Length",
    "Node",
    "NodeId",
    "None",
    "Option",
    "PropertyId",
    "Records",
    "RunError",
    "Running",
    "Sender",
    "Signal",
    "Some",
    "State",
    "String",
    "TurnError",
    "Ui",
    "UsageError",
    "WidgetKind",
];

/// Methods of `Ui`, which has one for each kind besides. `ui.rs` of the binding
/// defines them, also those that are not public.
const UI_METHODS: &[&str] = &[
    "application",
    "call",
    "copy_text",
    "create",
    "finish",
    "new",
    "paste_text",
    "quit",
    "records",
    "report",
    "sender",
    "state",
    "upgrade",
];

/// Methods of a typed handle, which has one for each property besides, and one
/// that begins with [`HANDLER`] for each event.
const HANDLE_METHODS: &[&str] = &[
    "child",
    "children",
    "clear",
    "close",
    "context_menu",
    "destroy",
    "detach",
    "focus",
    "insert",
    "node_id",
    "open",
    "remove_context_menu",
    "scroll_into_view",
    // Written by hand: of a Table, of a NativeHost, and of the extension traits for that.
    "records",
    "scroll_to",
    "follow",
    "content",
    "remove_content",
    "parts",
];
const HANDLER: &str = "on_";

/// Methods that both have from the traits they implement.
const TRAIT_METHODS: &[&str] = &["clone", "clone_from", "eq", "fmt", "ne"];

/// The keywords of Rust 2024 in lower case, also those without a use so far.
pub(crate) const KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];
const NOT_A_KEYWORD: &str = "one that is not a keyword of Rust, as a method gets it";

pub(crate) const NOT_USED: &str = "one the generated code does not use itself";

/// What the name of an enum or a kind must be instead, if the binding cannot
/// have a type of this name.
pub(crate) fn expected_type(name: &str) -> Option<&'static str> {
    TYPES.contains(&name).then_some(NOT_USED)
}

/// What the name of a kind must be instead, if the binding cannot have it.
pub(crate) fn expected_kind(name: &str) -> Option<&'static str> {
    let method = snake(name);
    let method = method.as_str();
    if KEYWORDS.contains(&method) {
        return Some(NOT_A_KEYWORD);
    }
    if UI_METHODS.contains(&method) || TRAIT_METHODS.contains(&method) {
        return Some("one that no other method of `Ui` has");
    }
    expected_type(name)
}

/// What the name of a property must be instead, if the binding cannot have it.
pub(crate) fn expected_property(name: &str) -> Option<&'static str> {
    if KEYWORDS.contains(&name) {
        return Some(NOT_A_KEYWORD);
    }
    let is_taken = HANDLE_METHODS.contains(&name)
        || TRAIT_METHODS.contains(&name)
        || name.starts_with(HANDLER);
    is_taken
        .then_some("one that no other method of a typed handle has, nor one that begins with `on_`")
}

/// Generates the Rust source of the binding's generated module, formatted by
/// `rustfmt`.
pub fn generate(spec: &Spec) -> io::Result<String> {
    rustfmt(&source(spec))
}

/// The unformatted source.
fn source(spec: &Spec) -> String {
    let enums: Vec<_> = spec.enums.iter().map(|e| e.name.as_str()).collect();
    let mut out = format!(
        "{HEADER}\n//! The widget kinds of the API spec as types.\n\n\
         use nativane_core::{{EventKind, NodeId, PropertyId, WidgetKind}};\n\
         pub use nativane_core::{{{}}};\n\n\
         use crate::node::{{Child, Node, Owner}};\n\
         use crate::property::{{IntoProperty, enum_values}};\n\
         use crate::ui::Ui;\n\
         use crate::{{Bytes, Insets, Length}};\n\n\
         enum_values!({});\n\n",
        enums.join(", "),
        enums.join(", "),
    );
    out.push_str("/// One method for each widget kind.\nimpl Ui {\n");
    for kind in &spec.kinds {
        let name = &kind.name;
        let shown = match kind.is_child() {
            _ if kind.owned => &format!(
                "It is not shown until its method `open`. One that never is stays, with its\n\
                     /// handlers, until it is {} or the application ends.",
                kind.way_out()
            ),
            true => {
                "It is not shown until it is the child of another node. One that never is stays,\n\
                 /// with its handlers, until it is destroyed or the application ends."
            }
            false => "It is shown when the function that makes it has returned.",
        };
        let _ = writeln!(
            out,
            "/// Makes {} [`{name}`]. {}\n///\n/// {shown}\n\
             #[track_caller]\n\
             pub fn {method}(&self) -> {name} {{\n\
             {name}(self.create(WidgetKind::{name}, \"{method}\")) }}\n",
            article(name),
            kind.doc,
            method = snake(name),
        );
    }
    out.push_str("}\n\n");
    for kind in &spec.kinds {
        widget(&mut out, spec, kind);
    }
    if spec.host().is_some() {
        extension(&mut out, spec);
    }
    out
}

/// The macro for the handle of an extension, with what every host has.
fn extension(out: &mut String, spec: &Spec) {
    out.push_str(
        "/// Makes the type of the handle of an extension, which can be a child wherever a node\n\
         /// can, with the properties and methods that every [`NativeHost`] has. What it shows\n\
         /// is added in an `impl`, see [`extension`](crate::extension).\n\
         #[macro_export]\n\
         macro_rules! extension {\n\
         ($(#[$about:meta])* $visible:vis struct $name:ident($instance:ty);) => {\n\
         $(#[$about])*\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq)]\n\
         $visible struct $name($crate::extension::Extension<$instance>);\n\n\
         impl $name {\n",
    );
    for property in spec.properties_of_every_host() {
        let Property { name, doc, .. } = property;
        let ty = match rust_type(&property.ty) {
            own @ ("bool" | "f64" | "String") => own.to_owned(),
            ours => format!("$crate::{ours}"),
        };
        let default = default_text(property, |item| format!("`{item}`"));
        let _ = writeln!(
            out,
            "/// {doc}\n///\n/// Default: {default}.\n\
             #[track_caller]\n\
             $visible fn {name}(&self, {name}: impl $crate::IntoProperty<{ty}>) -> $name {{\n\
             self.0.host().{name}({name}); *self }}\n"
        );
    }
    out.push_str(
        "/// Has a function follow a state or a signal, as [`NativeHost`]($crate::NativeHost)\n\
         /// does.\n\
         #[track_caller]\n\
         $visible fn follow<T: 'static>(&self, signal: impl Into<$crate::Signal<T>>, \
         show: impl FnMut(&T) + 'static) -> $name { self.0.host().follow(signal, show); *self }\n\n\
         /// Gives it the keyboard focus, when all changes made so far are shown.\n\
         #[track_caller]\n\
         $visible fn focus(&self) -> $name { self.0.host().focus(); *self }\n\n\
         /// Scrolls every ScrollView that it is in, as far as needed to show it.\n\
         #[track_caller]\n\
         $visible fn scroll_into_view(&self) -> $name { self.0.host().scroll_into_view(); *self }\n\n\
         /// Opens this Menu when the user asks for one here, as with the right button.\n\
         #[track_caller]\n\
         $visible fn context_menu(&self, menu: $crate::Menu) -> $name { \
         self.0.host().context_menu(menu); *self }\n\n\
         /// Destroys the Menu that `context_menu` has set.\n\
         #[track_caller]\n\
         $visible fn remove_context_menu(&self) -> $name { \
         self.0.host().remove_context_menu(); *self }\n\n\
         /// Takes it out of its parent. It keeps its state and can be a child again.\n\
         #[track_caller]\n\
         $visible fn detach(&self) { self.0.host().detach(); }\n\n\
         /// Destroys it, and frees the widget.\n\
         #[track_caller]\n\
         $visible fn destroy(&self) { self.0.host().destroy(); }\n\n\
         /// The node in the core, for tools and tests that work below this API.\n\
         $visible fn node_id(&self) -> Option<$crate::untyped::NodeId> { self.0.host().node_id() }\n\
         }\n\n\
         impl $crate::Child for $name {\n\
         fn node(&self) -> &$crate::extension::Node { $crate::Child::node(&self.0) }\n\
         }\n};\n}\n",
    );
}

fn widget(out: &mut String, spec: &Spec, kind: &Kind) {
    let name = &kind.name;
    let _ = writeln!(
        out,
        "/// {}\n///\n\
         /// Made by [`Ui::{}`]. This is a handle: copies refer to the same node, and every\n\
         /// method changes it at once, while the interface is built and later.\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub struct {name}(pub(crate) Node);\n\n\
         impl {name} {{",
        kind.doc,
        snake(name)
    );
    // `Spec::parse` only accepts names of properties that exist.
    for property in spec.properties_of(kind) {
        setter(out, name, property);
    }
    for event in &kind.events {
        // The same reference as above.
        let doc = spec.events.iter().find(|e| e.name == event.name);
        handler(out, name, event, doc.map_or("", |e| e.doc.as_str()));
    }
    children(out, spec, kind);
    if kind.focusable {
        let _ = writeln!(
            out,
            "/// Gives it the keyboard focus, when all changes made so far are shown. The last\n\
             /// call before that counts. Without effect if it is not shown or not enabled by then.\n\
             #[track_caller]\n\
             pub fn focus(&self) -> {name} {{ self.0.focus(); *self }}\n"
        );
    }
    if kind.is_closable() {
        out.push_str(
            "/// Closes it: runs the handler of `on_closed`, and then destroys it with all that is\n\
             /// in it. Closing it again does nothing until then, and is an error later.\n\
             #[track_caller]\n\
             pub fn close(&self) { self.0.close(); }\n\n",
        );
    }
    if kind.owned {
        let end = match kind.is_closable() {
            true => {
                "It is open until it is closed, by [`close`](Self::close) or with `owner`. Opening\n\
                 /// it again is an error: make a new one."
            }
            false => {
                "The first answer destroys it, after its handler. With `owner` or by\n\
                 /// [`destroy`](Self::destroy) it goes without one. Opening it again is an error:\n\
                 /// make a new one."
            }
        };
        let _ = writeln!(
            out,
            "/// Shows it over `owner`, a [`Window`] or a [`Dialog`], and does not wait for it to be\n\
             /// {}. While it is shown, the user cannot operate the windows that it is in\n\
             /// front of, and everything else goes on.\n///\n\
             /// {end}\n\
             #[track_caller]\n\
             pub fn open(&self, owner: impl Owner) {{ self.0.open(owner.window()); }}\n",
            kind.end()
        );
    }
    if kind.is_item() {
        let _ = writeln!(
            out,
            "/// Scrolls every [`ScrollView`] that it is in, as far as needed to show it, when all\n\
             /// changes made so far are shown. In each ScrollView the last call before that\n\
             /// counts. Without effect if it is not shown by then.\n\
             #[track_caller]\n\
             pub fn scroll_into_view(&self) -> {name} {{ self.0.scroll_into_view(); *self }}\n"
        );
    }
    if spec.has_context_menu(kind) {
        let _ = writeln!(
            out,
            "/// Opens this Menu when the user asks for one here, as with the right button. Where\n\
             /// several nodes at one place have one, it is that of the innermost. A Menu that is\n\
             /// in a Window or belongs to another node is an error.\n///\n\
             /// It goes with this node, and the one that this had so far is destroyed. A\n\
             /// shortcut in it is shown and does nothing: give it to an item of the bar.\n\
             #[track_caller]\n\
             pub fn context_menu(&self, menu: Menu) -> {name} {{ self.0.context_menu(&menu.0); *self }}\n\n\
             /// Destroys the Menu that [`context_menu`](Self::context_menu) has set.\n\
             #[track_caller]\n\
             pub fn remove_context_menu(&self) -> {name} {{ self.0.remove_context_menu(); *self }}\n"
        );
    }
    if kind.is_child() {
        out.push_str(
            "/// Takes it out of its parent. It keeps its state and can be a child again.\n///\n\
             /// Until then it is alive, with its handlers and what they hold: use\n\
             /// [`destroy`](Self::destroy) if it is not needed again.\n\
             #[track_caller]\n\
             pub fn detach(&self) { self.0.detach(); }\n\n",
        );
    }
    if kind.is_destroyed() {
        out.push_str(
            "/// Destroys it with all that is in it. Its handlers are dropped, and using it\n\
             /// again is an error.\n\
             #[track_caller]\n\
             pub fn destroy(&self) { self.0.destroy(); }\n\n",
        );
    }
    let _ = writeln!(
        out,
        "/// The node in the core, for tools and tests that work below this API. `None` if it\n\
         /// could not be made, which is an error of its own.\n\
         pub fn node_id(&self) -> Option<NodeId> {{ self.0.id() }}\n}}\n"
    );
    if kind.is_item() {
        let _ = writeln!(
            out,
            "impl Child for {name} {{ fn node(&self) -> &Node {{ &self.0 }} }}\n"
        );
    }
    child_trait(out, spec, kind);
    if kind.is_closable() {
        let _ = writeln!(
            out,
            "impl Owner for {name} {{ fn window(&self) -> &Node {{ &self.0 }} }}\n"
        );
    }
}

/// The default of a property. `link` writes the name of an item of the binding.
pub(crate) fn default_text(property: &Property, link: fn(&str) -> String) -> String {
    match &property.default {
        Default::Bool(value) => format!("`{value}`"),
        Default::F64(value) => format!("`{value}`"),
        Default::String(value) => format!("`{value:?}`"),
        Default::Length(None) => link("Length::AUTO"),
        Default::Length(Some(value)) => format!("`{value}`"),
        Default::Insets([t, r, b, l]) if [r, b, l] == [t, t, t] => format!("`{t}` on all sides"),
        Default::Insets([t, r, b, l]) => format!("`{t}`, `{r}`, `{b}`, `{l}`"),
        Default::Strings(texts) if texts.is_empty() => "none".into(),
        Default::Strings(texts) => format!("`{texts:?}`"),
        Default::Bytes | Default::Node => "none".into(),
        Default::Enum(value) => link(&enum_value(rust_type(&property.ty), value)),
    }
}

/// A value of an enum, such as `Align::Start`.
pub(crate) fn enum_value(of: &str, value: &str) -> String {
    format!("{of}::{}", pascal(value))
}

/// The parameter of the method of a property.
pub(crate) fn setter_parameter(property: &Property) -> String {
    let name = &property.name;
    match property.ty {
        Type::Node => "other: impl Child".into(),
        _ => format!("{name}: impl IntoProperty<{}>", rust_type(&property.ty)),
    }
}

/// The parameter of the method that sets the handler of an event.
pub(crate) fn handler_parameter(event: &KindEvent) -> String {
    let argument = event.payload.as_ref();
    let argument = argument.map_or("", |payload| rust_type(&payload.ty));
    format!("handler: impl FnMut({argument}) + 'static")
}

fn setter(out: &mut String, kind: &str, property: &Property) {
    let Property { key, name, doc, .. } = property;
    let default = default_text(property, |item| format!("[`{item}`]"));
    let mut limits = property.limits(&default, "`");
    if !limits.is_empty() {
        limits = format!("///\n/// {limits}\n");
    }
    let id = pascal(key);
    let set = match property.ty {
        Type::Node => format!("refer(PropertyId::{id}, other.node())"),
        _ => format!("set(PropertyId::{id}, {name}.into_property())"),
    };
    let _ = writeln!(
        out,
        "/// {doc}\n{limits}\
         #[track_caller]\n\
         pub fn {name}(&self, {}) -> {kind} {{\n\
         self.0.{set}; *self }}\n",
        setter_parameter(property),
    );
}

fn handler(out: &mut String, kind: &str, event: &KindEvent, doc: &str) {
    let name = &event.name;
    let (gets, method) = match &event.payload {
        Some(payload) => {
            let gets = format!(
                "The handler gets `{}`: {}\n///\n/// ",
                payload.name, payload.doc
            );
            (gets, "on_value")
        }
        None => (String::new(), "on"),
    };
    let _ = writeln!(
        out,
        "/// {doc}\n///\n/// {gets}It replaces the handler set before.\n\
         #[track_caller]\n\
         pub fn {HANDLER}{name}(&self, {}) -> {kind} {{\n\
         self.0.{method}(EventKind::{}, \"{HANDLER}{name}\", handler); *self }}\n",
        handler_parameter(event),
        pascal(name),
    );
}

fn children(out: &mut String, spec: &Spec, kind: &Kind) {
    let name = &kind.name;
    if let [of] = &kind.takes[..] {
        return children_of(out, name, of);
    }
    // Some kinds can be here and not in every container.
    let has_guests = spec.has_guests(kind);
    let trait_name = if !kind.takes.is_empty() || has_guests {
        format!("{name}Child")
    } else {
        "Child".to_owned()
    };
    let doc = match kind.children {
        Children::None => return,
        Children::One if has_guests => {
            "Puts a node into it, or adds a [`Menu`] after the others. Besides Menus it takes\n\
             /// only one, so take the present one out first with its `destroy` or `detach`."
        }
        Children::One => {
            "Puts a node into it. It takes only one, so take the present one out first with\n\
             /// its `destroy` or `detach`."
        }
        Children::Any => {
            "Adds a node after its other children. One that is a child already, here or\n\
             /// elsewhere, is moved."
        }
    };
    let _ = writeln!(
        out,
        "/// {doc}\n\
         #[track_caller]\n\
         pub fn child(&self, child: impl {trait_name}) -> {name} {{\n\
         self.0.insert(\"child\", child.node(), None); *self }}\n"
    );
    if kind.children != Children::Any {
        return;
    }
    let _ = writeln!(
        out,
        "/// Adds several nodes of the same kind, as [`child`](Self::child) does.\n\
         #[track_caller]\n\
         pub fn children<C: {trait_name}>(&self, children: impl IntoIterator<Item = C>) -> {name} {{\n\
         for child in children {{ self.0.insert(\"children\", child.node(), None); }}\n\
         *self }}\n\n\
         /// The same as [`child`](Self::child), but the node is at `index` afterwards,\n\
         /// counted from 0.\n\
         #[track_caller]\n\
         pub fn insert(&self, index: usize, child: impl {trait_name}) -> {name} {{\n\
         self.0.insert(\"insert\", child.node(), Some(index)); *self }}\n\n\
         /// Destroys all its children.\n\
         #[track_caller]\n\
         pub fn clear(&self) -> {name} {{ self.0.clear(); *self }}\n"
    );
}

/// The trait of what can be in a kind that takes certain kinds only, or that takes some
/// which no other container does.
fn child_trait(out: &mut String, spec: &Spec, kind: &Kind) {
    let name = &kind.name;
    let guests = spec
        .kinds
        .iter()
        .filter(|other| other.only_in.contains(name));
    let (what, kinds): (_, Vec<&String>) = match &kind.takes[..] {
        [_] => return,
        [] => (
            "any [`Child`]",
            guests.map(|other| &other.name).collect::<Vec<_>>(),
        ),
        takes => ("", takes.iter().collect()),
    };
    if kinds.is_empty() {
        return;
    }
    let links = kinds.iter().map(|kind| format!("[`{kind}`]"));
    let all: Vec<String> = links
        .chain((!what.is_empty()).then(|| what.to_owned()))
        .collect();
    let _ = writeln!(
        out,
        "/// What can be in a [`{name}`]: {}.\n\
         #[diagnostic::on_unimplemented(\n\
         message = \"`{{Self}}` cannot be in a `{name}`\",\n\
         label = \"not a node that a `{name}` takes\")]\n\
         pub trait {name}Child {{ #[doc(hidden)] fn node(&self) -> &Node; }}\n",
        all.join(" or ")
    );
    if kind.takes.is_empty() {
        let _ = writeln!(
            out,
            "impl<T: Child> {name}Child for T {{ fn node(&self) -> &Node {{ Child::node(self) }} }}\n"
        );
    }
    for of in kinds {
        let _ = writeln!(
            out,
            "impl {name}Child for {of} {{ fn node(&self) -> &Node {{ &self.0 }} }}\n"
        );
    }
}

/// The methods of a kind that takes only children of the kind `of`.
fn children_of(out: &mut String, name: &str, of: &str) {
    let _ = writeln!(
        out,
        "/// Adds a [`{of}`] after the others. One that is in it already, or in another\n\
         /// one, is moved.\n\
         #[track_caller]\n\
         pub fn child(&self, child: {of}) -> {name} {{\n\
         self.0.insert(\"child\", &child.0, None); *self }}\n\n\
         /// Adds several, as [`child`](Self::child) does.\n\
         #[track_caller]\n\
         pub fn children(&self, children: impl IntoIterator<Item = {of}>) -> {name} {{\n\
         for child in children {{ self.0.insert(\"children\", &child.0, None); }}\n\
         *self }}\n\n\
         /// The same as [`child`](Self::child), but it is at `index` afterwards, counted\n\
         /// from 0.\n\
         #[track_caller]\n\
         pub fn insert(&self, index: usize, child: {of}) -> {name} {{\n\
         self.0.insert(\"insert\", &child.0, Some(index)); *self }}\n\n\
         /// Destroys all its children.\n\
         #[track_caller]\n\
         pub fn clear(&self) -> {name} {{ self.0.clear(); *self }}\n"
    );
}

/// The type of a value in the binding.
fn rust_type(ty: &Type) -> &str {
    match ty {
        Type::Bool => "bool",
        Type::F64 => "f64",
        Type::String => "String",
        Type::Length => "Length",
        Type::Insets => "Insets",
        Type::Strings => "Vec<String>",
        Type::Bytes => "Bytes",
        Type::Node => "Node",
        Type::Enum(name) => name,
    }
}
