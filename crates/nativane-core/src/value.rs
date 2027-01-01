//! The hand-written value types.

use std::collections::HashMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::num::NonZeroU64;
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

use crate::{EnumId, EnumValue, ImageFile, ImageFileError, PropertyId, Shortcut, WidgetKind};

/// A value that a value type or a property does not allow.
#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
pub enum InvalidValue {
    /// A length in pixels must be finite and not negative.
    #[error("a length must be a finite number >= 0, not {0}")]
    Length(f64),
    /// Each side of insets must be finite.
    #[error("each side of insets must be a finite number, not {0}")]
    Insets(f64),
    /// The value is not of the property's type, or of another enum.
    #[error("property \"{property}\" takes {expected:?}, not {found:?}")]
    WrongType {
        /// Name of the property.
        property: &'static str,
        /// The property's type.
        expected: ValueType,
        /// The type of the value.
        found: ValueType,
    },
    /// A number of the value is infinite or NaN.
    #[error("property \"{property}\" takes finite numbers, not {value}")]
    NotFinite {
        /// Name of the property.
        property: &'static str,
        /// The offending number.
        value: f64,
    },
    /// A number of the value is smaller than the property allows.
    #[error("property \"{property}\" takes numbers >= {min}, not {value}")]
    BelowMin {
        /// Name of the property.
        property: &'static str,
        /// The offending number.
        value: f64,
        /// The smallest allowed number.
        min: f64,
    },
    /// A text of a list is empty, and the property does not allow it.
    #[error("property \"{property}\" takes no empty text, as number {index} is, counted from 0")]
    EmptyText {
        /// Name of the property.
        property: &'static str,
        /// Its place in the list.
        index: usize,
    },
    /// A text that is no shortcut, or one that nobody can have.
    #[error("property \"{property}\" takes shortcuts such as \"Ctrl+S\": {reason}")]
    Shortcut {
        /// Name of the property.
        property: &'static str,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// A text of a list is no extension of a file.
    #[error(
        "property \"{property}\" takes what comes after the last dot of a file name, such as \
         \"txt\", without a dot, but number {index}, counted from 0, is not"
    )]
    Extension {
        /// Name of the property.
        property: &'static str,
        /// Its place in the list.
        index: usize,
    },
    /// The name of a file has a folder with it.
    #[error("property \"{property}\" takes the name of a file alone, without \"/\" and \"\\\"")]
    FileName {
        /// Name of the property.
        property: &'static str,
    },
    /// Two texts of a list are equal, and the property does not allow it.
    #[error(
        "property \"{property}\" takes different texts, but number {second} is the same as \
         number {first}, counted from 0"
    )]
    EqualTexts {
        /// Name of the property.
        property: &'static str,
        /// Its first place in the list.
        first: usize,
        /// Its second place in the list.
        second: usize,
    },
}

/// Whether a text can be what comes after the last dot of a file name. The signs that are
/// left out mean something in the filters of a platform.
fn is_extension(text: &str) -> bool {
    let is_sign =
        |character: char| character.is_control() || r#"./\*?;,:|"<>[]"#.contains(character);
    !text.is_empty() && !text.contains(is_sign)
}

impl PropertyId {
    /// Whether a node may hold `value` in this property.
    pub fn check(self, value: &Value) -> Result<(), InvalidValue> {
        let property = self.name();
        let (expected, found) = (self.value_type(), value.value_type());
        if expected != found {
            return Err(InvalidValue::WrongType {
                property,
                expected,
                found,
            });
        }
        let (numbers, min) = match value {
            Value::F64(number) => (vec![*number], self.min()),
            Value::Length(length) => (length.as_px().into_iter().collect(), Some(0.0)),
            Value::Insets(i) => (vec![i.top, i.right, i.bottom, i.left], self.min()),
            Value::Strings(texts) if self.is_distinct() => return self.check_distinct(texts),
            Value::Strings(texts) if self == PropertyId::Extensions => {
                let wrong = texts.iter().position(|text| !is_extension(text));
                return wrong.map_or(Ok(()), |index| {
                    Err(InvalidValue::Extension { property, index })
                });
            }
            // Both signs on every platform, or a program would run on one alone.
            Value::String(name) if self == PropertyId::FileName => {
                return match name.contains(['/', '\\']) {
                    true => Err(InvalidValue::FileName { property }),
                    false => Ok(()),
                };
            }
            Value::String(text) if self.is_shortcut() && !text.is_empty() => {
                let checked = text.parse::<Shortcut>();
                return match checked {
                    Ok(_) => Ok(()),
                    Err(error) => Err(InvalidValue::Shortcut {
                        property,
                        reason: error.reason(),
                    }),
                };
            }
            Value::Bool(_)
            | Value::String(_)
            | Value::Strings(_)
            | Value::Bytes(_)
            // Which node it can be, the tree checks.
            | Value::Node(_)
            | Value::Enum(_) => {
                return Ok(());
            }
        };
        for value in numbers {
            if !value.is_finite() {
                return Err(InvalidValue::NotFinite { property, value });
            }
            if let Some(min) = min.filter(|min| value < *min) {
                return Err(InvalidValue::BelowMin {
                    property,
                    value,
                    min,
                });
            }
        }
        Ok(())
    }

