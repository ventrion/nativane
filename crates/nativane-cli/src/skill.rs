//! `nativane skill`: the skill for coding agents, which the command carries in
//! itself, in the project of an application (ADR 0032).
//!
//! Everything is looked at before anything is written, so that a refusal leaves
//! the project as it was. A file is only replaced or removed if it is as it was
//! installed, which the hashes in [`RECORD`] say. Nothing is written through a
//! link: a file takes the name of what was there, and a folder that is a link is
//! used only if it stays in the project.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use clap::{Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::text;
use crate::{Done, Failure};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where the skill is installed, from the root of the project.
const SKILL: &str = ".agents/skills/nativane";

/// The file in an installation that says what was installed.
const RECORD: &str = ".installed.json";

const MAIN: &str = "SKILL.md";
const REFERENCES: &str = "reference";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Language {
    Cpp,
    // Without this, its name would be `c-sharp`.
    #[value(name = "csharp")]
    CSharp,
    Go,
    Python,
    Rust,
    // Without these, its name would be `type-script`.
    #[value(name = "typescript")]
    TypeScript,
}

impl Language {
    const ALL: [Language; 6] = [
        Language::Cpp,
        Language::CSharp,
        Language::Go,
        Language::Python,
        Language::Rust,
        Language::TypeScript,
    ];

    fn name(self) -> &'static str {
        match self {
            Language::Cpp => "cpp",
            Language::CSharp => "csharp",
            Language::Go => "go",
            Language::Python => "python",
            Language::Rust => "rust",
            Language::TypeScript => "typescript",
        }
    }

    /// The files by which a project shows that it uses the language. With a `*` at the
    /// beginning one is any file whose name ends like this.
    fn signs(self) -> &'static [&'static str] {
        match self {
            Language::Cpp => &["CMakeLists.txt"],
            Language::CSharp => &["*.csproj"],
            Language::Go => &["go.mod"],
            Language::Python => &["pyproject.toml"],
            Language::Rust => &["Cargo.toml"],
            Language::TypeScript => &["tsconfig.json", "package.json"],
        }
    }

    /// The reference of the language, and then the guide on controls of one's
    /// own with its code, which there is none of for TypeScript yet.
    fn references(self) -> Vec<(String, &'static str)> {
        let (own, reference) = match self {
            Language::Cpp => (
                Some(include_str!("../skill/reference/own-control-cpp.md")),
                include_str!("../skill/reference/cpp.md"),
            ),
            Language::CSharp => (
                Some(include_str!("../skill/reference/own-control-csharp.md")),
                include_str!("../skill/reference/csharp.md"),
            ),
            Language::Go => (
                Some(include_str!("../skill/reference/own-control-go.md")),
                include_str!("../skill/reference/go.md"),
            ),
            Language::Python => (
                Some(include_str!("../skill/reference/own-control-python.md")),
                include_str!("../skill/reference/python.md"),
            ),
            Language::Rust => (
                Some(include_str!("../skill/reference/own-control-rust.md")),
                include_str!("../skill/reference/rust.md"),
            ),
            // It has no function for a widget of the platform yet.
            Language::TypeScript => (None, include_str!("../skill/reference/typescript.md")),
        };
        let name = self.name();
        let own = own.map(|own| (format!("{REFERENCES}/own-control-{name}.md"), own));
        std::iter::once((format!("{REFERENCES}/{name}.md"), reference))
            .chain(own)
            .collect()
    }
}

/// An agent that does not read `.agents/skills` of a project, and so gets a
/// link. ADR 0032 has the sources.
#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum Agent {
    /// Claude Code
    Claude,
    /// Cline
    Cline,
    /// Kiro
    Kiro,
    /// Grok Build in the terminal
    Grok,
}

impl Agent {
    const ALL: [Agent; 4] = [Agent::Claude, Agent::Cline, Agent::Kiro, Agent::Grok];

