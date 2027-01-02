//! The spec model through its public interface.

#![allow(clippy::unwrap_used)]

use nativane_bindgen::{
    Default, Spec, SpecError, Type, blood, c_header, cpp, csharp, go, python, rust_binding,
    rust_core, typescript,
};

const NATIVANE: &str = include_str!("../../../spec/nativane.toml");

const SMALL: &str = r#"
[[enum]]
name = "Align"
doc = "d"
values = [{ name = "start", code = 1, doc = "d" }]

[[property]]
name = "gap"
type = "f64"
default = 0
doc = "d"

[[property]]
name = "padding"
type = "insets"
default = 0
doc = "d"

[[group]]
name = "box"
doc = "d"
properties = ["gap"]

[[event]]
name = "click"
doc = "d"

[[kind]]
name = "Button"
doc = "d"
children = "none"
groups = ["box"]
properties = ["padding"]
events = [{ name = "click" }]
"#;

/// The error for `SMALL` with `from` replaced by `to`.
fn error(from: &str, to: &str) -> String {
    assert!(SMALL.contains(from), "{from}");
    Spec::parse(&SMALL.replacen(from, to, 1))
        .unwrap_err()
        .to_string()
}

/// The default of a property of type `ty` written as `default`.
fn default_of(ty: &str, default: &str) -> Result<Default, SpecError> {
    let text = format!(
        "[[enum]]\nname = \"Align\"\ndoc = \"d\"\nvalues = [{{ name = \"start\", code = 1, doc = \"d\" }}]\n\
         [[property]]\nname = \"p\"\ndoc = \"d\"\ntype = \"{ty}\"\ndefault = {default}\n"
    );
    Spec::parse(&text).map(|spec| spec.properties[0].default.clone())
}

#[test]
fn a_valid_spec_parses() {
    let spec = Spec::parse(SMALL).unwrap();
    let kind = &spec.kinds[0];
    assert_eq!(
        spec.kind_properties(kind).collect::<Vec<_>>(),
        ["gap", "padding"]
    );
    assert_eq!(spec.properties[0].ty, Type::F64);
    assert_eq!(spec.properties[1].default, Default::Insets([0.0; 4]));
}

#[test]
fn unknown_names_are_errors_that_name_the_entry() {
    assert_eq!(
        error("type = \"f64\"", "type = \"int\""),
        "property \"gap\": unknown type \"int\""
    );
    assert_eq!(
        error("groups = [\"box\"]", "groups = [\"row\"]"),
        "kind \"Button\": unknown group \"row\""
    );
    assert_eq!(
        error("properties = [\"gap\"]", "properties = [\"size\"]"),
        "group \"box\": unknown property \"size\""
    );
    assert_eq!(
        error("{ name = \"click\" }", "{ name = \"tap\" }"),
        "kind \"Button\": unknown event \"tap\""
    );
    assert_eq!(
        error(
            "{ name = \"click\" }",
            "{ name = \"click\", payload = { name = \"v\", doc = \"d\", type = \"Nope\" } }"
        ),
        "kind \"Button\", event \"click\", payload \"v\": unknown type \"Nope\""
    );
}

#[test]
fn duplicate_names_are_errors_that_name_the_entry() {
    assert_eq!(
        error("name = \"padding\"", "name = \"gap\""),
        "property \"gap\": duplicate name"
    );
    assert_eq!(
        error("properties = [\"padding\"]", "properties = [\"gap\"]"),
        "kind \"Button\", property \"gap\": duplicate name"
    );
    assert_eq!(
        error(
            "[{ name = \"click\" }]",
            "[{ name = \"click\" }, { name = \"click\" }]"
        ),
        "kind \"Button\", event \"click\": duplicate name"
    );
    assert_eq!(
        error(
            "values = [{ name = \"start\", code = 1, doc = \"d\" }]",
            "values = [{ name = \"start\", code = 1, doc = \"d\" }, \
             { name = \"start\", code = 2, doc = \"d\" }]"
        ),
        "enum \"Align\", value \"start\": duplicate name"
    );
}

#[test]
fn names_and_docs_are_checked() {
    assert!(error("name = \"gap\"", "name = \"Gap\"").starts_with("property \"Gap\":"));
    assert!(error("name = \"gap\"", "name = \"a_1\"").starts_with("property \"a_1\":"));
    assert!(error("name = \"Align\"", "name = \"Value\"").starts_with("enum \"Value\":"));
    assert!(error("doc = \"d\"", "doc = \"\"").starts_with("enum \"Align\":"));
}

#[test]
fn defaults_are_checked_against_the_type() {
    for (ty, default) in [
        ("bool", "1"),
        ("f64", "\"1\""),
        ("f64", "inf"),
        ("f64", "nan"),
        ("string", "false"),
        ("length", "-1"),
        ("length", "\"wide\""),
        ("insets", "[1, 2, 3]"),
        ("insets", "[1, 2, 3, inf]"),
        // Only none can be a default.
        ("bytes", "[1]"),
        ("bytes", "\"\""),
        ("Align", "0"),
    ] {
        let error = default_of(ty, default).unwrap_err();
        assert!(
            matches!(&error, SpecError::DefaultMismatch { entry, .. } if entry == "property \"p\""),
            "{ty} = {default}: {error}"
        );
    }
    assert_eq!(
        default_of("length", "2").unwrap(),
        Default::Length(Some(2.0))
    );
    assert_eq!(
        default_of("insets", "[1, 2, 3, 4]").unwrap(),
        Default::Insets([1.0, 2.0, 3.0, 4.0])
    );
    assert_eq!(
        default_of("Align", "\"middle\"").unwrap_err().to_string(),
        "property \"p\": enum \"Align\" has no value \"middle\""
    );
}