    /// Whether the texts are different and not empty as a node stores them.
    fn check_distinct(self, texts: &Strings) -> Result<(), InvalidValue> {
        let property = self.name();
        let texts = self.without_breaks(Value::Strings(texts.clone()));
        let Value::Strings(texts) = &texts else {
            return Ok(());
        };
        let mut places = HashMap::with_capacity(texts.len());
        for (index, text) in texts.iter().enumerate() {
            if text.is_empty() {
                return Err(InvalidValue::EmptyText { property, index });
            }
            if let Some(first) = places.insert(text.as_str(), index) {
                return Err(InvalidValue::EqualTexts {
                    property,
                    first,
                    second: index,
                });
            }
        }
        Ok(())
    }

    /// Whether a text of it is one line, but for the value of a TextArea.
    fn is_one_line(self) -> bool {
        use PropertyId::{Cancel, Confirm, FileName, Key, Options, Placeholder, Reject, Value};
        let is_button = matches!(self, Confirm | Reject | Cancel);
        is_button || matches!(self, Value | Placeholder | Options | FileName | Key)
    }

    /// The value as a node of this kind stores it, whoever sets it. A TextArea has
    /// `\n` for each line break, however it was written. A TextInput has one
    /// line, and so have an option, a key and a button of a Message, so CR and LF go from
    /// them. A Message always has the button that confirms, so that it can be
    /// answered: without a text of its own it is called as by default. A shortcut is
    /// written in one way.
    pub(crate) fn normalize(self, kind: WidgetKind, value: Value) -> Value {
        match value {
            Value::String(text) if (kind, self) == (WidgetKind::TextArea, PropertyId::Value) => {
                Value::String(if text.contains('\r') {
                    text.replace("\r\n", "\n").replace('\r', "\n")
                } else {
                    text
                })
            }
            value => self.without_breaks(value),
        }
    }

    fn without_breaks(self, value: Value) -> Value {
        let is_break = |character: char| matches!(character, '\r' | '\n');
        match value {
            Value::String(mut text) if self.is_one_line() => {
                text.retain(|character| !is_break(character));
                if self == PropertyId::Confirm && text.is_empty() {
                    return self.default_value();
                }
                Value::String(text)
            }
            Value::Strings(texts)
                if self.is_one_line() && texts.iter().any(|text| text.contains(is_break)) =>
            {
                let texts = texts.iter().map(|text| text.replace(is_break, ""));
                Value::Strings(texts.collect())
            }
            Value::String(text) if self.is_shortcut() => {
                let shortcut = text.parse::<Shortcut>();
                Value::String(shortcut.map_or(text, |shortcut| shortcut.to_string()))
            }
            value => value,
        }
    }
}

/// `auto`, or a finite number of logical pixels that is not negative.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Length(Option<f64>);

impl Length {
    /// Decided by the layout.
    pub const AUTO: Length = Length(None);

    /// A fixed number of logical pixels.
    pub fn px(pixels: f64) -> Result<Length, InvalidValue> {
        if pixels.is_finite() && pixels >= 0.0 {
            Ok(Length(Some(pixels)))
        } else {
            Err(InvalidValue::Length(pixels))
        }
    }

    /// The number of pixels, or `None` for `auto`.
    pub const fn as_px(self) -> Option<f64> {
        self.0
    }

    /// For defaults the generator has already validated.
    // The generator emits this for every default that is not `auto`.
    #[allow(dead_code)]
    pub(crate) const fn from_spec(pixels: f64) -> Length {
        Length(Some(pixels))
    }
}

/// Distances from the four edges of a rectangle, all finite.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    top: f64,
    right: f64,
    bottom: f64,
    left: f64,
}

