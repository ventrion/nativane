//! The description of an extension, through the public interface.

#![allow(clippy::unwrap_used)]

use nativane_bindgen::extension::{Extension, SHARED_PROPERTIES, ShapeType, go_package};
use nativane_bindgen::{Spec, Type};

const BROWSER: &str = include_str!("extensions/browser.toml");
const CANVAS: &str = include_str!("extensions/canvas.toml");
/// That of the tests of the bindings.
const TRIAL: &str = include_str!("../../../bindings/extension-test/extension.toml");

fn error(text: &str) -> String {
    Extension::parse(text).unwrap_err().to_string()
}

/// `text` with `from`, which it has, replaced once.
fn with(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

#[test]
fn the_browser_view_and_the_canvas_can_be_described() {
    let browser = Extension::parse(BROWSER).unwrap();
    assert_eq!(browser.prefix(), "nativane_browser");
    let view = &browser.kinds[0];
    assert_eq!(view.calls, ["back", "forward", "reload", "send"]);
    assert_eq!(view.value.as_deref(), Some("address"));
    assert_eq!(view.events[1].payload.as_ref().unwrap().ty, Type::String);
    assert_eq!(browser.calls[3].parameters[0].name, "text");

    let canvas = Extension::parse(CANVAS).unwrap();
    let kind = &canvas.kinds[0];
    assert!(kind.parts);
    assert_eq!(kind.shapes.len(), canvas.shapes.len());
    let types: Vec<_> = canvas.shapes[6].fields.iter().map(|f| &f.ty).collect();
    assert_eq!(
        types,
        [&ShapeType::Text, &ShapeType::Text, &ShapeType::Rect]
    );
    // The property is spelled as an application writes it.
    assert_eq!(canvas.property("chosen").unwrap().name, "value");
    assert_eq!(canvas.calls[0].returns.len(), 4);
}

#[test]
fn the_shared_properties_are_those_of_a_native_host() {
    let spec = Spec::parse(include_str!("../../../spec/nativane.toml")).unwrap();
    let host = spec.kinds.iter().find(|k| k.name == "NativeHost").unwrap();
    // What is its own is about the widget that it has, and not for an extension.
    let shared = spec
        .kind_properties(host)
        .filter(|key| !host.properties.iter().any(|own| own == key));
    assert_eq!(shared.collect::<Vec<_>>(), SHARED_PROPERTIES);
}

#[test]
fn a_name_that_something_else_has_is_refused() {
    for name in ["width", "content", "focus", "set_x", "enter", "type"] {
        let call = with(BROWSER, "name = \"back\"", &format!("name = \"{name}\""));
        assert!(
            error(&call).starts_with(&format!("call \"{name}\"")),
            "{name}"
        );
    }
    let property = with(BROWSER, "name = \"html\"", "name = \"grow\"");
    assert!(error(&property).contains("property \"grow\""));
    // A property and a call of one kind are both methods.
    let both = with(BROWSER, "name = \"back\"", "name = \"html\"");
    let both = with(&both, "calls = [\"back\"", "calls = [\"html\"");
    assert!(error(&both).contains("method \"html\""), "{}", error(&both));
}

#[test]
fn the_name_of_the_package_is_one_for_all_languages() {
    for name in ["Browser", "my_browser", "a--b", "b-2", "nativane", "nva"] {
        let text = with(BROWSER, "nativane-browser", name);
        assert!(error(&text).contains(name), "{name}");
    }
    for module in ["browser", "example.org/Browser", "example.org/a b"] {
        let text = with(
            BROWSER,
            "github.com/ventrion/nativane/extensions/browser/go",
            module,
        );
        assert!(error(&text).contains("module"), "{module}");
    }
    assert_eq!(go_package("example.org/acme/gauge/go"), "gauge");
    assert_eq!(go_package("example.org/acme/gauge"), "gauge");
}

#[test]
fn a_type_that_does_not_fit_is_refused() {
    let layout = with(BROWSER, "type = \"string\"", "type = \"length\"");
    let layout = with(&layout, "default = \"\"", "default = \"auto\"");
    assert_eq!(
        error(&layout),
        "property \"address\": the type \"length\" cannot be used here"
    );
    let result = with(
        CANVAS,
        "name = \"width\", type = \"f64\"",
        "name = \"width\", type = \"string\"",
    );
    assert_eq!(
        error(&result),
        "call \"state\", result \"width\": the type \"string\" cannot be used here"
    );
    let shape = with(CANVAS, "type = \"rect\"", "type = \"insets\"");
    assert!(error(&shape).contains("field \"rect\""));
}

#[test]
fn references_and_codes_are_checked() {
    let call = with(BROWSER, "calls = [\"back\"", "calls = [\"up\"");
    assert_eq!(error(&call), "kind \"BrowserView\": unknown call \"up\"");
    let value = with(BROWSER, "value = \"address\"", "value = \"title\"");
    assert!(error(&value).starts_with("kind \"BrowserView\", value"));
    let code = with(CANVAS, "code = 2", "code = 1");
    assert!(error(&code).starts_with("shape \"stroke\""));
}

#[test]
fn a_name_of_the_generated_code_is_refused() {
    for name in ["Error", "Part", "Library", "Match", "Lambda"] {
        let kind = with(TRIAL, "name = \"Stepper\"", &format!("name = \"{name}\""));
        assert!(
            error(&kind).starts_with(&format!("kind \"{name}\"")),
            "{name}"
        );
    }
    // The members of a class of C++, and a parameter next to the instance in C.
    for name in ["Amount", "Reset", "By"] {
        let kind = with(TRIAL, "name = \"Stepper\"", &format!("name = \"{name}\""));
        assert!(error(&kind).contains("none of its properties"), "{name}");
    }
    for name in ["func", "from", "type", "where", "times_len"] {
        let text = with(TRIAL, "name = \"by\"", &format!("name = \"{name}\""));
        let text = with(
            &text,
            "\"times\", type = \"f64\"",
            "\"times\", type = \"string\"",
        );
        assert!(
            error(&text).contains(&format!("parameter \"{name}\"")),
            "{name}"
        );
    }
}

#[test]
fn what_cannot_be_generated_yet_is_refused_by_name() {
    let refused = |text: &str| {
        let description = Extension::parse(text).unwrap();
        description.files().unwrap_err().to_string()
    };
    assert_eq!(
        refused(CANVAS),
        "shape \"fill\": a `[[shape]]` cannot be generated yet"
    );
    let returns = with(
        TRIAL,
        "name = \"reset\"",
        "name = \"reset\"\nreturns = [{ name = \"was\", type = \"f64\", doc = \"The last.\" }]",
    );
    assert_eq!(
        refused(&returns),
        "call \"reset\": `returns` cannot be generated yet"
    );
    for (name, default) in [("strings", "[]"), ("bytes", "[]")] {
        let property = with(TRIAL, "type = \"string\"", &format!("type = \"{name}\""));
        let property = with(&property, "default = \"\"", &format!("default = {default}"));
        assert_eq!(
            refused(&property),
            format!("property \"unit\": the type `{name}` cannot be generated yet")
        );
    }
}

#[test]
fn the_command_writes_the_files_and_says_which_are_out_of_date() {
    let place = tempfile::tempdir().unwrap();
    let description = place.path().join("gauge.toml");
    let text = with(TRIAL, "nativane-extension-test", "acme-gauge");
    std::fs::write(&description, text).unwrap();
    let run = |arguments: &[&str]| {
        let command = env!("CARGO_BIN_EXE_nativane-bindgen");
        let output = std::process::Command::new(command)
            .args(arguments)
            .arg(&description)
            .arg(place.path().join("made"))
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        (output.status.code(), String::from_utf8(text).unwrap())
    };
    let (status, told) = run(&["--check"]);
    assert_eq!(status, Some(1));
    assert!(
        told.contains("out of date: include/acme_gauge.h\n"),
        "{told}"
    );
    assert!(!place.path().join("made").exists());

    let (status, told) = run(&[]);
    assert_eq!(status, Some(0), "{told}");
    assert!(told.contains("wrote src/generated.rs\n"), "{told}");
    assert_eq!(run(&["--check"]), (Some(0), String::new()));

    let header = place.path().join("made/include/acme_gauge.h");
    std::fs::write(&header, "").unwrap();
    let stale = "out of date: include/acme_gauge.h\n";
    assert_eq!(run(&["--check"]), (Some(1), stale.to_owned()));

    std::fs::write(&description, "[extension]").unwrap();
    let (status, told) = run(&[]);
    assert_eq!(status, Some(1));
    assert!(told.contains("gauge.toml: "), "{told}");
    assert_eq!(run(&["--nonsense"]).0, Some(2));
}
