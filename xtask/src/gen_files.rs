//! `cargo xtask gen`: writes the generated files of the workspace.

use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use nativane_bindgen::extension::Extension;
use nativane_bindgen::{
    Spec, blood, blood_every, c_header, c_tests, cpp, cpp_every, csharp, csharp_every, go,
    go_every, guides, notes, own_control, python, python_every, reference, rust_binding, rust_core,
    rust_every, rust_ffi, typescript, typescript_every, update,
};

const SPEC: &str = "spec/nativane.toml";
const README: &str = "README.md";
const CORE: &str = "crates/nativane-core/src/generated.rs";
const RUST: &str = "crates/nativane/src/generated.rs";
const FFI: &str = "crates/nativane-ffi/src/generated.rs";
const HEADER: &str = "crates/nativane-ffi/include/nativane.h";
const GTK_HEADER: &str = "crates/nativane-ffi/include/nativane_gtk.h";
const WIN32_HEADER: &str = "crates/nativane-ffi/include/nativane_win32.h";
const APPKIT_HEADER: &str = "crates/nativane-ffi/include/nativane_appkit.h";
const C_TESTS: &str = "crates/nativane-ffi/tests/c/every.h";
const EVERY: &str = "crates/nativane-conformance/src/bin/nativane-binding/every.rs";
const CPP: &str = "bindings/cpp/include/nativane/generated.hpp";
const CPP_EVERY: &str = "bindings/cpp/conformance/every.hpp";
const PYTHON_ABI: &str = "bindings/python/src/nativane/_abi.py";
const PYTHON: &str = "bindings/python/src/nativane/_widgets.py";
const PYTHON_EVERY: &str = "bindings/python/conformance/every.py";
const GO: &str = "bindings/go/generated.go";
/// A module of Go has only what is in its own directory, so it has a copy.
const GO_HEADER: &str = "bindings/go/nativane.h";
const GO_EVERY: &str = "bindings/go/conformance/every.go";
const TYPESCRIPT: &str = "bindings/typescript/src/generated.ts";
const TYPESCRIPT_ADDON: &str = "bindings/typescript/native/generated.c";
const TYPESCRIPT_EVERY: &str = "bindings/typescript/conformance/every.ts";
const CSHARP_ABI: &str = "bindings/csharp/src/Nativane/Native.g.cs";
const CSHARP: &str = "bindings/csharp/src/Nativane/Generated.g.cs";
/// What every handle of an extension has as a NativeHost has it.
const CSHARP_EXTENSION: &str = "bindings/csharp/src/Nativane/Extensions/Extension.g.cs";
const CSHARP_EVERY: &str = "bindings/csharp/conformance/Every.g.cs";
const BLOOD: &str = "bindings/blood/generated.blood";
/// A package of Blood is fetched without what is outside of its directory.
const BLOOD_HEADER: &str = "bindings/blood/nativane.h";
const BLOOD_EVERY: &str = "bindings/blood/conformance/every.blood";
/// Where the skill is, and the copy that is compiled into the command: a package
/// of Cargo has only what is in its own directory.
const SKILL: &str = "skills/nativane/";
const CLI_SKILL: &str = "crates/nativane-cli/skill/";

/// Our own extensions: the description of each, the directory of its files, and that of
/// its module for Go, which the tests of the binding only see if it is within that.
const EXTENSIONS: &[(&str, &str, &str)] = &[
    (
        "bindings/extension-test/extension.toml",
        "bindings/extension-test",
        "bindings/go/internal/extensiontest",
    ),
    (
        "extensions/sample/extension.toml",
        "extensions/sample",
        "extensions/sample/go",
    ),
    (
        "extensions/canvas/extension.toml",
        "extensions/canvas",
        "extensions/canvas/go",
    ),
    (
        "extensions/browser/extension.toml",
        "extensions/browser",
        "extensions/browser/go",
    ),
    // Descriptions that are only compiled.
    (
        "bindings/extension-shapes/bare/extension.toml",
        "bindings/extension-shapes/bare",
        "bindings/go/internal/shapes/bare",
    ),
    (
        "bindings/extension-shapes/awkward/extension.toml",
        "bindings/extension-shapes/awkward",
        "bindings/go/internal/shapes/gauge2",
    ),
];

/// The API spec.
pub fn spec(root: &Path) -> Result<Spec, String> {
    let text = fs::read_to_string(root.join(SPEC)).map_err(|e| format!("{SPEC}: {e}"))?;
    Spec::parse(&text).map_err(|e| format!("{SPEC}: {e}"))
}

