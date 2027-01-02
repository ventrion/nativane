//! `cargo xtask version`: the version of Nativane, which its crates and packages
//! have in common.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

const WORKSPACE: &str = "Cargo.toml";
const SERVER: &str = "crates/nativane-cli/server.json";
/// The `Cargo.toml` that an author of an extension begins with.
const TEMPLATE: &str = "docs/reference/apps/extension/Cargo.toml";
/// The extensions that are released with Nativane, each in a directory of its own.
const EXTENSIONS: &str = "extensions";

/// A file, and what is before the version there, from the beginning of a line. The
/// version goes up to the next `"`, space or `<`.
const PLACES: [(&str, &str); 7] = [
    // First, as this is the version that the others have to have.
    (WORKSPACE, "version = \""),
    ("bindings/python/pyproject.toml", "version = \""),
    ("bindings/cpp/CMakeLists.txt", "project(nativane VERSION "),
    // That of the package for C#, whose suffix stays: `alpha` while it is experimental.
    (
        "bindings/csharp/src/Nativane/Nativane.csproj",
        "    <VersionPrefix>",
    ),
    // For the MCP Registry: that of the server, and that of its package.
    (SERVER, "  \"version\": \""),
    (SERVER, "      \"version\": \""),
    (TEMPLATE, "nativane = { version = \""),
];

/// What a file of an extension has, if the extension has it.
const OF_EXTENSIONS: [(&str, &str); 5] = [
    ("python/pyproject.toml", "version = \""),
    ("python/pyproject.toml", "dependencies = [\"nativane~="),
    (
        "go/go.mod",
        "require github.com/ventrion/nativane/bindings/go v",
    ),
    ("typescript/package.json", "  \"version\": \""),
    ("typescript/package.json", "    \"nativane\": \"~"),
];

/// All places: those of Nativane, and those of the extensions that are there.
fn places(root: &Path) -> Result<Vec<(String, &'static str)>, String> {
    let mut places: Vec<(String, &str)> = PLACES
        .iter()
        .map(|&(path, before)| (path.to_owned(), before))
        .collect();
    let mut names = Vec::new();
    let entries = match fs::read_dir(root.join(EXTENSIONS)) {
        Ok(entries) => Some(entries),
        // A checkout without extensions.
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(format!("{EXTENSIONS}: {error}")),
    };
    for entry in entries.into_iter().flatten() {
        let entry = entry.map_err(|e| format!("{EXTENSIONS}: {e}"))?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    for name in names {
        for (file, before) in OF_EXTENSIONS {
            let path = format!("{EXTENSIONS}/{name}/{file}");
            if root.join(&path).is_file() {
                places.push((path, before));
            }
        }
    }
    Ok(places)
}

/// Before the version that the crates want of each other.
const REQUIREMENT: &str = "version = \"=";

/// The version of the workspace. An error names each place that has another one.
pub fn read(root: &Path) -> Result<String, String> {
    let mut found = Vec::new();
    for (path, before) in places(root)? {
        let text = text(root, &path)?;
        let version = one(&text, &path, before)?.to_owned();
        found.push((path.clone(), version));
        if path == WORKSPACE {
            found.extend(requirements(&text).map(|version| (path.clone(), version.to_owned())));
        }
    }
    let version = found[0].1.clone();
    let others: Vec<String> = found
        .iter()
        .filter(|(_, other)| *other != version)
        .map(|(path, other)| format!("{path} has {other}"))
        .collect();
    if others.is_empty() {
        Ok(version)
    } else {
        Err(format!(
            "the version is {version}, but {}: run `cargo xtask version {version}`",
            others.join(", ")
        ))
    }
}

/// Writes the version to all places, whatever they have now.
pub fn write(root: &Path, version: &str) -> Result<(), String> {
    // What Cargo, Python and CMake all understand, and in the same way.
    let parts: Vec<&str> = version.split('.').collect();
    let is_number = |part: &&str| {
        !part.is_empty()
            && part.bytes().all(|byte| byte.is_ascii_digit())
            && (part.len() == 1 || !part.starts_with('0'))
    };
    if parts.len() != 3 || !parts.iter().all(is_number) {
        return Err(format!("`{version}` is not a version such as 0.1.0"));
    }
    // All are read before one is written.
    let mut files = BTreeMap::new();
    for (path, before) in places(root)? {
        let text = match files.remove(&path) {
            Some(text) => text,
            None => text(root, &path)?,
        };
        let old = one(&text, &path, before)?.to_owned();
        let mut new = text.replacen(
            &format!("\n{before}{old}"),
            &format!("\n{before}{version}"),
            1,
        );
        if path == WORKSPACE {
            let olds: Vec<String> = requirements(&new).map(str::to_owned).collect();
            for old in olds {
                new = new.replace(
                    &format!("{REQUIREMENT}{old}\""),
                    &format!("{REQUIREMENT}{version}\""),
                );
            }
        }
        files.insert(path, new);
    }
    for (path, new) in files {
        fs::write(root.join(&path), new).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(())
}

fn text(root: &Path, path: &str) -> Result<String, String> {
    fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))
}

