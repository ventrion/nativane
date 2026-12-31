//! The exported functions of a library in Rust: what a wrong use of them does, and a fault of
//! the library. That they do what the header says, the extension for the tests in C shows, which the
//! other languages use.

#![allow(unsafe_code)]

use std::ffi::{CStr, c_char, c_void};
use std::ptr::null_mut;

// So that it is linked.
use nativane_extension_test::{Tone, platform};

type TextFn = extern "C" fn(*mut c_void, *const c_char, usize);

unsafe extern "C" {
    safe fn nativane_extension_test_version() -> u32;
    safe fn nativane_extension_test_last_error() -> *const c_char;
    safe fn nativane_extension_test_stepper_new() -> *mut c_void;
    safe fn nativane_extension_test_stepper_widget(of: *mut c_void) -> *mut c_void;
    safe fn nativane_extension_test_stepper_set_amount(of: *mut c_void, amount: f64) -> i32;
    safe fn nativane_extension_test_stepper_set_tone(of: *mut c_void, tone: i32) -> i32;
    fn nativane_extension_test_stepper_set_unit(
        of: *mut c_void,
        unit: *const c_char,
        len: usize,
    ) -> i32;
    safe fn nativane_extension_test_stepper_on_unit_change(
        of: *mut c_void,
        function: Option<TextFn>,
        user_data: *mut c_void,
    ) -> i32;
    fn nativane_extension_test_stepper_rename(
        of: *mut c_void,
        unit: *const c_char,
        len: usize,
    ) -> i32;
    safe fn nativane_extension_test_stepper_reset(of: *mut c_void) -> i32;
    safe fn nativane_extension_test_stepper_parts(
        of: *mut c_void,
        function: *const c_void,
        user_data: *mut c_void,
    ) -> i32;
    safe fn nativane_extension_test_stepper_free(of: *mut c_void);
}

const INTERNAL: i32 = -1;
const HANDLE: i32 = -6;
const VALUE: i32 = -9;

fn last_error() -> String {
    // SAFETY: it ends with a NUL, and is there until the next error.
    let text = unsafe { CStr::from_ptr(nativane_extension_test_last_error()) };
    text.to_string_lossy().into_owned()
}

fn set_unit(of: *mut c_void, unit: &[u8]) -> i32 {
    // SAFETY: the text is as long as it says.
    unsafe { nativane_extension_test_stepper_set_unit(of, unit.as_ptr().cast(), unit.len()) }
}

fn rename(of: *mut c_void, unit: &str) -> i32 {
    // SAFETY: the text is as long as it says.
    unsafe { nativane_extension_test_stepper_rename(of, unit.as_ptr().cast(), unit.len()) }
}

#[test]
fn an_instance_that_is_not_there_is_an_error() {
    assert_eq!(nativane_extension_test_version(), 1);
    let of = nativane_extension_test_stepper_new();
    assert_eq!(nativane_extension_test_stepper_set_amount(of, 1.0), 0);
    assert_eq!(nativane_extension_test_stepper_widget(of), null_mut());

    let address = of as usize;
    let elsewhere = move || {
        let status = nativane_extension_test_stepper_reset(address as *mut c_void);
        (status, last_error().contains("another thread"))
    };
    let told = std::thread::spawn(elsewhere).join();
    assert!(matches!(told, Ok((HANDLE, true))));

    nativane_extension_test_stepper_free(of);
    let widget = platform::made().pop();
    assert!(widget.is_some_and(|widget| widget.is_freed.get()));
    assert_eq!(nativane_extension_test_stepper_reset(of), HANDLE);
    assert_eq!(nativane_extension_test_stepper_reset(null_mut()), HANDLE);
    nativane_extension_test_stepper_free(of);
    nativane_extension_test_stepper_free(null_mut());
}

#[test]
fn a_value_that_is_not_allowed_is_an_error_and_so_is_a_fault() {
    let of = nativane_extension_test_stepper_new();
    assert_eq!(nativane_extension_test_stepper_set_amount(of, -1.0), VALUE);
    assert_eq!(last_error(), "the amount cannot be -1");
    assert_eq!(set_unit(of, b"\xff"), VALUE);
    assert_eq!(last_error(), "the text is not UTF-8");
    // SAFETY: NULL is allowed.
    let null = |len| unsafe { nativane_extension_test_stepper_set_unit(of, std::ptr::null(), len) };
    assert_eq!((null(1), null(0)), (VALUE, 0));
    assert_eq!(nativane_extension_test_stepper_set_tone(of, 7), VALUE);
    assert_eq!(last_error(), "there is no value with the number 7");
    assert_eq!(
        nativane_extension_test_stepper_set_tone(of, Tone::Strong.code()),
        0
    );
    assert_eq!(
        nativane_extension_test_stepper_parts(of, std::ptr::null(), null_mut()),
        VALUE
    );

    platform::IS_BROKEN.set(true);
    assert_eq!(nativane_extension_test_stepper_reset(of), INTERNAL);
    assert_eq!(last_error(), "a fault of the library");
    platform::IS_BROKEN.set(false);
    assert_eq!(nativane_extension_test_stepper_reset(of), 0);

    platform::IS_MISSING.set(true);
    assert_eq!(nativane_extension_test_stepper_new(), null_mut());
    assert_eq!(last_error(), "the library was not found");
    platform::IS_MISSING.set(false);
    nativane_extension_test_stepper_free(of);
}

extern "C" fn keep(to: *mut c_void, text: *const c_char, len: usize) {
    // SAFETY: the test gives it a `Vec`, and the library a text of this length.
    let (to, text) = unsafe {
        let to = &mut *to.cast::<Vec<u8>>();
        (to, std::slice::from_raw_parts(text.cast::<u8>(), len))
    };
    to.extend_from_slice(text);
}

#[test]
fn null_takes_the_function_of_an_event_away() {
    let of = nativane_extension_test_stepper_new();
    let mut heard = Vec::<u8>::new();
    let data = (&raw mut heard).cast();
    assert_eq!(
        nativane_extension_test_stepper_on_unit_change(of, Some(keep), data),
        0
    );
    assert_eq!(rename(of, "km"), 0);
    assert_eq!(
        nativane_extension_test_stepper_on_unit_change(of, None, null_mut()),
        0
    );
    assert_eq!(rename(of, "m"), 0);
    nativane_extension_test_stepper_free(of);
    assert_eq!(heard, b"km");
}