    fn name(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Cline => "cline",
            Agent::Kiro => "kiro",
            Agent::Grok => "grok",
        }
    }

    /// The folder of the agent in a project.
    fn folder(self) -> &'static str {
        match self {
            Agent::Claude => ".claude",
            Agent::Cline => ".cline",
            Agent::Kiro => ".kiro",
            Agent::Grok => ".grok",
        }
    }

    /// What in the root of a project shows that the agent works there.
    fn signs(self) -> &'static [&'static str] {
        match self {
            Agent::Claude => &[".claude", "CLAUDE.md"],
            Agent::Cline => &[".cline", ".clinerules"],
            Agent::Kiro => &[".kiro"],
            Agent::Grok => &[".grok"],
        }
    }

    /// Where it looks for this skill, from the root of the project.
    fn place(self) -> String {
        format!("{}/skills/nativane", self.folder())
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum SkillCommand {
    /// Install the skill into the project, or update it
    #[command(after_help = INSTALL_HELP)]
    Install {
        /// Only the reference of this language; may be repeated. Without it,
        /// what was asked for before, else what the project uses, else all
        #[arg(long, value_enum)]
        language: Vec<Language>,
        /// Also for this agent, which looks in a folder of its own; may be
        /// repeated. Those of which the project shows a sign need no option
        #[arg(long, value_enum)]
        agent: Vec<Agent>,
        /// Give these agents a copy, not a link
        #[arg(long)]
        copy: bool,
        /// Replace what has been changed, and a newer skill
        #[arg(long)]
        force: bool,
    },
}

const INSTALL_HELP: &str = "\
The skill goes to .agents/skills/nativane of the project: the nearest folder
above that has a .git, else the present one. Agents that do not read that folder
get a link to it, or a copy where no link can be made. Nothing is written outside
of the project, and a file that was changed stops the update.";

/// The project that the command is run in.
struct Project {
    /// As the user knows it, for messages.
    root: PathBuf,
    /// Without links, to tell what is inside.
    real: PathBuf,
    git: bool,
    /// The present folder and those above it, up to the root.
    above: Vec<PathBuf>,
}

impl Project {
    fn find() -> Result<Project, Failure> {
        let here = std::env::current_dir()
            .map_err(|error| Failure::failed(format!("cannot tell the present folder: {error}")))?;
        let found = here.ancestors().find(|folder| folder.join(".git").exists());
        let root = found.unwrap_or(&here).to_path_buf();
        let above = here
            .ancestors()
            .take_while(|folder| folder.starts_with(&root))
            .map(Path::to_path_buf)
            .collect();
        Ok(Project {
            real: root.canonicalize().map_err(|error| cannot(&root, &error))?,
            git: found.is_some(),
            root,
            above,
        })
    }

    fn path(&self, name: &str) -> PathBuf {
        name.split('/')
            .fold(self.root.clone(), |path, part| path.join(part))
    }

    fn described(&self) -> String {
        let why = if self.git {
            "has .git"
        } else {
            "the present folder: no .git above"
        };
        format!("{} ({why})", shown(&self.root))
    }

    /// Refuses a name of which a part that is there is a link out of the
    /// project, or a link to nothing, or no folder.
    fn check_folder(&self, name: &str) -> Result<(), Failure> {
        let mut path = self.root.clone();
        for part in name.split('/') {
            path.push(part);
            if path.symlink_metadata().is_err() {
                return Ok(());
            }
            let real = path.canonicalize().map_err(|error| cannot(&path, &error))?;
            if !real.starts_with(&self.real) {
                return Err(Failure::failed(format!(
                    "{} leads out of the project, and nothing is written there",
                    shown(&path)
                )));
            }
            if !real.is_dir() {
                return Err(Failure::failed(format!("{} is no folder", shown(&path))));
            }
        }
        Ok(())
    }
}

fn shown(path: &Path) -> String {
    text::visible(&path.display().to_string())
}

fn cannot(path: &Path, error: &io::Error) -> Failure {
    Failure::failed(format!("cannot use {}: {error}", shown(path)))
}

/// What an installation says of itself.
#[derive(Debug, Deserialize, Serialize)]
struct Record {
    version: String,
    languages: Vec<Language>,
    /// Whether the languages were asked for, which an update keeps.
    asked: bool,
    /// The hash of each file, by its name from the folder of the skill.
    files: BTreeMap<String, String>,
}

/// The hash of a text, the same whatever git has made of its line ends.
fn hash(content: &[u8]) -> String {
    let mut plain = Vec::with_capacity(content.len());
    let mut bytes = content.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        if byte != b'\r' || bytes.peek() != Some(&b'\n') {
            plain.push(byte);
        }
    }
    Sha256::digest(&plain)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The files of the skill with these references. SKILL.md links only to those.
fn carried(languages: &[Language]) -> BTreeMap<String, String> {
    // A checkout on Windows may have other line ends.
    let plain = |text: &str| text.replace("\r\n", "\n");
    let main: String = plain(include_str!("../skill/SKILL.md"))
        .split_inclusive('\n')
        .filter(|line| {
            let left_out = Language::ALL.iter().filter(|one| !languages.contains(one));
            !left_out
                .into_iter()
                .any(|one| line.starts_with("- [") && line.contains(&one.references()[0].0))
        })
        .collect();
    let references = languages
        .iter()
        .flat_map(|language| language.references())
        .map(|(name, text)| (name, plain(text)));
    references.chain([(MAIN.to_owned(), main)]).collect()
}

/// Whether a record may name this file: only what a skill consists of, so that
/// nothing else is ever removed.
fn is_of_a_skill(name: &str) -> bool {
    let parts: Vec<Component> = Path::new(name).components().collect();
    match parts.as_slice() {
        [Component::Normal(file)] => *file == MAIN,
        [Component::Normal(folder), Component::Normal(file)] => {
            *folder == REFERENCES && Path::new(file).extension().is_some_and(|e| e == "md")
        }
        _ => false,
    }
}

/// What is at the name of a file of the skill.
enum Found {
    Nothing,
    File(String),
    /// A link or a folder, which is not looked into.
    Other,
}

fn found(path: &Path) -> Result<Found, Failure> {
    match path.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Found::Nothing),
        Err(error) => Err(cannot(path, &error)),
        Ok(metadata) if metadata.is_file() => {
            let content = fs::read(path).map_err(|error| cannot(path, &error))?;
            Ok(Found::File(hash(&content)))
        }
        Ok(_) => Ok(Found::Other),
    }
}

