//! Keys and the pointer for the widget in a NativeHost, as a user has them: section 7 of
//! the architecture document.

use std::cell::Cell;
use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::application::Caller;
use crate::{Action, ActionError, Application, Capability, Key, NodeId, Poster, Rect, WidgetKind};

/// What a user does to the widget in a NativeHost with the pointer or the keys. Nothing of it
/// leaves anything pressed.
#[derive(Clone, PartialEq)]
pub enum HostInput {
    /// Move the pointer here, where it stays.
    Hover(Place),
    /// Press a button of the pointer here and release it.
    Press {
        /// Where.
        place: Place,
        /// Which button.
        button: PointerButton,
        /// The keys that are held meanwhile.
        with: Modifiers,
        /// Whether twice, as a double click.
        is_double: bool,
    },
    /// Press a button at the first place, move to each of the others and release it at the
    /// last.
    Drag {
        /// At least two. Only the first one has to be in the host.
        places: Vec<Place>,
        /// Which button.
        button: PointerButton,
        /// The keys that are held meanwhile.
        with: Modifiers,
    },
    /// Turn the wheel here.
    Wheel {
        /// Where.
        place: Place,
        /// How far, as on a mouse: above 0 down, below 0 up.
        notches: i32,
    },
    /// Press and release one key after the other.
    Keys(Vec<KeyPress>),
    /// Type a text. A line break is the Enter key, and a tab the Tab key.
    Text(String),
}

impl fmt::Debug for HostInput {
    /// Without what is typed, which may be a secret.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            HostInput::Hover(place) => return f.debug_tuple("Hover").field(place).finish(),
            HostInput::Press { .. } => "Press",
            HostInput::Drag { places, .. } => {
                return f.debug_tuple("Drag").field(places).finish();
            }
            HostInput::Wheel { .. } => "Wheel",
            HostInput::Keys(_) => "Keys",
            HostInput::Text(_) => "Text",
        };
        f.debug_struct(name).finish_non_exhaustive()
    }
}

/// A place in the widget of a NativeHost.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// In logical pixels from the top left corner of the host.
    At {
        /// To the right.
        x: f64,
        /// Down.
        y: f64,
    },
    /// The middle of the [`Part`](crate::Part) with this name.
    Part(String),
}

impl Place {
    /// `x,y`, and any other text is the name of a part.
    pub fn parse(text: &str) -> Place {
        let number = |text: &str| {
            let text = text.trim();
            let is_plain = text
                .bytes()
                .all(|b| b.is_ascii_digit() || b"+-.".contains(&b));
            text.parse::<f64>()
                .ok()
                .filter(|n| is_plain && n.abs() <= FURTHEST)
        };
        let numbers = text.split_once(',').map(|(x, y)| (number(x), number(y)));
        match numbers {
            Some((Some(x), Some(y))) => Place::At { x, y },
            _ => Place::Part(text.to_owned()),
        }
    }
}

/// How far a place may be from the corner. The X server has 16 bits for a coordinate.
const FURTHEST: f64 = 32_767.0;

/// A button of the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerButton {
    /// The left one for most people.
    #[default]
    Primary,
    /// The one that opens a context menu.
    Secondary,
}

/// Keys that are held while something else is pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Command on macOS, and Control everywhere else.
    pub ctrl: bool,
    /// Option on macOS.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
}

impl FromStr for Modifiers {
    type Err = InvalidKey;

    /// `Shift`, `Ctrl` and `Alt`, joined with `+`.
    fn from_str(text: &str) -> Result<Modifiers, InvalidKey> {
        let mut held = Modifiers::default();
        for name in text.split('+') {
            let known = [
                ("ctrl", &mut held.ctrl),
                ("alt", &mut held.alt),
                ("shift", &mut held.shift),
            ];
            let mut known = known.into_iter();
            match known.find(|(known, _)| known.eq_ignore_ascii_case(name)) {
                Some((_, is_held)) if !*is_held => *is_held = true,
                _ => {
                    let reason = "the modifiers are Ctrl, Alt and Shift, each once";
                    return Err(InvalidKey::new(text, reason));
                }
            }
        }
        Ok(held)
    }
}

