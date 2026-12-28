//! Which texts are shortcuts, and which keys a control keeps.

use nativane_core::{PropertyId, Shortcut, WidgetKind};

fn written(text: &str) -> Result<String, &'static str> {
    let shortcut = text.parse::<Shortcut>();
    shortcut
        .map(|s| s.to_string())
        .map_err(|error| error.reason())
}

#[test]
fn a_shortcut_has_one_form() {
    for (text, form) in [
        ("Ctrl+S", "Ctrl+S"),
        ("shift+CTRL+s", "Ctrl+Shift+S"),
        ("Shift+Alt+Ctrl+9", "Ctrl+Alt+Shift+9"),
        ("Ctrl+Alt+C", "Ctrl+Alt+C"),
        ("Ctrl+Shift+V", "Ctrl+Shift+V"),
        ("f1", "F1"),
        ("Ctrl+F12", "Ctrl+F12"),
        ("Ctrl+F", "Ctrl+F"),
        ("delete", "Delete"),
        ("Shift+Delete", "Shift+Delete"),
        ("alt+pageup", "Alt+PageUp"),
        ("Ctrl+Enter", "Ctrl+Enter"),
        ("ctrl+plus", "Ctrl+Plus"),
        ("Alt+Ctrl+Minus", "Ctrl+Alt+Minus"),
    ] {
        assert_eq!(written(text).as_deref(), Ok(form), "{text}");
        assert_eq!(written(form).as_deref(), Ok(form), "{form}");
    }
}

#[test]
fn what_no_item_can_have_is_refused() {
    for text in [
        "S",
        "Shift+S",
        "Alt+S",
        "5",
        "Enter",
        "Up",
        "Shift+PageDown",
        "Plus",
        "Alt+Minus", // too few modifiers
        "Ctrl+Shift+Plus",
        "Ctrl+Shift+Minus", // it depends on the keyboard whether they need Shift
        "Ctrl+A",
        "ctrl+c",
        "Ctrl+V",
        "Ctrl+X",
        "Ctrl+Y",
        "Ctrl+Z",
        "Shift+Ctrl+Z",
        "Ctrl+Shift+A",
        "Ctrl+Q",
        "Ctrl+,",
        "F10",
        "Shift+F10",
        "Alt+F4", // taken
        "Ctrl+",
        "Ctrl",
        "+",
        "+S",
        "Ctrl++",
        "Ctrl+-",
        "Ctrl+Ctrl+S",
        "Ctrl+S+T",
        "Ctrl + S",
        "Ctrl+S ",
        "Cmd+S",
        "F0",
        "F13",
        "F01",
        "F+1",
        "Ctrl+Ä",
        "Ctrl+Escape",
        "S+Ctrl", // no shortcut
    ] {
        assert!(written(text).is_err(), "{text}");
        assert!(PropertyId::Shortcut.check(&text.into()).is_err(), "{text}");
    }
    assert!(PropertyId::Shortcut.check(&"".into()).is_ok());
    let error = PropertyId::Shortcut.check(&"ctrl+c".into()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "property \"shortcut\" takes shortcuts such as \"Ctrl+S\": text fields have these keys"
    );
    for (text, name) in [
        ("Ctrl++", "Plus"),
        ("ctrl+shift++", "Plus"),
        ("Ctrl+-", "Minus"),
    ] {
        let reason = written(text).unwrap_err();
        assert!(reason.contains(name), "{text}: {reason}");
    }
}

#[test]
fn the_control_with_the_focus_keeps_what_it_needs() {
    let keeps = |kind: WidgetKind, text: &str| kind.keeps(&text.parse().unwrap());
    use WidgetKind::{Button, List, NativeHost, ScrollView, Select, Slider, Table, TextInput};
    for text in ["Delete", "Ctrl+Left", "Alt+Up", "Ctrl+Home"] {
        assert!(keeps(TextInput, text), "{text}");
        assert!(keeps(NativeHost, text), "{text}");
        assert!(!keeps(Button, text), "{text}");
    }
    for text in ["Ctrl+S", "F5", "Ctrl+Enter", "Ctrl+PageUp", "Ctrl+Plus"] {
        assert!(!keeps(TextInput, text), "{text}");
    }
    for kind in [Table, List, ScrollView, Slider] {
        assert!(keeps(kind, "Ctrl+Up") && keeps(kind, "Ctrl+Down"));
        assert!(keeps(kind, "Ctrl+Home") && keeps(kind, "Ctrl+PageDown"));
        assert!(!keeps(kind, "Delete") && !keeps(kind, "Alt+Up") && !keeps(kind, "Ctrl+Enter"));
    }
    // They open its list on Windows.
    assert!(keeps(Select, "Alt+Down") && keeps(Select, "Ctrl+Alt+Up"));
    assert!(keeps(Select, "Ctrl+Home") && !keeps(Select, "Alt+Home") && !keeps(Select, "Alt+Left"));
}
