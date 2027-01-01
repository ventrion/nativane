/// Why a spec was refused. `entry` names the offending entry, such as
/// `property "gap"` or `kind "Button", event "click"`.
#[derive(Debug, thiserror::Error)]
pub enum SpecError {
    /// The text is not TOML, or does not have the shape of a spec.
    #[error("cannot read it: {0}")]
    Syntax(#[from] toml::de::Error),
    /// A name has the wrong case, or is reserved.
    #[error("{entry}: the name must be {expected}")]
    InvalidName {
        /// The offending entry.
        entry: String,
        /// What a valid name looks like.
        expected: &'static str,
    },
    /// A name that a language, or the generated code, has for something else.
    #[error("{entry}: \"{name}\" is {by}")]
    TakenName {
        /// The offending entry.
        entry: String,
        /// The name.
        name: String,
        /// Who has it.
        by: &'static str,
    },
    /// A documentation text is empty or longer than one line.
    #[error("{entry}: the doc text must be one non-empty line")]
    InvalidDoc {
        /// The offending entry.
        entry: String,
    },
    /// A code is not above zero, or belongs to another entry already.
    #[error("{entry}: the code must be above 0 and used only once, not {code}")]
    InvalidCode {
        /// The offending entry.
        entry: String,
        /// The code.
        code: i32,
    },
    /// Two entries have the same name.
    #[error("{entry}: duplicate name")]
    Duplicate {
        /// The second of the two entries.
        entry: String,
    },
    /// A type is neither built in nor a defined enum.
    #[error("{entry}: unknown type \"{name}\"")]
    UnknownType {
        /// The offending entry.
        entry: String,
        /// The type it asks for.
        name: String,
    },
    /// A type that exists, but not at this place.
    #[error("{entry}: the type \"{name}\" cannot be used here")]
    UnfitType {
        /// The offending entry.
        entry: String,
        /// The type it asks for.
        name: String,
    },
    /// A referenced group, property or event is not defined.
    #[error("{entry}: unknown {what} \"{name}\"")]
    UnknownReference {
        /// The offending entry.
        entry: String,
        /// What is referenced.
        what: &'static str,
        /// The name that is not defined.
        name: String,
    },
    /// A default does not match the type of its property.
    #[error("{entry}: the default must be {expected}")]
    DefaultMismatch {
        /// The offending entry.
        entry: String,
        /// What the type allows.
        expected: &'static str,
    },
    /// A `min` on a type without one, or one that is not a finite number.
    #[error("{entry}: only f64 and insets take a min, which must be a finite number")]
    InvalidMin {
        /// The offending entry.
        entry: String,
    },
    /// `distinct` on a type other than strings, or with a default that is not.
    #[error("{entry}: only strings can be distinct, with a default of different texts")]
    InvalidDistinct {
        /// The offending entry.
        entry: String,
    },
    /// `keeps` where no event says what the widget shows instead.
    #[error(
        "{entry}: `keeps` is for an extension, where each kind that has the property has an \
         event that names it"
    )]
    InvalidKeeps {
        /// The offending entry.
        entry: String,
    },
    /// `heard` where there is no later moment that the library could learn of.
    #[error(
        "{entry}: `heard` is for an extension, at an event that the application handles in a \
         later turn"
    )]
    InvalidHeard {
        /// The offending entry.
        entry: String,
    },
    /// `kinds` on a type other than node, or a node without.
    #[error("{entry}: a node, and nothing else, names the `kinds` that it can be of")]
    InvalidKinds {
        /// The offending entry.
        entry: String,
    },
    /// An event with a node, for which there is no use so far.
    #[error("{entry}: an event carries no node")]
    NodeInEvent {
        /// The offending entry.
        entry: String,
    },
    /// A default is smaller than the `min` of its property.
    #[error("{entry}: the default must not be less than {min}")]
    DefaultBelowMin {
        /// The offending entry.
        entry: String,
        /// The smallest allowed number.
        min: f64,
    },
    /// An event names a property its widget kind does not have.
    #[error("{entry}: the kind has no property \"{name}\"")]
    NotAKindProperty {
        /// The offending entry.
        entry: String,
        /// The property.
        name: String,
    },
    /// An event has both its own payload and a property.
    #[error("{entry}: give either a payload or a property, not both")]
    PayloadAndProperty {
        /// The offending entry.
        entry: String,
    },
    /// A default names a value its enum does not have.
    #[error("{entry}: enum \"{name}\" has no value \"{value}\"")]
    UnknownEnumValue {
        /// The offending entry.
        entry: String,
        /// The enum.
        name: String,
        /// The value asked for.
        value: String,
    },
    /// An enum has no values.
    #[error("{entry}: an enum needs at least one value")]
    EmptyEnum {
        /// The offending entry.
        entry: String,
    },
}