/// A key that is pressed in a NativeHost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKey {
    /// One that a [`Shortcut`](crate::Shortcut) can have too; never a
    /// [`Character`](Key::Character), [`Plus`](Key::Plus) or [`Minus`](Key::Minus).
    Named(Key),
    /// Tab.
    Tab,
    /// Escape.
    Escape,
    /// Backspace.
    Backspace,
    /// The key that types this character, with Shift if the keyboard has it there. With a
    /// modifier, a letter is a small one.
    Character(char),
}

/// A key with the modifiers that are held with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    /// The keys that are held.
    pub with: Modifiers,
    /// The key itself.
    pub key: HostKey,
}

/// What is no key.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{text:?} is no key: {reason}")]
pub struct InvalidKey {
    text: String,
    reason: &'static str,
}

impl InvalidKey {
    fn new(text: &str, reason: &'static str) -> InvalidKey {
        let text = text.to_owned();
        InvalidKey { text, reason }
    }
}

impl FromStr for KeyPress {
    type Err = InvalidKey;

    /// As a shortcut is written, such as `Ctrl+Shift+End`, and also `Tab`, `Escape`, `Space`,
    /// `Backspace` and any single character.
    fn from_str(text: &str) -> Result<KeyPress, InvalidKey> {
        let (with, name) = match text.strip_suffix('+') {
            // The character +, alone or after modifiers.
            Some("") => (None, "+"),
            Some(before) => (Some(before.strip_suffix('+').unwrap_or("")), "+"),
            None => match text.rsplit_once('+') {
                Some((with, name)) => (Some(with), name),
                None => (None, text),
            },
        };
        let mut with = with.map(Modifiers::from_str).transpose().map_err(|_| {
            let reason = "the modifiers are Ctrl, Alt and Shift, each once";
            InvalidKey::new(text, reason)
        })?;
        let mut characters = name.chars();
        let key = match (characters.next(), characters.next()) {
            (Some(only), None) if !only.is_control() => HostKey::Character(only),
            _ => match Key::parse(name) {
                Some(Key::Plus) => HostKey::Character('+'),
                Some(Key::Minus) => HostKey::Character('-'),
                Some(key) => HostKey::Named(key),
                None => {
                    let others = [
                        ("Tab", HostKey::Tab),
                        ("Escape", HostKey::Escape),
                        ("Space", HostKey::Character(' ')),
                        ("Backspace", HostKey::Backspace),
                    ];
                    let mut others = others.into_iter();
                    let other = others.find(|(known, _)| known.eq_ignore_ascii_case(name));
                    let reason = "there are single characters, Tab, Escape, Space, Backspace, \
                                  Enter, Delete, Up, Down, Left, Right, Home, End, PageUp, \
                                  PageDown, Plus, Minus and F1 to F12, each also after Ctrl+, \
                                  Alt+ and Shift+";
                    other.ok_or_else(|| InvalidKey::new(text, reason))?.1
                }
            },
        };
        let key = match key {
            HostKey::Character(character) if with.is_some() => {
                HostKey::Character(character.to_ascii_lowercase())
            }
            key => key,
        };
        let with = with.take().unwrap_or_default();
        Ok(KeyPress { with, key })
    }
}

impl KeyPress {
    /// Whether it copies, cuts or pastes in the text controls of a platform.
    fn is_for_clipboard(self) -> bool {
        match self.key {
            HostKey::Character('c' | 'v' | 'x') => self.with.ctrl,
            HostKey::Named(Key::Delete) => self.with.shift,
            _ => false,
        }
    }

    /// Whether it is Ctrl with a letter of another script. GTK and others look for the
    /// shortcut of such a key in the other layouts of the keyboard, where it may copy.
    fn is_shortcut_of_another_layout(self) -> bool {
        match self.key {
            HostKey::Character(letter) => {
                self.with.ctrl && letter.is_alphabetic() && !letter.is_ascii()
            }
            _ => false,
        }
    }