/// Brings the generated files below `root` up to date, or with `check` only
/// looks at them. Besides the spec, the skill for coding agents takes text and
/// code from files there, the README takes the state of the project, and the
/// guides take code from their programs. A link of a guide that leads nowhere
/// is an error. Returns the paths that were out of date.
pub fn run(root: &Path, check: bool) -> Result<Vec<String>, Box<dyn Error>> {
    let spec = spec(root)?;
    let outputs = [
        (CORE, rust_core::generate(&spec)?),
        (RUST, rust_binding::generate(&spec)?),
        (FFI, rust_ffi::generate(&spec)?),
        (HEADER, c_header::generate(&spec)),
        (GTK_HEADER, c_header::generate_gtk()),
        (WIN32_HEADER, c_header::generate_win32()),
        (APPKIT_HEADER, c_header::generate_appkit()),
        (C_TESTS, c_tests::generate(&spec)),
        (EVERY, rust_every::generate(&spec)?),
        (CPP, cpp::generate(&spec)),
        (CPP_EVERY, cpp_every::generate(&spec)),
        (PYTHON_ABI, python::generate_abi(&spec)),
        (PYTHON, python::generate_widgets(&spec)),
        (PYTHON_EVERY, python_every::generate(&spec)),
        (GO, go::generate(&spec)),
        (GO_HEADER, c_header::generate(&spec)),
        (GO_EVERY, go_every::generate(&spec)),
        (TYPESCRIPT, typescript::generate(&spec)),
        (TYPESCRIPT_ADDON, typescript::generate_table(&spec)),
        (TYPESCRIPT_EVERY, typescript_every::generate(&spec)),
        (CSHARP_ABI, csharp::generate_native(&spec)),
        (CSHARP, csharp::generate(&spec)),
        (CSHARP_EXTENSION, csharp::generate_extension(&spec)),
        (CSHARP_EVERY, csharp_every::generate(&spec)),
        (BLOOD, blood::generate(&spec)),
        (BLOOD_HEADER, c_header::generate(&spec)),
        (BLOOD_EVERY, blood_every::generate(&spec)),
    ];
    let read = |path: &str| fs::read_to_string(root.join(path));
    let skill = reference::generate(&spec, &read)?;
    let pages = reference::generate_pages(&spec, &read)?;
    let file = |path| read(path).map_err(|e| format!("{path}: {e}"));
    let readme = notes::readme(&file(README)?, &file(notes::STATE)?)
        .map_err(|e| format!("{README}: {e}"))?;

    let outputs: Vec<(String, String)> = outputs
        .into_iter()
        .chain(skill)
        .chain(pages)
        .chain([(README, readme)])
        .map(|(path, content)| (path.to_owned(), content))
        .collect();
    let guides = guides(root, &outputs)?;
    // The skill has the guide on own controls, made from it once it is filled.
    let own_control = match guides.iter().find(|(path, _)| path == own_control::GUIDE) {
        Some((_, guide)) => own_control::generate(guide, &read)?,
        None => Vec::new(),
    };

    let own_control = own_control
        .into_iter()
        .map(|(path, content)| (path.to_owned(), content));
    let mut outputs: Vec<(String, String)> = outputs
        .into_iter()
        .chain(guides)
        .chain(own_control)
        .collect();
    let copies: Vec<(String, String)> = outputs
        .iter()
        .filter_map(|(path, content)| {
            let file = path.strip_prefix(SKILL)?;
            Some((format!("{CLI_SKILL}{file}"), content.clone()))
        })
        .collect();
    outputs.extend(copies);

    for one in EXTENSIONS {
        outputs.extend(extension(root, one)?);
    }
    Ok(update(root, outputs, check)?)
}

/// The files of our own extension, each with its path.
fn extension(
    root: &Path,
    &(description, directory, go): &(&str, &str, &str),
) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let text = fs::read_to_string(root.join(description));
    let text = text.map_err(|e| format!("{description}: {e}"))?;
    let files = Extension::parse(&text)
        .map_err(|e| format!("{description}: {e}"))?
        .files()
        .map_err(|e| format!("{description}: {e}"))?;
    let place = |path: String| match path.strip_prefix("go/") {
        Some(file) => format!("{go}/{file}"),
        None => format!("{directory}/{path}"),
    };
    Ok(files
        .into_iter()
        .map(|(path, content)| (place(path), content))
        .collect())
}

