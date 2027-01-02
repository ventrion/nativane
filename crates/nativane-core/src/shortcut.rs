//! The keys that choose a MenuItem: their text, and who gets them first.

use std::fmt;
use std::str::FromStr;

use crate::WidgetKind;

/// A key of a [`Shortcut`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// A letter from `A` to `Z` or a digit: what the key types, wherever the layout of
    /// the keyboard has it. A digit needs Shift where the layout wants it, as a French
    /// one does. A backend can also have the comma here, for the role `settings`, which
    /// no text stands for.
    Character(char),
    /// `+`, whether or not it needs Shift: also the key with `=` where that needs none.
    Plus,
    /// `-`.
    Minus,
    /// `F1` to `F12`, by its number.
    Function(u8),
    /// The key that deletes; on macOS both keys of that name.
    Delete,
    /// Enter or Return.
    Enter,
    /// The arrow up.
    Up,
    /// The arrow down.
    Down,
    /// The arrow to the left.
    Left,
    /// The arrow to the right.
    Right,
    /// To the start.
    Home,
    /// To the end.
    End,
    /// A page up.
    PageUp,
    /// A page down.
    PageDown,
}

/// The keys that are written with a name.
const NAMED: [(&str, Key); 12] = [
    ("Plus", Key::Plus),
    ("Minus", Key::Minus),
    ("Delete", Key::Delete),
    ("Enter", Key::Enter),
    ("Up", Key::Up),
    ("Down", Key::Down),
    ("Left", Key::Left),
    ("Right", Key::Right),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
];

/// Keys that choose a MenuItem, such as `Ctrl+Shift+S`. A property of the type
/// `shortcut` holds the text that [`Display`](fmt::Display) writes, or `""`, so a backend
/// that gets a text can parse it, and never sees one that is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    /// Ctrl, or Command on macOS.
    pub ctrl: bool,
    /// Alt, or Option on macOS.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
    /// The key.
    pub key: Key,
}

/// Why a text is no shortcut.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{text:?} is no shortcut: {reason}")]
pub struct InvalidShortcut {
    text: String,
    reason: &'static str,
}

impl InvalidShortcut {
    /// What is wrong, in a few words.
    pub fn reason(&self) -> &'static str {
        self.reason
    }
}

impl Key {
    pub(crate) fn parse(name: &str) -> Option<Key> {
        let mut characters = name.chars();
        if let (Some(only), None) = (characters.next(), characters.next()) {
            let is_key = only.is_ascii_alphanumeric();
            return is_key.then(|| Key::Character(only.to_ascii_uppercase()));
        }
        if let Some(number) = name.strip_prefix(['F', 'f']) {
            // Not "F+1" or "F01", which `parse` takes.
            let is_plain = number.bytes().all(|b| b.is_ascii_digit()) && !number.starts_with('0');
            let number = number.parse().ok().filter(|_| is_plain);
            return number.filter(|n| (1..=12).contains(n)).map(Key::Function);
        }
        let mut named = NAMED.iter();
        named
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, key)| *key)
    }
}

impl Shortcut {
    /// Why nobody can have it, if so.
    fn refusal(self) -> Option<&'static str> {
        let Shortcut {
            ctrl,
            alt,
            shift,
            key,
        } = self;
        match key {
            Key::Character(_) | Key::Plus | Key::Minus if !ctrl => {
                Some("a letter, a digit, Plus and Minus need Ctrl")
            }
            Key::Plus | Key::Minus if shift => {
                Some("Plus and Minus go without Shift, which only some keyboards need for them")
            }
            Key::Character('A' | 'Z') if !alt => Some("text fields have these keys"),
            Key::Character('C' | 'V' | 'X' | 'Y') if !alt && !shift => {
                Some("text fields have these keys")
            }
            Key::Character('Q') if !alt && !shift => Some("the role \"quit\" has these keys"),
            Key::Function(10) if !ctrl && !alt => Some("this key opens a menu"),
            Key::Function(4) if alt && !ctrl && !shift => Some("these keys close a window"),
            Key::Character(_) | Key::Plus | Key::Minus | Key::Function(_) | Key::Delete => None,
            _ if !ctrl && !alt => Some("this key needs Ctrl or Alt"),
            _ => None,
        }
    }
}

