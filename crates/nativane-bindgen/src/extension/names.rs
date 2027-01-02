//! Which names a description may use. There is one rule for all languages, as the API is
//! the same in all of them: a name is refused if it is a word of one of the languages, or
//! a name that the generated code or the frame around it uses in one of them.

use std::collections::HashSet;

use super::{DRAW, Extension, go_package};
use crate::rust::snake;
use crate::{SpecError, cpp, go, python, rust_binding, typescript};

/// What a name is of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// A property or a call, which are methods of a handle.
    Method,
    /// A parameter of a call.
    Parameter,
    /// An enum or a kind.
    Type,
    /// A shape, which is a method of what writes a drawing.
    Shape,
    /// What only has to be no word: the package, a value of an enum, an event and its
    /// payload.
    Other,
}

/// The words of each language that are not in the lists of the generators of the core,
/// and those lists.
const WORDS: &[(&str, &[&str])] = &[
    (
        "a word of C",
        &[
            "alignas",
            "alignof",
            "asm",
            "auto",
            "bool",
            "break",
            "case",
            "char",
            "const",
            "constexpr",
            "continue",
            "default",
            "do",
            "double",
            "else",
            "enum",
            "extern",
            "false",
            "float",
            "for",
            "fortran",
            "goto",
            "if",
            "inline",
            "int",
            "long",
            "nullptr",
            "register",
            "restrict",
            "return",
            "short",
            "signed",
            "sizeof",
            "static",
            "static_assert",
            "struct",
            "switch",
            "thread_local",
            "true",
            "typedef",
            "typeof",
            "typeof_unqual",
            "union",
            "unsigned",
            "void",
            "volatile",
            "while",
        ],
    ),
    ("a word of C++", cpp::KEYWORDS),
    ("a word of C++", &["final", "import", "module", "override"]),
    ("a word of Python", python::KEYWORDS),
    (
        "a word of Python",
        &["False", "None", "True", "_", "case", "match", "type"],
    ),
    ("a word of Go", go::KEYWORDS),
    ("a word of Rust", rust_binding::KEYWORDS),
    (
        "a word of Rust",
        &["Self", "macro_rules", "raw", "safe", "union"],
    ),
    ("a word of TypeScript", typescript::KEYWORDS),
];

/// Names that the generated code or the frame uses, for a method of a handle. Those that
/// the frames have as methods the generators of the core know.
const METHODS: &[(&str, &[&str])] = &[
    ("a name that the code for Rust uses", &["widget_address"]),
    (
        "a name that the code for C++ uses",
        &[
            "described_name",
            "detail",
            "extension",
            "kind_name",
            "nativane",
            "std",
        ],
    ),
    (
        "a name that the code for Python uses",
        &["builtins", "self"],
    ),
    // With the `_` of a call that only the package uses, these are members of a handle.
    (
        "a name that the code for TypeScript uses",
        &[
            "app", "append", "change", "handle", "insert", "is_node", "is_open", "method", "on",
            "property", "with",
        ],
    ),
    (
        "a macro of <windows.h>, which code for C and C++ has",
        &["far", "interface", "near", "small"],
    ),
];

/// The same for a parameter of a call.
const PARAMETERS: &[(&str, &[&str])] = &[
    (
        "a name that the code for Go uses",
        &["append", "float64", "int32", "len", "nativane", "s"],
    ),
    (
        "a name that the code for Python uses",
        &["builtins", "self"],
    ),
    ("a name that the code for C uses", &["int32_t", "size_t"]),
    (
        "a macro of <windows.h>, which code for C and C++ has",
        &["far", "interface", "near", "small"],
    ),
];

/// The same for a shape.
const SHAPES: &[(&str, &[&str])] = &[
    ("a name that the code for Rust uses", &["fmt"]),
    ("a name that the code for C++ uses", &["nativane", "std"]),
    ("a name that the code for Python uses", &["builtins"]),
    (
        "a macro of <windows.h>, which code for C and C++ has",
        &["far", "interface", "near", "small"],
    ),
];

/// The same for an enum or a kind, as it is written and in `snake_case`.
const TYPES: &[(&str, &[&str])] = &[
    (
        "a name that the generated code uses",
        &[
            "binding",
            "c_abi",
            "error",
            "generated",
            "given",
            "last_error",
            "part",
            "version",
        ],
    ),
    (
        "a name that the code for Rust uses",
        &[
            "Any",
            "AssertUnwindSafe",
            "Box",
            "CString",
            "Extension",
            "Fn",
            "HashMap",
            "ManuallyDrop",
            "PartFn",
            "Rc",
            "RefCell",
            "Result",
            "ShapeColor",
            "ShapeReader",
            "Vec",
        ],
    ),
    (
        "a name that the code for C++ uses",
        &["detail", "name_of", "nativane", "std"],
    ),
    ("a name that the code for Python uses", &["builtins"]),
    ("a name that the code for Go uses", &["C", "New"]),
    // What the generated code imports from the package `nativane`.
    (
        "a name that the code for TypeScript uses",
        &["Handler", "Property", "Ui"],
    ),
];

/// A name for a package that the generated code has another use for.
const PACKAGES: &[(&str, &[&str])] = &[
    ("the namespace of the library of C++", &["std"]),
    ("a name that the code for Python uses", &["builtins"]),
];

fn taken(entry: &str, name: &str, by: &'static str) -> SpecError {
    SpecError::TakenName {
        entry: entry.to_owned(),
        name: name.to_owned(),
        by,
    }
}

