//! `nativane skill`, through the real binary, in projects of the tests' own.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Of what is shared only the running of the binary is used.
#[allow(dead_code)]
mod support;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use sha2::{Digest, Sha256};
use support::{Place, code, err, finish, out};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const SKILL: &str = ".agents/skills/nativane";
const ALL: [&str; 6] = ["cpp", "csharp", "go", "python", "rust", "typescript"];
/// Those that have a guide on controls of one's own.
const OWN_CONTROL: [&str; 5] = ["cpp", "csharp", "go", "python", "rust"];

/// A project with a `.git`, and a folder outside of it.
struct Project {
    place: Place,
}

impl Project {
    fn new() -> Project {
        let project = Project {
            place: Place::new(),
        };
        fs::create_dir_all(project.path(".git")).unwrap();
        fs::create_dir_all(project.outside()).unwrap();
        project
    }

    fn root(&self) -> PathBuf {
        self.place.path().join("project")
    }

    fn outside(&self) -> PathBuf {
        self.place.path().join("outside")
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root().join(name)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn run_in(&self, folder: &str, arguments: &[&str]) -> Output {
        let mut command = self.place.command(arguments);
        command
            .current_dir(self.path(folder))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        finish(command)
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.run_in("", arguments)
    }

    fn install(&self, arguments: &[&str]) -> String {
        let mut all = vec!["skill", "install"];
        all.extend(arguments);
        let output = self.run(&all);
        assert_eq!(code(&output), 0, "{}", err(&output));
        out(&output)
    }

    /// What `install` refuses with.
    fn refused(&self, arguments: &[&str]) -> String {
        let mut all = vec!["skill", "install"];
        all.extend(arguments);
        let output = self.run(&all);
        assert_eq!(code(&output), 3, "{}{}", out(&output), err(&output));
        assert_eq!(out(&output), "");
        err(&output)
    }

    fn status(&self) -> Value {
        let output = self.run(&["skill", "--json"]);
        assert_eq!(code(&output), 0, "{}", err(&output));
        serde_json::from_str(&out(&output)).unwrap()
    }

    /// The languages whose references are installed in this folder.
    fn references(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.path(folder).join("reference"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .map(|name| name.strip_suffix(".md").unwrap().to_owned())
            .collect();
        names.sort();
        // Each language comes with its guide on own controls, which its
        // reference links to.
        let (guides, names): (Vec<String>, Vec<String>) = names
            .into_iter()
            .partition(|name| name.starts_with("own-control-"));
        let expected: Vec<String> = names
            .iter()
            .filter(|name| OWN_CONTROL.contains(&name.as_str()))
            .map(|name| format!("own-control-{name}"))
            .collect();
        assert_eq!(guides, expected);
        for name in &names {
            let reference = self.read(&format!("{folder}/reference/{name}.md"));
            let link = format!("](own-control-{name}.md)");
            let is_ours = reference.contains("Generated from the API");
            let has_guide = is_ours && OWN_CONTROL.contains(&name.as_str());
            assert!(!has_guide || reference.contains(&link), "{name}");
        }
        names
    }

    /// Every reference that SKILL.md links to is there, and each that is there
    /// is linked to.
    fn assert_links_hold(&self, folder: &str) {
        let skill = self.read(&format!("{folder}/SKILL.md"));
        let linked: BTreeSet<&str> = skill
            .split("](reference/")
            .skip(1)
            .map(|rest| rest.split_once(".md)").unwrap().0)
            .collect();
        let there = self.references(folder);
        assert_eq!(linked, there.iter().map(String::as_str).collect());
    }

    /// Makes of the installation what another command would have left: this
    /// file with this content, recorded as installed by this version.
    fn installed_by(&self, version: &str, file: &str, content: &str) {
        self.write(&format!("{SKILL}/{file}"), content);
        let name = format!("{SKILL}/.installed.json");
        let mut record: Value = serde_json::from_str(&self.read(&name)).unwrap();
        record["version"] = version.into();
        let hash: String = Sha256::digest(content.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        record["files"][file] = hash.into();
        self.write(&name, &record.to_string());
    }
}

/// A link to a folder or a file. Says `false` on a Windows where the user may
/// not make any.
fn link(target: &Path, place: &Path) -> bool {
    // Windows does not follow a relative link that is written with `/`.
    let target: PathBuf = target.components().collect();
    let target = target.as_path();
    fs::create_dir_all(place.parent().unwrap()).unwrap();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, place);
    #[cfg(windows)]
    let made = if place.parent().unwrap().join(target).is_dir() {
        std::os::windows::fs::symlink_dir(target, place)
    } else {
        std::os::windows::fs::symlink_file(target, place)
    };
    made.is_ok()
}

fn is_link(path: &Path) -> bool {
    path.symlink_metadata().unwrap().file_type().is_symlink()
}

/// The skill as it is in the repository, without the checkout's line ends.
fn source(name: &str) -> String {
    let skill = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/nativane");
    fs::read_to_string(skill.join(name))
        .unwrap()
        .replace("\r\n", "\n")
}

#[test]
fn the_whole_skill_goes_to_the_root_of_the_project() {
    let project = Project::new();
    fs::create_dir_all(project.path("app/src")).unwrap();
    let output = project.run_in("app/src", &["skill", "install"]);
    assert_eq!(code(&output), 0, "{}", err(&output));
    let said = out(&output);
    assert!(said.contains(VERSION), "{said}");
    assert!(
        said.contains("cpp, csharp, go, python, rust, typescript"),
        "{said}"
    );
    // How to keep only one, as an empty project shows none.
    assert!(said.contains("skill install --language"), "{said}");
    assert!(said.contains("project"), "{said}");

    // All that the repository has, and nothing else.
    for name in ["SKILL.md"]
        .into_iter()
        .map(str::to_owned)
        .chain(ALL.map(|language| format!("reference/{language}.md")))
        .chain(OWN_CONTROL.map(|language| format!("reference/own-control-{language}.md")))
    {
        assert_eq!(project.read(&format!("{SKILL}/{name}")), source(&name));
    }
    let skill = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/nativane");
    assert_eq!(fs::read_dir(&skill).unwrap().count(), 2);
    assert_eq!(fs::read_dir(skill.join("reference")).unwrap().count(), 11);
    assert!(source("SKILL.md").contains(&format!("version: \"{VERSION}\"")));
    // No agent has left a sign.
    assert!(!project.path(".claude").exists());
}

#[test]
fn without_git_above_the_present_folder_is_the_project() {
    let place = Place::new();
    let output = place.run(&["skill", "install", "--language", "go"]);
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(out(&output).contains("no .git"), "{}", out(&output));
    assert!(place.path().join(SKILL).join("SKILL.md").is_file());
}

#[test]
fn what_the_project_uses_chooses_the_references() {
    for (file, language) in [
        ("Cargo.toml", "rust"),
        ("CMakeLists.txt", "cpp"),
        ("pyproject.toml", "python"),
        ("go.mod", "go"),
        ("tsconfig.json", "typescript"),
        ("package.json", "typescript"),
        ("Notes.csproj", "csharp"),
    ] {
        let project = Project::new();
        project.write(file, "");
        let said = project.install(&[]);
        // A project of C# has a name of its own.
        let sign = match language {
            "csharp" => "*.csproj",
            _ => file,
        };
        assert!(said.contains(&format!("{language} ({sign})")), "{said}");
        assert_eq!(project.references(SKILL), [language]);
        project.assert_links_hold(SKILL);
    }
}

#[test]
fn a_package_json_alone_says_nothing_next_to_another_language() {
    let project = Project::new();
    project.write("Cargo.toml", "");
    project.write("package.json", "{}");
    let said = project.install(&[]);
    assert_eq!(project.references(SKILL), ["rust"], "{said}");

    // With a tsconfig.json, the project has both.
    let project = Project::new();
    project.write("Cargo.toml", "");
    project.write("package.json", "{}");
    project.write("tsconfig.json", "{}");
    let said = project.install(&[]);
    assert!(said.contains("Cargo.toml, tsconfig.json"), "{said}");
    assert_eq!(project.references(SKILL), ["rust", "typescript"]);
}

#[test]
fn what_is_asked_for_stays_until_something_else_is() {
    let project = Project::new();
    project.write("Cargo.toml", "");
    project.install(&["--language", "go", "--language", "python"]);
    assert_eq!(project.references(SKILL), ["go", "python"]);
    project.assert_links_hold(SKILL);
    project.install(&[]);
    assert_eq!(project.references(SKILL), ["go", "python"]);
    // What is no longer asked for goes, as nobody has changed it.
    project.install(&["--language", "cpp"]);
    assert_eq!(project.references(SKILL), ["cpp"]);
    project.assert_links_hold(SKILL);
}

#[test]
fn a_changed_file_stops_the_update_and_is_named() {
    let project = Project::new();
    project.install(&["--language", "rust"]);
    project.write(&format!("{SKILL}/reference/rust.md"), "mine\n");
    let message = project.refused(&["--language", "go"]);
    assert!(message.contains("reference/rust.md"), "{message}");
    assert!(message.contains("--force"), "{message}");
    // Nothing has moved.
    assert_eq!(project.references(SKILL), ["rust"]);
    assert_eq!(
        project.read(&format!("{SKILL}/reference/rust.md")),
        "mine\n"
    );
    let status = project.status();
    assert_eq!(status["installation"]["state"], "changed");
    assert_eq!(status["installation"]["changed"][0], "reference/rust.md");

    project.install(&["--force"]);
    assert_eq!(
        project.read(&format!("{SKILL}/reference/rust.md")),
        source("reference/rust.md")
    );
    assert_eq!(project.status()["installation"]["state"], "current");
}

#[test]
fn an_older_skill_is_told_and_updated_without_a_question() {
    let project = Project::new();
    project.install(&[]);
    project.installed_by("0.0.0", "SKILL.md", "of another build\n");
    assert_eq!(project.status()["installation"]["state"], "older");
    let said = out(&project.run(&["skill"]));
    assert!(said.contains("older"), "{said}");
    project.install(&[]);
    assert_eq!(
        project.read(&format!("{SKILL}/SKILL.md")),
        source("SKILL.md")
    );
    assert_eq!(project.status()["installation"]["state"], "current");
}

#[test]
fn a_newer_skill_is_not_replaced_unless_forced() {
    let project = Project::new();
    project.install(&[]);
    project.installed_by("99.0.0", "SKILL.md", "of the future\n");
    let status = project.status();
    assert_eq!(status["installation"]["state"], "newer");
    assert_eq!(status["installation"]["version"], "99.0.0");
    assert!(project.refused(&[]).contains("99.0.0"));
    project.install(&["--force"]);
    assert_eq!(project.status()["installation"]["state"], "current");
}

#[test]
fn line_ends_that_git_has_changed_are_no_change() {
    let project = Project::new();
    project.install(&[]);
    let name = format!("{SKILL}/SKILL.md");
    project.write(&name, &project.read(&name).replace('\n', "\r\n"));
    assert_eq!(project.status()["installation"]["state"], "current");
    project.install(&[]);
}

#[test]
fn a_folder_that_was_copied_by_hand_is_taken_over_only_if_it_is_the_same() {
    let project = Project::new();
    project.write(&format!("{SKILL}/SKILL.md"), &source("SKILL.md"));
    project.install(&[]);

    let project = Project::new();
    project.write(&format!("{SKILL}/SKILL.md"), "mine\n");
    assert!(project.refused(&[]).contains("SKILL.md"));
    assert_eq!(project.read(&format!("{SKILL}/SKILL.md")), "mine\n");
    assert!(!project.path(SKILL).join("reference").exists());
}

#[test]
fn an_agent_with_a_sign_gets_a_link() {
    let project = Project::new();
    project.write("CLAUDE.md", "");
    fs::create_dir_all(project.path(".kiro")).unwrap();
    let said = project.install(&[]);
    assert!(said.contains(".claude/skills/nativane"), "{said}");
    for folder in [".claude/skills/nativane", ".kiro/skills/nativane"] {
        assert_eq!(
            project.read(&format!("{folder}/SKILL.md")),
            source("SKILL.md")
        );
    }
    assert!(!project.path(".cline").exists());
    assert!(!project.path(".grok").exists());
    if cfg!(unix) {
        let place = project.path(".claude/skills/nativane");
        assert_eq!(
            fs::read_link(&place).unwrap(),
            Path::new("../../.agents/skills/nativane")
        );
    }
    // A second time there is nothing to do.
    project.install(&[]);
    let status = project.status();
    assert_eq!(status["agents"][0]["agent"], "claude");
    assert_ne!(status["agents"][0]["kind"], "none");
}

#[test]
fn an_agent_can_be_named_and_given_a_copy() {
    let project = Project::new();
    project.install(&["--agent", "cline", "--agent", "grok", "--copy"]);
    for folder in [".cline/skills/nativane", ".grok/skills/nativane"] {
        assert!(!is_link(&project.path(folder)));
        project.assert_links_hold(folder);
    }
    // The copy is updated like the installation, and as carefully.
    project.install(&["--language", "rust"]);
    assert_eq!(project.references(".cline/skills/nativane"), ["rust"]);
    project.write(".grok/skills/nativane/SKILL.md", "mine\n");
    let message = project.refused(&["--language", "go"]);
    assert!(
        message.contains(".grok/skills/nativane/SKILL.md"),
        "{message}"
    );
    assert_eq!(project.references(SKILL), ["rust"]);
}

#[test]
fn a_folder_of_skills_that_is_a_link_already_needs_nothing() {
    let project = Project::new();
    fs::create_dir_all(project.path(".agents/skills")).unwrap();
    if !link(
        Path::new("../.agents/skills"),
        &project.path(".claude/skills"),
    ) {
        return;
    }
    project.install(&[]);
    assert!(!is_link(&project.path(SKILL)));
    assert!(project.path(".claude/skills/nativane/SKILL.md").is_file());
}

#[test]
fn something_else_at_the_place_of_a_link_is_kept() {
    let project = Project::new();
    project.write(".claude/skills/nativane", "mine\n");
    let message = project.refused(&[]);
    assert!(message.contains(".claude/skills/nativane"), "{message}");
    assert!(!project.path(SKILL).exists());
    project.install(&["--force"]);
    assert!(project.path(".claude/skills/nativane/SKILL.md").is_file());

    let project = Project::new();
    fs::create_dir_all(project.path("elsewhere")).unwrap();
    if !link(
        Path::new("../../elsewhere"),
        &project.path(".claude/skills/nativane"),
    ) {
        return;
    }
    project.refused(&[]);
    project.install(&["--force"]);
    assert!(project.path(".claude/skills/nativane/SKILL.md").is_file());
    assert_eq!(fs::read_dir(project.path("elsewhere")).unwrap().count(), 0);
}

#[test]
fn nothing_is_written_through_a_link_that_leads_out_of_the_project() {
    for folder in [
        ".agents",
        ".agents/skills",
        SKILL,
        ".claude",
        ".claude/skills",
    ] {
        let project = Project::new();
        if !link(&project.outside(), &project.path(folder)) {
            return;
        }
        project.write("CLAUDE.md", "");
        for force in [&[][..], &["--force"]] {
            let message = project.refused(force);
            assert!(
                message.contains("out of the project"),
                "{folder}: {message}"
            );
        }
        assert_eq!(fs::read_dir(project.outside()).unwrap().count(), 0);
        // Nor anything else: the whole command is refused.
        assert!(!project.path(SKILL).join("SKILL.md").exists(), "{folder}");
    }
}

#[test]
fn a_file_of_the_skill_that_is_a_link_is_replaced_not_followed() {
    let project = Project::new();
    let theirs = project.outside().join("theirs.md");
    fs::write(&theirs, "theirs\n").unwrap();
    if !link(&theirs, &project.path(SKILL).join("SKILL.md")) {
        return;
    }
    assert!(project.refused(&[]).contains("SKILL.md"));
    project.install(&["--force"]);
    assert!(!is_link(&project.path(SKILL).join("SKILL.md")));
    assert_eq!(fs::read_to_string(theirs).unwrap(), "theirs\n");

    let project = Project::new();
    fs::create_dir_all(project.path("elsewhere")).unwrap();
    assert!(link(
        Path::new("../../../elsewhere"),
        &project.path(SKILL).join("reference"),
    ));
    let message = project.refused(&["--force"]);
    assert!(message.contains("reference"), "{message}");
    assert_eq!(fs::read_dir(project.path("elsewhere")).unwrap().count(), 0);
}

#[test]
fn a_record_cannot_name_what_is_to_be_removed() {
    let project = Project::new();
    project.install(&[]);
    project.write("keep.md", "keep\n");
    project.installed_by(VERSION, "../../../keep.md", "keep\n");
    // The write of `installed_by` went to the same file.
    project.install(&["--language", "rust"]);
    assert_eq!(project.read("keep.md"), "keep\n");
}

#[test]
fn status_and_install_print_json() {
    let project = Project::new();
    project.write("Cargo.toml", "");
    let before = project.status();
    assert_eq!(before["command_version"], VERSION);
    assert_eq!(before["project"]["git"], true);
    assert_eq!(before["installation"]["path"], SKILL);
    assert_eq!(before["installation"]["state"], "none");

    let output = project.run(&["skill", "install", "--json", "--agent", "claude"]);
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = out(&output);
    assert_eq!(text.matches('\n').count(), 1, "{text}");
    let done: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(done["languages"], serde_json::json!(["rust"]));
    assert_eq!(done["path"], SKILL);
    assert_eq!(done["written"].as_array().unwrap().len(), 3);
    assert_eq!(done["agents"][0]["path"], ".claude/skills/nativane");

    let after = project.status();
    assert_eq!(after["installation"]["state"], "current");
    assert_eq!(after["installation"]["version"], VERSION);
}

#[test]
fn what_concerns_an_application_is_wrong_usage() {
    let project = Project::new();
    for arguments in [
        &["skill", "--pid", "1"][..],
        &["skill", "install", "--language", "c"],
        &["skill", "install", "--agent", "nobody"],
    ] {
        assert_eq!(code(&project.run(arguments)), 2, "{arguments:?}");
    }
}