    /// The key that types a character of a text.
    fn typing(character: char) -> KeyPress {
        let key = match character {
            '\n' => HostKey::Named(Key::Enter),
            '\t' => HostKey::Tab,
            other => HostKey::Character(other),
        };
        let with = Modifiers::default();
        KeyPress { with, key }
    }
}

/// One thing that the user does, for the backend, see
/// [`Backend::input`](crate::Backend::input).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputStep {
    /// The pointer goes here, in logical pixels from the top left corner of the host. Outside
    /// of it only while a button is pressed.
    Move {
        /// To the right.
        x: f64,
        /// Down.
        y: f64,
    },
    /// This button goes down where the pointer is.
    Down(PointerButton),
    /// It goes up. Every `Down` has an `Up` after it.
    Up(PointerButton),
    /// The wheel turns by these notches, not 0, down if they are above 0.
    Wheel(i32),
    /// The key goes down and up.
    Key(KeyPress),
}

/// Input for the widget in a NativeHost that a backend is to make, see
/// [`Backend::input`](crate::Backend::input). One that is dropped without an answer has
/// failed.
pub struct InputRequest {
    steps: Vec<InputStep>,
    with: Modifiers,
    got: Cell<Got>,
    answer: Answered,
    poster: Poster,
}

/// What the widget has got so far.
#[derive(Clone, Copy, Debug, Default)]
struct Got {
    /// Anything at all.
    is_begun: bool,
    moves: u32,
    downs: u32,
    /// Keys, or notches of the wheel.
    others: u32,
}

/// How much of the input the widget of a NativeHost had got when the rest was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given {
    /// So many keys, notches, clicks or places of a drag. 0 if it was only the movement to the
    /// place, or a modifier.
    pub done: u32,
    /// Of so many.
    pub of: u32,
    what: &'static str,
}

impl fmt::Display for Given {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Given { done, of, what } = self;
        let plural = match (of, *what) {
            (1, _) => "",
            (_, "notch") => "es",
            _ => "s",
        };
        write!(f, "after {done} of {of} {what}{plural}")?;
        match (done, *what) {
            (0, "click" | "notch" | "place") => f.write_str(", with the pointer at the place"),
            _ => Ok(()),
        }
    }
}

impl InputRequest {
    /// What to do, in this order. Never empty, and either with the pointer or with keys.
    pub fn steps(&self) -> &[InputStep] {
        &self.steps
    }

    /// The keys that are held while the pointer does something.
    pub fn with(&self) -> Modifiers {
        self.with
    }

    /// The widget has got this step, or of a wheel one notch. An error that is
    /// [answered](Self::answer) later says how much it has got.
    pub fn given(&self, step: InputStep) {
        let mut got = self.got.get();
        got.is_begun = true;
        match step {
            InputStep::Move { .. } => got.moves += 1,
            InputStep::Down(_) => got.downs += 1,
            InputStep::Up(_) => {}
            InputStep::Wheel(_) | InputStep::Key(_) => got.others += 1,
        }
        self.got.set(got);
    }

    /// The widget has got an event that is no whole step, such as of a modifier.
    pub fn begun(&self) {
        let is_begun = true;
        self.got.set(Got {
            is_begun,
            ..self.got.get()
        });
    }

    /// Whether the application still has to run a turn, such as for what the last step has
    /// changed. Whoever waits for the answer runs turns as well, and those do not count.
    pub fn is_turn_wanted(&self) -> bool {
        self.poster.0.is_turn_wanted()
    }

    /// What to [answer](Self::answer) with when the focus is not in the host.
    pub fn focus_is_elsewhere(&self) -> ActionError {
        let reason = match self.got.get().is_begun {
            false => {
                "the focus is not in the NativeHost; the action \"focus\" gives it, or a \
                 \"press\" if the widget takes it then"
            }
            true => "the focus has left the NativeHost, and the other keys were not sent",
        };
        ActionError::Failed(reason.into())
    }

