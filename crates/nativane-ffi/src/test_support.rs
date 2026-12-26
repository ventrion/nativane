//! What a test in C needs besides the ABI: to do what a user does, and to see
//! what has arrived. Declared in `tests/c/support.h`.

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char};

use nativane_core::Action;

use crate::error::{Failure, Outcome, export};
use crate::generated::status;
use crate::node::with_node;
use crate::text::Text;

/// Does what a user does, through the control of the platform. The effect is
/// there after the next turn.
///
/// # Safety
///
/// `action` is a string that ends with a NUL.
#[unsafe(no_mangle)]
unsafe extern "C" fn nva_test_perform(node: u64, action: *const c_char) -> i32 {
    // SAFETY: the caller has promised a string.
    let action = unsafe { Text::new(action, usize::MAX) };
    export(c"nva_test_perform", move || {
        let action = match action.read()? {
            "click" => Action::Click,
            "toggle" => Action::Toggle,
            "submit" => Action::Submit,
            "focus" => Action::Focus,
            "close" => Action::Close,
            text => match text.strip_prefix("type ") {
                Some(text) => Action::SetValue(text.into()),
                None => return Err(Failure::new(status::VALUE, format!("no action {text:?}"))),
            },
        };
        with_node(node, |app, node| {
            let result = app.core.perform(node, &action);
            result.map_err(|error| Failure::new(status::STATE, error.to_string()))
        })
    })
}

/// The value of a property as Rust shows it, until the next call on this thread.
///
/// # Safety
///
/// `name` is a string that ends with a NUL.
#[unsafe(no_mangle)]
unsafe extern "C" fn nva_test_property(node: u64, name: *const c_char) -> *const c_char {
    thread_local! {
        static VALUE: RefCell<CString> = RefCell::default();
    }
    // SAFETY: the caller has promised a string.
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy();
    let value: Outcome<String> = with_node(node, |app, node| {
        let properties = app.core.kind(node)?.properties();
        let property = properties.iter().find(|property| property.name() == name);
        Ok(match property {
            Some(property) => format!("{:?}", app.core.property(node, *property)?),
            None => "no such property".to_owned(),
        })
    });
    let value = value.unwrap_or_else(|failure| failure.message);
    VALUE.with_borrow_mut(|last| {
        *last = CString::new(value).unwrap_or_default();
        last.as_ptr()
    })
}