fn record(folder: &Path) -> Option<Record> {
    let path = folder.join(RECORD);
    if !path.symlink_metadata().is_ok_and(|found| found.is_file()) {
        return None;
    }
    let mut record: Record = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    record.files.retain(|name, _| is_of_a_skill(name));
    Some(record)
}

/// The numbers of a version, to tell which is newer.
fn numbers(version: &str) -> Vec<u64> {
    version
        .split(['.', '-', '+'])
        .map_while(|part| part.parse().ok())
        .collect()
}

/// What has to happen to the folder of one installation.
struct Plan {
    /// From the root of the project.
    place: String,
    write: Vec<(String, String)>,
    remove: Vec<String>,
    record: Record,
    /// The files that somebody has changed, from the folder of the skill.
    changed: Vec<String>,
    /// The version that is installed, if it is newer than the command.
    newer: Option<String>,
}

impl Plan {
    fn of(
        project: &Project,
        place: &str,
        languages: &[Language],
        asked: bool,
    ) -> Result<Plan, Failure> {
        project.check_folder(place)?;
        let folder = project.path(place);
        let references = folder.join(REFERENCES);
        if let Ok(metadata) = references.symlink_metadata()
            && !metadata.is_dir()
        {
            return Err(Failure::failed(format!(
                "{} is a link or a file: remove it, the references go there",
                shown(&references)
            )));
        }
        let old = record(&folder);
        let installed = |name: &str| old.as_ref().and_then(|record| record.files.get(name));
        let files = carried(languages);
        let mut plan = Plan {
            place: place.to_owned(),
            write: Vec::new(),
            remove: Vec::new(),
            record: Record {
                version: VERSION.to_owned(),
                languages: languages.to_vec(),
                asked,
                files: files
                    .iter()
                    .map(|(name, content)| (name.clone(), hash(content.as_bytes())))
                    .collect(),
            },
            changed: Vec::new(),
            newer: old
                .as_ref()
                .filter(|record| numbers(&record.version) > numbers(VERSION))
                .map(|record| record.version.clone()),
        };
        for (name, content) in files {
            match found(&folder.join(&name))? {
                Found::File(there) if Some(&there) == plan.record.files.get(&name) => continue,
                Found::File(there) if installed(&name) == Some(&there) => {}
                Found::Nothing => {}
                Found::File(_) | Found::Other => plan.changed.push(name.clone()),
            }
            plan.write.push((name, content));
        }
        for (name, was) in old.iter().flat_map(|record| &record.files) {
            if plan.record.files.contains_key(name) {
                continue;
            }
            match found(&folder.join(name))? {
                Found::Nothing => continue,
                Found::File(there) if there == *was => {}
                Found::File(_) | Found::Other => plan.changed.push(name.clone()),
            }
            plan.remove.push(name.clone());
        }
        Ok(plan)
    }

