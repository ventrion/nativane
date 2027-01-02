//! The description of an extension, through the public interface.

#![allow(clippy::unwrap_used)]

use nativane_bindgen::extension::{Extension, SHARED_PROPERTIES, ShapeType, go_package};
use nativane_bindgen::{Spec, Type};

const BROWSER: &str = include_str!("extensions/browser.toml");
const CANVAS: &str = include_str!("../../../extensions/canvas/extension.toml");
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
    assert_eq!(canvas.calls[0].returns.len(), 5);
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
        "call \"view\", result \"width\": the type \"string\" cannot be used here"
    );
    let shape = with(CANVAS, "type = \"rect\"", "type = \"insets\"");
    assert!(error(&shape).contains("field \"frame\""));
}

#[test]
fn references_and_codes_are_checked() {
    let call = with(BROWSER, "calls = [\"back\"", "calls = [\"up\"");
    assert_eq!(error(&call), "kind \"BrowserView\": unknown call \"up\"");
    let value = with(BROWSER, "value = \"address\"", "value = \"title\"");
    assert!(error(&value).starts_with("kind \"BrowserView\", value"));
    let code = with(CANVAS, "code = 2", "code = 1");
    assert!(error(&code).starts_with("shape \"round_rect\""));
}

#[test]
fn a_name_of_the_generated_code_is_refused() {
    for name in ["Error", "Part", "Version", "Match", "Lambda"] {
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

#[test]
fn a_word_of_a_language_is_no_name_in_any_of_them() {
    let named = |from: &str, to: &str| error(&with(TRIAL, from, to));
    for (word, language) in [
        ("default", "C"),
        ("range", "Go"),
        ("type", "Python"),
        ("lambda", "Python"),
        ("match", "Python"),
        ("template", "C++"),
        ("namespace", "C++"),
    ] {
        let property = named("name = \"unit\"", &format!("name = \"{word}\""));
        assert_eq!(
            property,
            format!("property \"{word}\": \"{word}\" is a word of {language}")
        );
    }
    let value = named("name = \"strong\"", "name = \"select\"");
    assert_eq!(
        value,
        "enum \"Tone\", value \"select\": \"select\" is a word of Go"
    );
    let event = named("name = \"limit\"", "name = \"defer\"");
    assert!(event.ends_with("\"defer\" is a word of Go"), "{event}");
    let package = named("nativane-extension-test", "default");
    assert!(package.ends_with("\"default\" is a word of C"), "{package}");
    let module = named("internal/extensiontest", "internal/func");
    assert!(module.ends_with("\"func\" is a word of Go"), "{module}");
}

#[test]
fn a_name_that_the_generated_code_uses_is_refused_with_its_language() {
    let parameter = error(&with(TRIAL, "name = \"by\"", "name = \"len\""));
    assert_eq!(
        parameter,
        "call \"step\", parameter \"len\": \"len\" is a name that the code for Go uses"
    );
    let property = error(&with(TRIAL, "name = \"unit\"", "name = \"widget_address\""));
    assert!(
        property.ends_with("that the code for Rust uses"),
        "{property}"
    );
    for name in ["Result", "Box", "Vec", "Fn", "Float", "Std", "Given"] {
        let kind = with(TRIAL, "name = \"Stepper\"", &format!("name = \"{name}\""));
        assert!(
            error(&kind).starts_with(&format!("kind \"{name}\"")),
            "{name}"
        );
    }
    // Two entries that make one name.
    let kind = with(TRIAL, "name = \"Stepper\"", "name = \"StringFn\"");
    assert!(
        error(&kind).ends_with("made twice in the code for C"),
        "{}",
        error(&kind)
    );
}

#[test]
fn a_key_that_would_change_nothing_is_refused() {
    let files = |text: &str| {
        Extension::parse(text)
            .unwrap()
            .files()
            .unwrap_err()
            .to_string()
    };
    for (key, what) in [
        ("min = 0", "a `min`"),
        ("affects_size = true", "`affects_size`"),
    ] {
        let property = with(TRIAL, "default = 0\n", &format!("default = 0\n{key}\n"));
        assert_eq!(
            files(&property),
            format!("property \"amount\": {what} cannot be generated yet")
        );
    }
    let shortcut = with(TRIAL, "type = \"string\"", "type = \"shortcut\"");
    assert!(files(&shortcut).contains("`shortcut`"));
    let focusable = with(TRIAL, "value = \"amount\"", "focusable = true");
    assert!(error(&focusable).contains("focusable"));
}

#[test]
fn only_a_property_that_an_event_names_can_keep_what_it_shows() {
    let kept = Extension::parse(TRIAL).unwrap();
    assert!(kept.property("amount").unwrap().keeps && !kept.property("unit").unwrap().keeps);
    let refused = "property \"amount\": `keeps` is for an extension, where each kind that has \
                   the property has an event that names it";
    let without = with(
        TRIAL,
        "  { name = \"change\", property = \"amount\", heard = true },\n",
        "",
    );
    assert_eq!(error(&without), refused);
    // Another kind has it too, and no event.
    let other = "\n[[kind]]\nname = \"Dial\"\ndoc = \"Another one.\"\nproperties = [\"amount\"]\n";
    assert_eq!(error(&format!("{TRIAL}{other}")), refused);
    // Without the key both are as they should be, and the trait has nothing of it.
    let plain = with(&format!("{without}{other}"), "keeps = true\n", "");
    let code = made(&plain, "src/generated.rs");
    assert!(code.contains("fn set_amount(&self, amount: f64) -> Result<(), Error>;"));
    assert!(!code.contains("Given"), "{code}");
    // The header says it of each property that an event names, for a library in C.
    let header = made(TRIAL, "include/nativane_extension_test.h");
    assert_eq!(
        header.matches("_KEPT if it keeps what it shows.").count(),
        4
    );
    let header = made(&plain, "include/nativane_extension_test.h");
    assert_eq!(
        header.matches("_KEPT if it keeps what it shows.").count(),
        3
    );
}

#[test]
fn a_library_learns_only_of_the_events_that_say_so() {
    let heard = "name = \"change\", property = \"amount\", heard = true";
    let kind = Extension::parse(TRIAL).unwrap().kinds.remove(0);
    let named = kind.events.iter().filter(|event| event.heard);
    let named: Vec<_> = named.map(|event| event.name.as_str()).collect();
    assert_eq!(named, ["change", "limit"]);

    // Without the key nothing is made for it, in any language.
    let plain = with(TRIAL, heard, "name = \"change\", property = \"amount\"");
    let plain = with(&plain, "name = \"limit\", heard = true", "name = \"limit\"");
    for (path, text) in Extension::parse(&plain).unwrap().files().unwrap() {
        assert!(!text.to_lowercase().contains("heard"), "{path}");
    }

    // The package answers this one at once, so there is no later moment.
    let internal = with(
        TRIAL,
        "parts = true",
        "parts = true\ninternal = [\"limit\"]",
    );
    assert_eq!(
        error(&internal),
        "kind \"Stepper\", event \"limit\": `heard` is for an extension, at an event that the \
         application handles in a later turn"
    );
    // One that names a property waits for its turn, also if it is internal.
    let internal = with(
        TRIAL,
        "parts = true",
        "parts = true\ninternal = [\"change\"]",
    );
    assert!(Extension::parse(&internal).is_ok());

    // It is a function of the library as any other.
    let call = "[[call]]\nname = \"change_heard\"\ndoc = \"A call.\"\n\n[[kind]]";
    let twice = with(TRIAL, "[[kind]]", call);
    let twice = with(&twice, "calls = [", "calls = [\"change_heard\", ");
    assert!(error(&twice).contains("made twice in the code for C"));
}

/// The file of this path that is made from a description.
fn made(text: &str, path: &str) -> String {
    let files = Extension::parse(text).unwrap().files().unwrap();
    let found = files.into_iter().find(|(one, _)| one == path);
    found.unwrap().1
}

#[test]
fn every_parameter_is_documented_in_every_language() {
    let text = with(TRIAL, "doc = \"How often.\"", "doc = \"So many times.\"");
    let prefix = "nativane_extension_test";
    for path in [
        format!("include/{prefix}.h"),
        format!("include/{prefix}.hpp"),
        "src/generated.rs".to_owned(),
        format!("python/src/{prefix}/_generated.py"),
        "go/generated.go".to_owned(),
        "typescript/src/generated.ts".to_owned(),
        "csharp/Generated.g.cs".to_owned(),
    ] {
        assert!(made(&text, &path).contains("So many times."), "{path}");
    }
}

#[test]
fn a_word_in_capitals_begins_a_parameter_of_go_in_lower_case() {
    let text = with(TRIAL, "name = \"by\"", "name = \"url_of_id\"");
    assert!(made(&text, "go/generated.go").contains("Step(urlOfID float64"));
}

/// The command, run in `place` with this description, for the directory `made` there.
fn command(place: &std::path::Path, description: &str) -> (Option<i32>, String) {
    std::fs::write(place.join("gauge.toml"), description).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_nativane-bindgen"))
        .args(["gauge.toml", "made"])
        .current_dir(place)
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

#[test]
fn a_file_written_by_hand_is_not_replaced_and_nothing_else_is_written() {
    let place = tempfile::tempdir().unwrap();
    let by_hand = place.path().join("made/src/generated.rs");
    std::fs::create_dir_all(by_hand.parent().unwrap()).unwrap();
    std::fs::write(&by_hand, "fn mine() {}\n").unwrap();
    let (status, told) = command(place.path(), TRIAL);
    assert_eq!(status, Some(1), "{told}");
    assert!(
        told.contains("src/generated.rs: it has no line with `@generated`"),
        "{told}"
    );
    assert_eq!(std::fs::read_to_string(&by_hand).unwrap(), "fn mine() {}\n");
    assert!(!place.path().join("made/include").exists());
}

#[test]
fn the_files_do_not_depend_on_where_the_command_runs() {
    let generated = |config: &str| {
        let place = tempfile::tempdir().unwrap();
        std::fs::write(place.path().join("rustfmt.toml"), config).unwrap();
        let (status, told) = command(place.path(), TRIAL);
        assert_eq!(status, Some(0), "{told}");
        std::fs::read_to_string(place.path().join("made/src/generated.rs")).unwrap()
    };
    assert_eq!(
        generated("max_width = 40\nhard_tabs = true\n"),
        generated("")
    );
}

#[test]
fn one_page_has_what_an_agent_needs_in_every_language() {
    let page = |text: &str| {
        let files = Extension::parse(text).unwrap().files().unwrap();
        let mut pages = files.into_iter().filter(|(path, _)| path.ends_with(".md"));
        let page = pages.next().unwrap();
        assert_eq!(pages.next(), None);
        page
    };
    let (path, text) = page(TRIAL);
    assert_eq!(path, "skills/nativane-extension-test/SKILL.md");
    // The front matter comes first, or nothing finds the page.
    assert!(text.starts_with("---\nname: nativane-extension-test\ndescription: \"A number"));
    let has = |line: &str| assert!(text.lines().any(|l| l == line), "{line}\n{text}");
    has("| `unit(string)` | `\"\"` | What stands behind the number, of 15 bytes at most. |");
    has("| `on_limit(handler)` | The number cannot go on in this direction. |");
    has(
        "| strong | `Tone::Strong` | `nativane_extension_test::tone::strong` | `Tone.STRONG` \
         | `extensiontest.ToneStrong` | `\"strong\"` | `Tone.Strong` | In bold. |",
    );
    assert!(text.contains("| `step(by: f64, times: f64)` | "), "{text}");

    // A chain of methods in each language, to begin with.
    let has_chain = |lines: &str| assert!(text.contains(lines), "{lines}\n{text}");
    has_chain(
        "```rust\nuse nativane_extension_test::stepper;\n\nstepper(ui)\n    .id(\"stepper\")\n    \
         .accessible_label(\"Stepper\")\n    .amount(0.0)\n    .on_change(|_| {});\n```",
    );
    has_chain("nativane_extension_test::stepper(ui)\n    .id(\"stepper\")\n");
    has_chain("    .on_change([](const auto&) {});\n```");
    has_chain("    .on_change(lambda _: None)\n)\n```");
    has_chain(
        "    AccessibleLabel(\"Stepper\").\n    Amount(0.0).\n    OnChange(func(float64) {})\n```",
    );
    has_chain(
        "```ts\nimport { stepper } from \"@nativane/extension-test\";\n\nstepper(ui)\n  \
         .id(\"stepper\")\n  .accessibleLabel(\"Stepper\")\n  .amount(0)\n  \
         .onChange(() => {});\n```",
    );

    has_chain(
        "```csharp\nusing Nativane.ExtensionTest;\n\nnew Stepper(ui)\n    .Id(\"stepper\")\n    \
         .AccessibleLabel(\"Stepper\")\n    .Amount(0.0)\n    .OnChange(_ => { });\n```",
    );

    let without_go: String = TRIAL
        .lines()
        .filter(|line| !line.starts_with("go = "))
        .map(|line| format!("{line}\n"))
        .collect();
    let (_, text) = page(&without_go);
    assert!(
        !text.contains("| Go |") && !text.contains("n Go "),
        "{text}"
    );

    let without_npm: String = TRIAL
        .lines()
        .filter(|line| !line.starts_with("npm = "))
        .map(|line| format!("{line}\n"))
        .collect();
    let (_, text) = page(&without_npm);
    assert!(!text.contains("TypeScript"), "{text}");
    let (_, text) = page(&with(TRIAL, "csharp = \"Nativane.ExtensionTest\"\n", ""));
    assert!(!text.contains("C#"), "{text}");
}

/// The description in which the event `limit` may be internal.
fn unheard_limit() -> String {
    with(TRIAL, "name = \"limit\", heard = true", "name = \"limit\"")
}

#[test]
fn what_is_internal_is_an_event_or_a_call_of_the_kind() {
    let trial = unheard_limit();
    let internal = |names: &str| {
        with(
            &trial,
            "parts = true",
            &format!("parts = true\ninternal = {names}"),
        )
    };
    let kind = &Extension::parse(&internal("[\"new\", \"draw\", \"limit\", \"find\"]"))
        .unwrap()
        .kinds[0];
    assert!(kind.is_internal("new") && kind.is_internal("find") && !kind.is_internal("reset"));
    assert!(error(&internal("[\"amount\"]")).contains("\"amount\""));
    assert!(error(&internal("[\"find\", \"find\"]")).contains("\"find\""));
    // Without shapes there is no `draw`.
    let kind = with(
        TRIAL,
        "shapes = [\"clear\", \"dot\", \"panel\", \"sign\"]",
        "",
    );
    let kind = with(&kind, "parts = true", "parts = true\ninternal = [\"draw\"]");
    assert!(error(&kind).contains("\"draw\""));
}

#[test]
fn an_application_does_not_see_what_is_internal() {
    let text = with(
        &unheard_limit(),
        "parts = true",
        "parts = true\ninternal = [\"new\", \"draw\", \"limit\", \"find\"]",
    );
    let rust = made(&text, "src/generated.rs");
    for one in [
        "fn stepper(",
        "fn find(",
        "fn on_limit(",
        "fn draw(",
        "struct StepperDrawing",
    ] {
        assert!(rust.contains(&format!("pub(crate) {one}")), "{one}");
        assert!(!rust.contains(&format!("pub {one}")), "{one}");
    }
    let go = made(&text, "go/generated.go");
    for one in [
        "func newStepper(",
        ") find(",
        ") onLimit(",
        ") draw(",
        "type stepperDrawing",
    ] {
        assert!(go.contains(one), "{one}");
    }
    let python = made(&text, "python/src/nativane_extension_test/_generated.py");
    for one in ["def find_(", "def on_limit_(", "def draw_("] {
        assert!(python.contains(one), "{one}");
    }
    let (all, _) = python.split_once("]").unwrap();
    assert!(
        all.contains("\"Stepper\"") && !all.contains("\"stepper\"") && !all.contains("Drawing\"")
    );
    let typescript = made(&text, "typescript/src/generated.ts");
    for one in ["find_(", "onLimit_(", "draw_("] {
        assert!(typescript.contains(one), "{one}");
    }
    assert!(
        !typescript.contains("export function stepper("),
        "{typescript}"
    );
    let cpp = made(&text, "include/nativane_extension_test.hpp");
    let (seen, hidden) = cpp.split_once("friend struct stepper_internals;").unwrap();
    assert!(
        !seen.contains("> find(") && hidden.contains("> find("),
        "{hidden}"
    );
    assert!(hidden.contains("#include \"nativane_extension_test_by_hand.hpp\""));
    let page = made(&text, "skills/nativane-extension-test/SKILL.md");
    assert!(page.contains("](making.md)"));
    assert!(
        !page.contains("find(")
            && !page.contains("StepperDrawing")
            && !page.contains("stepper(ui)")
    );
    // The example has the first event that an application sees.
    let text = with(
        TRIAL,
        "parts = true",
        "parts = true\ninternal = [\"change\"]",
    );
    let page = made(&text, "skills/nativane-extension-test/SKILL.md");
    assert!(
        page.contains("stepper(ui)") && page.contains(".on_wraps_change("),
        "{page}"
    );
    assert!(
        !page.contains("on_change(") && !page.contains("OnChange("),
        "{page}"
    );
}

#[test]
fn a_shape_or_a_result_has_no_name_that_is_in_the_way() {
    let shape = |name: &str| {
        error(&with(
            TRIAL,
            "name = \"panel\"",
            &format!("name = \"{name}\""),
        ))
    };
    assert!(shape("box").contains("a word of Rust"));
    assert!(shape("std").contains("C++"));
    let field = error(&with(TRIAL, "name = \"is_round\"", "name = \"len\""));
    assert!(
        field.contains("field \"len\"") && field.contains("Go"),
        "{field}"
    );
    let result = error(&with(
        TRIAL,
        "name = \"at\", type = \"f64\"",
        "name = \"text\", type = \"f64\"",
    ));
    assert!(result.contains("no parameter of the call"), "{result}");
    let kind = with(TRIAL, "name = \"Tone\"", "name = \"StepperDrawing\"");
    let kind = kind.replace("type = \"Tone\"", "type = \"StepperDrawing\"");
    assert!(
        error(&kind).contains("for its drawings"),
        "{}",
        error(&kind)
    );
}

#[test]
fn only_a_description_with_npm_has_files_for_typescript() {
    let paths = |text: &str| -> Vec<String> {
        let files = Extension::parse(text).unwrap().files().unwrap();
        files
            .into_iter()
            .map(|(path, _)| path)
            .filter(|path| path.starts_with("typescript/"))
            .collect()
    };
    assert_eq!(
        paths(TRIAL),
        ["typescript/src/generated.ts", "typescript/src/ffi.ts"]
    );
    let npm = "npm = \"@nativane/extension-test\"";
    assert!(paths(&with(TRIAL, npm, "")).is_empty());
    // Only the file with the calls of C names koffi.
    let generated = made(TRIAL, "typescript/src/generated.ts");
    assert!(!generated.contains("koffi"), "{generated}");
    assert!(made(TRIAL, "typescript/src/ffi.ts").contains("from \"koffi\""));
}

#[test]
fn the_name_of_the_package_on_npm_is_checked() {
    let npm = "npm = \"@nativane/extension-test\"";
    for name in ["gauge", "@acme/gauge", "@acme/gauge.2_x"] {
        let text = with(TRIAL, npm, &format!("npm = \"{name}\""));
        assert!(Extension::parse(&text).is_ok(), "{name}");
    }
    for name in [
        "Gauge",
        "@acme",
        "@acme/",
        "acme/gauge",
        "_gauge",
        "a b",
        "",
    ] {
        let told = error(&with(TRIAL, npm, &format!("npm = \"{name}\"")));
        assert!(told.contains("a package on npm"), "{name}: {told}");
    }
}

#[test]
fn a_name_of_typescript_is_refused_in_every_description() {
    let named = |to: &str| error(&with(TRIAL, "name = \"unit\"", &format!("name = \"{to}\"")));
    assert_eq!(
        named("instanceof"),
        "property \"instanceof\": \"instanceof\" is a word of TypeScript"
    );
    for name in ["method", "insert", "is_open"] {
        let told = named(name);
        assert!(
            told.ends_with("is a name that the code for TypeScript uses"),
            "{told}"
        );
    }
    for name in ["Handler", "Property", "Ui"] {
        let kind = with(TRIAL, "name = \"Stepper\"", &format!("name = \"{name}\""));
        assert!(
            error(&kind).starts_with(&format!("kind \"{name}\"")),
            "{name}"
        );
    }
}

#[test]
fn the_canvas_can_be_generated() {
    let files = Extension::parse(CANVAS).unwrap().files().unwrap();
    assert!(files.iter().any(|(path, _)| path == "src/generated.rs"));
}

#[test]
fn a_call_with_one_result_returns_it_without_braces_in_cpp() {
    let cpp = made(TRIAL, "include/nativane_extension_test.hpp");
    // Clang refuses braces around a single number with -Werror.
    assert!(cpp.contains("return shapes_;"), "{cpp}");
    assert!(cpp.contains("return {at_, is_last_ != 0};"), "{cpp}");
}

#[test]
fn the_name_for_csharp_can_be_left_out_and_then_nothing_is_made_or_refused_for_it() {
    let code = made(TRIAL, "csharp/Generated.g.cs");
    assert!(
        code.contains("\nnamespace Nativane.ExtensionTest;\n"),
        "{code}"
    );

    let without = with(TRIAL, "csharp = \"Nativane.ExtensionTest\"\n", "");
    // A word of C# alone, which was a name before there was C#.
    let without = with(&without, "name = \"by\"", "name = \"object\"");
    let files = Extension::parse(&without).unwrap().files().unwrap();
    assert!(files.iter().all(|(path, _)| !path.ends_with(".cs")));
}

#[test]
fn a_namespace_that_csharp_cannot_have_is_refused() {
    let named = |name: &str| {
        error(&with(
            TRIAL,
            "csharp = \"Nativane.ExtensionTest\"",
            &format!("csharp = \"{name}\""),
        ))
    };
    for name in [
        "",
        "acme.Gauge",
        "Acme..Gauge",
        "Acme.Gauge-2",
        "Acme.2",
        "Acme Gauge",
    ] {
        let error = named(name);
        assert!(error.contains("a namespace for C#"), "{name}: {error}");
    }
    for (name, by) in [
        ("Nativane", "a namespace of Nativane itself"),
        ("Nativane.Gtk", "a namespace of Nativane itself"),
        ("System.Gauge", "a namespace of .NET itself"),
        ("Acme.Signal", "a name that the code for C# uses"),
    ] {
        let error = named(name);
        assert!(error.ends_with(by), "{name}: {error}");
    }
    // Code of an application would find the namespace where it names the kind: also that in
    // `Acme.Dashboard`, if a later word is the kind.
    for name in [
        "Stepper",
        "Stepper.Widgets",
        "Acme.Stepper",
        "Acme.Stepper.Controls",
    ] {
        assert_eq!(
            named(name),
            "kind \"Stepper\": \"Stepper\" is a word of the namespace for C#, which an \
             application would find for it: change the key `csharp`, or leave it out"
        );
    }
    let fits = with(TRIAL, "Nativane.ExtensionTest", "AcmeStepper");
    assert!(Extension::parse(&fits).is_ok());
}

#[test]
fn a_name_that_csharp_cannot_have_is_refused_where_there_is_one_for_it() {
    let named = |from: &str, to: &str| {
        error(&with(
            TRIAL,
            &format!("name = \"{from}\""),
            &format!("name = \"{to}\""),
        ))
    };
    assert_eq!(
        named("by", "object"),
        "call \"step\", parameter \"object\": \"object\" is a word of C#"
    );
    for (from, to) in [
        // The place of the call, which every method takes.
        ("by", "line"),
        // What every object of .NET has.
        ("step", "get_type"),
        // A tuple has it already.
        ("is_last", "rest"),
        ("Tone", "ExtensionKind"),
    ] {
        let text = TRIAL.replace(&format!("\"{from}\""), &format!("\"{to}\""));
        let error = error(&text);
        assert!(
            error.ends_with("is a name that the code for C# uses"),
            "{to}: {error}"
        );
    }
}