impl Insets {
    /// Insets in the order of CSS.
    pub fn new(top: f64, right: f64, bottom: f64, left: f64) -> Result<Insets, InvalidValue> {
        match [top, right, bottom, left]
            .into_iter()
            .find(|side| !side.is_finite())
        {
            Some(side) => Err(InvalidValue::Insets(side)),
            None => Ok(Insets::from_spec(top, right, bottom, left)),
        }
    }

    /// The same distance on all four sides.
    pub fn uniform(all: f64) -> Result<Insets, InvalidValue> {
        Insets::new(all, all, all, all)
    }

    /// Distance from the top edge.
    pub const fn top(self) -> f64 {
        self.top
    }

    /// Distance from the right edge.
    pub const fn right(self) -> f64 {
        self.right
    }

    /// Distance from the bottom edge.
    pub const fn bottom(self) -> f64 {
        self.bottom
    }

    /// Distance from the left edge.
    pub const fn left(self) -> f64 {
        self.left
    }

    /// For numbers already known to be finite.
    pub(crate) const fn from_spec(top: f64, right: f64, bottom: f64, left: f64) -> Insets {
        Insets {
            top,
            right,
            bottom,
            left,
        }
    }
}

/// A list of texts. A copy shares them, and two that share them are equal without
/// a look at the texts, so a list of some thousand can go from the tree to the
/// batch and the backend.
#[derive(Clone, Debug, Default)]
pub struct Strings(Arc<[String]>);

impl Deref for Strings {
    type Target = [String];

    fn deref(&self) -> &[String] {
        &self.0
    }
}

impl PartialEq for Strings {
    fn eq(&self, other: &Strings) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Eq for Strings {}

impl<T: Into<String>> FromIterator<T> for Strings {
    fn from_iter<I: IntoIterator<Item = T>>(texts: I) -> Strings {
        Strings(texts.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<String>, const N: usize> From<[T; N]> for Strings {
    fn from(texts: [T; N]) -> Strings {
        texts.into_iter().collect()
    }
}

impl From<Vec<String>> for Strings {
    fn from(texts: Vec<String>) -> Strings {
        Strings(texts.into())
    }
}

/// The content of a file. A copy shares it, so a large one goes from the tree to
/// the batch and the backend as it is, and two that share it are equal without a
/// look at it. The debug output has its length alone.
#[derive(Clone, Default)]
pub struct Bytes(Arc<File>);

#[derive(Default)]
struct File {
    content: Box<[u8]>,
    /// What [`ImageFile::read`] has found, once it was asked.
    picture: OnceLock<Result<ImageFile, ImageFileError>>,
}

impl Bytes {
    /// What `read` makes of the content, which it is asked for once.
    pub(crate) fn picture(
        &self,
        read: impl FnOnce(&[u8]) -> Result<ImageFile, ImageFileError>,
    ) -> Result<ImageFile, ImageFileError> {
        *self.0.picture.get_or_init(|| read(&self.0.content))
    }
}

impl Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0.content
    }
}

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0.content
    }
}

impl fmt::Debug for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} bytes>", self.len())
    }
}

impl PartialEq for Bytes {
    fn eq(&self, other: &Bytes) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self[..] == other[..]
    }
}

impl Eq for Bytes {}

impl Hash for Bytes {
    /// Only of its ends, as files that differ nearly always do so there.
    fn hash<H: Hasher>(&self, state: &mut H) {
        const END: usize = 1024;
        self.len().hash(state);
        self[..self.len().min(END)].hash(state);
        self[self.len().saturating_sub(END)..].hash(state);
    }
}

impl From<&[u8]> for Bytes {
    fn from(bytes: &[u8]) -> Bytes {
        Bytes::from(bytes.to_vec())
    }
}

impl From<Vec<u8>> for Bytes {
    fn from(bytes: Vec<u8>) -> Bytes {
        Bytes(Arc::new(File {
            content: bytes.into(),
            picture: OnceLock::new(),
        }))
    }
}

/// A width and a height in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

impl Rect {
    /// The rectangle with this upper left corner and this size.
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// The part of it in another one. Its size is negative if it lies beside it.
    pub(crate) fn within(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Rect {
            x,
            y,
            width: (self.x + self.width).min(other.x + other.width) - x,
            height: (self.y + self.height).min(other.y + other.height) - y,
        }
    }

    pub(crate) fn without(&self, insets: Insets) -> Rect {
        Rect {
            x: self.x + insets.left,
            y: self.y + insets.top,
            width: self.width - insets.left - insets.right,
            height: self.height - insets.top - insets.bottom,
        }
    }
}