    /// Why this plan needs `--force`, a line for each reason.
    fn objections(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .changed
            .iter()
            .map(|name| format!("{}/{name} has been changed", self.place))
            .collect();
        if let Some(version) = &self.newer
            && !(self.write.is_empty() && self.remove.is_empty())
        {
            lines.push(format!(
                "{} is of version {}, newer than this command ({VERSION})",
                self.place,
                text::visible(version)
            ));
        }
        lines
    }

    fn apply(&self, project: &Project) -> Result<(), Failure> {
        let folder = project.path(&self.place);
        for name in &self.remove {
            let path = folder.join(name);
            fs::remove_file(&path).map_err(|error| cannot(&path, &error))?;
        }
        for (name, content) in &self.write {
            write(&folder.join(name), content.as_bytes())?;
        }
        let mut record = serde_json::to_string_pretty(&self.record)
            .map_err(|error| Failure::failed(format!("cannot write the record: {error}")))?;
        record.push('\n');
        write(&folder.join(RECORD), record.as_bytes())
    }
}

/// Gives the name to a new file with this content. What had the name, also a
/// link, is replaced and not written to.
fn write(path: &Path, content: &[u8]) -> Result<(), Failure> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let written = || -> io::Result<()> {
        fs::create_dir_all(folder)?;
        #[cfg_attr(windows, allow(unused_mut))]
        let mut builder = tempfile::Builder::new();
        // Less the umask, as for any new file.
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
        let mut file = builder.tempfile_in(folder)?;
        file.write_all(content)?;
        file.persist(path).map_err(|error| error.error)?;
        Ok(())
    };
    written().map_err(|error| cannot(path, &error))
}

/// What the place of an agent is to become.
enum Place {
    /// The installation is there already: a link, or a folder that is one.
    Linked,
    /// A link is to be made, after what is there has been removed.
    Link { remove: bool },
    /// A folder with a copy.
    Copy { plan: Plan, remove: bool },
}

/// The path without its links, also if its end is not there yet.
fn real(path: &Path) -> Option<PathBuf> {
    if path.symlink_metadata().is_ok() {
        return path.canonicalize().ok();
    }
    Some(real(path.parent()?)?.join(path.file_name()?))
}

/// The way from one folder to another, both without links.
fn relative(from: &Path, to: &Path) -> PathBuf {
    let shared = from
        .components()
        .zip(to.components())
        .take_while(|(a, b)| a == b)
        .count();
    let up = from.components().skip(shared).map(|_| Component::ParentDir);
    up.chain(to.components().skip(shared)).collect()
}

fn is_link(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|found| found.file_type().is_symlink())
}

/// Removes a link or a file, never what a link points to.
fn remove_name(path: &Path) -> Result<(), Failure> {
    // Windows removes a link to a folder as a folder.
    fs::remove_file(path)
        .or_else(|error| {
            if cfg!(windows) && is_link(path) {
                fs::remove_dir(path)
            } else {
                Err(error)
            }
        })
        .map_err(|error| cannot(path, &error))
}

fn symlink(target: &Path, place: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, place);
    #[cfg(windows)]
    return std::os::windows::fs::symlink_dir(target, place);
}

