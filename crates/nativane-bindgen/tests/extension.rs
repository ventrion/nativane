//! The description of an extension, through the public interface.

#![allow(clippy::unwrap_used)]

use nativane_bindgen::extension::{Extension, SHARED_PROPERTIES, ShapeType, go_package};
use nativane_bindgen::{Spec, Type};

const BROWSER: &str = include_str!("extensions/browser.toml");
const CANVAS: &str = include_str!("extensions/canvas.toml");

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
    let node = with(BROWSER, "type = \"string\"", "type = \"node\"");
    let node = with(&node, "default = \"\"", "default = \"none\"");
    assert_eq!(
        error(&node),
        "property \"address\": the type \"node\" cannot be used here"
    );
    let kinds = with(
        BROWSER,
        "default = \"\"",
        "default = \"\"\nkinds = [\"Label\"]",
    );
    assert_eq!(
        error(&kinds),
        "property \"address\": a node, and nothing else, names the `kinds` that it can be of"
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
