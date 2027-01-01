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
    safe fn nativane_extension_test_stepper_change_heard(of: *mut c_void) -> i32;
    safe fn nativane_extension_test_stepper_limit_heard(of: *mut c_void) -> i32;
    safe fn nativane_extension_test_stepper_parts(
        of: *mut c_void,
        function: *const c_void,
        user_data: *mut c_void,
    ) -> i32;
    fn nativane_extension_test_stepper_draw(
        of: *mut c_void,
        numbers: *const f64,
        count: usize,
        text: *const c_char,
        len: usize,
    ) -> i32;
    fn nativane_extension_test_stepper_count(of: *mut c_void, shapes: *mut f64) -> i32;
    safe fn nativane_extension_test_stepper_free(of: *mut c_void);
}

const KEPT: i32 = 1;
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

#[test]
fn a_value_for_which_the_widget_keeps_what_it_shows_is_no_error() {
    let of = nativane_extension_test_stepper_new();
    let widget = platform::made().remove(0);
    assert_eq!(nativane_extension_test_stepper_set_amount(of, 1.0), 0);
    widget.lead(8.0);
    assert_eq!(nativane_extension_test_stepper_set_amount(of, 1.0), KEPT);
    assert_eq!(widget.amount.get(), 8.0);
    assert_eq!(last_error(), "");
    assert_eq!(nativane_extension_test_stepper_set_amount(of, -1.0), VALUE);
    assert_eq!(nativane_extension_test_stepper_set_amount(of, 2.0), 0);
    assert_eq!(nativane_extension_test_stepper_set_amount(of, 1.0), 0);
    assert_eq!(widget.amount.get(), 1.0);
    nativane_extension_test_stepper_free(of);
}

#[test]
fn whoever_uses_the_library_says_when_an_event_was_handled() {
    let of = nativane_extension_test_stepper_new();
    let widget = platform::made().remove(0);
    assert_eq!(nativane_extension_test_stepper_change_heard(of), 0);
    assert_eq!(nativane_extension_test_stepper_limit_heard(of), 0);
    assert_eq!(widget.heard.take(), [("change", 0.0), ("limit", 0.0)]);
    nativane_extension_test_stepper_free(of);
    assert_eq!(nativane_extension_test_stepper_change_heard(of), HANDLE);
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

fn draw(of: *mut c_void, numbers: &[f64], text: &[u8]) -> i32 {
    let (count, len) = (numbers.len(), text.len());
    // SAFETY: both are as long as it says.
    unsafe {
        nativane_extension_test_stepper_draw(of, numbers.as_ptr(), count, text.as_ptr().cast(), len)
    }
}

fn count(of: *mut c_void) -> f64 {
    let mut shapes = -1.0;
    // SAFETY: there is a place for the result.
    assert_eq!(
        unsafe { nativane_extension_test_stepper_count(of, &raw mut shapes) },
        0
    );
    shapes
}

#[test]
fn a_drawing_that_is_not_right_is_refused_and_the_one_before_stays() {
    let of = nativane_extension_test_stepper_new();
    assert_eq!(draw(of, &[], b""), 0);
    assert_eq!(count(of), 0.0);
    let sign = [40.0, 2.0, 1.0, 5.0, 6.0, 1.0, 0.0, 0.5];
    assert_eq!(
        draw(of, &[&[1.0], &sign[..]].concat(), "\u{e9}b".as_bytes()),
        0
    );
    assert_eq!(count(of), 2.0);

    let refused = |numbers: &[f64], text: &[u8], why: &str| {
        assert_eq!(draw(of, numbers, text), VALUE, "{why}");
        assert_eq!(last_error(), why);
        assert_eq!(count(of), 2.0);
    };
    let dot = |field: usize, value: f64| {
        let mut dot = [2.0, 0.0, 0.0, 1.0, 255.0, 255.0];
        dot[field] = value;
        dot
    };
    // What is only right as far as it goes, at every place.
    for end in 1..sign.len() {
        assert_eq!(draw(of, &sign[..end], "\u{e9}b".as_bytes()), VALUE, "{end}");
        assert!(
            last_error().contains("the list ends within"),
            "{}",
            last_error()
        );
    }
    refused(
        &[1.0, 2.0, 0.0],
        b"",
        "shape 2 of the drawing (`dot`): the list ends within `at`",
    );
    for code in [0.0, 5.0, 1.5, -1.0, 1e300] {
        assert_eq!(draw(of, &[code], b""), VALUE, "{code}");
    }
    refused(
        &[5.0],
        b"",
        "shape 1 of the drawing: no shape has the code 5",
    );
    refused(
        &[f64::NAN],
        b"",
        "shape 1 of the drawing: `code` has the number NaN",
    );
    refused(
        &dot(3, f64::INFINITY),
        b"",
        "shape 1 of the drawing (`dot`): `size` has the number inf",
    );
    refused(
        &dot(2, f64::NAN),
        b"",
        "shape 1 of the drawing (`dot`): `at` has the number NaN",
    );
    for color in [0.5, 4_294_967_296.0, -0.5, -1e300] {
        let why = "shape 1 of the drawing (`dot`): `color` cannot be ";
        assert_eq!(draw(of, &dot(5, color), b""), VALUE);
        assert!(last_error().starts_with(why), "{}", last_error());
    }
    let panel = |is_round, tone| [3.0, 0.0, 0.0, 1.0, 1.0, is_round, tone];
    refused(
        &panel(2.0, 1.0),
        b"",
        "shape 1 of the drawing (`panel`): `is_round` cannot be 2",
    );
    refused(
        &panel(1.0, 3.0),
        b"",
        "shape 1 of the drawing (`panel`): `tone` cannot be 3",
    );
    // A length that is not that of what comes.
    for lie in [-1.0, 0.5, 2.0, 1e9, 1e300] {
        let mut wrong = sign;
        wrong[2] = lie;
        assert_eq!(draw(of, &wrong, "\u{e9}b".as_bytes()), VALUE, "{lie}");
    }
    let named = |len| [40.0, len, 0.0, 0.0, 0.0, 1.0];
    refused(
        &named(3.0),
        b"ab",
        "shape 1 of the drawing (`sign`): the text has no 3 bytes for `name`",
    );
    // Within a character.
    refused(
        &named(1.0),
        "\u{e9}".as_bytes(),
        "shape 1 of the drawing (`sign`): the text has no 1 bytes for `name`",
    );
    refused(
        &named(1.0),
        b"ab",
        "the text of the drawing has 1 bytes too many",
    );
    refused(&named(1.0), b"\xff", "the text is not UTF-8");
    // SAFETY: the library looks for NULL.
    unsafe {
        let null = std::ptr::null();
        assert_eq!(
            nativane_extension_test_stepper_draw(of, null, 1, null.cast(), 0),
            VALUE
        );
        assert_eq!(nativane_extension_test_stepper_count(of, null_mut()), VALUE);
    }
    assert_eq!(last_error(), "the place for a result is NULL");
    assert_eq!(count(of), 2.0);
    nativane_extension_test_stepper_free(of);
}