/// What the place of an agent needs, and why that needs `--force`.
fn place_of(
    project: &Project,
    agent: Agent,
    languages: &[Language],
    asked: bool,
    copy: bool,
) -> Result<(Place, Vec<String>), Failure> {
    let name = agent.place();
    let path = project.path(&name);
    let (parent, _) = name.rsplit_once('/').unwrap_or((&name, ""));
    project.check_folder(parent)?;
    let skill = real(&project.path(SKILL));
    let is_skill =
        skill.is_some() && real(&project.path(parent)).map(|p| p.join("nativane")) == skill;
    if is_skill {
        return Ok((Place::Linked, Vec::new()));
    }
    let metadata = match path.symlink_metadata() {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(cannot(&path, &error)),
    };
    let Some(metadata) = metadata else {
        let place = if copy {
            let plan = Plan::of(project, &name, languages, asked)?;
            Place::Copy {
                plan,
                remove: false,
            }
        } else {
            Place::Link { remove: false }
        };
        return Ok((place, Vec::new()));
    };
    if metadata.is_dir() {
        let plan = Plan::of(project, &name, languages, asked)?;
        let objections = plan.objections();
        return Ok((
            Place::Copy {
                plan,
                remove: false,
            },
            objections,
        ));
    }
    // A link to the installation, which may not be there yet.
    let ours = metadata.file_type().is_symlink() && {
        let target = fs::read_link(&path).map_err(|error| cannot(&path, &error))?;
        let from = path.parent().unwrap_or(&project.root);
        let joined = from.join(target);
        let lexical = joined.components().fold(PathBuf::new(), |mut all, part| {
            match part {
                Component::ParentDir => {
                    all.pop();
                }
                Component::CurDir => {}
                part => all.push(part),
            }
            all
        });
        lexical == project.path(SKILL) || (skill.is_some() && path.canonicalize().ok() == skill)
    };
    if ours && !copy {
        return Ok((Place::Linked, Vec::new()));
    }
    let objections = if ours {
        Vec::new()
    } else {
        vec![format!(
            "{name} is something else than a link to {SKILL} or a folder"
        )]
    };
    let place = if copy {
        // The files are planned once what is in the way is gone.
        let files = carried(languages);
        let plan = Plan {
            place: name,
            record: Record {
                version: VERSION.to_owned(),
                languages: languages.to_vec(),
                asked,
                files: files
                    .iter()
                    .map(|(file, content)| (file.clone(), hash(content.as_bytes())))
                    .collect(),
            },
            write: files.into_iter().collect(),
            remove: Vec::new(),
            changed: Vec::new(),
            newer: None,
        };
        Place::Copy { plan, remove: true }
    } else {
        Place::Link { remove: true }
    };
    Ok((place, objections))
}

/// Makes the link, or a copy where that cannot be done. Says which.
fn link(
    project: &Project,
    agent: Agent,
    languages: &[Language],
    asked: bool,
) -> Result<&'static str, Failure> {
    let name = agent.place();
    let path = project.path(&name);
    let parent = path.parent().unwrap_or(&project.root);
    fs::create_dir_all(parent).map_err(|error| cannot(parent, &error))?;
    let from = parent
        .canonicalize()
        .map_err(|error| cannot(parent, &error))?;
    let skill = project.path(SKILL);
    let to = skill
        .canonicalize()
        .map_err(|error| cannot(&skill, &error))?;
    // Relative, so that it holds wherever the project is checked out.
    if symlink(&relative(&from, &to), &path).is_ok() {
        return Ok("link");
    }
    Plan::of(project, &name, languages, asked)?.apply(project)?;
    Ok("copy")
}

/// The languages that the project shows it uses, each with the file that shows it.
fn detected(project: &Project) -> Vec<(Language, &'static str)> {
    let has = |sign: &str| {
        let mut folders = project.above.iter();
        folders.any(|folder| has_sign(folder, sign))
    };
    let mut found: Vec<_> = Language::ALL
        .into_iter()
        .filter_map(|language| {
            let sign = language.signs().iter().find(|sign| has(sign))?;
            Some((language, *sign))
        })
        .collect();
    // Projects in other languages have a package.json for their tools.
    if found.len() > 1 {
        found.retain(|(_, sign)| *sign != "package.json");
    }
    found
}

/// Whether the folder has a file of this name, as [`Language::signs`] has it.
fn has_sign(folder: &Path, sign: &str) -> bool {
    let Some(end) = sign.strip_prefix('*') else {
        return folder.join(sign).is_file();
    };
    fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry.file_name().to_string_lossy().ends_with(end) && entry.path().is_file()
        })
    })
}