/// The table of "First widget set" in the architecture document.
#[test]
fn the_spec_holds_the_first_widget_set() {
    let spec = Spec::parse(NATIVANE).unwrap();
    let common = "id visible accessible_label accessible_description";
    let widget = format!(
        "{common} enabled width height min_width min_height max_width max_height \
         grow shrink align_self column_span"
    );
    let expected = [
        (
            "Window",
            common,
            "title width height",
            "close_requested closed",
        ),
        (
            "Dialog",
            common,
            "title width height",
            "close_requested closed",
        ),
        (
            "Message",
            common,
            "title text confirm reject cancel",
            "confirm reject cancel",
        ),
        (
            "OpenDialog",
            common,
            "title extensions multiple folder",
            "confirm cancel",
        ),
        (
            "SaveDialog",
            common,
            "title extensions file_name",
            "confirm cancel",
        ),
        ("Column", &widget, "gap padding align justify", ""),
        ("Row", &widget, "gap padding align justify", ""),
        ("Grid", &widget, "columns gap padding align", ""),
        ("ScrollView", &widget, "axis", ""),
        ("Tabs", &widget, "value", "change"),
        (
            "Tab",
            "id visible accessible_label accessible_description enabled",
            "text key",
            "",
        ),
        ("Label", &widget, "text wrap style names", ""),
        ("Button", &widget, "text primary", "click"),
        ("TextInput", &widget, "value placeholder", "change submit"),
        ("TextArea", &widget, "value wrap", "change"),
        ("Checkbox", &widget, "text checked", "change"),
        ("Toggle", &widget, "text checked", "change"),
        ("Slider", &widget, "number minimum maximum step", "change"),
        ("ProgressBar", &widget, "number maximum indeterminate", ""),
        ("Image", &widget, "data fit", ""),
        ("Select", &widget, "options value", "change"),
        ("RadioGroup", &widget, "options value", "change"),
        ("Table", &widget, "selection multiple", "change submit"),
        (
            "TableColumn",
            "id visible accessible_label accessible_description",
            "text width grow text_align sort",
            "click",
        ),
        ("Separator", &widget, "", ""),
        (
            "Menu",
            "id visible accessible_label accessible_description enabled",
            "text",
            "",
        ),
        (
            "MenuItem",
            "id visible accessible_label accessible_description enabled",
            "text checked shortcut role",
            "click",
        ),
        ("List", &widget, "row_height", ""),
        (
            "NativeHost",
            &widget,
            "hosted_value kind_name",
            "set_value click_part",
        ),
    ];
    assert_eq!(spec.kinds.len(), expected.len());
    for (kind, (name, shared, own, events)) in spec.kinds.iter().zip(expected) {
        assert_eq!(kind.name, name);
        let properties: Vec<_> = shared
            .split_whitespace()
            .chain(own.split_whitespace())
            .collect();
        assert_eq!(
            spec.kind_properties(kind).collect::<Vec<_>>(),
            properties,
            "{name}"
        );
        let actual: Vec<_> = kind.events.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(actual.join(" "), events, "{name}");
    }
    let defaults: Vec<_> = spec
        .properties
        .iter()
        .map(|p| (p.name.as_str(), p.default.clone(), p.min))
        .collect();
    let text = |name| (name, Default::String(String::new()), None);
    let yes = |name| (name, Default::Bool(true), None);
    let auto = |name| (name, Default::Length(None), None);
    let value = |name, value: &str| (name, Default::Enum(value.to_owned()), None);
    assert_eq!(
        defaults,
        [
            text("id"),
            yes("visible"),
            text("accessible_label"),
            text("accessible_description"),
            yes("enabled"),
            auto("width"),
            auto("height"),
            auto("min_width"),
            auto("min_height"),
            auto("max_width"),
            auto("max_height"),
            ("grow", Default::F64(0.0), Some(0.0)),
            ("shrink", Default::F64(1.0), Some(0.0)),
            value("align_self", "auto"),
            text("title"),
            ("gap", Default::F64(0.0), Some(0.0)),
            ("padding", Default::Insets([0.0; 4]), Some(0.0)),
            value("align", "start"),
            value("justify", "start"),
            ("columns", Default::F64(1.0), Some(1.0)),
            ("column_span", Default::F64(1.0), Some(1.0)),
            value("axis", "vertical"),
            text("text"),
            text("key"),
            yes("wrap"),
            value("style", "body"),
            ("names", Default::Node, None),
            ("primary", Default::Bool(false), None),
            text("value"),
            // The value of a NativeHost, whose entry is `hosted_value`.
            text("value"),
            text("kind_name"),
            text("placeholder"),
            ("options", Default::Strings(Vec::new()), None),
            ("checked", Default::Bool(false), None),
            // Spelled `value`; its entry is `number`.
            ("value", Default::F64(0.0), None),
            ("minimum", Default::F64(0.0), None),
            ("maximum", Default::F64(100.0), None),
            ("step", Default::F64(1.0), Some(0.0)),
            ("selection", Default::Strings(Vec::new()), None),
            ("multiple", Default::Bool(false), None),
            ("extensions", Default::Strings(Vec::new()), None),
            ("folder", Default::Bool(false), None),
            text("file_name"),
            value("text_align", "start"),
            ("row_height", Default::Length(None), None),
            value("sort", "none"),
            text("shortcut"),
            value("role", "none"),
            ("indeterminate", Default::Bool(false), None),
            ("data", Default::Bytes, None),
            value("fit", "contain"),
            ("confirm", Default::String("OK".into()), None),
            text("reject"),
            text("cancel"),
        ]
    );
    let capabilities: Vec<_> = spec.capabilities.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        capabilities,
        [
            "multiple_windows",
            "screenshot",
            "native_host",
            "menus",
            "file_dialogs",
            "host_input"
        ]
    );
}

#[test]
fn generation_is_deterministic() {
    let spec = Spec::parse(NATIVANE).unwrap();
    let first = rust_core::generate(&spec).unwrap();
    assert!(first.starts_with("// @generated by nativane-bindgen"));
    assert_eq!(
        rust_core::generate(&Spec::parse(NATIVANE).unwrap()).unwrap(),
        first
    );
}

#[test]
fn a_code_is_above_zero_and_belongs_to_one_entry() {
    assert_eq!(
        error("code = 1", "code = 0"),
        "enum \"Align\", value \"start\": the code must be above 0 and used only once, not 0"
    );
    let capability = "[[capability]]\nname = \"c\"\ncode = 1\ndoc = \"d\"\n";
    assert_eq!(
        Spec::parse(&format!("{capability}{SMALL}"))
            .unwrap_err()
            .to_string(),
        "enum \"Align\", value \"start\": the code must be above 0 and used only once, not 1"
    );
}

#[test]
fn every_list_refuses_a_duplicate_name() {
    let twice = |entry: &str| {
        Spec::parse(&format!("{entry}{entry}"))
            .unwrap_err()
            .to_string()
    };
    for (entry, expected) in [
        (
            "[[capability]]\nname = \"c\"\ncode = 1\ndoc = \"d\"\n",
            "capability \"c\"",
        ),
        (
            "[[enum]]\nname = \"E\"\ndoc = \"d\"\nvalues = [{ name = \"v\", code = 1, doc = \"d\" }]\n",
            "enum \"E\"",
        ),
        (
            "[[group]]\nname = \"g\"\ndoc = \"d\"\nproperties = []\n",
            "group \"g\"",
        ),
        ("[[event]]\nname = \"e\"\ndoc = \"d\"\n", "event \"e\""),
        (
            "[[kind]]\nname = \"K\"\ndoc = \"d\"\nchildren = \"none\"\n",
            "kind \"K\"",
        ),
    ] {
        assert_eq!(twice(entry), format!("{expected}: duplicate name"));
    }
}

#[test]
fn an_empty_enum_and_a_doc_of_several_lines_are_refused() {
    assert_eq!(
        error(
            "values = [{ name = \"start\", code = 1, doc = \"d\" }]",
            "values = []"
        ),
        "enum \"Align\": an enum needs at least one value"
    );
    assert_eq!(
        error("doc = \"d\"", "doc = \"one\\ntwo\""),
        "enum \"Align\": the doc text must be one non-empty line"
    );
}

