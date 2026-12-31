//! What a property can be given: a value or a signal.

use nativane_core::{Bytes, Insets, InvalidValue, Length, SignalId, Strings, Value};

use crate::signal::{Signal, State};
use crate::ui::Ui;

/// What the method of a property takes, where `T` is the type of the property:
/// a value, or a signal of such values, which the property then follows.
///
/// | `T` | Values |
/// |---|---|
/// | `String` | `&str`, `String`, `&String` |
/// | `bool` | `bool` |
/// | `f64` | `f64`, `i32`, `u32` |
/// | [`Length`] | [`Length`], or `f64` and `i32` in logical pixels |
/// | [`Insets`] | [`Insets`], or `f64` and `i32` for all four sides |
/// | `Vec<String>` | an array, a slice or a `Vec` of `&str` or `String` |
/// | [`Bytes`] | [`Bytes`], or `Vec<u8>`, `&[u8]` and arrays of `u8`, such as `include_bytes!` gives |
/// | an enum | its values |
///
/// In place of a value stands a [`Signal`] or a [`State`] of one of these
/// types, by value or by reference. The results of [`Insets::new`] and
/// [`Length::px`] need no `?`: an error in them is one of the property.
///
/// ```
/// # fn build(ui: nativane::Ui) {
/// let is_busy = ui.state(false);
/// ui.button()
///     .text("Save")
///     .width(120)
///     .enabled(is_busy.map(|busy| !busy));
/// # }
/// ```
///
/// A property that follows a signal has the signal's value after every turn.
/// Setting it again ends that. If the user edits it, the application takes the
/// new value over in `on_change`; otherwise the edit is undone:
///
/// ```
/// # fn build(ui: nativane::Ui) {
/// let name = ui.state(String::new());
/// ui.text_input().value(name).on_change(move |text| name.set(text));
/// # }
/// ```
#[diagnostic::on_unimplemented(
    message = "a property of the type `{T}` cannot be set to `{Self}`",
    label = "not a value or signal of the type `{T}`",
    note = "a `String` property takes `&str` or `String`, `f64` takes `f64`, `i32` or `u32`, `Length` and `Insets` also a number in pixels, `Vec<String>` an array, a slice or a `Vec` of `&str` or `String`, `Bytes` a `Vec<u8>`, a slice or `include_bytes!`",
    note = "`format!(\"{{value}}\")` makes a text of a value, `state.map(|value| format!(\"{{value}}\"))` a text that follows a state"
)]
pub trait IntoProperty<T> {
    #[doc(hidden)]
    fn into_property(self) -> Property;
}

/// What a value or a signal for a property comes down to.
#[doc(hidden)]
pub struct Property(pub(crate) Source);

impl Property {
    pub fn from_value(value: Result<Value, InvalidValue>) -> Property {
        Property(Source::Value(value))
    }
}

pub(crate) enum Source {
    Value(Result<Value, InvalidValue>),
    Signal(Reader),
}

pub(crate) struct Reader {
    pub ui: Ui,
    /// `None` for a signal that could not be made and never changes.
    pub id: Option<SignalId>,
    /// The current value of the signal. Holds a handle, so that the signal
    /// lives as long as this.
    pub read: Box<dyn FnMut() -> Option<Result<Value, InvalidValue>>>,
}

/// A type whose values a property of type `T` can have. See the table of
/// [`IntoProperty`].
#[diagnostic::on_unimplemented(
    message = "a property of the type `{T}` cannot have the value `{Self}`",
    label = "not a signal of values for the type `{T}`",
    note = "convert the values of the signal, for example with `.map(|value| format!(\"{{value}}\"))` for a text"
)]
pub trait IntoValue<T> {
    #[doc(hidden)]
    fn into_value(self) -> Result<Value, InvalidValue>;
}

/// The other direction, for what an event carries and for a property of an extension.
pub trait FromValue: Sized {
    #[doc(hidden)]
    fn from_value(value: Value) -> Option<Self>;
}

impl FromValue for bool {
    fn from_value(value: Value) -> Option<bool> {
        match value {
            Value::Bool(value) => Some(value),
            _ => None,
        }
    }
}

impl FromValue for f64 {
    fn from_value(value: Value) -> Option<f64> {
        match value {
            Value::F64(value) => Some(value),
            _ => None,
        }
    }
}

impl FromValue for String {
    fn from_value(value: Value) -> Option<String> {
        match value {
            Value::String(value) => Some(value),
            _ => None,
        }
    }
}

/// `Type: From => conversion` for every kind of value. There is no blanket
/// implementation of `IntoProperty` for them, as it would exclude signals.
impl FromValue for Vec<String> {
    fn from_value(value: Value) -> Option<Vec<String>> {
        match value {
            Value::Strings(texts) => Some(texts.to_vec()),
            _ => None,
        }
    }
}

macro_rules! values {
    ($($property:ty: $from:ty => $convert:expr;)*) => { $(
        impl $crate::IntoValue<$property> for $from {
            fn into_value(self) -> Result<$crate::untyped::Value, $crate::InvalidValue> {
                let convert: fn($from) -> Result<$crate::untyped::Value, $crate::InvalidValue> =
                    $convert;
                convert(self)
            }
        }

        impl $crate::IntoProperty<$property> for $from {
            fn into_property(self) -> $crate::property::Property {
                let value = $crate::IntoValue::<$property>::into_value(self);
                $crate::property::Property::from_value(value)
            }
        }
    )* };
}
pub(crate) use values;

