//! Lists of texts as values, and what holds for those of a Select.

use nativane_core::{InvalidValue, PropertyId, Strings, Value};

fn list<const N: usize>(texts: [&str; N]) -> Value {
    Strings::from(texts).into()
}

#[test]
fn options_are_different_and_not_empty() {
    let check = |value| PropertyId::Options.check(&value);
    assert_eq!(check(list([])), Ok(()));
    assert_eq!(check(list(["A4", "a4", "A4 "])), Ok(()));
    assert_eq!(
        check(list(["A4", "Letter", "A4"])),
        Err(InvalidValue::EqualTexts {
            property: "options",
            first: 0,
            second: 2,
        })
    );
    assert_eq!(
        check(list(["A4", ""])),
        Err(InvalidValue::EmptyText {
            property: "options",
            index: 1,
        })
    );
}

/// An option is one line, so what counts is what is left without the breaks.
#[test]
fn options_are_compared_without_their_line_breaks() {
    let check = |value| PropertyId::Options.check(&value);
    assert!(matches!(
        check(list(["A4", "A\r\n4"])),
        Err(InvalidValue::EqualTexts { second: 1, .. })
    ));
    assert!(matches!(
        check(list(["\n"])),
        Err(InvalidValue::EmptyText { index: 0, .. })
    ));
}

#[test]
fn a_list_equals_another_with_the_same_texts() {
    let texts: Strings = (0..5000).map(|number| format!("Option {number}")).collect();
    let copy = texts.clone();
    assert!(std::ptr::eq(&texts[0], &copy[0]), "a copy shares the texts");
    let same: Strings = texts.iter().map(String::as_str).collect();
    assert_eq!(texts, same);
    assert_ne!(texts, texts[1..].iter().map(String::as_str).collect());
}
