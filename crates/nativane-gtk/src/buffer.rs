//! The buffer of a TextInput. That of GTK holds at most 65,535 bytes and drops the rest
//! of what the application sets or the user pastes, and with the next letter the
//! application would have lost it too.

// GTK asks for the text with a function of C, see `get_text`.
#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::ffi::c_char;

use gtk4::glib::translate::from_glib_borrow;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{ffi, glib};

glib::wrapper! {
    /// A buffer that holds a text of any length.
    pub struct LongBuffer(ObjectSubclass<LongBufferImpl>) @extends gtk4::EntryBuffer;
}

impl LongBuffer {
    pub(crate) fn new() -> LongBuffer {
        glib::Object::new()
    }
}

pub struct LongBufferImpl {
    /// The text and the NUL that GTK reads it up to.
    text: RefCell<String>,
    /// How many characters the text has, without the NUL.
    length: Cell<u32>,
}

impl Default for LongBufferImpl {
    fn default() -> LongBufferImpl {
        LongBufferImpl {
            text: RefCell::new("\0".into()),
            length: Cell::new(0),
        }
    }
}

#[glib::object_subclass]
impl ObjectSubclass for LongBufferImpl {
    const NAME: &'static str = "NativaneLongBuffer";
    type Type = LongBuffer;
    type ParentType = gtk4::EntryBuffer;

    fn class_init(class: &mut Self::Class) {
        // Not the one of gtk4-rs, which gives a new copy of the text at each call and
        // frees the last, while GtkText still reads it.
        let parent: &mut glib::Class<gtk4::EntryBuffer> = class;
        parent.as_mut().get_text = Some(get_text);
    }
}

/// The text where it is, valid until it changes, as GTK expects it.
///
/// # Safety
///
/// `buffer` is a `LongBuffer`, and `n_bytes` null or valid for a write.
unsafe extern "C" fn get_text(
    buffer: *mut ffi::GtkEntryBuffer,
    n_bytes: *mut usize,
) -> *const c_char {
    // SAFETY: GTK calls this with the object whose class it is in.
    let buffer: glib::translate::Borrowed<gtk4::EntryBuffer> = unsafe { from_glib_borrow(buffer) };
    let Some(buffer) = buffer.downcast_ref::<LongBuffer>() else {
        return c"".as_ptr();
    };
    let text = buffer.imp().text.borrow();
    if !n_bytes.is_null() {
        // SAFETY: not null, and the caller's to write into.
        unsafe { *n_bytes = text.len() - 1 };
    }
    text.as_ptr().cast()
}

/// Where the character at `position` begins, the NUL behind the last one.
fn byte_of(text: &str, position: u32) -> usize {
    let mut places = text.char_indices();
    places
        .nth(position as usize)
        .map_or(text.len() - 1, |(at, _)| at)
}

impl ObjectImpl for LongBufferImpl {}

impl EntryBufferImpl for LongBufferImpl {
    fn length(&self) -> u32 {
        self.length.get()
    }

    fn insert_text(&self, position: u32, chars: &str) -> u32 {
        // A copy, in case it is a part of the text itself.
        let chars = chars.to_owned();
        let position = position.min(self.length.get());
        let count = u32::try_from(chars.chars().count()).unwrap_or(u32::MAX);
        {
            let mut text = self.text.borrow_mut();
            let at = byte_of(&text, position);
            text.insert_str(at, &chars);
        }
        self.length.set(self.length.get().saturating_add(count));
        self.obj().emit_inserted_text(position, &chars, count);
        count
    }

    fn delete_text(&self, position: u32, n_chars: Option<u32>) -> u32 {
        let position = position.min(self.length.get());
        let rest = self.length.get() - position;
        let count = n_chars.map_or(rest, |count| count.min(rest));
        if count > 0 {
            self.obj().emit_deleted_text(position, count);
        }
        count
    }

    /// The class handler of the signal takes the text out, after GtkText has read what
    /// goes, to be able to bring it back. The one of GTK would do that to its own text.
    fn deleted_text(&self, position: u32, n_chars: Option<u32>) {
        {
            let mut text = self.text.borrow_mut();
            let from = byte_of(&text, position);
            let to = n_chars.map_or(text.len() - 1, |count| {
                byte_of(&text, position.saturating_add(count))
            });
            text.replace_range(from..to, "");
            self.length.set(length_of(&text));
        }
        let buffer = self.obj();
        buffer.notify("text");
        buffer.notify("length");
    }
}

/// How many characters a text has before its NUL.
fn length_of(text: &str) -> u32 {
    u32::try_from(text.chars().count() - 1).unwrap_or(u32::MAX)
}