fn one<'a>(text: &'a str, path: &str, before: &str) -> Result<&'a str, String> {
    let mut found = text.lines().filter_map(|line| line.strip_prefix(before));
    match (found.next(), found.next()) {
        (Some(rest), None) => Ok(rest.split(['"', ' ', '<']).next().unwrap_or(rest)),
        _ => Err(format!(
            "{path}: not exactly one line begins with `{before}`"
        )),
    }
}

fn requirements(text: &str) -> impl Iterator<Item = &str> {
    text.split(REQUIREMENT)
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkout() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    fn copy() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for (path, _) in places(&checkout()).unwrap() {
            let to = root.path().join(&path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            let from = checkout().join(path);
            fs::copy(from, to).unwrap();
        }
        root
    }

    #[test]
    fn all_places_have_the_version_of_the_workspace() {
        let root = checkout();
        assert_eq!(read(&root).unwrap(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn a_new_version_goes_to_all_places_and_changes_nothing_else() {
        let root = copy();
        let old = read(root.path()).unwrap();
        write(root.path(), "12.0.345").unwrap();
        assert_eq!(read(root.path()).unwrap(), "12.0.345");
        let text = fs::read_to_string(root.path().join(WORKSPACE)).unwrap();
        assert!(
            text.contains("nativane-core\", version = \"=12.0.345\""),
            "{text}"
        );

        write(root.path(), &old).unwrap();
        for (path, _) in places(&checkout()).unwrap() {
            let was = checkout().join(&path);
            assert_eq!(
                fs::read_to_string(root.path().join(&path)).unwrap(),
                fs::read_to_string(was).unwrap()
            );
        }
    }

    #[test]
    fn the_packages_of_the_extensions_follow() {
        let root = copy();
        write(root.path(), "12.0.345").unwrap();
        for (file, has) in [
            ("python/pyproject.toml", "nativane~=12.0.345\""),
            ("go/go.mod", "bindings/go v12.0.345\n"),
            ("typescript/package.json", "\"version\": \"12.0.345\""),
            ("typescript/package.json", "\"nativane\": \"~12.0.345\""),
        ] {
            let text = fs::read_to_string(root.path().join("extensions/sample").join(file));
            let text = text.unwrap();
            assert!(text.contains(has), "{text}");
        }
    }

    #[test]
    fn a_place_with_another_version_is_named_and_can_be_repaired() {
        let root = copy();
        let version = read(root.path()).unwrap();
        for (path, before, after) in [
            (PLACES[1].0, "\nversion = \"", "\nversion = \"9"),
            (WORKSPACE, REQUIREMENT, "version = \"=9"),
        ] {
            let file = root.path().join(path);
            let text = fs::read_to_string(&file).unwrap();
            fs::write(&file, text.replacen(before, after, 1)).unwrap();
            let error = read(root.path()).unwrap_err();
            assert!(error.contains(&format!("{path} has 9{version}")), "{error}");
            write(root.path(), &version).unwrap();
            assert_eq!(read(root.path()).unwrap(), version);
        }
    }

    #[test]
    fn the_package_for_csharp_follows_and_keeps_its_suffix() {
        let root = copy();
        let project = root
            .path()
            .join("bindings/csharp/src/Nativane/Nativane.csproj");
        let suffix = |text: &str| -> Vec<String> {
            let lines = text.lines().filter(|line| line.contains("VersionSuffix"));
            lines.map(str::to_owned).collect()
        };
        let before = suffix(&fs::read_to_string(&project).unwrap());
        write(root.path(), "12.0.345").unwrap();
        let text = fs::read_to_string(&project).unwrap();
        assert!(
            text.contains("<VersionPrefix>12.0.345</VersionPrefix>\n"),
            "{text}"
        );
        assert_eq!(suffix(&text), before);
    }

    #[test]
    fn only_three_numbers_are_a_version() {
        let root = copy();
        for wrong in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.3-beta",
            "v1.2.3",
            "1.02.3",
        ] {
            assert!(write(root.path(), wrong).is_err(), "{wrong}");
        }
        read(root.path()).unwrap();
    }
}
