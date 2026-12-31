//! From an error to a status, the last error, and those who are told of it.

use std::any::Any;
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char};
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};

use nativane_core::{BackendError, InvalidValue, TurnError, UsageError};

use crate::application::{self, App};
use crate::generated::status;
use crate::handle;

/// Why a call has failed.
pub(crate) struct Failure {
    pub status: i32,
    pub message: String,
    /// Whether the handle is 0: the call that gave no handle has left the
    /// message that matters.
    is_consequence: bool,
    /// Whether nobody but the caller learns of it.
    is_for_the_caller: bool,
}

pub(crate) type Outcome<T> = Result<T, Failure>;

impl Failure {
    pub fn new(status: i32, message: impl Into<String>) -> Failure {
        Failure {
            status,
            message: message.into(),
            is_consequence: false,
            is_for_the_caller: false,
        }
    }

    /// Does not tell the application, and does not count as a failed call that
    /// builds its interface.
    pub fn for_the_caller(mut self) -> Failure {
        self.is_for_the_caller = true;
        self
    }

    pub fn zero_handle() -> Failure {
        let mut failure = Failure::new(status::HANDLE, "the handle is 0");
        failure.is_consequence = true;
        failure
    }
}

impl std::fmt::Debug for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.status, self.message)
    }
}

impl From<UsageError> for Failure {
    fn from(error: UsageError) -> Failure {
        let status = match &error {
            UsageError::StaleNode(_) | UsageError::StaleSignal(_) | UsageError::StaleEffect(_) => {
                status::HANDLE
            }
            UsageError::NoSuchProperty { .. }
            | UsageError::NoSuchEvent { .. }
            | UsageError::NotOpened(_)
            | UsageError::InvalidOwner(_)
            | UsageError::NotFocusable(_)
            | UsageError::NoContextMenu(_)
            | UsageError::NotAMenu(_)
            | UsageError::NotAHost(_)
            | UsageError::TakesNoRecords(_)
            | UsageError::NotASource(_)
            | UsageError::SignalOfRow(_) => status::KIND,
            UsageError::InvalidValue(_)
            | UsageError::InvalidContent(_)
            | UsageError::NotEmbeddable(_)
            | UsageError::NoSuchRecord { .. }
            // Of the binding for Rust, which has the records.
            | UsageError::EqualKeys(_)
            | UsageError::EmptyKey
            | UsageError::ReplacedWhileUpdated(_)
            | UsageError::ChangedKey { .. } => status::VALUE,
            UsageError::InvalidParent { .. }
            | UsageError::SecondChild(_)
            | UsageError::Cycle
            | UsageError::TooDeep
            | UsageError::IndexOutOfRange { .. }
            | UsageError::HasParent
            | UsageError::MenuInUse
            | UsageError::AlwaysRoot(_)
            | UsageError::NeverRoot(_)
            | UsageError::NeedsOwner(_)
            | UsageError::OwnerNotOpen(_)
            | UsageError::AlreadyOpen(_)
            | UsageError::Closing(_)
            | UsageError::ListInRow => status::TREE,
            UsageError::MissingCapability(_) => status::CAPABILITY,
            UsageError::TooManyNodes
            | UsageError::TooManySignals
            | UsageError::TooManyEffects
            | UsageError::TooManyRecords(_)
            | UsageError::TooManyRows { .. } => status::LIMIT,
            UsageError::Recomputing
            | UsageError::SourceInRow
            // Of the binding for Rust, which knows what is read.
            | UsageError::UnnamedInput(_)
<<<<<<< HEAD
            | UsageError::UnnamedRecords => status::STATE,
            // Of the binding for Rust; the others have the status of the extension.
            UsageError::Extension(_) => status::PLATFORM,
=======
            | UsageError::UnnamedRecords
            | UsageError::KeptSorted => status::STATE,
>>>>>>> extensions
            UsageError::OtherApplication => status::OTHER_APPLICATION,
            UsageError::ApplicationGone => status::ENDED,
        };
        let message = match error {
            // Numbers that nobody has seen in this form.
            UsageError::StaleNode(_) => "the node was destroyed".to_owned(),
            UsageError::StaleSignal(_) => "the signal was released".to_owned(),
            UsageError::StaleEffect(_) => {
                "the effect was released, or its node destroyed".to_owned()
            }
            UsageError::NotASource(_) => {
                "the signal is computed from others, so the program cannot change it".to_owned()
            }
            UsageError::SignalOfRow(_) => {
                "the signal belongs to a row of a List, which changes and releases it".to_owned()
            }
            error => error.to_string(),
        };
        Failure::new(status, message)
    }
}

impl From<InvalidValue> for Failure {
    fn from(error: InvalidValue) -> Failure {
        UsageError::from(error).into()
    }
}

impl From<BackendError> for Failure {
    fn from(error: BackendError) -> Failure {
        Failure::new(status::PLATFORM, error.to_string())
    }
}

