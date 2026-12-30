//! Strings that come from the caller, and lists of them that go to it.

use std::ffi::{CStr, c_char, c_void};

use nativane_core::{Bytes, Strings};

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

/// A list of strings for the program, each with a NUL after it. The pointers are
/// valid as long as this.
pub(crate) struct Pointers {
    /// All texts one after the other, as there may be 100,000 of them.
    _bytes: Vec<u8>,
    pub starts: Vec<*const c_char>,
    pub lengths: Vec<usize>,
}

impl Pointers {
    pub fn new(texts: &[String]) -> Pointers {
        let size = texts.iter().map(|text| text.len() + 1).sum();
        let mut bytes = Vec::with_capacity(size);
        let mut offsets = Vec::with_capacity(texts.len());
        for text in texts {
            offsets.push(bytes.len());
            bytes.extend_from_slice(text.as_bytes());
            bytes.push(0);
        }
        // It does not move any more, also not with the struct.
        let start = bytes.as_ptr();
        let starts = offsets
            .iter()
            .map(|offset| start.wrapping_add(*offset).cast());
        Pointers {
            starts: starts.collect(),
            lengths: texts.iter().map(String::len).collect(),
            _bytes: bytes,
        }
    }
}

/// Bytes as section 8 defines them, not looked at so far.
#[derive(Clone, Copy)]
pub(crate) struct Data {
    data: *const c_void,
    size: usize,
}

impl Data {
    /// # Safety
    ///
    /// Until the exported function returns, `data` is NULL or points to `size` bytes.
    pub unsafe fn new(data: *const c_void, size: usize) -> Data {
        Data { data, size }
    }

    /// A copy of them.
    pub fn read(&self) -> Outcome<Bytes> {
        let refuse = |message: &str| Failure::new(status::VALUE, message);
        if self.size == 0 {
            return Ok(Bytes::default());
        }
        if self.data.is_null() {
            return Err(refuse("the data is NULL, but its size is not 0"));
        }
        // No object is larger, so the caller has passed a wrong number.
        if isize::try_from(self.size).is_err() {
            return Err(refuse("the data is too long"));
        }
        // SAFETY: the caller of `new` has promised `size` bytes.
        let bytes = unsafe { std::slice::from_raw_parts(self.data.cast::<u8>(), self.size) };
        Ok(Bytes::from(bytes))
    }
}

/// A list of strings as section 8 defines it, not looked at so far.
#[derive(Clone, Copy)]
pub(crate) struct Texts {
    texts: *const *const c_char,
    lengths: *const usize,
    count: usize,
}

impl Texts {
    /// # Safety
    ///
    /// Until the exported function returns, `texts` is NULL or points to `count`
    /// pointers and `lengths` is NULL or points to `count` numbers, and each pair
    /// of them is as for [`Text::new`], with `NVA_STRLEN` where `lengths` is NULL.
    pub unsafe fn new(texts: *const *const c_char, lengths: *const usize, count: usize) -> Texts {
        Texts {
            texts,
            lengths,
            count,
        }
    }

    pub fn read(&self) -> Outcome<Strings> {
        let refuse = |message: String| Failure::new(status::VALUE, message);
        if self.count == 0 {
            return Ok(Strings::default());
        }
        if self.texts.is_null() {
            return Err(refuse("the list of strings is NULL".into()));
        }
        // No object is larger, so the caller has passed a wrong number.
        if self.count > isize::MAX as usize / size_of::<usize>() {
            return Err(refuse("the list of strings is too long".into()));
        }
        // SAFETY: the caller of `new` has promised `count` pointers.
        let starts = unsafe { std::slice::from_raw_parts(self.texts, self.count) };
        let lengths = (!self.lengths.is_null()).then(|| {
            // SAFETY: the caller of `new` has promised `count` numbers.
            unsafe { std::slice::from_raw_parts(self.lengths, self.count) }
        });
        let texts = starts.iter().enumerate().map(|(index, start)| {
            let len = lengths.map_or(STRLEN, |lengths| lengths[index]);
            // SAFETY: the caller of `new` has promised it for each pair.
            let text = unsafe { Text::new(*start, len) };
            let text = text.read().map(str::to_owned);
            text.map_err(|failure| {
                refuse(format!(
                    "text number {index}, counted from 0: {}",
                    failure.message
                ))
            })
        });
        texts.collect::<Outcome<Vec<_>>>().map(Strings::from)
    }
}
