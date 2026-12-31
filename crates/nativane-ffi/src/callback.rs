//! Functions of the program: called on the UI thread, released exactly once.

use std::cell::Cell;
use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::error::{self, Failure, Outcome};
use crate::application::App;
use crate::generated::status;
use crate::handle;

// An exception of C++ may unwind out of these, which would be undefined with
// the ABI "C".
pub(crate) type ReleaseFn = unsafe extern "C-unwind" fn(*mut c_void);
pub(crate) type TaskFn = unsafe extern "C-unwind" fn(*mut c_void);
pub(crate) type ErrorFn = unsafe extern "C-unwind" fn(*mut c_void, i32, i32);
pub(crate) type RecomputeFn = unsafe extern "C-unwind" fn(*mut c_void) -> i32;
pub(crate) type ValueFn = unsafe extern "C-unwind" fn(*mut c_void, u64);
pub(crate) type TextFn = unsafe extern "C-unwind" fn(*mut c_void, *const c_char, usize);
pub(crate) type EventFn = unsafe extern "C-unwind" fn(*mut c_void, u64);
pub(crate) type StringEventFn = unsafe extern "C-unwind" fn(*mut c_void, u64, *const c_char, usize);
pub(crate) type BoolEventFn = unsafe extern "C-unwind" fn(*mut c_void, u64, i32);
pub(crate) type F64EventFn = unsafe extern "C-unwind" fn(*mut c_void, u64, f64);
pub(crate) type StringsEventFn =
    unsafe extern "C-unwind" fn(*mut c_void, u64, *const *const c_char, *const usize, usize);
pub(crate) type CellsFn = unsafe extern "C-unwind" fn(*mut c_void, usize, usize, usize, u64);
pub(crate) type KeysFn = unsafe extern "C-unwind" fn(*mut c_void, usize, usize, u64);
pub(crate) type PartsFn = unsafe extern "C-unwind" fn(*mut c_void, u64);
pub(crate) type FindFn =
    unsafe extern "C-unwind" fn(*mut c_void, *const *const c_char, *const usize, usize, *mut i64);

pub(crate) type ListRowFn = unsafe extern "C-unwind" fn(*mut c_void, usize, u64, u64);

/// The functions for the records of a Table, which share their user data.
#[derive(Clone, Copy)]
pub(crate) struct RecordFns {
    pub cells: Option<CellsFn>,
    pub keys: Option<KeysFn>,
    pub find: Option<FindFn>,
}

/// The same for a List.
#[derive(Clone, Copy)]
pub(crate) struct RowFns {
    pub row: Option<ListRowFn>,
    pub keys: Option<KeysFn>,
    pub find: Option<FindFn>,
}

thread_local! {
    /// How many callbacks are running on this thread, one inside the other.
    static RUNNING: Cell<usize> = const { Cell::new(0) };
    /// What the innermost of them has said with `nva_callback_fail`.
    static FAILED: Cell<Option<String>> = const { Cell::new(None) };
}

/// Marks the callback that is running as failed, unless it is already.
pub(crate) fn fail(message: String) {
    // Not there while the thread ends, when nobody can be told any more.
    let _ = FAILED.try_with(|failed| failed.set(Some(failed.take().unwrap_or(message))));
}

/// Replaces what `fail` has left, and returns it.
fn exchange_failure(new: Option<String>) -> Option<String> {
    FAILED.try_with(|failed| failed.replace(new)).ok().flatten()
}

/// Whether the program has been called and has not returned yet.
pub(crate) fn is_running() -> bool {
    RUNNING.get() > 0
}

/// The call that a callback came with, to name in its errors.
#[derive(Clone, Copy)]
pub(crate) struct Origin {
    pub function: &'static CStr,
    /// The first argument, which belongs to the application that is told.
    pub handle: u64,
}

/// A callback with its user data. Dropping it calls the release function.
pub(crate) struct Callback<F> {
    function: Option<F>,
    user_data: *mut c_void,
    release: Option<ReleaseFn>,
    origin: Origin,
}

// SAFETY: a program that passes a callback to `nva_app_post` promises that its
// user data may be used and released on the UI thread. No other callback leaves
// the thread that it was made on.
unsafe impl Send for Callback<TaskFn> {}

impl<F: Copy> Callback<F> {
    /// # Safety
    ///
    /// `function` may be called with `user_data`, and other arguments as the
    /// header says, until `release` is called with it, which happens once.
    pub unsafe fn new(
        function: Option<F>,
        user_data: *mut c_void,
        release: Option<ReleaseFn>,
        origin: Origin,
    ) -> Callback<F> {
        Callback {
            function,
            user_data,
            release,
            origin,
        }
    }

    pub fn function(&self) -> Option<F> {
        self.function
    }

    pub fn is_null(&self) -> bool {
        self.function.is_none()
    }

    /// Refuses one that is NULL, called `name` in the header.
    pub fn check(&self, name: &str) -> Outcome<()> {
        match self.function {
            Some(_) => Ok(()),
            None => Err(Failure::new(status::VALUE, format!("`{name}` is NULL"))),
        }
    }

    /// Hands the function and its user data to `call`, unless it is NULL. Tells
    /// the application if it has failed.
    pub fn call(&self, call: impl FnOnce(F, *mut c_void)) {
        if let Some(Err(failure)) = self.ask(call) {
            self.tell(failure);
        }
    }

    /// The same for a function that computes something. A failure is the caller's
    /// to tell. `None` if the function is NULL.
    pub fn ask<T>(&self, call: impl FnOnce(F, *mut c_void) -> T) -> Option<Outcome<T>> {
        let function = self.function?;
        Some(run(self.origin, || call(function, self.user_data)))
    }

    /// Tells the application that the function has failed. No call returns it.
    pub fn tell(&self, failure: Failure) {
        self.origin.tell(failure);
    }
}

impl Origin {
    fn tell(self, failure: Failure) {
        error::tell_owner(self.function, self.handle, failure, false);
    }
}

impl<F> Drop for Callback<F> {
    fn drop(&mut self) {
        if let Some(release) = self.release {
            // SAFETY: the caller of `new` has promised this, and `drop` runs once.
            let result = run(self.origin, || unsafe { release(self.user_data) });
            if let Err(failure) = result {
                self.origin.tell(failure);
            }
        }
    }
}

/// Runs code of the program. An error if it says that it has failed.
fn run<T>(origin: Origin, call: impl FnOnce() -> T) -> Outcome<T> {
    let application = handle::owner(origin.handle);
    if let Some(number) = application {
        App::count_callback(number, 1);
    }
    RUNNING.set(RUNNING.get() + 1);
    let outer = exchange_failure(None);
    // It could otherwise get into the frames of the platform, which it must not
    // unwind. What is thrown here comes from another runtime, so whether it can
    // be caught is not even specified.
    let Ok(result) = catch_unwind(AssertUnwindSafe(call)) else {
        error::print(
            "",
            "an exception has left a callback, which ends the process",
        );
        std::process::abort();
    };
    RUNNING.set(RUNNING.get() - 1);
    if let Some(number) = application {
        App::count_callback(number, -1);
    }
    match exchange_failure(outer) {
        Some(message) => Err(Failure::new(status::CALLBACK, message)),
        None => Ok(result),
    }
}