/// The guides with their code, each with its path. Their links may lead to
/// `generated` files, which are looked at as they are going to be.
fn guides(
    root: &Path,
    generated: &[(String, String)],
) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let read = |path: &str| match generated.iter().find(|(name, _)| name == path) {
        Some((_, content)) => Ok(content.clone()),
        None => fs::read_to_string(root.join(path)),
    };
    let entries = match fs::read_dir(root.join(guides::GUIDES)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", guides::GUIDES).into()),
    };
    let mut names = Vec::new();
    for entry in entries {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.ends_with(".md") && name != guides::CONTENTS {
            names.push(format!("{}/{name}", guides::GUIDES));
        }
    }
    names.sort();
    let mut filled = Vec::new();
    for path in names {
        let text = read(&path).map_err(|e| format!("{path}: {e}"))?;
        let content = guides::fill(&path, &text, &read)?;
        let exists = |target: &str| {
            generated.iter().any(|(name, _)| name == target) || root.join(target).exists()
        };
        guides::check_links(&path, &content, &read, &exists)?;
        filled.push((path, content));
    }
    // These pages are no guides, but their links are looked at too.
    let is_page = |path: &str| reference::PAGES.iter().any(|(_, page)| *page == path);
    for (page, content) in generated.iter().filter(|(path, _)| is_page(path)) {
        let exists = |target: &str| {
            generated.iter().any(|(name, _)| name == target) || root.join(target).exists()
        };
        guides::check_links(page, content, &read, &exists)?;
    }
    let path = format!("{}/{}", guides::GUIDES, guides::CONTENTS);
    match read(&path) {
        Ok(text) => {
            let content = guides::contents(&path, &text, &filled)?;
            let exists = |target: &str| {
                generated.iter().any(|(name, _)| name == target) || root.join(target).exists()
            };
            guides::check_links(&path, &content, &read, &exists)?;
            filled.push((path, content));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{path}: {e}").into()),
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 58] = [
        CORE,
        RUST,
        FFI,
        HEADER,
        GTK_HEADER,
        WIN32_HEADER,
        APPKIT_HEADER,
        C_TESTS,
        EVERY,
        CPP,
        CPP_EVERY,
        PYTHON_ABI,
        PYTHON,
        PYTHON_EVERY,
        GO,
        GO_HEADER,
        GO_EVERY,
        TYPESCRIPT,
        TYPESCRIPT_ADDON,
        TYPESCRIPT_EVERY,
        CSHARP_ABI,
        CSHARP,
        CSHARP_EXTENSION,
        CSHARP_EVERY,
        BLOOD,
        BLOOD_HEADER,
        BLOOD_EVERY,
        "skills/nativane/SKILL.md",
        "skills/nativane/reference/rust.md",
        "skills/nativane/reference/cpp.md",
        "skills/nativane/reference/python.md",
        "skills/nativane/reference/go.md",
        "skills/nativane/reference/typescript.md",
        "skills/nativane/reference/csharp.md",
        "docs/install-cpp.md",
        "docs/extensions.md",
        "extensions/canvas/skills/nativane-canvas/making.md",
        "extensions/browser/skills/nativane-browser/using.md",
        README,
        "skills/nativane/reference/own-control-rust.md",
        "skills/nativane/reference/own-control-cpp.md",
        "skills/nativane/reference/own-control-python.md",
        "skills/nativane/reference/own-control-go.md",
        "skills/nativane/reference/own-control-typescript.md",
        "skills/nativane/reference/own-control-csharp.md",
        "crates/nativane-cli/skill/SKILL.md",
        "crates/nativane-cli/skill/reference/rust.md",
        "crates/nativane-cli/skill/reference/cpp.md",
        "crates/nativane-cli/skill/reference/python.md",
        "crates/nativane-cli/skill/reference/go.md",
        "crates/nativane-cli/skill/reference/typescript.md",
        "crates/nativane-cli/skill/reference/csharp.md",
        "crates/nativane-cli/skill/reference/own-control-rust.md",
        "crates/nativane-cli/skill/reference/own-control-cpp.md",
        "crates/nativane-cli/skill/reference/own-control-python.md",
        "crates/nativane-cli/skill/reference/own-control-go.md",
        "crates/nativane-cli/skill/reference/own-control-typescript.md",
        "crates/nativane-cli/skill/reference/own-control-csharp.md",
    ];

    /// Those, and the files of our extensions.
    fn all() -> Vec<String> {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let of = |one: &(&str, &str, &str)| {
            let files = extension(&repository, one).unwrap();
            files.into_iter().map(|(path, _)| path)
        };
        let extensions = EXTENSIONS.iter().flat_map(of);
        ALL.iter()
            .map(|&path| path.into())
            .chain(extensions)
            .collect()
    }

    fn workspace() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("spec")).unwrap();
        for file in ALL.iter().filter(|file| **file != README) {
            fs::create_dir_all(root.path().join(file).parent().unwrap()).unwrap();
        }
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let copy = |file: &str| {
            let to = root.path().join(file);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(repository.join(file), to).unwrap();
        };
        // What a text in this directory links to, but for the skill, which is generated.
        let linked = |directory: &str, text: &str| {
            for link in guides::links(text) {
                let link = link.split('#').next().unwrap_or_default();
                let target = repository.join(directory).join(link);
                let to = root.path().join(directory).join(link);
                if link.contains("../skills") || link.contains("://") || link.is_empty() {
                    continue;
                }
                if target.is_dir() {
                    fs::create_dir_all(to).unwrap();
                } else {
                    fs::create_dir_all(to.parent().unwrap()).unwrap();
                    fs::copy(target, to).unwrap();
                }
            }
        };
        copy(SPEC);
        EXTENSIONS
            .iter()
            .for_each(|(description, _, _)| copy(description));
        for (template, _) in reference::FILES {
            copy(template);
            let text = fs::read_to_string(repository.join(template)).unwrap();
            reference::sources(&text).for_each(copy);
        }
        for kind in spec(&repository).unwrap().kinds {
            copy(&format!("{}/{}.md", notes::NOTES, kind.name));
        }
        // The guides with their programs, and what they link to.
        copy(&format!("{}/{}", guides::GUIDES, guides::CONTENTS));
        for name in guides::ORDER {
            let guide = format!("{}/{name}.md", guides::GUIDES);
            copy(&guide);
            // The programs, and the other files that the guide takes in. One whose
            // code is all from elsewhere has no directory.
            for file in fs::read_dir(repository.join(guides::GUIDES).join(name))
                .into_iter()
                .flatten()
            {
                let file = file.unwrap().file_name().into_string().unwrap();
                copy(&format!("{}/{name}/{file}", guides::GUIDES));
            }
            let text = fs::read_to_string(repository.join(&guide)).unwrap();
            guides::sources(&text).for_each(copy);
            linked(guides::GUIDES, &text);
        }
        for (template, page) in reference::PAGES {
            copy(template);
            let text = fs::read_to_string(repository.join(template)).unwrap();
            reference::sources(&text).for_each(copy);
            linked(Path::new(page).parent().unwrap().to_str().unwrap(), &text);
        }
        let (begin, end) = notes::README_MARKS;
        fs::write(root.path().join(README), format!("{begin}\n{end}\n")).unwrap();
        root
    }

    #[test]
    fn check_reports_stale_files_and_changes_nothing() {
        let root = workspace();
        let file = root.path().join(CORE);

        assert_eq!(run(root.path(), true).unwrap(), all());
        assert!(!file.exists());

        fs::write(&file, "old").unwrap();
        assert_eq!(run(root.path(), true).unwrap(), all());
        assert_eq!(fs::read_to_string(&file).unwrap(), "old");
    }

    #[test]
    fn gen_writes_files_that_then_pass_the_check() {
        let root = workspace();
        assert_eq!(run(root.path(), false).unwrap(), all());
        assert!(run(root.path(), true).unwrap().is_empty());
        assert!(run(root.path(), false).unwrap().is_empty());
    }

    #[test]
    fn a_kind_without_notes_is_an_error_naming_the_file() {
        let root = workspace();
        let notes = "docs/reference/kinds/Button.md";
        fs::remove_file(root.path().join(notes)).unwrap();
        let error = run(root.path(), false).unwrap_err().to_string();
        assert!(error.starts_with(notes), "{error}");

        fs::write(root.path().join(notes), "A `{on:nothing}`.\n").unwrap();
        let error = run(root.path(), false).unwrap_err().to_string();
        assert!(error.starts_with(notes), "{error}");
    }

    #[test]
    fn a_guide_is_stale_until_it_has_its_code_and_a_dead_link_is_an_error() {
        let root = workspace();
        run(root.path(), false).unwrap();
        let guide = root.path().join("docs/guides/form.md");
        let text = fs::read_to_string(&guide).unwrap();

        fs::write(&guide, text.replacen("App::new", "App::old", 1)).unwrap();
        assert_eq!(run(root.path(), true).unwrap(), ["docs/guides/form.md"]);

        fs::write(&guide, format!("{text}\n[x](records.md#nowhere)\n")).unwrap();
        let error = run(root.path(), false).unwrap_err().to_string();
        assert!(error.contains("records.md#nowhere"), "{error}");
    }

    #[test]
    fn an_invalid_spec_is_an_error_naming_the_file() {
        let root = workspace();
        fs::write(root.path().join(SPEC), "nonsense = 1").unwrap();
        let error = run(root.path(), false).unwrap_err().to_string();
        assert!(error.starts_with(SPEC), "{error}");
    }
}
