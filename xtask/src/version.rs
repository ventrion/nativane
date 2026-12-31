//! `cargo xtask version`: the version of Nativane, which its crates and packages
//! have in common.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const WORKSPACE: &str = "Cargo.toml";
const SERVER: &str = "crates/nativane-cli/server.json";

/// A file, and what is before the version there, from the beginning of a line. The
/// version goes up to the next `"` or space.
const PLACES: [(&str, &str); 5] = [
    // First, as this is the version that the others have to have.
    (WORKSPACE, "version = \""),
    ("bindings/python/pyproject.toml", "version = \""),
    ("bindings/cpp/CMakeLists.txt", "project(nativane VERSION "),
    // For the MCP Registry: that of the server, and that of its package.
    (SERVER, "  \"version\": \""),
    (SERVER, "      \"version\": \""),
];

/// Before the version that the crates want of each other.
const REQUIREMENT: &str = "version = \"=";

/// The version of the workspace. An error names each place that has another one.
pub fn read(root: &Path) -> Result<String, String> {
    let mut found = Vec::new();
    for (path, before) in PLACES {
        let text = text(root, path)?;
        found.push((path, one(&text, path, before)?.to_owned()));
        if path == WORKSPACE {
            found.extend(requirements(&text).map(|version| (path, version.to_owned())));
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
    for (path, before) in PLACES {
        let text = match files.remove(path) {
            Some(text) => text,
            None => text(root, path)?,
        };
        let old = one(&text, path, before)?.to_owned();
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
        fs::write(root.join(path), new).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(())
}

fn text(root: &Path, path: &str) -> Result<String, String> {
    fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))
}

fn one<'a>(text: &'a str, path: &str, before: &str) -> Result<&'a str, String> {
    let mut found = text.lines().filter_map(|line| line.strip_prefix(before));
    match (found.next(), found.next()) {
        (Some(rest), None) => Ok(rest.split(['"', ' ']).next().unwrap_or(rest)),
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

    fn copy() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for (path, _) in PLACES {
            let to = root.path().join(path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path);
            fs::copy(from, to).unwrap();
        }
        root
    }

    #[test]
    fn all_places_have_the_version_of_the_workspace() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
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
        for (path, _) in PLACES {
            let was = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path);
            assert_eq!(
                fs::read_to_string(root.path().join(path)).unwrap(),
                fs::read_to_string(was).unwrap()
            );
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
