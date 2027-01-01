//! The model of the API spec. All lists keep the order of the spec.

/// The whole API spec.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    /// The version of the C ABI.
    pub abi: AbiVersion,
    /// The backends that open no context menus yet, each one of [`BACKENDS`].
    pub without_context_menus: Vec<String>,
    /// Features a backend may or may not have.
    pub capabilities: Vec<Capability>,
    /// The enums properties and payloads may use.
    pub enums: Vec<Enum>,
    /// Every property, defined once and referenced by groups and kinds.
    pub properties: Vec<Property>,
    /// Named lists of properties that several kinds share.
    pub groups: Vec<Group>,
    /// Every event.
    pub events: Vec<Event>,
    /// The widget kinds.
    pub kinds: Vec<Kind>,
}

impl Spec {
    /// The property of the entry `key`.
    pub fn property(&self, key: &str) -> Option<&Property> {
        self.properties.iter().find(|property| property.key == key)
    }

    /// Whether some kinds can be in `kind` and not in every container, as a Menu in a
    /// Window.
    pub(crate) fn has_guests(&self, kind: &Kind) -> bool {
        let mut kinds = self.kinds.iter();
        kinds.any(|other| other.only_in.contains(&kind.name))
    }

    /// Whether a Menu can open at nodes of this kind.
    pub(crate) fn has_context_menu(&self, kind: &Kind) -> bool {
        kind.is_item() && self.kinds.iter().any(|kind| kind.name == MENU)
    }

    /// All properties of `kind`: those of its groups, then its own.
    pub fn properties_of<'a>(&'a self, kind: &'a Kind) -> impl Iterator<Item = &'a Property> {
        self.kind_properties(kind)
            .filter_map(|key| self.property(key))
    }

    /// The kind that shows a widget of the platform.
    pub(crate) fn host(&self) -> Option<&Kind> {
        self.kinds.iter().find(|kind| kind.name == "NativeHost")
    }

    /// The properties that a host has whatever is in it, and so every extension.
    pub(crate) fn properties_of_every_host(&self) -> impl Iterator<Item = &Property> {
        let host = self.host();
        host.into_iter().flat_map(|host| {
            self.properties_of(host)
                .filter(|property| !host.properties.contains(&property.key))
        })
    }

    /// The keys of all properties of `kind`: those of its groups, then its own.
    pub fn kind_properties<'a>(&'a self, kind: &'a Kind) -> impl Iterator<Item = &'a str> {
        kind.groups
            .iter()
            .filter_map(|name| self.groups.iter().find(|group| group.name == *name))
            .flat_map(|group| &group.properties)
            .chain(&kind.properties)
            .map(String::as_str)
    }
}

/// The version of the C ABI. Section 8 of the architecture document says what
/// raises which part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbiVersion {
    /// Raised by a change that breaks compiled programs.
    pub major: u16,
    /// Raised by any other change.
    pub minor: u16,
}

/// A named feature of a backend.
#[derive(Clone, Debug, PartialEq)]
pub struct Capability {
    /// Name in snake_case.
    pub name: String,
    /// Its number in the C ABI, above zero.
    pub code: i32,
    /// One line of documentation.
    pub doc: String,
}

/// A closed set of named values.
#[derive(Clone, Debug, PartialEq)]
pub struct Enum {
    /// Name in PascalCase.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// The values, at least one.
    pub values: Vec<EnumValue>,
}

/// One value of an [`Enum`].
#[derive(Clone, Debug, PartialEq)]
pub struct EnumValue {
    /// Name in snake_case.
    pub name: String,
    /// Its number in the C ABI, above zero and unique among all enums and
    /// capabilities.
    pub code: i32,
    /// One line of documentation.
    pub doc: String,
}

/// The type of a property or an event payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    /// `bool`
    Bool,
    /// `f64`
    F64,
    /// `string`, UTF-8.
    String,
    /// `length`: `auto` or logical pixels.
    Length,
    /// `insets`: four numbers.
    Insets,
    /// `strings`: a list of texts, each UTF-8.
    Strings,
    /// `bytes`: the content of a file.
    Bytes,
    /// `node`: another node, of one of the [`kinds`](Property::kinds) of the property.
    Node,
    /// The enum of this name.
    Enum(String),
}

impl Type {
    /// Whether a property of it can follow a signal, which holds a value of the
    /// application. A node is none.
    pub(crate) fn can_be_bound(&self) -> bool {
        *self != Type::Node
    }
}

/// The default of a property, already checked against its type.
#[derive(Clone, Debug, PartialEq)]
pub enum Default {
    /// Default of a `bool`.
    Bool(bool),
    /// Default of an `f64`, finite.
    F64(f64),
    /// Default of a `string`.
    String(String),
    /// Default of a `length`: `None` is `auto`, otherwise finite and not negative.
    Length(Option<f64>),
    /// Default of `insets`: top, right, bottom, left, all finite.
    Insets([f64; 4]),
    /// Default of `strings`.
    Strings(Vec<String>),
    /// Default of `bytes`, which is always none.
    Bytes,
    /// Default of a `node`, which is always none.
    Node,
    /// Name of the default value of the property's enum.
    Enum(String),
}