#[test]
fn min_is_checked() {
    assert_eq!(
        error("default = 0\ndoc", "default = -1\nmin = 0\ndoc"),
        "property \"gap\": the default must not be less than 0"
    );
    assert_eq!(
        error(
            "type = \"insets\"\ndefault = 0",
            "type = \"insets\"\ndefault = [0, 0, -1, 0]\nmin = 0"
        ),
        "property \"padding\": the default must not be less than 0"
    );
    for bad in ["default = 0\nmin = inf", "default = 0\nmin = \"0\""] {
        assert!(error("default = 0", bad).starts_with("property \"gap\": only f64"));
    }
    assert!(
        error(
            "type = \"f64\"\ndefault = 0",
            "type = \"bool\"\ndefault = true\nmin = 0"
        )
        .starts_with("property \"gap\": only f64")
    );
}

#[test]
fn affects_size_is_a_bool() {
    let marked = SMALL.replacen("default = 0", "default = 0\naffects_size = true", 1);
    let spec = Spec::parse(&marked).unwrap();
    assert!(spec.properties[0].affects_size);
    assert!(!spec.properties[1].affects_size);
    let text = error("default = 0", "default = 0\naffects_size = \"yes\"");
    assert!(text.contains("affects_size"), "{text}");
}

#[test]
fn no_event_of_our_own_kinds_has_a_library_that_learns_of_it() {
    let text = error("name = \"click\" }", "name = \"click\", heard = true }");
    assert!(text.contains("`heard` is for an extension"), "{text}");
}

#[test]
fn no_property_of_our_own_kinds_keeps_what_it_shows() {
    let text = error("default = 0", "default = 0\nkeeps = true");
    assert!(text.contains("`keeps` is for an extension"), "{text}");
}

#[test]
fn only_a_list_of_strings_can_be_distinct() {
    let list = |default: &str| {
        let text = format!("type = \"strings\"\ndefault = {default}\ndistinct = true");
        SMALL.replacen("type = \"f64\"\ndefault = 0", &text, 1)
    };
    let spec = Spec::parse(&list("[\"A4\", \"Letter\"]")).unwrap();
    let texts = ["A4", "Letter"].map(str::to_owned).to_vec();
    assert_eq!(spec.properties[0].default, Default::Strings(texts));
    assert!(spec.properties[0].distinct && !spec.properties[1].distinct);

    let refused = [
        list("[\"A4\", \"A4\"]"),
        list("[\"\"]"),
        SMALL.replacen("default = 0", "default = 0\ndistinct = true", 1),
    ];
    for text in refused {
        let error = Spec::parse(&text).unwrap_err().to_string();
        assert!(error.contains("only strings can be distinct"), "{error}");
    }
    let error = Spec::parse(&list("\"A4\"")).unwrap_err().to_string();
    assert!(error.contains("a list of strings"), "{error}");
}