    /// The widget has got it, or not all of it, and nothing is pressed any more.
    pub fn answer(self, result: Result<(), ActionError>) {
        self.conclude(result);
    }

    fn conclude(&self, result: Result<(), ActionError>) {
        let result = result.map_err(|error| match self.so_far() {
            Some(given) => ActionError::Partly {
                given,
                error: Box::new(error),
            },
            None => error,
        });
        lock(&self.answer).get_or_insert(result);
    }

    fn so_far(&self) -> Option<Given> {
        let got = self.got.get();
        let count = |is_it: fn(&InputStep) -> bool| {
            let count = self.steps.iter().filter(|step| is_it(step)).count();
            u32::try_from(count).unwrap_or(u32::MAX)
        };
        let moves = count(|step| matches!(step, InputStep::Move { .. }));
        let downs = count(|step| matches!(step, InputStep::Down(_)));
        let (done, of, what) = match self.steps.last()? {
            InputStep::Key(_) => (got.others, count(|_| true), "key"),
            InputStep::Wheel(notches) => (got.others, notches.unsigned_abs(), "notch"),
            _ if moves > 1 => (got.moves.min(got.downs * moves), moves, "place"),
            _ => (got.downs, downs, "click"),
        };
        got.is_begun.then_some(Given { done, of, what })
    }
}

/// The keys for copy, cut and paste, which the widget does not get.
pub fn clipboard_refused() -> ActionError {
    let reason = "the keys for copy, cut and paste would read or replace what the person at the \
                  computer has in the clipboard";
    ActionError::NotPossible(reason.into())
}

impl Drop for InputRequest {
    fn drop(&mut self) {
        let given_up = "the application has not given the input to the widget";
        self.conclude(Err(ActionError::Failed(given_up.into())));
        // For the turn, which everybody waits for. Fails if the application has ended.
        let _ = self.poster.post(|_| {});
    }
}

impl fmt::Debug for InputRequest {
    /// Without the text, which may be a secret.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InputRequest").finish_non_exhaustive()
    }
}

type Answered = Arc<Mutex<Option<Result<(), ActionError>>>>;

fn lock(answer: &Answered) -> MutexGuard<'_, Option<Result<(), ActionError>>> {
    answer.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Input that is on its way to the widget in a NativeHost.
#[derive(Clone, Debug)]
pub struct Inputting(Answered);

impl Inputting {
    /// What has come of it. `None` while it is on its way; a turn follows when it is over.
    pub fn result(&self) -> Option<Result<(), ActionError>> {
        lock(&self.0).clone()
    }
}

impl Application {
    /// Has the platform give the widget in a NativeHost what a user would do to it, with the
    /// pointer or with keys. Nothing of it is a handler that is called: the widget gets
    /// events of its platform, in several turns of the loop.
    ///
    /// Refused like [`perform`](Self::perform), and also for what cannot be done: see section
    /// 7 of the architecture document. A host that is out of view is scrolled to first.
    pub fn input(&self, host: NodeId, input: &HostInput) -> Result<Inputting, ActionError> {
        // Of `Focus`, as that is for a widget that the user can reach, too.
        self.check_reach(host, &Action::Focus)?;
        if self.kind(host) != Ok(WidgetKind::NativeHost) {
            return Err(ActionError::Unsupported);
        }
        let inner = &self.inner;
        let content = inner.with_backend(Caller::User, |backend| backend.content_type(host));
        if content.ok_or(ActionError::NotReady)?.is_none() {
            let reason = "nothing is in the NativeHost";
            return Err(ActionError::NotPossible(reason.into()));
        }
        let (steps, with) = self.steps_of(host, input)?;
        // Nothing moves for a backend that only says that it cannot.
        let is_possible = inner.info.capabilities.contains(&Capability::HostInput);
        if is_possible && self.is_out_of_view(host) != Ok(false) {
            self.scroll_to(host);
        }
        let answer = Answered::default();
        let request = InputRequest {
            steps,
            with,
            got: Cell::default(),
            answer: Arc::clone(&answer),
            poster: self.poster(),
        };
        inner
            .with_backend(Caller::User, |backend| backend.input(host, request))
            .ok_or(ActionError::NotReady)?;
        match lock(&answer).clone() {
            Some(Err(error)) => Err(error),
            _ => Ok(Inputting(Arc::clone(&answer))),
        }
    }