/// A rectangle in logical pixels, such as the frame of a node.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// The handle of a node: a slot index and the generation of that slot, in 64
/// bits that are never all zero. It goes stale when the node is destroyed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(NonZeroU64);

impl NodeId {
    /// How many bits the slot has at most, and as many the generation, in every
    /// handle that an application gives out. So the C ABI has room in 64 bits to
    /// say which application a handle belongs to.
    pub const PART_BITS: u32 = 22;

    /// The handle for a slot. Returns `None` if both parts are zero.
    pub const fn new(index: u32, generation: u32) -> Option<NodeId> {
        NodeId::from_u64((generation as u64) << 32 | index as u64)
    }

    /// The handle a number stands for. Zero is never a handle.
    pub const fn from_u64(raw: u64) -> Option<NodeId> {
        match NonZeroU64::new(raw) {
            Some(raw) => Some(NodeId(raw)),
            None => None,
        }
    }

    /// The handle as a number, for interfaces such as the C ABI.
    pub const fn to_u64(self) -> NonZeroU64 {
        self.0
    }

    /// The slot index.
    pub const fn index(self) -> u32 {
        self.0.get() as u32
    }

    /// The generation of the slot.
    pub const fn generation(self) -> u32 {
        (self.0.get() >> 32) as u32
    }
}

impl From<NonZeroU64> for NodeId {
    fn from(raw: NonZeroU64) -> Self {
        NodeId(raw)
    }
}

impl From<NodeId> for NonZeroU64 {
    fn from(id: NodeId) -> Self {
        id.0
    }
}

/// The type of a [`Value`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueType {
    /// `bool`
    Bool,
    /// `f64`
    F64,
    /// `string`
    String,
    /// `length`
    Length,
    /// `insets`
    Insets,
    /// `strings`
    Strings,
    /// `bytes`
    Bytes,
    /// `node`
    Node,
    /// One of the enums of the spec.
    Enum(EnumId),
}

/// The value of a property or of an event payload.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A `bool`.
    Bool(bool),
    /// An `f64`.
    F64(f64),
    /// A `string`.
    String(String),
    /// A `length`.
    Length(Length),
    /// `insets`.
    Insets(Insets),
    /// `strings`, a list of texts.
    Strings(Strings),
    /// `bytes`, the content of a file.
    Bytes(Bytes),
    /// A `node` of the same application, or none.
    Node(Option<NodeId>),
    /// A value of one of the enums of the spec.
    Enum(EnumValue),
}

impl Value {
    /// The type of this value.
    pub const fn value_type(&self) -> ValueType {
        match self {
            Value::Bool(_) => ValueType::Bool,
            Value::F64(_) => ValueType::F64,
            Value::String(_) => ValueType::String,
            Value::Length(_) => ValueType::Length,
            Value::Insets(_) => ValueType::Insets,
            Value::Strings(_) => ValueType::Strings,
            Value::Bytes(_) => ValueType::Bytes,
            Value::Node(_) => ValueType::Node,
            Value::Enum(value) => ValueType::Enum(value.id()),
        }
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Value::Bool(value)
    }
}

impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Value::F64(value)
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Value::String(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Value::String(value.to_owned())
    }
}

impl From<Length> for Value {
    fn from(value: Length) -> Self {
        Value::Length(value)
    }
}

impl From<Insets> for Value {
    fn from(value: Insets) -> Self {
        Value::Insets(value)
    }
}

impl From<Bytes> for Value {
    fn from(value: Bytes) -> Self {
        Value::Bytes(value)
    }
}

impl From<NodeId> for Value {
    fn from(value: NodeId) -> Self {
        Value::Node(Some(value))
    }
}

impl From<Strings> for Value {
    fn from(value: Strings) -> Self {
        Value::Strings(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The public constructors cannot build these, `check` refuses them anyway.
    #[test]
    fn check_does_not_rely_on_the_constructors() {
        let length = Value::Length(Length::from_spec(-1.0));
        assert!(matches!(
            PropertyId::Width.check(&length),
            Err(InvalidValue::BelowMin {
                property: "width",
                ..
            })
        ));
        let insets = Value::Insets(Insets::from_spec(0.0, f64::INFINITY, 0.0, 0.0));
        assert!(matches!(
            PropertyId::Padding.check(&insets),
            Err(InvalidValue::NotFinite {
                property: "padding",
                ..
            })
        ));
    }
}