/// Refuses a name that something else has, with the language that has it.
pub(super) fn check(entry: &str, name: &str, role: Role) -> Result<(), SpecError> {
    let own = snake(name);
    let used = match role {
        Role::Method => METHODS,
        Role::Parameter => PARAMETERS,
        Role::Type => TYPES,
        Role::Shape => SHAPES,
        Role::Other => &[],
    };
    for (by, list) in WORDS.iter().chain(used) {
        if list.contains(&name) || list.contains(&own.as_str()) {
            return Err(taken(entry, name, by));
        }
    }
    // What the binding of the core for each language has already, on the frames too.
    let by_core: [Option<&str>; 5] = match role {
        Role::Method => [
            rust_binding::expected_property(name),
            cpp::expected_property(name),
            python::expected_property(name),
            go::expected_property(name),
            typescript::expected_property(name),
        ],
        Role::Type => [
            rust_binding::expected_type(name),
            cpp::expected_type(name),
            python::expected_type(name),
            go::expected_type(name),
            typescript::expected_type(name),
        ],
        Role::Parameter | Role::Shape | Role::Other => [None; 5],
    };
    let languages = [
        "a name that the code for Rust uses",
        "a name that the code for C++ uses",
        "a name that the code for Python uses",
        "a name that the code for Go uses",
        "a name that the code for TypeScript uses",
    ];
    match by_core
        .iter()
        .zip(languages)
        .find(|(found, _)| found.is_some())
    {
        Some((_, by)) => Err(taken(entry, name, by)),
        None => Ok(()),
    }
}

/// Refuses a name for the package, or for the last part of its module of Go, that is a
/// word of a language. `prefix` is the name in `snake_case`.
pub(super) fn package(entry: &str, prefix: &str, module: Option<&str>) -> Result<(), SpecError> {
    for name in [Some(prefix), module.map(go_package)].into_iter().flatten() {
        for (by, list) in WORDS.iter().chain(PACKAGES) {
            if list.contains(&name) {
                return Err(taken(entry, name, by));
            }
        }
    }
    Ok(())
}

/// Refuses two entries that make one name among the functions and types of C, or those of
/// a package of Go, such as a kind `StringFn` next to the type `<prefix>_string_fn`.
pub(super) fn distinct(extension: &Extension) -> Result<(), SpecError> {
    let prefix = extension.prefix();
    let mut in_c: HashSet<String> = ["fn", "i32_fn", "f64_fn", "string_fn", "part_fn"]
        .into_iter()
        .chain(["version", "last_error"])
        .map(|own| format!("{prefix}_{own}"))
        .collect();
    let mut in_go = HashSet::new();
    let in_c_twice = "made twice in the code for C";
    let in_go_twice = "made twice in the code for Go";
    let add = |names: &mut HashSet<String>, entry: &str, name: String, by| match names
        .insert(name.clone())
    {
        true => Ok(()),
        false => Err(taken(entry, &name, by)),
    };
    for one in &extension.enums {
        let entry = format!("enum \"{}\"", one.name);
        let ty = format!("{prefix}_{}", snake(&one.name));
        add(&mut in_go, &entry, go::name(&one.name), in_go_twice)?;
        for value in &one.values {
            let constant = format!("{ty}_{}", value.name).to_uppercase();
            add(&mut in_c, &entry, constant, in_c_twice)?;
            let constant = go::constant(&one.name, &value.name);
            add(&mut in_go, &entry, constant, in_go_twice)?;
        }
        add(&mut in_c, &entry, ty, in_c_twice)?;
    }
    for shape in &extension.shapes {
        let entry = format!("shape \"{}\"", shape.name);
        let constant = format!("{prefix}_shape_{}", shape.name).to_uppercase();
        add(&mut in_c, &entry, constant, in_c_twice)?;
    }
    for kind in extension.kinds.iter().filter(|kind| kind.draws()) {
        let entry = format!("kind \"{}\"", kind.name);
        let types = extension.enums.iter().map(|one| &one.name);
        let types = types.chain(extension.kinds.iter().map(|one| &one.name));
        let own = [
            format!("{}Drawing", kind.name),
            format!("{}Shape", kind.name),
        ];
        let writer = snake(&own[0]);
        let names = types.filter(|name| own.contains(name));
        if let Some(name) = names
            .chain(kind.shapes.iter().filter(|s| **s == writer))
            .next()
        {
            return Err(taken(&entry, name, "made of its name for its drawings"));
        }
        add(
            &mut in_go,
            &entry,
            format!("{}Drawing", go::name(&kind.name)),
            in_go_twice,
        )?;
    }
    for kind in &extension.kinds {
        let entry = format!("kind \"{}\"", kind.name);
        let ty = format!("{prefix}_{}", snake(&kind.name));
        let own = go::name(&kind.name);
        let is_package = extension
            .go
            .as_deref()
            .is_some_and(|module| own.to_lowercase() == go_package(module));
        let new = if is_package {
            "New".to_owned()
        } else {
            format!("New{own}")
        };
        add(&mut in_go, &entry, own, in_go_twice)?;
        add(&mut in_go, &entry, new, in_go_twice)?;
        let methods = [
            "new",
            "widget",
            "free",
            "enter",
            "parts",
            "click_part",
            DRAW,
        ];
        let setters = extension.kind_properties(kind);
        let setters = setters.map(|property| format!("set_{}", property.name));
        let events = kind.events.iter().map(|event| format!("on_{}", event.name));
        let heard = kind.events.iter().filter(|event| event.heard);
        let heard = heard.map(|event| format!("{}_heard", event.name));
        let methods = methods.into_iter().map(str::to_owned).chain(setters);
        let methods = methods.chain(events).chain(heard);
        for method in methods.chain(kind.calls.iter().cloned()) {
            add(&mut in_c, &entry, format!("{ty}_{method}"), in_c_twice)?;
        }
        add(&mut in_c, &entry, ty, in_c_twice)?;
    }
    Ok(())
}