    fn steps_of(
        &self,
        host: NodeId,
        input: &HostInput,
    ) -> Result<(Vec<InputStep>, Modifiers), ActionError> {
        let none = Modifiers::default();
        Ok(match input {
            HostInput::Hover(place) => (vec![self.step_to(host, place, true)?], none),
            HostInput::Press {
                place,
                button,
                with,
                is_double,
            } => {
                let mut steps = vec![self.step_to(host, place, true)?];
                for _ in 0..if *is_double { 2 } else { 1 } {
                    steps.extend([InputStep::Down(*button), InputStep::Up(*button)]);
                }
                (steps, *with)
            }
            HostInput::Drag {
                places,
                button,
                with,
            } => {
                let mut steps = Vec::new();
                for (index, place) in places.iter().enumerate() {
                    steps.push(self.step_to(host, place, index == 0)?);
                    if index == 0 {
                        steps.push(InputStep::Down(*button));
                    }
                }
                if places.len() < 2 {
                    let reason = "a drag needs two places at least";
                    return Err(ActionError::Failed(reason.into()));
                }
                steps.push(InputStep::Up(*button));
                (steps, *with)
            }
            HostInput::Wheel { place, notches } => {
                if *notches == 0 {
                    let reason = "a wheel that does not turn does nothing";
                    return Err(ActionError::Failed(reason.into()));
                }
                let place = self.step_to(host, place, true)?;
                (vec![place, InputStep::Wheel(*notches)], none)
            }
            HostInput::Keys(keys) => (self.key_steps(keys.iter().copied())?, none),
            HostInput::Text(text) => {
                let text = text.replace("\r\n", "\n").replace('\r', "\n");
                (self.key_steps(text.chars().map(KeyPress::typing))?, none)
            }
        })
    }

    fn key_steps(
        &self,
        keys: impl Iterator<Item = KeyPress>,
    ) -> Result<Vec<InputStep>, ActionError> {
        let keys: Vec<KeyPress> = keys.collect();
        if keys.iter().any(|key| key.is_for_clipboard()) {
            return Err(clipboard_refused());
        }
        if keys.iter().any(|key| key.is_shortcut_of_another_layout()) {
            let reason = "Ctrl with a letter of another script may be a key for the clipboard, as \
                          the platform looks for it in the other layouts of the keyboard; give \
                          the Latin letter of the shortcut, such as Ctrl+A";
            return Err(ActionError::NotPossible(reason.into()));
        }
        if keys.is_empty() {
            return Err(ActionError::Failed("there is no key to press".into()));
        }
        Ok(keys.into_iter().map(InputStep::Key).collect())
    }

    /// The step to a place. One that `has_to_be_in` the host is refused outside of it.
    fn step_to(
        &self,
        host: NodeId,
        place: &Place,
        has_to_be_in: bool,
    ) -> Result<InputStep, ActionError> {
        let (x, y) = match place {
            Place::At { x, y } => (*x, *y),
            Place::Part(name) => {
                let Rect {
                    x,
                    y,
                    width,
                    height,
                } = self.part_named(host, name)?.frame;
                (x + width / 2.0, y + height / 2.0)
            }
        };
        let observed = self.observe(host).ok().flatten();
        // One that is not laid out yet is not up to date either.
        let frame = observed.ok_or(ActionError::NotReady)?.frame;
        let is_in = (0.0..frame.width).contains(&x) && (0.0..frame.height).contains(&y);
        if !(x.is_finite() && y.is_finite()) || has_to_be_in && !is_in {
            return Err(ActionError::Failed(format!(
                "the place {x},{y} is outside of the NativeHost, which is {}x{}",
                frame.width, frame.height
            )));
        }
        Ok(InputStep::Move { x, y })
    }
}