impl From<&TurnError> for Failure {
    fn from(error: &TurnError) -> Failure {
        let status = match error {
            TurnError::Apply(_) => status::PLATFORM,
            _ => status::TURN,
        };
        Failure::new(status, with_causes(error))
    }
}

/// Some errors name what has caused them only as their source.
pub(crate) fn with_causes(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        message = format!("{message}: {cause}");
        source = cause.source();
    }
    message
}

/// What an exported function returns.
pub(crate) trait Returned {
    type Raw;
    fn succeeded(self) -> Self::Raw;
    fn failed(status: i32) -> Self::Raw;
}

/// A status.
impl Returned for () {
    type Raw = i32;
    fn succeeded(self) -> i32 {
        status::OK
    }
    fn failed(status: i32) -> i32 {
        status
    }
}

/// 1, 0 or a status.
impl Returned for bool {
    type Raw = i32;
    fn succeeded(self) -> i32 {
        self.into()
    }
    fn failed(status: i32) -> i32 {
        status
    }
}

/// A handle or 0.
impl Returned for u64 {
    type Raw = u64;
    fn succeeded(self) -> u64 {
        self
    }
    fn failed(_: i32) -> u64 {
        0
    }
}

/// Runs an exported function: every one that can fail goes through here. An
/// error is told to the application that `handle`, the first argument, belongs
/// to. What `body` owns, such as a refused callback, is dropped before that.
pub(crate) fn export<T: Returned>(
    function: &'static CStr,
    handle: u64,
    body: impl FnOnce() -> Outcome<T>,
) -> T::Raw {
    let outcome = catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|panic| {
        let message = format!("panic: {}", panic_message(panic.as_ref()));
        Err(Failure::new(status::INTERNAL, message))
    });
    match outcome {
        Ok(value) => value.succeeded(),
        Err(failure) => {
            let status = failure.status;
            tell_owner(function, handle, failure, true);
            T::failed(status)
        }
    }
}

/// Tells the application that a handle belongs to, unless it has ended by now or
/// belongs to another thread.
pub(crate) fn tell_owner(
    function: &'static CStr,
    handle: u64,
    failure: Failure,
    is_returned: bool,
) {
    let owner = handle::owner(handle).and_then(|number| application::find(number).ok());
    tell(function, owner.as_deref(), failure, is_returned);
}

/// Keeps an error as the last one, and tells the application of it. Without an
/// application it is printed, unless a call returns it.
pub(crate) fn tell(
    function: &'static CStr,
    app: Option<&App>,
    failure: Failure,
    is_returned: bool,
) {
    let Failure {
        status,
        message,
        is_consequence,
        is_for_the_caller,
    } = failure;
    if is_consequence && last_status() != status::OK {
        return;
    }
    let error = LastError::new(status, function, &message);
    let Some(app) = app.filter(|_| !is_consequence && !is_for_the_caller) else {
        set(error);
        if !is_returned {
            print(function.to_str().unwrap_or_default(), &message);
        }
        return;
    };
    set(error.clone());
    app.tell(function, status, &message, is_returned);
    // The handler may have made wrong calls of its own. The text stays where it
    // is if not, as the handler may have passed it on.
    let is_same = LAST.try_with(|last| *last.borrow() == error);
    if is_same == Ok(false) {
        set(error);
    }
}

fn panic_message(panic: &(dyn Any + Send)) -> &str {
    let text = panic.downcast_ref::<&str>().copied();
    let text = text.or_else(|| panic.downcast_ref::<String>().map(String::as_str));
    text.unwrap_or("no message")
}

/// Tells the developer. Not with `eprintln!`, which panics if stderr is broken.
pub(crate) fn print(function: &str, message: &str) {
    let separator = if function.is_empty() { "" } else { ": " };
    let _ = writeln!(
        std::io::stderr(),
        "nativane: {function}{separator}{message}"
    );
}

#[derive(Clone, PartialEq)]
struct LastError {
    status: i32,
    function: &'static CStr,
    message: CString,
}

impl LastError {
    fn new(status: i32, function: &'static CStr, message: &str) -> LastError {
        // A message may quote what the program has passed.
        let message = message.replace('\0', "\u{fffd}");
        LastError {
            status,
            function,
            message: CString::new(message).unwrap_or_default(),
        }
    }
}

thread_local! {
    static LAST: RefCell<LastError> = RefCell::new(LastError::new(status::OK, c"", ""));
}

fn set(error: LastError) {
    // Fails while the thread ends, when nobody can ask for it any more.
    let _ = LAST.try_with(|last| last.replace(error));
}

/// The status of the last error on this thread.
pub(crate) fn last_status() -> i32 {
    LAST.try_with(|last| last.borrow().status)
        .unwrap_or(status::OK)
}

/// Its message, until the next one on this thread.
pub(crate) fn last_message() -> *const c_char {
    LAST.try_with(|last| last.borrow().message.as_ptr())
        .unwrap_or(c"".as_ptr())
}

/// The function that has failed.
pub(crate) fn last_function() -> *const c_char {
    LAST.try_with(|last| last.borrow().function.as_ptr())
        .unwrap_or(c"".as_ptr())
}
