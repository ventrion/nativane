//! Strings that come from the caller.

use std::ffi::{CStr, c_char};

use crate::error::{Failure, Outcome};
use crate::generated::status;

/// A string as section 8 defines it, not looked at so far.
#[derive(Clone, Copy)]
pub(crate) struct Text {
    start: *const c_char,
    len: usize,
}

/// `NVA_STRLEN`: the string ends with a NUL.
const STRLEN: usize = usize::MAX;

impl Text {
    /// # Safety
    ///
    /// Until the exported function returns, `start` is NULL or points to `len`
    /// bytes that nobody changes, or for `NVA_STRLEN` to a string that ends with
    /// a NUL.
    pub unsafe fn new(start: *const c_char, len: usize) -> Text {
        Text { start, len }
    }

    pub fn read(&self) -> Outcome<&str> {
        let refuse = |message: String| Err(Failure::new(status::VALUE, message));
        std::str::from_utf8(self.bytes()?)
            .or_else(|error| refuse(format!("the string is not UTF-8: {error}")))
    }

    /// The same for a text that is never refused: what cannot be read is replaced
    /// or left out.
    pub fn read_anyway(&self) -> String {
        String::from_utf8_lossy(self.bytes().unwrap_or_default()).into_owned()
    }

    fn bytes(&self) -> Outcome<&[u8]> {
        let refuse = |message: &str| Err(Failure::new(status::VALUE, message));
        Ok(match self.len {
            0 => &[],
            _ if self.start.is_null() => return refuse("the string is NULL"),
            // SAFETY: the caller of `new` has promised a string with a NUL.
            STRLEN => unsafe { CStr::from_ptr(self.start) }.to_bytes(),
            // No object is larger, so the caller has passed a wrong length.
            len if len > isize::MAX as usize => return refuse("the string is too long"),
            // SAFETY: the caller of `new` has promised `len` bytes.
            len => unsafe { std::slice::from_raw_parts(self.start.cast(), len) },
        })
    }
}