#[test]
fn a_node_names_the_kinds_that_it_can_be_of() {
    let node = |default: &str, kinds: &str| {
        let text = format!("type = \"node\"\ndefault = {default}\n{kinds}");
        SMALL.replacen("type = \"f64\"\ndefault = 0", &text, 1)
    };
    let spec = Spec::parse(&node("\"none\"", "kinds = [\"Button\"]")).unwrap();
    assert_eq!(spec.properties[0].ty, Type::Node);
    assert_eq!(spec.properties[0].default, Default::Node);
    assert_eq!(spec.properties[0].kinds, ["Button"]);
    let on_a_number = "default = 0\nkinds = [\"Button\"]";
    for (text, expected) in [
        (node("\"none\"", ""), "names the `kinds`"),
        (
            SMALL.replacen("default = 0", on_a_number, 1),
            "names the `kinds`",
        ),
        (node("\"button\"", "kinds = [\"Button\"]"), "no node yet"),
        (
            node("\"none\"", "kinds = [\"Buton\"]"),
            "unknown kind \"Buton\"",
        ),
    ] {
        let error = Spec::parse(&text).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn nothing_offers_the_default_of_a_node_as_a_value() {
    let spec = Spec::parse(NATIVANE).unwrap();
    for source in [
        c_header::generate(&spec),
        rust_binding::generate(&spec).unwrap(),
        cpp::generate(&spec),
        python::generate_widgets(&spec),
        go::generate(&spec),
        typescript::generate(&spec),
        blood::generate(&spec),
    ] {
        // The end of what the spec says of `names`.
        let (_, after) = source.split_once("wins if there is one.").unwrap();
        let after: String = after.chars().take(60).collect();
        assert!(!after.contains("Default"), "{after}");
    }
}

#[test]
fn the_properties_that_change_a_leafs_size_are_marked() {
    let spec = Spec::parse(include_str!("../../../spec/nativane.toml")).unwrap();
    let marked = spec.properties.iter().filter(|p| p.affects_size);
    let marked: Vec<_> = marked.map(|p| p.name.as_str()).collect();
    assert_eq!(marked, ["axis", "text", "wrap", "style", "options", "data"]);
}

#[test]
fn a_kind_names_the_backends_that_do_not_have_it_yet() {
    let with = |backend: &str| {
        let kind = "name = \"Button\"\n";
        SMALL.replacen(kind, &format!("{kind}unfinished = [\"{backend}\"]\n"), 1)
    };
    let spec = Spec::parse(&with("win32")).unwrap();
    assert_eq!(spec.kinds[0].unfinished, ["win32"]);
    assert!(Spec::parse(SMALL).unwrap().kinds[0].unfinished.is_empty());
    assert_eq!(
        Spec::parse(&with("windows")).unwrap_err().to_string(),
        "kind \"Button\": unknown backend \"windows\""
    );
    let menus = |backend: &str| format!("[context_menu]\nunfinished = [\"{backend}\"]\n{SMALL}");
    let spec = Spec::parse(&menus("win32")).unwrap();
    assert_eq!(spec.without_context_menus, ["win32"]);
    assert_eq!(
        Spec::parse(&menus("windows")).unwrap_err().to_string(),
        "context_menu: unknown backend \"windows\""
    );
}

#[test]
fn an_edit_event_takes_its_payload_from_a_property_of_the_kind() {
    let linked = |property: &str| {
        SMALL.replace(
            "{ name = \"click\" }",
            &format!("{{ name = \"click\", property = \"{property}\" }}"),
        )
    };
    let spec = Spec::parse(&linked("gap")).unwrap();
    let payload = spec.kinds[0].events[0].payload.as_ref().unwrap();
    assert_eq!(
        (
            payload.name.as_str(),
            &payload.ty,
            payload.property.as_deref()
        ),
        ("gap", &Type::F64, Some("gap"))
    );
    assert_eq!(
        Spec::parse(&linked("size")).unwrap_err().to_string(),
        "kind \"Button\", event \"click\": unknown property \"size\""
    );
    let other = linked("gap").replace("groups = [\"box\"]", "");
    assert_eq!(
        Spec::parse(&other).unwrap_err().to_string(),
        "kind \"Button\", event \"click\": the kind has no property \"gap\""
    );
    assert_eq!(
        error(
            "{ name = \"click\" }",
            "{ name = \"click\", property = \"gap\", \
             payload = { name = \"v\", doc = \"d\", type = \"f64\" } }"
        ),
        "kind \"Button\", event \"click\": give either a payload or a property, not both"
    );
}

#[test]
fn a_name_that_becomes_a_keyword_is_refused() {
    assert!(error("name = \"gap\"", "name = \"self\"").starts_with("property \"self\":"));
    assert!(
        error("name = \"start\"", "name = \"self\"").starts_with("enum \"Align\", value \"self\":")
    );
    assert!(error("name = \"Button\"", "name = \"Self\"").starts_with("kind \"Self\":"));
}

/// The names a crate exports, read from its `lib.rs` and other sources.
fn exports(sources: &[&str]) -> Vec<String> {
    fn names(source: &str, out: &mut Vec<String>) {
        for item in syn::parse_file(source).unwrap().items {
            let (visibility, name) = match &item {
                syn::Item::Enum(i) => (&i.vis, &i.ident),
                syn::Item::Struct(i) => (&i.vis, &i.ident),
                syn::Item::Trait(i) => (&i.vis, &i.ident),
                syn::Item::Type(i) => (&i.vis, &i.ident),
                // What is in it has the module in its path, and hides nothing.
                syn::Item::Mod(i) => (&i.vis, &i.ident),
                syn::Item::Use(i) if matches!(i.vis, syn::Visibility::Public(_)) => {
                    used(&i.tree, out);
                    continue;
                }
                _ => continue,
            };
            if matches!(visibility, syn::Visibility::Public(_)) {
                out.push(name.to_string());
            }
        }
    }
    fn used(tree: &syn::UseTree, out: &mut Vec<String>) {
        match tree {
            syn::UseTree::Path(path) => {
                if matches!(*path.tree, syn::UseTree::Glob(_)) {
                    assert_eq!(path.ident, "generated", "teach this test about this glob");
                } else {
                    used(&path.tree, out);
                }
            }
            syn::UseTree::Name(name) => out.push(name.ident.to_string()),
            syn::UseTree::Rename(rename) => out.push(rename.rename.to_string()),
            syn::UseTree::Group(group) => group.items.iter().for_each(|tree| used(tree, out)),
            syn::UseTree::Glob(_) => panic!("teach this test about this glob"),
        }
    }

    let mut out = Vec::new();
    sources.iter().for_each(|source| names(source, &mut out));
    out
}

#[test]
fn an_enum_may_not_take_the_name_of_a_type_of_the_core() {
    let spec = Spec::parse(NATIVANE).unwrap();
    let exports = exports(&[
        include_str!("../../nativane-core/src/lib.rs"),
        include_str!("../../nativane-core/src/generated.rs"),
    ]);
    assert!(exports.iter().any(|name| name == "NodeId"));
    assert!(exports.iter().any(|name| name == "WidgetKind"));
    for name in exports {
        if spec.enums.iter().any(|e| e.name == name) {
            continue;
        }
        let error = error("name = \"Align\"", &format!("name = \"{name}\""));
        assert!(
            error.starts_with(&format!("enum \"{name}\": the name must be")),
            "{error}"
        );
    }
}

/// The methods of the types of a source file, traits left out.
fn methods(source: &str, of: &str) -> Vec<String> {
    let mut out = Vec::new();
    for item in syn::parse_file(source).unwrap().items {
        let syn::Item::Impl(item) = item else {
            continue;
        };
        let is_wanted = match &*item.self_ty {
            syn::Type::Path(path) => path.path.is_ident(of),
            _ => false,
        };
        if item.trait_.is_none() && is_wanted {
            out.extend(item.items.into_iter().filter_map(|item| match item {
                syn::ImplItem::Fn(method) => Some(method.sig.ident.to_string()),
                _ => None,
            }));
        }
    }
    out
}

/// The binding exports its generated types with a glob, which an export by
/// name would hide without a word.
#[test]
fn a_kind_or_enum_may_not_take_a_name_of_the_binding() {
    let exports = exports(&[include_str!("../../nativane/src/lib.rs")]);
    assert!(exports.iter().any(|name| name == "Ui"));
    // Modules are in lower case.
    let types = exports
        .iter()
        .filter(|name| name.starts_with(char::is_uppercase));
    for name in types.map(String::as_str).chain(["Align"]) {
        let error = error("name = \"Button\"", &format!("name = \"{name}\""));
        assert!(
            error.starts_with(&format!("kind \"{name}\": the name must be")),
            "{error}"
        );
        if name != "Align" {
            let error = self::error("name = \"Align\"", &format!("name = \"{name}\""));
            assert!(
                error.starts_with(&format!("enum \"{name}\": the name must be")),
                "{error}"
            );
        }
    }
}

/// A kind becomes a method of `Ui`, a property one of its kinds.
#[test]
fn a_method_of_the_binding_may_not_have_a_keyword_as_its_name() {
    let expected = "the name must be one that is not a keyword of Rust, as a method gets it";
    for name in ["type", "match", "box", "gen"] {
        let refused = error("name = \"gap\"", &format!("name = \"{name}\""));
        assert_eq!(refused, format!("property \"{name}\": {expected}"));
        let kind = name[..1].to_uppercase() + &name[1..];
        let refused = error("name = \"Button\"", &format!("name = \"{kind}\""));
        assert_eq!(refused, format!("kind \"{kind}\": {expected}"));
    }
}

#[test]
fn a_property_may_not_take_the_name_of_a_fixed_method() {
    // All that a kind can have.
    let full = SMALL
        .replace(
            "children = \"none\"",
            "children = \"any\"\nfocusable = true",
        )
        .replace("name = \"box\"", "name = \"item\"")
        .replace("groups = [\"box\"]", "groups = [\"item\"]")
        .replace("name = \"click\"", "name = \"closed\"");
    let source = rust_binding::generate(&Spec::parse(&full).unwrap()).unwrap();
    let mut fixed = methods(&source, "Button");
    assert_eq!(fixed.len(), 13, "{fixed:?}");
    fixed.retain(|name| name != "gap" && name != "padding");
    let others = ["clone", "eq", "on_submit", "content", "remove_content"];
    fixed.extend(others.map(String::from));
    for name in fixed {
        let error = error("name = \"gap\"", &format!("name = \"{name}\""));
        assert_eq!(
            error,
            format!(
                "property \"{name}\": the name must be one that no other method of a typed \
                 handle has, nor one that begins with `on_`"
            )
        );
    }
}

#[test]
fn a_kind_may_not_take_the_name_of_a_fixed_method() {
    let mut fixed = methods(include_str!("../../nativane/src/ui.rs"), "Ui");
    assert!(fixed.iter().any(|name| name == "application"));
    fixed.extend(["clone", "eq"].map(String::from));
    for method in fixed {
        let words = method.split('_');
        let kind: String = words
            .map(|word| word[..1].to_uppercase() + &word[1..])
            .collect();
        let error = error("name = \"Button\"", &format!("name = \"{kind}\""));
        assert!(
            error.starts_with(&format!("kind \"{kind}\": the name must be one")),
            "{error}"
        );
    }
}

/// A keyword of C++ gets a `_`, since a name that is none in other languages must
/// not depend on it.
#[test]
fn a_keyword_of_cpp_is_marked() {
    let spec = SMALL
        .replace("name = \"gap\"", "name = \"double\"")
        .replace("\"gap\"", "\"double\"")
        .replace("name = \"Button\"", "name = \"Switch\"");
    let source = cpp::generate(&Spec::parse(&spec).unwrap());
    for expected in [
        "class switch_ : public",
        "nativane::switch_ switch_(",
        "nativane::switch_ double_(const property<double>& double_,",
        "&nva_switch_set_double,",
        "{\"switch_\", \"double_\", where}",
    ] {
        assert!(source.contains(expected), "{expected} is not in:\n{source}");
    }
}

#[test]
fn a_name_that_the_binding_for_cpp_has_itself_is_refused() {
    let headers = [
        include_str!("../../../bindings/cpp/include/nativane/app.hpp"),
        include_str!("../../../bindings/cpp/include/nativane/error.hpp"),
        include_str!("../../../bindings/cpp/include/nativane/node.hpp"),
        include_str!("../../../bindings/cpp/include/nativane/property.hpp"),
        include_str!("../../../bindings/cpp/include/nativane/signal.hpp"),
    ];
    // Those in `detail` are not in the way, but there is no need for them either.
    let types = headers.iter().flat_map(|header| header.lines());
    let types = types.filter_map(|line| line.strip_prefix("class "));
    let types: Vec<_> = types
        .filter_map(|rest| rest.split([' ', ';', '<']).next())
        .filter(|name| !["node", "reporter", "ui_base"].contains(name))
        .collect();
    for expected in ["app", "child", "error", "length", "property", "signal"] {
        assert!(types.contains(&expected), "{expected} is not in {types:?}");
    }
    let methods = [
        "state",
        "post",
        "copy_text",
        "paste_text",
        "quit",
        "handle",
        "make",
    ];
    for name in types.into_iter().chain(methods) {
        let words = name.split('_');
        let kind: String = words.map(|w| w[..1].to_uppercase() + &w[1..]).collect();
        let error = error("name = \"Button\"", &format!("name = \"{kind}\""));
        assert!(
            error.starts_with(&format!("kind \"{kind}\": the name must be one")),
            "{error}"
        );
    }
    let property = error("name = \"gap\"", "name = \"handle\"");
    assert!(property.starts_with("property \"handle\": "), "{property}");
    // A class of C++ cannot have a member of its own name.
    let same = error("name = \"Button\"", "name = \"Gap\"");
    assert!(same.starts_with("kind \"Gap\": "), "{same}");
}

/// As in C++: a name that is no keyword in other languages does not depend on it.
#[test]
fn a_keyword_of_python_is_marked() {
    let spec = SMALL
        .replace("name = \"gap\"", "name = \"with\"")
        .replace("\"gap\"", "\"with\"")
        .replace("name = \"Button\"", "name = \"Lambda\"");
    let source = python::generate_widgets(&Spec::parse(&spec).unwrap());
    for expected in [
        "def with_(self, with_: float | Signal[float]) -> Lambda:",
        "\"with_\"",
        "library.nva_lambda_set_with,",
        "def lambda_(self) -> Lambda:",
        "create(self, \"lambda_\", library.nva_lambda_new)",
    ] {
        assert!(source.contains(expected), "{expected} is not in:\n{source}");
    }
}

#[test]
fn a_name_that_the_binding_for_python_has_itself_is_refused() {
    let files = [
        include_str!("../../../bindings/python/src/nativane/_app.py"),
        include_str!("../../../bindings/python/src/nativane/_errors.py"),
        include_str!("../../../bindings/python/src/nativane/_host.py"),
        include_str!("../../../bindings/python/src/nativane/_node.py"),
        include_str!("../../../bindings/python/src/nativane/_signal.py"),
        include_str!("../../../bindings/python/src/nativane/_ui.py"),
        include_str!("../../../bindings/python/src/nativane/_values.py"),
    ];
    // A class that is only in its file is not in the way of a generated one.
    let of_the_file = [
        "Call",
        "Cell",
        "Given",
        "PropertyType",
        "Recomputation",
        "Refused",
        "Task",
    ];
    let mut classes = Vec::new();
    let mut methods = Vec::new();
    let mut class = "";
    let is_public = |name: &&str| !name.starts_with('_');
    let name_in = |rest: &'static str| rest.split(['(', ':', '[']).next().unwrap();
    for line in files.iter().flat_map(|file| file.lines()) {
        if let Some(rest) = line.strip_prefix("class ") {
            class = name_in(rest);
            classes.push(class);
        } else if let Some(rest) = line.strip_prefix("    def ") {
            methods.push((class, name_in(rest)));
        }
    }
    classes.retain(|name| is_public(name) && !of_the_file.contains(name));
    assert!(classes.contains(&"Signal") && classes.contains(&"TakesChildren"));
    for name in classes {
        let error = error("name = \"Button\"", &format!("name = \"{name}\""));
        let start = format!("kind \"{name}\": the name must be one");
        assert!(error.starts_with(&start), "{error}");
    }
    let of_nodes = [
        "Child",
        "Closable",
        "Focusable",
        "Followable",
        "HostContent",
        "Node",
        "TakesChild",
        "TakesChildren",
    ];
    methods.retain(|(_, name)| is_public(name));
    assert!(methods.contains(&("UiBase", "post")) && methods.contains(&("Node", "node_id")));
    for (class, name) in methods {
        if class == "UiBase" {
            let words = name.split('_');
            let kind: String = words.map(|w| w[..1].to_uppercase() + &w[1..]).collect();
            let error = error("name = \"Button\"", &format!("name = \"{kind}\""));
            assert!(error.contains("the name must be one"), "{error}");
        } else if of_nodes.contains(&class) {
            let error = error("name = \"gap\"", &format!("name = \"{name}\""));
            assert!(error.contains("the name must be one"), "{error}");
        }
    }
}

#[test]
fn a_name_that_the_binding_for_go_has_itself_is_refused() {
    let sources = [
        include_str!("../../../bindings/go/app.go"),
        include_str!("../../../bindings/go/errors.go"),
        include_str!("../../../bindings/go/extension.go"),
        include_str!("../../../bindings/go/extension_computed.go"),
        include_str!("../../../bindings/go/host.go"),
        include_str!("../../../bindings/go/node.go"),
        include_str!("../../../bindings/go/property.go"),
        include_str!("../../../bindings/go/signal.go"),
    ];
    let lines = sources.iter().flat_map(|source| source.lines());
    let declared = lines.filter_map(|line| {
        let mut words = line.split([' ', '(', '[']);
        let is_one = matches!(words.next(), Some("type" | "func" | "const" | "var"));
        words.next().filter(|_| is_one)
    });
    let public: Vec<_> = declared
        .filter(|name| name.starts_with(|c: char| c.is_ascii_uppercase()))
        .collect();
    for expected in ["App", "Auto", "Child", "Map", "NewState", "UI"] {
        assert!(
            public.contains(&expected),
            "{expected} is not in {public:?}"
        );
    }
    for name in public.into_iter().chain(["Post", "Handle"]) {
        let kind = if name == "UI" { "Ui" } else { name };
        let error = error("name = \"Button\"", &format!("name = \"{kind}\""));
        assert!(
            error.starts_with(&format!("kind \"{kind}\": the name must be one")),
            "{error}"
        );
    }
    let property = error("name = \"gap\"", "name = \"bind_gap\"");
    assert!(
        property.contains("does not begin with `bind_`"),
        "{property}"
    );
}

/// Go writes `ID` in capitals, and has no keyword that a name could be.
#[test]
fn a_name_is_spelled_as_go_does_it() {
    let spec = SMALL
        .replace("name = \"gap\"", "name = \"group_id\"")
        .replace("\"gap\"", "\"group_id\"")
        .replace("name = \"Button\"", "name = \"Switch\"");
    let source = go::generate(&Spec::parse(&spec).unwrap());
    for expected in [
        "func (ui UI) Switch() Switch {",
        "func (n Switch) GroupID(value float64) Switch {",
        "func (n Switch) BindGroupID(value Signal[float64]) Switch {",
        "C.nva_switch_set_group_id",
    ] {
        assert!(source.contains(expected), "{expected} is not in:\n{source}");
    }
}

#[test]
fn a_name_that_the_binding_for_typescript_has_itself_is_refused() {
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bindings/typescript/src");
    let mut public = Vec::new();
    for entry in std::fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        // What is for extensions is a module of its own, whose names no kind comes to.
        if ["generated.ts", "extension.ts"]
            .map(Some)
            .contains(&path.file_name().and_then(|n| n.to_str()))
        {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        public.extend(text.lines().filter_map(|line| {
            let mut words = line.strip_prefix("export ")?.split_whitespace();
            let keyword = words.find(|word| !["abstract", "declare"].contains(word))?;
            let name = words.next()?;
            let name = name.split(|c: char| !c.is_alphanumeric()).next()?;
            // And no list of names, which are declared elsewhere.
            let is_a_type = ["class", "type", "interface"].contains(&keyword) && !name.is_empty();
            is_a_type.then(|| name.to_owned())
        }));
    }
    for expected in ["Application", "Node", "Signal", "State", "Handler"] {
        assert!(
            public.iter().any(|name| name == expected),
            "{expected} is not in {public:?}"
        );
    }
    for kind in public
        .iter()
        .map(String::as_str)
        .chain(["Quit", "State", "Then"])
    {
        let error = error("name = \"Button\"", &format!("name = \"{kind}\""));
        assert!(
            error.starts_with(&format!("kind \"{kind}\": the name must be one")),
            "{error}"
        );
    }
    for property in [
        "then",
        "constructor",
        "scroll_to",
        "context_menu",
        "on_click",
    ] {
        let error = error("name = \"gap\"", &format!("name = \"{property}\""));
        assert!(
            error.starts_with(&format!("property \"{property}\": the name must be one")),
            "{error}"
        );
    }
}

/// JavaScript takes a reserved word as the name of a method, so none gets a `_`.
#[test]
fn a_name_is_spelled_as_typescript_does_it() {
    let spec = SMALL
        .replace("name = \"gap\"", "name = \"group_id\"")
        .replace("\"gap\"", "\"group_id\"")
        .replace("name = \"padding\"", "name = \"export\"")
        .replace("[\"padding\"]", "[\"export\"]")
        .replace("name = \"Button\"", "name = \"Switch\"")
        .replace("name = \"start\"", "name = \"space_between\"");
    let spec = Spec::parse(&spec).unwrap();
    let source = typescript::generate(&spec);
    for expected in [
        "  switch(): Switch {",
        "export class Switch extends Node {",
        "  groupId(value: Property<number>): this {",
        "  export(value: Property<Insets>): this {",
        "  onClick(handler: Handler): this {",
        "export type Align = \"space-between\";",
        "  switchSetGroupId: (node: bigint, value: number) => number;",
    ] {
        assert!(source.contains(expected), "{expected} is not in:\n{source}");
    }
    let table = typescript::generate_table(&spec);
    let expected = "{\"switchSetGroupId\", NATIVANE_NUMBER, {.number_ = nva_switch_set_group_id}},";
    assert!(table.contains(expected), "{table}");
}

#[test]
fn each_function_of_a_kind_is_in_the_table_of_the_addon_once() {
    let spec = Spec::parse(NATIVANE).unwrap();
    let table = typescript::generate_table(&spec);
    // One without a shape for what it takes would be an `#error`.
    assert!(!table.contains("#error"), "{table}");
    let sections = nativane_bindgen::c_abi::sections(&spec);
    let of_kinds = sections
        .iter()
        .filter(|section| spec.kinds.iter().any(|kind| kind.name == section.title));
    let mut count = 0;
    for function in of_kinds.flat_map(|section| &section.functions) {
        let entry = format!("= {}}}}},", function.name);
        assert_eq!(table.matches(&entry).count(), 1, "{}", function.name);
        count += 1;
    }
    assert!(count > 100, "{count}");
    // No two have the same name in JavaScript.
    let names: Vec<_> = table
        .lines()
        .filter_map(|line| line.strip_prefix("    {\""))
        .filter_map(|line| line.split('"').next())
        .collect();
    let different: std::collections::HashSet<_> = names.iter().collect();
    assert_eq!(names.len(), different.len());
}

#[test]
fn the_kinds_that_can_take_the_focus_are_marked() {
    let spec = Spec::parse(NATIVANE).unwrap();
    let marked = spec.kinds.iter().filter(|kind| kind.focusable);
    let marked: Vec<_> = marked.map(|kind| kind.name.as_str()).collect();
    assert_eq!(
        marked,
        [
            "Tabs",
            "Button",
            "TextInput",
            "TextArea",
            "Checkbox",
            "Toggle",
            "Slider",
            "Select",
            "RadioGroup",
            "Table",
            "List",
            "NativeHost"
        ]
    );
}

/// The compiler checks the rest, and the tests of `nativane` what it does.
#[test]
fn the_binding_has_only_the_methods_that_fit_a_kind() {
    let methods = |spec: &str, kind: &str| {
        let source = rust_binding::generate(&Spec::parse(spec).unwrap()).unwrap();
        assert!(source.starts_with("// @generated by nativane-bindgen"));
        methods(&source, kind).join(" ")
    };
    // It is not in the group `item`, so it is a root like a Window.
    assert_eq!(methods(SMALL, "Button"), "gap padding on_click node_id");
    let focusable = SMALL.replacen(
        "children = \"none\"",
        "children = \"any\"\nfocusable = true",
        1,
    );
    assert_eq!(
        methods(&focusable, "Button"),
        "gap padding on_click child children insert clear focus node_id"
    );
    let item = SMALL.replacen("name = \"box\"", "name = \"item\"", 1);
    let item = item.replacen("groups = [\"box\"]", "groups = [\"item\"]", 1);
    assert_eq!(
        methods(&item, "Button"),
        "gap padding on_click scroll_into_view detach destroy node_id"
    );
    assert_eq!(
        methods(NATIVANE, "Window"),
        "id visible accessible_label accessible_description title width height \
         on_close_requested on_closed child close node_id"
    );
    assert_eq!(
        methods(NATIVANE, "Dialog"),
        "id visible accessible_label accessible_description title width height \
         on_close_requested on_closed child close open node_id"
    );
    // Nobody closes it but the user, with an answer, so it can be taken back.
    assert_eq!(
        methods(NATIVANE, "Message"),
        "id visible accessible_label accessible_description title text confirm reject cancel \
         on_confirm on_reject on_cancel open destroy node_id"
    );
    assert_eq!(
        methods(NATIVANE, "SaveDialog"),
        "id visible accessible_label accessible_description title extensions file_name \
         on_confirm on_cancel open destroy node_id"
    );
    assert_eq!(
        methods(NATIVANE, "Ui"),
        "window dialog message open_dialog save_dialog column row grid scroll_view tabs tab label \
         button text_input text_area checkbox toggle slider progress_bar image select radio_group table table_column separator menu menu_item \
         list native_host"
    );
    // It is not in the group `item`, but can be in a Table.
    assert_eq!(
        methods(NATIVANE, "TableColumn"),
        "id visible accessible_label accessible_description text width grow text_align sort \
         on_click detach destroy node_id"
    );
}

#[test]
fn a_property_may_be_spelled_differently_in_the_api() {
    let spelled = "name = \"gap\"\nspelled = \"value\"";
    let spec = Spec::parse(&SMALL.replacen("name = \"gap\"", spelled, 1)).unwrap();
    let gap = spec.property("gap").expect("the entry keeps its name");
    assert_eq!((gap.key.as_str(), gap.name.as_str()), ("gap", "value"));
    let padding = spec.property("padding").unwrap();
    assert_eq!(
        (padding.key.as_str(), padding.name.as_str()),
        ("padding", "padding")
    );

    let core = rust_core::generate(&spec).unwrap();
    assert!(core.contains("PropertyId::Gap => \"value\""), "{core}");
    let binding = rust_binding::generate(&spec).unwrap();
    assert!(binding.contains("fn value("), "{binding}");
    assert!(!binding.contains("fn gap("), "{binding}");
    assert!(
        binding.contains("PropertyId::Gap, value.into_property()"),
        "{binding}"
    );
}

#[test]
fn an_edit_event_carries_a_spelled_property_under_its_spelling() {
    let spec = SMALL
        .replacen("name = \"gap\"", "name = \"gap\"\nspelled = \"value\"", 1)
        .replacen(
            "name = \"click\" }",
            "name = \"click\", property = \"gap\" }",
            1,
        );
    let spec = Spec::parse(&spec).unwrap();
    let payload = spec.kinds[0].events[0].payload.clone().unwrap();
    assert_eq!(payload.name, "value");
    assert_eq!(payload.property.as_deref(), Some("gap"));
}

#[test]
fn a_kind_has_each_spelling_once() {
    let message = error("name = \"gap\"", "name = \"gap\"\nspelled = \"padding\"");
    assert_eq!(
        message,
        "kind \"Button\", property \"padding\": duplicate name"
    );
}

#[test]
fn a_spelling_is_checked_like_a_name() {
    for spelled in ["Value", "type", "on_value"] {
        let to = format!("name = \"gap\"\nspelled = \"{spelled}\"");
        let message = error("name = \"gap\"", &to);
        assert!(message.contains("property \"gap\""), "{spelled}: {message}");
    }
}

#[test]
fn a_name_that_the_binding_for_csharp_has_itself_is_refused() {
    let src = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../bindings/csharp/src/Nativane"
    );
    let mut types = Vec::new();
    for entry in std::fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        if !file.ends_with(".cs") || file.ends_with(".g.cs") {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        // Those of the namespace, which are not indented.
        types.extend(text.lines().filter_map(|line| {
            let first = line.split_whitespace().next()?;
            if line.starts_with(' ') || !["public", "internal"].contains(&first) {
                return None;
            }
            let mut words = line.split_whitespace();
            words.find(|word| ["class", "struct", "interface", "enum"].contains(word))?;
            let name = words.next()?;
            let name = name.split(|c: char| !c.is_alphanumeric()).next()?;
            Some(name.to_owned())
        }));
    }
    // A part of a kind, such as what `Table` has for records, is no name besides it.
    let generated = std::fs::read_to_string(format!("{src}/Generated.g.cs")).unwrap();
    types.retain(|name| !generated.contains(&format!(" partial class {name} : Node, ")));
    for expected in [
        "App", "Calls", "Node", "Signal", "State", "Length", "Records",
    ] {
        assert!(
            types.iter().any(|name| name == expected),
            "{expected} is not in {types:?}"
        );
    }
    // Besides those types: what `Ui` and every object have, a kind that has a property
    // or an event of its own name, and the interface of what a Table takes.
    for kind in types.iter().map(String::as_str).chain([
        "Quit",
        "GetType",
        "Padding",
        "OnClick",
        "ITableChild",
    ]) {
        let error = error("name = \"Button\"", &format!("name = \"{kind}\""));
        assert!(
            error.starts_with(&format!("kind \"{kind}\": the name must be one")),
            "{error}"
        );
    }
    for property in [
        "equals",
        "to_string",
        "handle",
        "ui",
        "scroll_to",
        "context_menu",
        "on_click",
    ] {
        let error = error("name = \"gap\"", &format!("name = \"{property}\""));
        assert!(
            error.starts_with(&format!("property \"{property}\": the name must be one")),
            "{error}"
        );
    }
}

#[test]
fn a_name_is_spelled_as_csharp_does_it() {
    let spec = SMALL
        .replace("name = \"gap\"", "name = \"group_id\"")
        .replace("\"gap\"", "\"group_id\"")
        .replace("name = \"Button\"", "name = \"Switch\"")
        .replace("name = \"start\"", "name = \"space_between\"");
    let source = csharp::generate(&Spec::parse(&spec).unwrap());
    for expected in [
        "public Switch Switch([CallerFilePath]",
        "public sealed unsafe partial class Switch : Node",
        "public Switch GroupId(double value, ",
        "public Switch GroupId(Signal<double> signal, ",
        "public Switch Padding(Insets value, ",
        "public Switch Padding(double value, ",
        "public Switch OnClick(Action handler, ",
        "public Switch OnClick(Func<Task> handler, ",
        "SpaceBetween = 1,",
    ] {
        assert!(source.contains(expected), "{expected} is not in:\n{source}");
    }
}

#[test]
fn each_function_of_the_library_is_declared_in_csharp_once() {
    let spec = Spec::parse(NATIVANE).unwrap();
    let native = csharp::generate_native(&spec);
    // One with a type that the binding has none for would be an `#error`.
    assert!(!native.contains("#error"), "{native}");
    let mut sections = nativane_bindgen::c_abi::sections(&spec);
    sections.extend(nativane_bindgen::c_abi::gtk_sections());
    sections.extend(nativane_bindgen::c_abi::win32_sections());
    sections.extend(nativane_bindgen::c_abi::appkit_sections());
    for constant in [
        "internal const double Auto = -1e300;",
        "internal const int Thread = -4;",
        "internal const int Callback = -16;",
    ] {
        assert!(native.contains(constant), "{constant} is not in:\n{native}");
    }
    for function in sections.iter().flat_map(|section| &section.functions) {
        let declared = format!(" {}(", function.name);
        assert_eq!(native.matches(&declared).count(), 1, "{}", function.name);
    }
}

/// The .NET types that the hand-written code names, which a type of the namespace hides,
/// and what `Ui` has for the binding alone.
#[test]
fn a_name_that_hides_what_the_binding_for_csharp_uses_is_refused() {
    for kind in [
        "Given",
        "Ended",
        "Exception",
        "Environment",
        "Console",
        "Volatile",
        "Interlocked",
        "Encoding",
        "GC",
        "GCHandle",
        "Marshal",
        "StackTrace",
        "CultureInfo",
    ] {
        let error = error("name = \"Button\"", &format!("name = \"{kind}\""));
        assert!(
            error.starts_with(&format!("kind \"{kind}\": the name must be one")),
            "{error}"
        );
    }
}

/// The members of the classes in a file of C#, each with the name of its class.
fn csharp_members(text: &str) -> Vec<(String, String)> {
    let word = |text: &str| {
        let text = text.trim_end();
        // Without the type parameters of a method.
        let text = match text.ends_with('>') {
            true => text.rsplit_once('<').map_or(text, |(name, _)| name),
            false => text,
        };
        let name = text.rsplit(|c: char| !c.is_alphanumeric()).next();
        name.unwrap_or_default().to_owned()
    };
    let access = |line: &str| {
        ["public ", "internal ", "private "]
            .iter()
            .any(|of| line.starts_with(of))
    };
    let mut class = String::new();
    let mut members = Vec::new();
    for line in text.lines() {
        if access(line) {
            let mut words = line.split_whitespace();
            class = match words.find(|w| ["class", "struct", "interface", "enum"].contains(w)) {
                Some(_) => word(
                    words
                        .next()
                        .unwrap_or_default()
                        .split('(')
                        .next()
                        .unwrap_or(""),
                ),
                None => String::new(),
            };
        } else if let Some(line) = line.strip_prefix("    ").filter(|line| access(line)) {
            let end = line.find(['(', '=', ';', '{']).unwrap_or(line.len());
            members.push((class.clone(), word(&line[..end])));
        }
    }
    members
}

/// So that whoever adds a member to `Ui` or to a handle cannot forget to refuse its name.
#[test]
fn a_member_of_a_class_of_the_binding_for_csharp_is_no_name_of_the_spec() {
    let src = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../bindings/csharp/src/Nativane"
    );
    let spec = Spec::parse(NATIVANE).unwrap();
    // The methods that come from the spec itself.
    let pascal = |name: &str| -> String {
        let words = name.split('_').map(|word| {
            let (first, rest) = word.split_at(1);
            first.to_uppercase() + rest
        });
        words.collect()
    };
    let of_spec: Vec<String> = spec
        .properties
        .iter()
        .map(|property| pascal(&property.name))
        .chain(
            spec.events
                .iter()
                .map(|event| format!("On{}", pascal(&event.name))),
        )
        .chain(spec.kinds.iter().map(|kind| kind.name.clone()))
        .collect();
    let mut of_ui = Vec::new();
    let mut of_handles = Vec::new();
    for entry in std::fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "cs") {
            continue;
        }
        for (class, member) in csharp_members(&std::fs::read_to_string(path).unwrap()) {
            // A constructor has the name of its class, and a private field none of the spec.
            if class == member || !member.starts_with(|c: char| c.is_ascii_uppercase()) {
                continue;
            }
            if class == "Ui" {
                of_ui.push(member);
            } else if class == "Node" || spec.kinds.iter().any(|kind| kind.name == class) {
                of_handles.push(member);
            }
        }
    }
    for (members, expected) in [
        (&of_ui, ["State", "Quit", "ReleaseLater"]),
        (&of_handles, ["Handle", "Child", "ScrollTo"]),
    ] {
        for expected in expected {
            assert!(
                members.iter().any(|name| name == expected),
                "{expected} is not in {members:?}"
            );
        }
    }
    // `State` is no kind of the spec, but what `Ui` has by hand may be a method of one.
    for kind in of_ui
        .iter()
        .filter(|name| !spec.kinds.iter().any(|k| k.name == **name))
    {
        let error = error("name = \"Button\"", &format!("name = \"{kind}\""));
        assert!(
            error.starts_with(&format!("kind \"{kind}\": the name must be one")),
            "{error}"
        );
    }
    for member in of_handles.iter().filter(|name| !of_spec.contains(name)) {
        let property = member
            .char_indices()
            .fold(String::new(), |mut out, (at, c)| {
                if c.is_ascii_uppercase() && at > 0 {
                    out.push('_');
                }
                out.push(c.to_ascii_lowercase());
                out
            });
        let error = error("name = \"gap\"", &format!("name = \"{property}\""));
        assert!(
            error.starts_with(&format!("property \"{property}\": the name must be one")),
            "{error}"
        );
    }
}

/// `Options` takes what `Children` does: any sequence.
#[test]
fn a_list_of_texts_is_any_sequence_in_csharp() {
    let source = csharp::generate(&Spec::parse(NATIVANE).unwrap());
    let expected = "public Select Options(IEnumerable<string> value, ";
    assert!(source.contains(expected), "{expected} is not in the source");
}