impl FromStr for Shortcut {
    type Err = InvalidShortcut;

    fn from_str(text: &str) -> Result<Shortcut, InvalidShortcut> {
        let refuse = |reason| {
            let text = text.to_owned();
            Err(InvalidShortcut { text, reason })
        };
        if text.ends_with("++") {
            return refuse("the key with + is called Plus");
        }
        let (modifiers, key) = match text.rsplit_once('+') {
            // The comma itself has no name, only a reason.
            Some((modifiers, ",")) if modifiers.eq_ignore_ascii_case("ctrl") => {
                return refuse("the role \"settings\" has these keys");
            }
            Some((_, "-")) => return refuse("the key with - is called Minus"),
            Some((modifiers, key)) => (modifiers.split('+').collect(), key),
            None => (Vec::new(), text),
        };
        let mut held = [("Ctrl", false), ("Alt", false), ("Shift", false)];
        for modifier in modifiers {
            let mut known = held.iter_mut();
            match known.find(|(name, _)| name.eq_ignore_ascii_case(modifier)) {
                Some((_, true)) => return refuse("a modifier is there twice"),
                Some((_, is_held)) => *is_held = true,
                None => return refuse("the modifiers are Ctrl, Alt and Shift"),
            }
        }
        let Some(key) = Key::parse(key) else {
            return refuse(
                "it ends with a letter, a digit, Plus, Minus, F1 to F12, Delete, Enter, Up, \
                 Down, Left, Right, Home, End, PageUp or PageDown",
            );
        };
        let [ctrl, alt, shift] = held.map(|(_, is_held)| is_held);
        let shortcut = Shortcut {
            ctrl,
            alt,
            shift,
            key,
        };
        shortcut.refusal().map_or(Ok(shortcut), refuse)
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let held = [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ];
        for (_, name) in held.into_iter().filter(|(is_held, _)| *is_held) {
            f.write_str(name)?;
        }
        match self.key {
            Key::Character(character) => write!(f, "{character}"),
            Key::Function(number) => write!(f, "F{number}"),
            named => {
                let mut names = NAMED.iter().filter(|(_, key)| *key == named);
                f.write_str(names.next().map_or("", |(name, _)| name))
            }
        }
    }
}

impl WidgetKind {
    /// Whether a control of this kind keeps these keys for itself while it has the focus,
    /// so that no item of a menu is chosen with them. The widget in a NativeHost gets every
    /// other key first, too, where the platform allows it.
    pub fn keeps(self, shortcut: &Shortcut) -> bool {
        let key = shortcut.key;
        if matches!(
            key,
            Key::Character(_) | Key::Plus | Key::Minus | Key::Function(_)
        ) {
            return false;
        }
        let is_page = matches!(key, Key::PageUp | Key::PageDown);
        match self {
            WidgetKind::TextInput => !is_page && key != Key::Enter,
            WidgetKind::TextArea => key != Key::Enter,
            // They open its list on Windows.
            WidgetKind::Select if shortcut.alt => matches!(key, Key::Up | Key::Down),
            WidgetKind::Table
            | WidgetKind::List
            | WidgetKind::ScrollView
            | WidgetKind::Slider
            | WidgetKind::Select => !shortcut.alt && !matches!(key, Key::Enter | Key::Delete),
            // They choose among its options, or its pages.
            WidgetKind::RadioGroup | WidgetKind::Tabs => {
                !shortcut.alt && matches!(key, Key::Up | Key::Down | Key::Left | Key::Right)
            }
            WidgetKind::NativeHost => true,
            // They take no focus, or have a use only for Enter and Space.
            WidgetKind::Window
            | WidgetKind::Dialog
            | WidgetKind::Message
            | WidgetKind::OpenDialog
            | WidgetKind::SaveDialog
            | WidgetKind::Column
            | WidgetKind::Row
            | WidgetKind::Grid
            | WidgetKind::Tab
            | WidgetKind::Label
            | WidgetKind::Button
            | WidgetKind::Checkbox
            | WidgetKind::Toggle
            | WidgetKind::ProgressBar
            | WidgetKind::Image
            | WidgetKind::TableColumn
            | WidgetKind::Separator
            | WidgetKind::Menu
            | WidgetKind::MenuItem => false,
        }
    }
}
