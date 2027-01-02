//! A process that was forked has copies of what GTK, GIO and the X server have made for its
//! parent, and none of their threads. Giving such a copy back can wait for ever for a lock
//! that one of them held, or tell the server to drop what the parent still uses.

use std::mem::ManuallyDrop;
use std::ops::Deref;

/// A value that only the process that has made it drops. A fork forgets it, and the system
/// takes the memory back.
pub(crate) struct Ours<T> {
    value: ManuallyDrop<T>,
    process: u32,
}

impl<T> Ours<T> {
    pub fn new(value: T) -> Self {
        Ours {
            value: ManuallyDrop::new(value),
            process: std::process::id(),
        }
    }

    /// Whether this process has made it.
    pub fn is_own(&self) -> bool {
        self.process == std::process::id()
    }
}

impl<T> Deref for Ours<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> Drop for Ours<T> {
    fn drop(&mut self) {
        if self.is_own() {
            // SAFETY: nothing reaches the value after the `Drop` of what holds it.
            #[allow(unsafe_code)]
            unsafe {
                ManuallyDrop::drop(&mut self.value)
            }
        }
    }
}