/// A typed, named value on a node.
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    /// The `name` of the entry, in snake_case. Groups, kinds and events refer
    /// to it, and it tells the properties apart.
    pub key: String,
    /// What the API calls the property, in snake_case: `spelled` of the entry,
    /// or else its `name`. Two kinds may call different properties alike.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// The type of the value.
    pub ty: Type,
    /// The value of a new node.
    pub default: Default,
    /// The smallest allowed number, for `f64` and `insets`.
    pub min: Option<f64>,
    /// Whether the texts of `strings` must all be different, and none empty.
    pub distinct: bool,
    /// Whether the text is a shortcut, which the core checks.
    pub is_shortcut: bool,
    /// Whether the value changes the natural size of a leaf.
    pub affects_size: bool,
    /// Whether the widget of an extension may keep what it shows when it is given another
    /// value. Only a library in Rust needs to know it before.
    pub keeps: bool,
    /// The kinds of the nodes that a `node` can be. Empty for any other type.
    pub kinds: Vec<String>,
}

impl Property {
    /// What the documentation of a language says after that of the property: the default,
    /// as it is written there, and the smallest number between two marks for code. Empty
    /// for a node, as no application can set that to none.
    pub(crate) fn limits(&self, default: &str, mark: &str) -> String {
        if self.ty == Type::Node {
            return String::new();
        }
        let min = self.min.map(|min| format!(" Smallest: {mark}{min}{mark}."));
        format!("Default: {default}.{}", min.unwrap_or_default())
    }
}

/// A named list of properties.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Name in snake_case.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// Property names.
    pub properties: Vec<String>,
}

/// Something a node reports to the application.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Name in snake_case.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
}

/// The names of the backends, as each says its own.
pub const BACKENDS: &[&str] = &["headless", "gtk4", "web", "win32", "appkit"];

/// How many children a widget kind takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Children {
    /// A leaf.
    None,
    /// Exactly one child.
    One,
    /// Any number of children.
    Any,
}

/// A widget kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    /// Name in PascalCase.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// How many children it takes.
    pub children: Children,
    /// The only kinds that it can be in. Empty for one that every container takes, and
    /// for a Window.
    pub only_in: Vec<String>,
    /// The only kinds that it takes as children. Empty if there is no such limit.
    pub takes: Vec<String>,
    /// Whether its control can take the keyboard focus.
    pub focusable: bool,
    /// Whether it is shown over another window, by opening it.
    pub owned: bool,
    /// The backends that do not have it yet, each one of [`BACKENDS`]. Empty for
    /// every kind once a milestone is done.
    pub unfinished: Vec<String>,
    /// Names of the property groups it has.
    pub groups: Vec<String>,
    /// Names of its properties outside those groups.
    pub properties: Vec<String>,
    /// The events it emits.
    pub events: Vec<KindEvent>,
}

impl Kind {
    /// Whether it takes part in the layout of a container.
    pub(crate) fn is_item(&self) -> bool {
        self.groups.iter().any(|group| group == ITEM)
    }

    /// Whether it can be in another node.
    pub(crate) fn is_child(&self) -> bool {
        self.is_item() || !self.only_in.is_empty()
    }

    /// Whether an application can close it, and may open others over it.
    pub(crate) fn is_closable(&self) -> bool {
        self.events.iter().any(|event| event.name == CLOSED)
    }

    /// Whether it is taken away by destroying it: it can be in another node, or it is
    /// a question over a window, which the user closes with an answer.
    pub(crate) fn is_destroyed(&self) -> bool {
        self.is_child() || (self.owned && !self.is_closable())
    }

    /// What ends it, as a participle: only one that is opened is ever answered.
    pub(crate) fn end(&self) -> &'static str {
        match self.is_closable() {
            true => "closed",
            false => "answered",
        }
    }

    /// The same for one that was never opened.
    pub(crate) fn way_out(&self) -> &'static str {
        match self.is_closable() {
            true => "closed",
            false => "destroyed",
        }
    }
}

/// The event of the kinds that an application can close.
const CLOSED: &str = "closed";

/// The group of the kinds that every container takes.
const ITEM: &str = "item";

/// The kind that a context menu is.
const MENU: &str = "Menu";

/// An event as one widget kind emits it.
#[derive(Clone, Debug, PartialEq)]
pub struct KindEvent {
    /// Name of the [`Event`].
    pub name: String,
    /// The value the event carries, if any.
    pub payload: Option<Payload>,
    /// Whether the library of an extension learns when the application has handled it.
    pub heard: bool,
}

/// The value an event carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Payload {
    /// Name in snake_case.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// The type of the value.
    pub ty: Type,
    /// The key of the property this value is the new content of, if the event
    /// reports a user edit. Name, doc and type are then those of the property.
    pub property: Option<String>,
}