fn names(languages: &[Language]) -> String {
    let names: Vec<&str> = languages.iter().map(|language| language.name()).collect();
    names.join(", ")
}

fn install(
    project: &Project,
    language: &[Language],
    agent: &[Agent],
    copy: bool,
    force: bool,
    as_json: bool,
) -> Result<Done, Failure> {
    project.check_folder(SKILL)?;
    let before = record(&project.path(SKILL));
    let (mut languages, asked, why) = if !language.is_empty() {
        (language.to_vec(), true, "as asked for".to_owned())
    } else if let Some(record) = before.filter(|record| record.asked) {
        (record.languages, true, "as asked for before".to_owned())
    } else {
        let found = detected(project);
        if found.is_empty() {
            let why = "all, as no file of the project shows one";
            (Language::ALL.to_vec(), false, why.to_owned())
        } else {
            let (languages, signs): (Vec<_>, Vec<_>) = found.into_iter().unzip();
            (languages, false, signs.join(", "))
        }
    };
    languages.sort();
    languages.dedup();

    let plan = Plan::of(project, SKILL, &languages, asked)?;
    let mut objections = plan.objections();
    let mut places = Vec::new();
    for one in Agent::ALL {
        let signs = one.signs().iter().any(|sign| project.path(sign).exists());
        if !signs && !agent.contains(&one) {
            continue;
        }
        let (place, more) = place_of(project, one, &languages, asked, copy)?;
        objections.extend(more);
        places.push((one, place));
    }
    if !force && !objections.is_empty() {
        return Err(Failure::failed(format!(
            "nothing was written:\n  {}\nKeep what you need of it elsewhere and run again with \
             --force, which replaces it.",
            objections.join("\n  ")
        )));
    }

    plan.apply(project)?;
    let mut agents = Vec::new();
    for (one, place) in places {
        let kind = match place {
            Place::Linked => "link",
            Place::Link { remove } => {
                if remove {
                    remove_name(&project.path(&one.place()))?;
                }
                link(project, one, &languages, asked)?
            }
            Place::Copy { plan, remove } => {
                if remove {
                    remove_name(&project.path(&plan.place))?;
                }
                plan.apply(project)?;
                "copy"
            }
        };
        agents.push((one, kind));
    }

    let written: Vec<&String> = plan.write.iter().map(|(name, _)| name).collect();
    if as_json {
        return Ok(line(&json!({
            "version": VERSION,
            "project": project_json(project),
            "path": SKILL,
            "languages": languages,
            "written": written,
            "removed": plan.remove,
            "agents": agents
                .iter()
                .map(|(one, kind)| json!({"agent": one.name(), "path": one.place(), "kind": kind}))
                .collect::<Vec<_>>(),
        })));
    }
    let what = if written.is_empty() && plan.remove.is_empty() {
        "was up to date"
    } else {
        "is installed"
    };
    let mut output = format!(
        "The skill of Nativane {VERSION} {what} in {SKILL}\nProject: {}\nReferences: {} ({why})\n",
        project.described(),
        names(&languages),
    );
    // A new project shows no language, and most of the references are too many.
    if !asked && detected(project).is_empty() {
        output += "Only those of one language: `nativane skill install --language cpp|csharp|go|python|rust`\n";
    }
    for (one, kind) in agents {
        output += &match kind {
            "link" => format!("{}: a link to it for {}\n", one.place(), one.name()),
            _ => format!("{}: a copy of it for {}\n", one.place(), one.name()),
        };
    }
    Ok(Done {
        output: output.into_bytes(),
        ..Done::default()
    })
}

fn project_json(project: &Project) -> Value {
    json!({"path": project.root.display().to_string(), "git": project.git})
}

fn line(value: &Value) -> Done {
    Done {
        output: format!("{value}\n").into_bytes(),
        ..Done::default()
    }
}

/// What there is of one installation.
struct State {
    /// `none`, `current`, `older`, `newer`, `changed` or `unknown`.
    name: &'static str,
    record: Option<Record>,
    changed: Vec<String>,
}

