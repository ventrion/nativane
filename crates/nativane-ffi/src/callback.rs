//! Functions of the program: called on the UI thread, released exactly once.

use std::cell::Cell;
use std::ffi::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

// An exception of C++ may unwind out of these, which would be undefined with
// the ABI "C".
pub(crate) type ReleaseFn = unsafe extern "C-unwind" fn(*mut c_void);
pub(crate) type TaskFn = unsafe extern "C-unwind" fn(*mut c_void);
pub(crate) type ErrorFn = unsafe extern "C-unwind" fn(*mut c_void, i32, i32);
pub(crate) type EventFn = unsafe extern "C-unwind" fn(*mut c_void, u64);
pub(crate) type StringEventFn = unsafe extern "C-unwind" fn(*mut c_void, u64, *const c_char, usize);
pub(crate) type BoolEventFn = unsafe extern "C-unwind" fn(*mut c_void, u64, i32);

thread_local! {
    /// How many callbacks are running on this thread, one inside the other.
    static RUNNING: Cell<usize> = const { Cell::new(0) };
}

/// Whether the program has been called and has not returned yet.
pub(crate) fn is_running() -> bool {
    RUNNING.get() > 0
}

/// A callback with its user data. Dropping it calls the release function.
pub(crate) struct Callback<F> {
    function: Option<F>,
    user_data: *mut c_void,
    release: Option<ReleaseFn>,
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
    ) -> Callback<F> {
        Callback {
            function,
            user_data,
            release,
        }
    }

    pub fn is_null(&self) -> bool {
        self.function.is_none()
    }

    /// Hands the function and its user data to `call`, unless it is NULL.
    pub fn call(&self, call: impl FnOnce(F, *mut c_void)) {
        if let Some(function) = self.function {
            run(|| call(function, self.user_data));
        }
    }
}

impl<F> Drop for Callback<F> {
    fn drop(&mut self) {
        if let Some(release) = self.release {
            // SAFETY: the caller of `new` has promised this, and `drop` runs once.
            run(|| unsafe { release(self.user_data) });
        }
    }
}

/// Runs code of the program.
fn run(call: impl FnOnce()) {
    RUNNING.set(RUNNING.get() + 1);
    // It could otherwise get into the frames of the platform, which it must not
    // unwind. What is thrown here comes from another runtime, so whether it can
    // be caught is not even specified.
    if catch_unwind(AssertUnwindSafe(call)).is_err() {
        crate::error::print(
            "",
            "an exception has left a callback, which ends the process",
        );
        std::process::abort();
    }
    RUNNING.set(RUNNING.get() - 1);
}
