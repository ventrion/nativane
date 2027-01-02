//! `cargo xtask site-data`: writes `api.json`, what the site of the project
//! shows about the API and the repository. The types of
//! [`nativane_bindgen::reference::site`] are its form.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process;

use nativane_bindgen::reference::site::{self, Command, Decision, IssueData, Repository};
use serde_json::Value;

use crate::gen_files;

/// Where the data goes if the command names no directory.
pub const DIRECTORY: &str = "site/.data";

/// Writes `api.json` into the directory and returns its path.
pub fn run(
    root: &Path,
    directory: &Path,
    revision: Option<String>,
) -> Result<String, Box<dyn Error>> {
    let text = json(root, revision)?;
    let file = directory.join("api.json");
    fs::create_dir_all(directory)?;
    fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file.display().to_string())
}

fn json(root: &Path, revision: Option<String>) -> Result<String, Box<dyn Error>> {
    let spec = gen_files::spec(root)?;
    let read = |path: &str| fs::read_to_string(root.join(path));
    let repository = Repository {
        revision,
        decisions: decisions(root)?,
        issues: issues(&file(root, "docs/inspection.schema.json")?)?,
        commands: commands(root)?,
        versions: versions(root)?,
    };
    let api = site::api(&spec, &read, repository)?;
    Ok(serde_json::to_string_pretty(&api)? + "\n")
}

fn file(root: &Path, path: &str) -> Result<String, String> {
    fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))
}

/// The decision records, by their numbers.
fn decisions(root: &Path) -> Result<Vec<Decision>, Box<dyn Error>> {
    let mut decisions = Vec::new();
    for entry in fs::read_dir(root.join("docs/adr"))? {
        let name = entry?.file_name();
        let Some(name) = name.to_str().filter(|name| name.ends_with(".md")) else {
            continue;
        };
        let path = format!("docs/adr/{name}");
        let number = name.split('-').next().unwrap_or_default().parse();
        let number = number.map_err(|e| format!("{path}: no number: {e}"))?;
        let text = file(root, &path)?;
        let title = text.lines().find_map(|line| line.strip_prefix("# "));
        let title = title
            .ok_or_else(|| format!("{path}: no heading"))?
            .to_owned();
        decisions.push(Decision {
            number,
            title,
            file: path,
        });
    }
    decisions.sort_by_key(|decision| decision.number);
    Ok(decisions)
}

/// The types of issue, as the schema of the inspection protocol has them.
fn issues(schema: &str) -> Result<Vec<IssueData>, Box<dyn Error>> {
    let schema: Value = serde_json::from_str(schema)?;
    let variants = schema["$defs"]["Issue"]["oneOf"].as_array();
    let variants = variants.ok_or("the schema of the inspection has no issues")?;
    variants
        .iter()
        .map(|variant| {
            let ty = variant["properties"]["type"]["const"].as_str();
            let doc = variant["description"].as_str();
            let (ty, doc) = ty
                .zip(doc)
                .ok_or("an issue of the schema lacks a name or a text")?;
            Ok(IssueData {
                ty: ty.to_owned(),
                doc: doc.replace('\n', " "),
                advice: String::new(),
            })
        })
        .collect()
}

/// The commands of `nativane` and what it says about each.
fn commands(root: &Path) -> Result<Vec<Command>, Box<dyn Error>> {
    let help = |arguments: &[&str]| -> Result<String, Box<dyn Error>> {
        let output = process::Command::new(env!("CARGO"))
            .args(["run", "--locked", "--quiet", "-p", "nativane-cli", "--"])
            .args(arguments)
            .current_dir(root)
            .output()?;
        if !output.status.success() {
            let error = String::from_utf8_lossy(&output.stderr);
            return Err(format!("nativane {}: {error}", arguments.join(" ")).into());
        }
        Ok(String::from_utf8(output.stdout)?)
    };
    let top = help(&["--help"])?;
    let list = top
        .lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty());
    let mut commands = Vec::new();
    for line in list {
        let Some((name, about)) = line.trim().split_once(' ') else {
            continue;
        };
        if name != "help" {
            commands.push(Command {
                name: name.to_owned(),
                about: about.trim().to_owned(),
                help: help(&[name, "--help"])?,
            });
        }
    }
    Ok(commands)
}