fn state(folder: &Path) -> Result<State, Failure> {
    let record = record(folder);
    let mut state = State {
        name: "none",
        record: None,
        changed: Vec::new(),
    };
    let Some(record) = record else {
        if folder.join(MAIN).symlink_metadata().is_ok() {
            state.name = "unknown";
        }
        return Ok(state);
    };
    let now = carried(&record.languages);
    let mut missing = false;
    for (name, was) in &record.files {
        let carries = now.get(name).map(|content| hash(content.as_bytes()));
        match found(&folder.join(name))? {
            Found::Nothing => missing = true,
            Found::File(there) if there == *was || Some(&there) == carries.as_ref() => {}
            Found::File(_) | Found::Other => state.changed.push(name.clone()),
        }
    }
    let same = record.files.len() == now.len()
        && now
            .iter()
            .all(|(name, content)| record.files.get(name) == Some(&hash(content.as_bytes())));
    state.name = if !state.changed.is_empty() {
        "changed"
    } else if numbers(&record.version) > numbers(VERSION) {
        "newer"
    } else if !same || missing {
        "older"
    } else {
        "current"
    };
    state.record = Some(record);
    Ok(state)
}

fn status(project: &Project, as_json: bool) -> Result<Done, Failure> {
    project.check_folder(SKILL)?;
    let skill = project.path(SKILL);
    let installation = state(&skill)?;
    let mut agents = Vec::new();
    for one in Agent::ALL {
        let place = one.place();
        let path = project.path(&place);
        let signs = one.signs().iter().any(|sign| project.path(sign).exists());
        let there = path.symlink_metadata().is_ok();
        if !signs && !there {
            continue;
        }
        let kind = if !there {
            "none"
        } else if skill.exists() && path.canonicalize().ok() == skill.canonicalize().ok() {
            "link"
        } else if path.symlink_metadata().is_ok_and(|found| found.is_dir()) {
            "copy"
        } else {
            "other"
        };
        let copy = match kind {
            "copy" => Some(state(&path)?.name),
            _ => None,
        };
        agents.push((one, place, kind, copy));
    }
    let version = installation.record.as_ref().map(|record| &record.version);
    let languages = installation.record.as_ref().map(|record| &record.languages);
    if as_json {
        return Ok(line(&json!({
            "command_version": VERSION,
            "project": project_json(project),
            "installation": {
                "path": SKILL,
                "state": installation.name,
                "version": version,
                "languages": languages,
                "changed": installation.changed,
            },
            "agents": agents
                .iter()
                .map(|(one, place, kind, copy)| {
                    json!({"agent": one.name(), "path": place, "kind": kind, "state": copy})
                })
                .collect::<Vec<_>>(),
        })));
    }
    let mut output = format!(
        "nativane {VERSION}\nProject: {}\n{SKILL}: {}\n",
        project.described(),
        described(&installation),
    );
    for (one, place, kind, copy) in agents {
        let what = match (kind, copy) {
            ("link", _) => "a link to it".to_owned(),
            ("copy", Some(state)) => format!("a copy, {state}"),
            ("none", _) => "missing: run `nativane skill install`".to_owned(),
            _ => "something else than the skill".to_owned(),
        };
        output += &format!("{place} ({}): {what}\n", one.name());
    }
    Ok(Done {
        output: output.into_bytes(),
        ..Done::default()
    })
}

fn described(state: &State) -> String {
    let Some(record) = &state.record else {
        return match state.name {
            "none" => "not installed: run `nativane skill install`".to_owned(),
            _ => "there, but not installed by this command".to_owned(),
        };
    };
    let what = match state.name {
        "changed" => format!("changed: {}", state.changed.join(", ")),
        "older" => "older than this command, or of another build of it: run \
                    `nativane skill install`"
            .to_owned(),
        "newer" => "newer than this command".to_owned(),
        name => name.to_owned(),
    };
    format!(
        "version {}, references {}, {what}",
        text::visible(&record.version),
        names(&record.languages)
    )
}

pub(crate) fn run(command: Option<&SkillCommand>, as_json: bool) -> Result<Done, Failure> {
    let project = Project::find()?;
    match command {
        None => status(&project, as_json),
        Some(SkillCommand::Install {
            language,
            agent,
            copy,
            force,
        }) => install(&project, language, agent, *copy, *force, as_json),
    }
}