/// The same for the enums of the spec, whose list is generated.
macro_rules! enum_values {
    ($($name:ident),*) => {
        $crate::property::values! { $($name: $name => |value| Ok(value.into());)* }
    };
}
pub(crate) use enum_values;

/// Has an enum of an extension be the value of its properties and events. In the core it is
/// its name. `nativane-bindgen` writes this, see [`extension`](crate::extension).
#[macro_export]
macro_rules! extension_enum {
    ($name:ident { $($variant:ident = $text:literal),* }) => {
        impl $crate::IntoValue<$name> for $name {
            fn into_value(self) -> Result<$crate::untyped::Value, $crate::InvalidValue> {
                let text = match self { $($name::$variant => $text),* };
                Ok($crate::untyped::Value::String(text.into()))
            }
        }

        impl $crate::IntoProperty<$name> for $name {
            fn into_property(self) -> $crate::extension::Property {
                $crate::extension::Property::from_value($crate::IntoValue::into_value(self))
            }
        }

        impl $crate::extension::FromValue for $name {
            fn from_value(value: $crate::untyped::Value) -> Option<$name> {
                match <String as $crate::extension::FromValue>::from_value(value)?.as_str() {
                    $($text => Some($name::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

values! {
    String: String => |text| Ok(text.into());
    String: &String => |text| Ok(text.as_str().into());
    String: &str => |text| Ok(text.into());
    String: &&str => |text| Ok((*text).into());
    bool: bool => |value| Ok(value.into());
    f64: f64 => |value| Ok(value.into());
    f64: i32 => |value| Ok(f64::from(value).into());
    f64: u32 => |value| Ok(f64::from(value).into());
    Length: Length => |length| Ok(length.into());
    Length: Result<Length, InvalidValue> => |length| Ok(length?.into());
    Length: f64 => |pixels| Ok(Length::px(pixels)?.into());
    Length: i32 => |pixels| Ok(Length::px(pixels.into())?.into());
    Bytes: Bytes => |bytes| Ok(bytes.into());
    Bytes: &Bytes => |bytes| Ok(bytes.clone().into());
    Insets: Insets => |insets| Ok(insets.into());
    Insets: Result<Insets, InvalidValue> => |insets| Ok(insets?.into());
    Insets: f64 => |all| Ok(Insets::uniform(all)?.into());
    Insets: i32 => |all| Ok(Insets::uniform(all.into())?.into());
}

/// The same for lists of texts, which are of `&str` or `String`.
macro_rules! texts {
    ($([$($size:tt)*] $from:ty;)*) => { $(
        impl<T: AsRef<str>, $($size)*> IntoValue<Vec<String>> for $from {
            fn into_value(self) -> Result<Value, InvalidValue> {
                let texts = self.iter().map(|text| text.as_ref());
                Ok(texts.collect::<Strings>().into())
            }
        }

        impl<T: AsRef<str>, $($size)*> IntoProperty<Vec<String>> for $from {
            fn into_property(self) -> Property {
                Property::from_value(self.into_value())
            }
        }
    )* };
}

texts! {
    [] Vec<T>;
    [] &Vec<T>;
    [] &[T];
    [const N: usize] [T; N];
    [const N: usize] &[T; N];
}

/// The same for the content of a file.
macro_rules! bytes {
    ($([$($size:tt)*] $from:ty;)*) => { $(
        impl<$($size)*> IntoValue<Bytes> for $from {
            fn into_value(self) -> Result<Value, InvalidValue> {
                Ok(Bytes::from(&self[..]).into())
            }
        }

        impl<$($size)*> IntoProperty<Bytes> for $from {
            fn into_property(self) -> Property {
                Property::from_value(self.into_value())
            }
        }
    )* };
}

bytes! {
    [] Vec<u8>;
    [] &Vec<u8>;
    [] &[u8];
    [const N: usize] [u8; N];
    [const N: usize] &[u8; N];
}

impl<T, V: IntoValue<T> + Clone + PartialEq + 'static> IntoProperty<T> for Signal<V> {
    fn into_property(self) -> Property {
        let (ui, id) = (self.ui(), self.signal_id());
        let read = Box::new(move || self.last().map(|value| V::clone(&value).into_value()));
        Property(Source::Signal(Reader { ui, id, read }))
    }
}

impl<T, V: IntoValue<T> + Clone + PartialEq + 'static> IntoProperty<T> for &Signal<V> {
    fn into_property(self) -> Property {
        self.clone().into_property()
    }
}

impl<T, V: IntoValue<T> + Clone + PartialEq + 'static> IntoProperty<T> for State<V> {
    fn into_property(self) -> Property {
        Signal::clone(&self).into_property()
    }
}

impl<T, V: IntoValue<T> + Clone + PartialEq + 'static> IntoProperty<T> for &State<V> {
    fn into_property(self) -> Property {
        Signal::clone(self).into_property()
    }
}