/// The versions that the languages and platforms ask for, each from the file
/// that asks.
fn versions(root: &Path) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    // Name, file, and what stands before and after the version.
    const ASKED: [(&str, &str, &str, &str); 9] = [
        ("rust", "Cargo.toml", "rust-version = \"", "\""),
        (
            "python",
            "bindings/python/pyproject.toml",
            "requires-python = \">=",
            "\"",
        ),
        ("go", "bindings/go/go.mod", "\ngo ", "\n"),
        (
            "typescript",
            "bindings/typescript/package.json",
            "\"node\": \">=",
            "\"",
        ),
        (
            "csharp",
            "bindings/csharp/src/Nativane/Nativane.csproj",
            "<TargetFramework>net",
            "</TargetFramework>",
        ),
        (
            "cpp",
            "bindings/cpp/cmake/nativane-targets.cmake",
            "cxx_std_",
            ")",
        ),
        (
            "cmake",
            "bindings/cpp/CMakeLists.txt",
            "cmake_minimum_required(VERSION ",
            ")",
        ),
        (
            "gtk",
            "crates/nativane-gtk/Cargo.toml",
            "features = [\"v",
            "\"",
        ),
        (
            "windows_10",
            "docs/adr/0017-win32-backend.md",
            "The backend needs version ",
            ",",
        ),
    ];
    ASKED
        .into_iter()
        .map(|(name, path, before, after)| {
            let text = file(root, path)?;
            let version = text
                .split_once(before)
                .and_then(|(_, rest)| rest.split_once(after))
                .map(|(version, _)| version.replace('_', "."))
                .ok_or_else(|| format!("{path}: no version of {name}"))?;
            Ok((name.to_owned(), version))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGUAGES: [&str; 6] = ["rust", "cpp", "python", "go", "typescript", "csharp"];

    fn root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    /// Fails at the first text that is empty.
    fn no_empty_text(value: &Value, at: &str) {
        match value {
            Value::String(text) => assert!(!text.trim().is_empty(), "{at} is empty"),
            Value::Array(values) => {
                for (number, value) in values.iter().enumerate() {
                    no_empty_text(value, &format!("{at}[{number}]"));
                }
            }
            Value::Object(members) => {
                for (name, value) in members {
                    no_empty_text(value, &format!("{at}.{name}"));
                }
            }
            _ => {}
        }
    }

    /// The entry of a list whose member `key` is `name`.
    fn entry<'a>(list: &'a Value, key: &str, name: &str) -> &'a Value {
        let found = list.as_array().unwrap().iter().find(|e| e[key] == name);
        found.unwrap_or_else(|| panic!("{name} is missing"))
    }

    fn in_all_languages(value: &Value, what: &str) {
        for language in LANGUAGES {
            assert!(!value[language].is_null(), "{what} lacks {language}");
        }
    }

    #[test]
    fn the_data_has_all_of_the_spec_in_all_languages() {
        let spec = gen_files::spec(&root()).unwrap();
        let text = json(&root(), Some("abc123".into())).unwrap();
        let api: Value = serde_json::from_str(&text).unwrap();
        no_empty_text(&api, "api");
        assert_eq!(api["revision"], "abc123");

        for kind in &spec.kinds {
            let data = entry(&api["kinds"], "name", &kind.name);
            in_all_languages(&data["languages"], &kind.name);
            let common = data["notes"].as_array().unwrap().iter();
            for note in common.filter(|note| note["only"].is_null()) {
                in_all_languages(&note["languages"], &kind.name);
            }
            for event in &kind.events {
                let data = entry(&data["events"], "name", &event.name);
                in_all_languages(&data["languages"], &event.name);
            }
        }
        for property in &spec.properties {
            let data = entry(&api["properties"], "key", &property.key);
            in_all_languages(&data["languages"], &property.key);
        }
        for event in &spec.events {
            entry(&api["events"], "name", &event.name);
        }
        for e in &spec.enums {
            let data = entry(&api["enums"], "name", &e.name);
            for value in &e.values {
                let data = entry(&data["values"], "name", &value.name);
                in_all_languages(&data["languages"], &value.name);
            }
        }
        let methods = api["methods"].as_array().unwrap();
        assert!(!methods.is_empty());
        for method in methods {
            let mut languages = method["languages"].clone();
            // It has no function for a widget of the platform yet.
            if ["content", "remove_content"]
                .iter()
                .any(|name| method["name"] == *name)
            {
                assert!(languages["typescript"].is_null());
                languages["typescript"] = true.into();
            }
            in_all_languages(&languages, "a method");
        }
        for record in api["records"].as_array().unwrap() {
            in_all_languages(&record["languages"], "a record method");
        }
        entry(&api["commands"], "name", "tree");
        entry(&api["issues"], "type", "text_clipped");
        assert_eq!(api["decisions"][0]["number"], 1);
        assert_eq!(api["versions"]["python"], "3.11");
        assert_eq!(api["versions"]["typescript"], "24");
        assert_eq!(api["versions"]["csharp"], "10.0");
    }

    /// A cell of a table of the report, as a number, or none if it is empty.
    fn number(cell: &str) -> Option<f64> {
        let cell = cell.split(' ').next().unwrap_or_default().replace(',', "");
        (!cell.is_empty()).then(|| cell.parse().unwrap())
    }

    /// The numbers that the site shows are those of the report of the milestone.
    #[test]
    fn the_measurements_are_those_of_the_report() {
        let report = file(&root(), "docs/acceptance-m4.md").unwrap();
        let data = file(&root(), "docs/acceptance-m4/measurements.json").unwrap();
        let data: Value = serde_json::from_str(&data).unwrap();
        assert!(report.contains(data["revision"].as_str().unwrap()));
        let measurements = &report[report.find("## Measurements").unwrap()..];
        for (heading, platform, memory) in [
            (
                "Windows",
                "windows",
                &["private_working_set", "private_bytes"][..],
            ),
            ("macOS", "macos", &["physical_footprint"]),
            ("Linux", "linux", &["pss", "private"]),
        ] {
            let section = measurements
                .split(&format!("### {heading}\n"))
                .nth(1)
                .unwrap();
            let section = section.split("\n### ").next().unwrap();
            let rows: Vec<Vec<&str>> = section
                .lines()
                .filter_map(|line| line.strip_prefix('|')?.strip_suffix('|'))
                .map(|line| line.split('|').map(str::trim).collect())
                .filter(|cells: &Vec<_>| cells[0] != "Program" && !cells[0].starts_with('-'))
                .collect();
            let data = entry(&data["platforms"], "platform", platform);
            let programs = data["programs"].as_array().unwrap();
            assert_eq!(programs.len(), rows.len(), "{platform}");
            for (program, cells) in programs.iter().zip(rows) {
                let name = match program["language"].as_str() {
                    None => "empty".to_owned(),
                    Some(language) => {
                        let language = match language {
                            "rust" => "Rust",
                            "cpp" => "C++",
                            "python" => "Python",
                            _ => "Go",
                        };
                        format!("`{}`, {language}", program["program"].as_str().unwrap())
                    }
                };
                assert!(cells[0].starts_with(&name), "{platform}: {name}");
                let times = &program["startup_ms"];
                let times = format!("{} ({}–{})", times["median"], times["min"], times["max"]);
                assert_eq!(cells[1], times, "{platform}: {name}");
                let mut numbers: Vec<_> = memory
                    .iter()
                    .map(|kind| program["memory_mib"][kind].as_f64())
                    .collect();
                numbers.push(program["program_bytes"].as_f64());
                numbers.push(program["program_bytes_stripped"].as_f64());
                let cells: Vec<_> = cells[2..].iter().map(|cell| number(cell)).collect();
                assert_eq!(numbers, cells, "{platform}: {name}");
            }
            // The sizes of the library and the package are in a sentence.
            let sentence = section
                .lines()
                .find(|line| line.contains("the Python package"));
            let sentence = sentence.unwrap().replace(',', "");
            let library = &data["library"];
            assert!(sentence.contains(library["file"].as_str().unwrap()));
            for size in [
                &library["bytes"],
                &library["bytes_stripped"],
                &data["python_package_bytes"],
            ] {
                let number = size.to_string();
                let written = sentence.split([' ', '.']).any(|word| word == number);
                assert!(size.is_null() || written, "{platform}: {size}");
            }
        }
    }

    /// The notes are short: what holds for all is two to six sentences.
    #[test]
    fn the_notes_on_each_kind_are_two_to_six_sentences() {
        for kind in gen_files::spec(&root()).unwrap().kinds {
            let path = format!("{}/{}.md", nativane_bindgen::notes::NOTES, kind.name);
            let parts = nativane_bindgen::notes::parts(&file(&root(), &path).unwrap()).unwrap();
            let common = parts.iter().filter(|part| part.only.is_none());
            let text: Vec<_> = common.map(|part| part.text.as_str()).collect();
            // What is in code is no end of a sentence.
            let outside: String = text.join(" ").split('`').step_by(2).collect();
            let sentences = outside
                .split_whitespace()
                .filter(|word| word.ends_with(['.', '?', '!']) || word.ends_with(".\""))
                .count();
            assert!(
                (2..=6).contains(&sentences),
                "{path}: {sentences} sentences"
            );
        }
    }
}
