//! Generator of the skill for coding agents in `skills/nativane`: `SKILL.md` and
//! a reference of the API for each language.
//!
//! Each file comes from a template in `docs/reference`, which is written by hand.
//! What follows from the spec is put in by the generator, with the spelling of
//! the generator of each binding. Code is never written into a template: it is
//! copied from a file that the checks compile and run. A line of a template that
//! is one of these is replaced:
//!
//! | Line | Is replaced by |
//! |---|---|
//! | `{{snippet FILE NAME}}` | the lines of the file between `snippet: NAME` and `end: NAME` |
//! | `{{file FILE}}` | the whole file |
//! | `{{kinds FILE...}}` | every widget kind, each with the snippet of its name in one of the files |
//! | `{{groups}}` | the properties that several kinds share |
//! | `{{methods}}` | the methods that are neither a property nor an event |
//! | `{{enums}}` | every enum with its values |
//! | `{{state SECTION}}` | that section of `docs/state.md` |
//! | `{{section FILE HEADING}}` | the part of the document under that `##` heading |
//!
//! The page for whoever writes an extension, `docs/extensions.md`, is made in the same way.
//!
//! `{{kind_names}}` and `{{version}}`, that of the framework, are replaced
//! anywhere in a line. Under each kind, the
//! references have the notes of [`crate::notes`].

pub mod site;

use std::fmt::Write as _;
use std::io;

use thiserror::Error;

use crate::rust::{pascal, snake};
use crate::{Children, Enum, EnumValue, Kind, KindEvent, Property, Spec, Type};
use crate::{cpp, csharp, go, notes, python, rust_binding, typescript};

/// Where the templates are.
pub const TEMPLATES: &str = "docs/reference";

/// The template of each generated file, and the file.
pub const FILES: [(&str, &str); 7] = [
    ("docs/reference/skill.md.in", "skills/nativane/SKILL.md"),
    (
        "docs/reference/rust.md.in",
        "skills/nativane/reference/rust.md",
    ),
    (
        "docs/reference/cpp.md.in",
        "skills/nativane/reference/cpp.md",
    ),
    (
        "docs/reference/python.md.in",
        "skills/nativane/reference/python.md",
    ),
    ("docs/reference/go.md.in", "skills/nativane/reference/go.md"),
    (
        "docs/reference/typescript.md.in",
        "skills/nativane/reference/typescript.md",
    ),
    (
        "docs/reference/csharp.md.in",
        "skills/nativane/reference/csharp.md",
    ),
];

/// The line that says that a file is generated.
const NOTE: &str = "<!-- Generated from the API of Nativane. Do not edit. -->";

/// The kind that takes a widget of the platform.
const NATIVE_HOST: &str = "NativeHost";
/// The kind that shows records.
const TABLE: &str = "Table";
const LIST: &str = "List";

/// Why the skill cannot be generated.
#[derive(Debug, Error)]
pub enum ReferenceError {
    /// A file that a template names, or a template.
    #[error("{path}: {source}")]
    Read {
        /// The file, relative to the root of the repository.
        path: String,
        /// Why it cannot be read.
        source: io::Error,
    },
    /// A line of a template that cannot be replaced.
    #[error("{template}: {message}")]
    Template {
        /// The template.
        template: String,
        /// What is wrong.
        message: String,
    },
}

/// The files that a template takes text or code from, apart from the notes.
pub fn sources(template: &str) -> impl Iterator<Item = &str> {
    template.lines().filter_map(directive).flat_map(|words| {
        let files = match words.first() {
            Some(&"snippet" | &"file" | &"section") => 1,
            Some(&"kinds") => words.len(),
            _ => 0,
        };
        let state = (words.first() == Some(&"state")).then_some(notes::STATE);
        words.into_iter().skip(1).take(files).chain(state)
    })
}

/// Generates the files, each with its path relative to the root of the
/// repository. `read` gets the content of such a path.
pub fn generate(
    spec: &Spec,
    read: &dyn Fn(&str) -> io::Result<String>,
) -> Result<Vec<(&'static str, String)>, ReferenceError> {
    let languages: [Option<&dyn Spelling>; 7] = [
        None,
        Some(&Rust),
        Some(&Cpp),
        Some(&Python),
        Some(&Go),
        Some(&TypeScript),
        Some(&CSharp),
    ];
    FILES
        .into_iter()
        .zip(languages)
        .map(|((template, path), language)| {
            let page = Page {
                spec,
                read,
                template,
                language,
            };
            Ok((path, page.fill()?))
        })
        .collect()
}

/// Templates with their pages: that on installing for C++, that for whoever writes an
/// extension, that on how an application makes a canvas and that on the browser view, each
/// part of the skill of its package.
pub const PAGES: [(&str, &str); 4] = [
    ("docs/reference/cpp-install.md.in", "docs/install-cpp.md"),
    ("docs/reference/extensions.md.in", "docs/extensions.md"),
    (
        "docs/reference/canvas.md.in",
        "extensions/canvas/skills/nativane-canvas/making.md",
    ),
    (
        "docs/reference/browser.md.in",
        "extensions/browser/skills/nativane-browser/using.md",
    ),
];

/// Generates [`PAGES`], like the files of [`generate`].
pub fn generate_pages(
    spec: &Spec,
    read: &dyn Fn(&str) -> io::Result<String>,
) -> Result<Vec<(&'static str, String)>, ReferenceError> {
    let fill = |(template, path)| {
        let page = Page {
            spec,
            read,
            template,
            language: None,
        };
        Ok((path, page.fill()?))
    };
    PAGES.into_iter().map(fill).collect()
}

/// The file of the notes on a kind.
fn note_path(kind: &Kind) -> String {
    format!("{}/{}.md", notes::NOTES, kind.name)
}

fn note_error(kind: &Kind, message: String) -> ReferenceError {
    ReferenceError::Template {
        template: note_path(kind),
        message,
    }
}

/// The parts of the notes on a kind, whose names all are in the spec.
fn note(
    spec: &Spec,
    read: &dyn Fn(&str) -> io::Result<String>,
    kind: &Kind,
) -> Result<Vec<notes::Part>, ReferenceError> {
    let path = note_path(kind);
    let text = read(&path).map_err(|source| ReferenceError::Read { path, source })?;
    let parts = notes::parts(&text).map_err(|message| note_error(kind, message))?;
    for part in &parts {
        spell(spec, &Rust, &part.text).map_err(|message| note_error(kind, message))?;
    }
    Ok(parts)
}

/// The text with `{on:…}`, `{set:…}` and `{do:…}` as the language spells them.
fn spell(spec: &Spec, language: &dyn Spelling, text: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find('}').ok_or("a `{` is not closed")?;
        let name = &rest[1..end];
        let spelled = match name.split_once(':') {
            Some(("on", event)) if spec.events.iter().any(|e| e.name == event) => {
                Some(language.event_name(event))
            }
            Some(("set", property)) if spec.properties.iter().any(|p| p.name == property) => {
                Some(language.property_name(property))
            }
            Some(("do", method)) if METHODS.iter().any(|(m, _)| *m == method) => {
                let call = language.method(method);
                let call = call.split('(').next().unwrap_or(call);
                language.has(method).then(|| call.to_owned())
            }
            _ => None,
        };
        out.push_str(&spelled.ok_or_else(|| format!("`{{{name}}}` is not in the API"))?);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The words of a line such as `{{snippet file name}}`.
fn directive(line: &str) -> Option<Vec<&str>> {
    let inner = line.strip_prefix("{{")?.strip_suffix("}}")?;
    Some(inner.split_whitespace().collect())
}

/// One file that is generated.
struct Page<'a> {
    spec: &'a Spec,
    read: &'a dyn Fn(&str) -> io::Result<String>,
    template: &'a str,
    /// `None` for what says the same for all languages.
    language: Option<&'a dyn Spelling>,
}

impl Page<'_> {
    fn fill(&self) -> Result<String, ReferenceError> {
        let template = self.file(self.template)?;
        let names: Vec<_> = self
            .spec
            .kinds
            .iter()
            .map(|k| format!("`{}`", k.name))
            .collect();
        let mut out = String::new();
        for line in template.lines() {
            match directive(line).as_deref() {
                Some(["snippet", file, name]) => self.code(&mut out, file, Some(name))?,
                Some(["file", file]) => self.code(&mut out, file, None)?,
                Some(["kinds", files @ ..]) => self.kinds(&mut out, files)?,
                Some(["groups"]) => self.groups(&mut out)?,
                Some(["methods"]) => self.methods(&mut out)?,
                Some(["enums"]) => self.enums(&mut out)?,
                Some(["state", name]) => self.state(&mut out, name)?,
                Some(["section", file, heading @ ..]) => {
                    self.section(&mut out, file, &heading.join(" "))?
                }
                Some(_) => return Err(self.error(format!("unknown line `{line}`"))),
                None => {
                    let line = line.replace("{{version}}", env!("CARGO_PKG_VERSION"));
                    out.push_str(&line.replace("{{kind_names}}", &names.join(", ")));
                    out.push('\n');
                }
            }
        }
        Ok(with_note(&out, NOTE))
    }

    fn error(&self, message: String) -> ReferenceError {
        ReferenceError::Template {
            template: self.template.to_owned(),
            message,
        }
    }

    fn file(&self, path: &str) -> Result<String, ReferenceError> {
        (self.read)(path).map_err(|source| ReferenceError::Read {
            path: path.to_owned(),
            source,
        })
    }

    fn language(&self) -> Result<&dyn Spelling, ReferenceError> {
        self.language
            .ok_or_else(|| self.error("this needs a language".to_owned()))
    }

    /// A section of the state of the project.
    fn state(&self, out: &mut String, name: &str) -> Result<(), ReferenceError> {
        let text = self.file(notes::STATE)?;
        let section = notes::section(&text, name)
            .ok_or_else(|| self.error(format!("{} has no section `{name}`", notes::STATE)))?;
        out.push_str(&section);
        out.push('\n');
        Ok(())
    }

    /// The part of a document under a heading of the second level, with that heading.
    fn section(&self, out: &mut String, path: &str, name: &str) -> Result<(), ReferenceError> {
        let text = self.file(path)?;
        let heading = format!("## {name}");
        let mut lines = text.lines().skip_while(|line| *line != heading);
        let found = lines
            .next()
            .ok_or_else(|| self.error(format!("{path} has no `{heading}`")))?;
        let body: Vec<_> = lines.take_while(|line| !line.starts_with("## ")).collect();
        let _ = writeln!(out, "{found}\n\n{}", body.join("\n").trim());
        Ok(())
    }

    /// A block of code from a file.
    fn code(&self, out: &mut String, path: &str, name: Option<&str>) -> Result<(), ReferenceError> {
        let text = self.file(path)?;
        let code = snippet(&text, name).ok_or_else(|| {
            let name = name.unwrap_or_default();
            self.error(format!(
                "{path} has no `snippet: {name}` with its `end: {name}`"
            ))
        })?;
        fence(out, path, &code);
        Ok(())
    }

    fn kinds(&self, out: &mut String, files: &[&str]) -> Result<(), ReferenceError> {
        let language = self.language()?;
        let texts = self.texts(files)?;
        for kind in &self.spec.kinds {
            let _ = writeln!(out, "### {}\n\n{}\n", kind.name, kind.doc);
            for part in note(self.spec, self.read, kind)? {
                if part.is_for(language.id()) {
                    let text = spell(self.spec, language, &part.text)
                        .map_err(|message| note_error(kind, message))?;
                    let _ = writeln!(out, "{text}\n");
                }
            }
            let children = match kind.children {
                Children::None => "It has no children.",
                Children::One => "It takes one child.",
                Children::Any => "It takes any number of children.",
            };
            let _ = writeln!(
                out,
                "`{}` makes one, a `{}`. {children}\n",
                language.constructor(kind),
                language.handle(kind)
            );
            self.properties(out, language, &kind.properties);
            let shared: Vec<_> = self
                .spec
                .groups
                .iter()
                .filter(|group| kind.groups.contains(&group.name))
                .map(|group| format!("[{}](#{})", group.name, anchor(&group.name)))
                .collect();
            let _ = writeln!(out, "Shared properties: {}.\n", shared.join(", "));
            self.events(out, language, &kind.events)?;
            let mut methods = methods_of(kind);
            methods.retain(|method| language.has(method));
            if !methods.is_empty() {
                let names: Vec<_> = methods
                    .iter()
                    .map(|method| format!("`{}`", language.method(method)))
                    .collect();
                let _ = writeln!(
                    out,
                    "[Other methods](#other-methods): {}.\n",
                    names.join(", ")
                );
            }
            let (path, code) = self.sample(&texts, kind)?;
            fence(out, path, &code);
            out.push('\n');
        }
        out.pop();
        Ok(())
    }

    fn texts<'f>(&self, files: &[&'f str]) -> Result<Vec<(&'f str, String)>, ReferenceError> {
        files
            .iter()
            .map(|path| Ok((*path, self.file(path)?)))
            .collect()
    }

    /// The code that shows a kind, and the file that it is from.
    fn sample<'f>(
        &self,
        texts: &[(&'f str, String)],
        kind: &Kind,
    ) -> Result<(&'f str, String), ReferenceError> {
        texts
            .iter()
            .find_map(|(path, text)| Some((*path, snippet(text, Some(&kind.name))?)))
            .ok_or_else(|| {
                let files: Vec<_> = texts.iter().map(|(path, _)| *path).collect();
                self.error(format!(
                    "none of {} has a `snippet: {}`",
                    files.join(", "),
                    kind.name
                ))
            })
    }

    /// A table of properties.
    fn properties(&self, out: &mut String, language: &dyn Spelling, names: &[String]) {
        // `Spec::parse` only accepts names of properties that exist.
        let properties: Vec<_> = names
            .iter()
            .filter_map(|key| self.spec.property(key))
            .collect();
        if properties.is_empty() {
            return;
        }
        out.push_str("| Property | Default | What it is |\n|---|---|---|\n");
        for property in properties {
            let setters: Vec<_> = language
                .setters(property)
                .iter()
                .map(|setter| format!("`{setter}`"))
                .collect();
            let min = property.min.map(|min| format!(" Smallest: `{min}`."));
            row(
                out,
                &[
                    &setters.join("<br>"),
                    &language.default(property),
                    &format!("{}{}", property.doc, min.unwrap_or_default()),
                ],
            );
        }
        out.push('\n');
    }

    fn events(
        &self,
        out: &mut String,
        language: &dyn Spelling,
        events: &[KindEvent],
    ) -> Result<(), ReferenceError> {
        if events.is_empty() {
            return Ok(());
        }
        out.push_str("| Event | The handler | When |\n|---|---|---|\n");
        for event in events {
            let doc = self.spec.events.iter().find(|e| e.name == event.name);
            let doc = doc.map_or("", |e| e.doc.as_str());
            let gets = event
                .payload
                .as_ref()
                .map(|payload| format!(" The handler gets `{}`: {}", payload.name, payload.doc));
            let (method, handler) = language.handler(event);
            row(
                out,
                &[
                    &format!("`{method}`"),
                    &format!("`{handler}`"),
                    &format!("{doc}{}", gets.unwrap_or_default()),
                ],
            );
        }
        out.push('\n');
        Ok(())
    }

    fn groups(&self, out: &mut String) -> Result<(), ReferenceError> {
        let language = self.language()?;
        for group in &self.spec.groups {
            let without: Vec<_> = self
                .spec
                .kinds
                .iter()
                .filter(|kind| !kind.groups.contains(&group.name))
                .map(|kind| format!("`{}`", kind.name))
                .collect();
            let who = match without.is_empty() {
                true => "Every kind has these.".to_owned(),
                false => format!("Every kind except {} has these.", without.join(" and ")),
            };
            // A description that only says whose properties they are is left out.
            let what = match group.doc.starts_with("Properties of") {
                true => String::new(),
                false => format!("{} ", group.doc),
            };
            let _ = writeln!(out, "### {}\n\n{what}{who}\n", heading(&group.name));
            self.properties(out, language, &group.properties);
        }
        out.pop();
        Ok(())
    }

    fn methods(&self, out: &mut String) -> Result<(), ReferenceError> {
        let language = self.language()?;
        out.push_str("| Method | Kinds | What it does |\n|---|---|---|\n");
        for (method, doc) in METHODS.iter().filter(|(method, _)| language.has(method)) {
            let kinds: Vec<_> = self
                .spec
                .kinds
                .iter()
                .filter(|kind| methods_of(kind).contains(method))
                .map(|kind| kind.name.as_str())
                .collect();
            if kinds.is_empty() {
                continue;
            }
            let all_but_window = kinds.len() + 1 == self.spec.kinds.len();
            let kinds = match all_but_window {
                true => "every kind except Window".to_owned(),
                false => kinds.join(", "),
            };
            row(
                out,
                &[&format!("`{}`", language.method(method)), &kinds, doc],
            );
        }
        Ok(())
    }

    fn enums(&self, out: &mut String) -> Result<(), ReferenceError> {
        let language = self.language()?;
        for e in &self.spec.enums {
            let _ = writeln!(out, "### {}\n\n{}\n", e.name, e.doc);
            out.push_str("| Value | What it means |\n|---|---|\n");
            for value in &e.values {
                let name = format!("`{}`", language.value(e, value));
                row(out, &[&name, &value.doc]);
            }
            out.push('\n');
        }
        out.pop();
        Ok(())
    }
}

/// `note` after the front matter, if there is one, and else first.
pub(crate) fn with_note(text: &str, note: &str) -> String {
    let after = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.find("\n---\n"))
        .map(|end| end + "---\n".len() + "\n---\n".len());
    let (front, rest) = text.split_at(after.unwrap_or(0));
    format!("{front}{note}\n{rest}")
}

pub(crate) fn row(out: &mut String, cells: &[&str]) {
    for cell in cells {
        // Also in code, a `|` would end the cell.
        let _ = write!(out, "| {} ", cell.replace('|', "\\|"));
    }
    out.push_str("|\n");
}

/// The heading of the section of a group.
fn heading(group: &str) -> String {
    format!("Shared: {group}")
}

/// The link to that heading, as GitHub and others make it.
fn anchor(group: &str) -> String {
    format!("shared-{group}")
}

pub(crate) fn fence(out: &mut String, path: &str, code: &str) {
    let language = match path.rsplit_once('.').map_or("", |(_, end)| end) {
        "rs" => "rust",
        "cpp" | "hpp" => "cpp",
        "mm" => "objc++",
        "py" => "python",
        "go" => "go",
        "ts" => "ts",
        "cs" => "csharp",
        "fs" => "fsharp",
        "csproj" => "xml",
        "sh" => "sh",
        "ps1" => "powershell",
        "toml" => "toml",
        "json" => "json",
        "c" | "h" => "c",
        "m" => "objc",
        "js" => "javascript",
        _ if path.ends_with("CMakeLists.txt") => "cmake",
        _ => "text",
    };
    let _ = writeln!(out, "```{language}\n{code}```");
}

/// The lines between `snippet: NAME` and `end: NAME` in a comment, or all of
/// them without a name, in both cases without such marks and without the
/// indentation that all of them have. Where a name comes again, its lines follow
/// after a blank one.
pub(crate) fn snippet(text: &str, name: Option<&str>) -> Option<String> {
    let mark = |line: &str| {
        let line = line.trim_start();
        let comment = line.strip_prefix("//").or_else(|| line.strip_prefix('#'))?;
        let comment = comment.trim();
        let (kind, name) = comment.split_once(": ")?;
        matches!(kind, "snippet" | "end").then(|| (kind.to_owned(), name.to_owned()))
    };
    let mut inside = name.is_none();
    let mut is_ended = name.is_none();
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        match mark(line) {
            Some((kind, found)) if Some(found.as_str()) == name => {
                inside = kind == "snippet";
                if inside && lines.last().is_some_and(|line| !line.is_empty()) {
                    lines.push("");
                }
                is_ended = kind == "end";
            }
            Some(_) => {}
            // The preamble of cgo cannot begin right after the marker.
            None if inside && line.is_empty() && lines.is_empty() => {}
            // Without a marker, the blank lines on both its sides would add up.
            None if inside && !(line.is_empty() && lines.ends_with(&["", ""])) => lines.push(line),
            None => {}
        }
    }
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    if lines.is_empty() || !is_ended {
        return None;
    }
    let indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    let mut out = String::new();
    for line in lines {
        out.push_str(line.get(indent..).unwrap_or_default());
        out.push('\n');
    }
    Some(out)
}

/// The methods that are neither a property nor an event, with what they do.
const METHODS: &[(&str, &str)] = &[
    (
        "child",
        "Adds a node after the other children. One that is a child already, here or elsewhere, \
         is moved. A Window, a Dialog and a ScrollView take one only.",
    ),
    ("children", "Adds several nodes, as `child` does."),
    (
        "insert",
        "The same as `child`, but the node is at `index` afterwards, counted from 0.",
    ),
    ("clear", "Destroys all children."),
    (
        "focus",
        "Gives it the keyboard focus, when all changes made so far are shown. It may be called \
         at any time, also in the handler that empties the input and before the window is \
         shown; of several calls before the next picture, the last one counts. Without effect \
         if it is not shown or not enabled by then.",
    ),
    (
        "scroll_into_view",
        "Scrolls every ScrollView that it is in, as far as needed to show it, when all changes \
         made so far are shown. It may be called at any time, like `focus` and together with it: \
         the focus is given first. In each ScrollView the last call before the next picture \
         counts.",
    ),
    (
        "context_menu",
        "Opens this Menu when the user asks for one here: with the right button, with Ctrl and a \
         click on macOS, or with the key for it on Windows and Linux. Of several nodes at one \
         place the innermost one with a menu counts. The Menu is no child, but goes with the \
         node, and with another one in its place. A right click in a Table selects the row \
         first, so the handler of an item finds it in the selection.",
    ),
    (
        "remove_context_menu",
        "Destroys the Menu that `context_menu` has set.",
    ),
    (
        "open",
        "Shows it over a Window or a Dialog, its owner, and returns at once. While it is \
         shown, the user cannot operate the windows that it is in front of; handlers, posted \
         work and other windows go on. It is open until it is closed or, for a Message, \
         answered, and goes with its owner. Opening it again is an error: make a new one.",
    ),
    (
        "records",
        "Shows these records, each as a row, in place of those that it has. The function returns \
         the texts of one, in the order of the columns. It is called again when the record has \
         changed. Selection and position stay.",
    ),
    // `records` of a List, whose function builds a row of nodes.
    (
        "rows",
        "Shows these records, each as a row of nodes, in place of those that it has. The \
         function builds the row of one from the signal of its record and returns its node. It \
         runs for the rows in view and some around them, and what it makes goes with the row.",
    ),
    (
        "scroll_to",
        "Scrolls to the record with this key, as far as needed to show its row, when all changes \
         made so far are shown. Without effect if there is no such record then.",
    ),
    (
        "close",
        "Closes the window: runs the handler of `closed`, and then destroys it with all that \
         is in it. The Dialogs over it are closed before it, and a Message over it \
         goes without an answer. It does not ask \
         `close_requested`.",
    ),
    (
        "detach",
        "Takes it out of its parent. It keeps its state and can be a child again.",
    ),
    (
        "destroy",
        "Destroys it with all that is in it. Its handlers are dropped, and using it again is \
         an error.",
    ),
    (
        "content",
        "Shows a widget of the platform in it, in place of the one it has.",
    ),
    (
        "remove_content",
        "Takes the widget out of it, so that it can be used elsewhere.",
    ),
    (
        "follow",
        "Has the widget in it follow a state or signal: the function gets the value and shows it \
         in the widget. It runs once the interface is built, and again after each handler that \
         has changed the signal, until the node is destroyed. It may do what a handler may. A \
         second call adds a function.",
    ),
    (
        "parts",
        "Has a function tell an agent the parts of the widget, such as the bars of a chart, each \
         with a name, a text and a frame in the host. It is asked whenever an agent looks, reads \
         states and sets none.",
    ),
];

/// The names in [`METHODS`] that a kind has.
fn methods_of(kind: &Kind) -> Vec<&'static str> {
    let is_closable = kind.is_closable();
    let is_host = kind.name == NATIVE_HOST;
    METHODS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| match *name {
            "child" => kind.children != Children::None,
            "children" | "insert" | "clear" => kind.children == Children::Any,
            "focus" => kind.focusable,
            "open" => kind.owned,
            "close" => is_closable,
            "scroll_into_view" | "context_menu" | "remove_context_menu" => kind.is_item(),
            "records" => kind.name == TABLE,
            "rows" => kind.name == LIST,
            "scroll_to" => kind.name == TABLE || kind.name == LIST,
            "detach" => kind.is_child(),
            "destroy" => kind.is_destroyed(),
            _ => is_host,
        })
        .collect()
}

/// How a binding spells what the spec defines. The names and signatures come
/// from the generator of the binding.
trait Spelling {
    /// The name of the language, as in [`notes::LANGUAGES`].
    fn id(&self) -> &'static str;
    /// The method of the event of this name.
    fn event_name(&self, event: &str) -> String;
    /// The method of the property that the API calls so.
    fn property_name(&self, property: &str) -> String;
    fn constructor(&self, kind: &Kind) -> String;
    fn handle(&self, kind: &Kind) -> String;
    /// The methods of a property.
    fn setters(&self, property: &Property) -> Vec<String>;
    fn default(&self, property: &Property) -> String;
    /// The method of an event, and what the handler is.
    fn handler(&self, event: &KindEvent) -> (String, String);
    fn value(&self, of: &Enum, value: &EnumValue) -> String;
    /// A method of [`METHODS`], as a call of it looks.
    fn method(&self, name: &str) -> &'static str;
    /// Whether the binding has that method at all.
    fn has(&self, _method: &str) -> bool {
        true
    }
}

struct Rust;
struct Cpp;
struct Python;
struct Go;
struct TypeScript;
struct CSharp;

impl Spelling for Rust {
    fn id(&self) -> &'static str {
        "rust"
    }

    fn event_name(&self, event: &str) -> String {
        format!("on_{event}")
    }

    fn property_name(&self, property: &str) -> String {
        property.to_owned()
    }

    fn constructor(&self, kind: &Kind) -> String {
        format!("ui.{}()", snake(&kind.name))
    }

    fn handle(&self, kind: &Kind) -> String {
        kind.name.clone()
    }

    fn setters(&self, property: &Property) -> Vec<String> {
        let parameter = rust_binding::setter_parameter(property);
        vec![format!("{}({parameter})", property.name)]
    }

    fn default(&self, property: &Property) -> String {
        rust_binding::default_text(property, |item| format!("`{item}`"))
    }

    fn handler(&self, event: &KindEvent) -> (String, String) {
        let parameter = rust_binding::handler_parameter(event);
        let handler = parameter
            .strip_prefix("handler: impl ")
            .unwrap_or(&parameter);
        (format!("on_{}(handler)", event.name), handler.to_owned())
    }

    fn value(&self, of: &Enum, value: &EnumValue) -> String {
        rust_binding::enum_value(&of.name, &value.name)
    }

    fn method(&self, name: &str) -> &'static str {
        match name {
            "child" => "child(node)",
            "children" => "children(nodes_of_one_kind)",
            "insert" => "insert(index, node)",
            "clear" => "clear()",
            "focus" => "focus()",
            "scroll_into_view" => "scroll_into_view()",
            "context_menu" => "context_menu(menu)",
            "remove_context_menu" => "remove_context_menu()",
            "open" => "open(window)",
            "records" => "records(records, |record| texts)",
            "rows" => "records(records, |record| node)",
            "scroll_to" => "scroll_to(key)",
            "close" => "close()",
            "detach" => "detach()",
            "destroy" => "destroy()",
            "content" => "content(&widget)",
            "follow" => "follow(signal, |value| ...)",
            "parts" => "parts(|| vec![Part { name, text, frame }])",
            _ => "remove_content()",
        }
    }
}

impl Spelling for Cpp {
    fn id(&self) -> &'static str {
        "cpp"
    }

    fn event_name(&self, event: &str) -> String {
        format!("on_{event}")
    }

    fn property_name(&self, property: &str) -> String {
        cpp::name(property)
    }

    fn constructor(&self, kind: &Kind) -> String {
        format!("ui.{}()", cpp::name(&kind.name))
    }

    fn handle(&self, kind: &Kind) -> String {
        format!("nativane::{}", cpp::name(&kind.name))
    }

    fn setters(&self, property: &Property) -> Vec<String> {
        let parameter = cpp::setter_parameter(property);
        vec![format!("{}({parameter})", cpp::name(&property.name))]
    }

    fn default(&self, property: &Property) -> String {
        cpp::default_text(property)
    }

    fn handler(&self, event: &KindEvent) -> (String, String) {
        let arguments = cpp::handler_arguments(event);
        (
            format!("on_{}(handler)", event.name),
            format!("void({arguments})"),
        )
    }

    fn value(&self, of: &Enum, value: &EnumValue) -> String {
        format!(
            "nativane::{}::{}",
            cpp::name(&of.name),
            cpp::name(&value.name)
        )
    }

    fn method(&self, name: &str) -> &'static str {
        match name {
            "child" => "child(node)",
            "children" => "children({first, second})",
            "insert" => "insert(index, node)",
            "clear" => "clear()",
            "focus" => "focus()",
            "scroll_into_view" => "scroll_into_view()",
            "context_menu" => "context_menu(menu)",
            "remove_context_menu" => "remove_context_menu()",
            "open" => "open(window)",
            "records" => "records(records, function)",
            "rows" => "records(records, function)",
            "scroll_to" => "scroll_to(key)",
            "close" => "close()",
            "detach" => "detach()",
            "destroy" => "destroy()",
            "content" => "content(widget)",
            "follow" => "follow(signal, function)",
            "parts" => "parts(function)",
            _ => "remove_content()",
        }
    }
}

impl Spelling for Python {
    fn id(&self) -> &'static str {
        "python"
    }

    fn event_name(&self, event: &str) -> String {
        format!("on_{event}")
    }

    fn property_name(&self, property: &str) -> String {
        python::method(property)
    }

    fn constructor(&self, kind: &Kind) -> String {
        format!("ui.{}()", python::method(&kind.name))
    }

    fn handle(&self, kind: &Kind) -> String {
        kind.name.clone()
    }

    fn setters(&self, property: &Property) -> Vec<String> {
        let parameter = python::setter_parameter(property);
        vec![format!("{}({parameter})", python::method(&property.name))]
    }

    fn default(&self, property: &Property) -> String {
        match property.ty {
            Type::Node => "none".to_owned(),
            _ => format!("`{}`", python::default_value(property)),
        }
    }

    fn handler(&self, event: &KindEvent) -> (String, String) {
        let parameter = python::handler_parameter(event);
        let handler = parameter.strip_prefix("handler: ").unwrap_or(&parameter);
        (format!("on_{}(handler)", event.name), handler.to_owned())
    }

    fn value(&self, of: &Enum, value: &EnumValue) -> String {
        python::enum_value(&of.name, &value.name)
    }

    fn method(&self, name: &str) -> &'static str {
        match name {
            "child" => "child(node)",
            "children" => "children([first, second])",
            "insert" => "insert(index, node)",
            "clear" => "clear()",
            "focus" => "focus()",
            "scroll_into_view" => "scroll_into_view()",
            "context_menu" => "context_menu(menu)",
            "remove_context_menu" => "remove_context_menu()",
            "open" => "open(window)",
            "records" => "records(records, function)",
            "rows" => "records(records, function)",
            "scroll_to" => "scroll_to(key)",
            "close" => "close()",
            "detach" => "detach()",
            "destroy" => "destroy()",
            "content" => "content(widget)",
            "follow" => "follow(signal, function)",
            "parts" => "parts(function)",
            _ => "remove_content()",
        }
    }
}

impl Spelling for Go {
    fn id(&self) -> &'static str {
        "go"
    }

    fn event_name(&self, event: &str) -> String {
        format!("On{}", pascal(event))
    }

    fn property_name(&self, property: &str) -> String {
        go::name(property)
    }

    fn constructor(&self, kind: &Kind) -> String {
        format!("ui.{}()", go::name(&kind.name))
    }

    fn handle(&self, kind: &Kind) -> String {
        format!("nativane.{}", go::name(&kind.name))
    }

    fn setters(&self, property: &Property) -> Vec<String> {
        let mut setters = vec![go::set_signature(property)];
        setters.extend(go::insets_signature(property));
        if property.ty.can_be_bound() {
            setters.push(go::bind_signature(property));
        }
        setters
    }

    fn default(&self, property: &Property) -> String {
        match property.ty {
            Type::Node => "none".to_owned(),
            _ => format!("`{}`", go::default_value(property, str::to_owned)),
        }
    }

    fn handler(&self, event: &KindEvent) -> (String, String) {
        let signature = go::handler_signature(event);
        let method = format!("On{}", pascal(&event.name));
        let handler = signature
            .strip_prefix(&format!("{method}(handler "))
            .and_then(|rest| rest.strip_suffix(')'))
            .unwrap_or(&signature);
        (format!("{method}(handler)"), handler.to_owned())
    }

    fn value(&self, of: &Enum, value: &EnumValue) -> String {
        format!("nativane.{}", go::constant(&of.name, &value.name))
    }

    fn method(&self, name: &str) -> &'static str {
        match name {
            "child" => "Child(node)",
            "children" => "Children(first, second)",
            "insert" => "Insert(index, node)",
            "clear" => "Clear()",
            "focus" => "Focus()",
            "scroll_into_view" => "ScrollIntoView()",
            "context_menu" => "ContextMenu(menu)",
            "remove_context_menu" => "RemoveContextMenu()",
            "open" => "Open(window)",
            "records" => "nativane.TableRecords(table, records, function)",
            "rows" => "nativane.ListRecords(list, records, function)",
            "scroll_to" => "ScrollTo(key)",
            "close" => "Close()",
            "detach" => "Detach()",
            "destroy" => "Destroy()",
            "content" => "gtk.Content(host, widget)",
            "follow" => "nativane.Follow(host, signal, function)",
            "parts" => "Parts(function)",
            _ => "gtk.RemoveContent(host)",
        }
    }
}

impl Spelling for TypeScript {
    fn id(&self) -> &'static str {
        "typescript"
    }

    fn event_name(&self, event: &str) -> String {
        typescript::handler_name(event)
    }

    fn property_name(&self, property: &str) -> String {
        typescript::name(property)
    }

    fn constructor(&self, kind: &Kind) -> String {
        format!("ui.{}()", typescript::name(&kind.name))
    }

    fn handle(&self, kind: &Kind) -> String {
        kind.name.clone()
    }

    fn setters(&self, property: &Property) -> Vec<String> {
        vec![typescript::setter_signature(property)]
    }

    fn default(&self, property: &Property) -> String {
        let value = typescript::default_value(property);
        // The binding marks what is code, except numbers.
        match value.parse::<f64>() {
            Ok(_) => format!("`{value}`"),
            Err(_) => value,
        }
    }

    fn handler(&self, event: &KindEvent) -> (String, String) {
        (
            format!("{}(handler)", typescript::handler_name(&event.name)),
            typescript::handler_type(event),
        )
    }

    fn value(&self, _of: &Enum, value: &EnumValue) -> String {
        format!("\"{}\"", typescript::kebab(&value.name))
    }

    fn method(&self, name: &str) -> &'static str {
        match name {
            "child" => "child(node)",
            "children" => "children(first, second)",
            "insert" => "insert(index, node)",
            "clear" => "clear()",
            "focus" => "focus()",
            "scroll_into_view" => "scrollIntoView()",
            "context_menu" => "contextMenu(menu)",
            "remove_context_menu" => "removeContextMenu()",
            "open" => "open(owner)",
            "records" => "records(records, texts)",
            "rows" => "records(records, row)",
            "scroll_to" => "scrollTo(key)",
            "close" => "close()",
            "detach" => "detach()",
            "destroy" => "destroy()",
            "follow" => "follow(signal, show)",
            _ => "parts(tell)",
        }
    }

    // No widget of the platform can be in a NativeHost yet.
    fn has(&self, method: &str) -> bool {
        !matches!(method, "content" | "remove_content")
    }
}

impl Spelling for CSharp {
    fn id(&self) -> &'static str {
        "csharp"
    }

    fn event_name(&self, event: &str) -> String {
        csharp::handler_name(event)
    }

    fn property_name(&self, property: &str) -> String {
        csharp::name(property)
    }

    fn constructor(&self, kind: &Kind) -> String {
        format!("ui.{}()", kind.name)
    }

    fn handle(&self, kind: &Kind) -> String {
        kind.name.clone()
    }

    fn setters(&self, property: &Property) -> Vec<String> {
        csharp::setter_signatures(property)
    }

    fn default(&self, property: &Property) -> String {
        let value = csharp::default_value(property);
        // The binding marks what is code, except numbers.
        match value.parse::<f64>() {
            Ok(_) => format!("`{value}`"),
            Err(_) => value,
        }
    }

    fn handler(&self, event: &KindEvent) -> (String, String) {
        (
            format!("{}(handler)", csharp::handler_name(&event.name)),
            csharp::handler_type(event),
        )
    }

    fn value(&self, of: &Enum, value: &EnumValue) -> String {
        format!("{}.{}", of.name, csharp::name(&value.name))
    }

    fn method(&self, name: &str) -> &'static str {
        match name {
            "child" => "Child(node)",
            "children" => "Children(first, second)",
            "insert" => "Insert(index, node)",
            "clear" => "Clear()",
            "focus" => "Focus()",
            "scroll_into_view" => "ScrollIntoView()",
            "context_menu" => "ContextMenu(menu)",
            "remove_context_menu" => "RemoveContextMenu()",
            "open" => "Open(owner)",
            "records" => "Records(records, texts)",
            "rows" => "Records(records, row)",
            "scroll_to" => "ScrollTo(key)",
            "close" => "Close()",
            "detach" => "Detach()",
            "destroy" => "Destroy()",
            "content" => "Content(widget)",
            "follow" => "Follow(signal, show)",
            "parts" => "Parts(tell)",
            _ => "RemoveContent()",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "fn f() {\n    // snippet: a\n    let x = 1;\n\n    // snippet: b\n    \
                        x + 1;\n    // end: b\n    // end: a\n}\n";

    #[test]
    fn a_snippet_is_what_its_marks_enclose_without_marks_and_indentation() {
        assert_eq!(snippet(CODE, Some("a")).unwrap(), "let x = 1;\n\nx + 1;\n");
        assert_eq!(snippet(CODE, Some("b")).unwrap(), "x + 1;\n");
        assert!(
            snippet(CODE, None)
                .unwrap()
                .starts_with("fn f() {\n    let x")
        );
        assert_eq!(
            snippet("# snippet: c\nx\n# end: c\n", Some("c")).unwrap(),
            "x\n"
        );
        let marked = "# snippet: c\nx\n\n\n# end: d\n\n\ny\n# end: c\n";
        assert_eq!(snippet(marked, Some("c")).unwrap(), "x\n\n\ny\n");
    }

    #[test]
    fn a_node_is_shown_without_a_signal_and_without_a_default_to_set() {
        let spec = Spec::parse(include_str!("../../../spec/nativane.toml")).unwrap();
        let names = spec.property("names").unwrap();
        let languages: [&dyn Spelling; 6] = [&Rust, &Cpp, &Python, &Go, &TypeScript, &CSharp];
        for language in languages {
            assert_eq!(language.setters(names).len(), 1);
            assert_eq!(language.default(names), "none");
        }
    }

    #[test]
    fn typescript_is_spelled_as_its_binding_declares_it() {
        let spec = Spec::parse(include_str!("../../../spec/nativane.toml")).unwrap();
        let binding = typescript::generate(&spec);
        for kind in &spec.kinds {
            let constructor = TypeScript.constructor(kind);
            let method = constructor.strip_prefix("ui.").unwrap();
            assert!(
                binding.contains(&format!("  {method}: {}", kind.name)),
                "{method}"
            );
            for property in spec.properties_of(kind) {
                let setter = &TypeScript.setters(property)[0];
                assert!(binding.contains(&format!("  {setter}: this")), "{setter}");
            }
            for event in &kind.events {
                let (_, handler) = TypeScript.handler(event);
                let name = TypeScript.event_name(&event.name);
                let declared = format!("  {name}(handler: {handler}): this");
                assert!(binding.contains(&declared), "{declared}");
            }
        }
        for method in ["content", "remove_content"] {
            assert!(!TypeScript.has(method));
            assert!(spell(&spec, &TypeScript, &format!("{{do:{method}}}")).is_err());
        }
    }

    #[test]
    fn csharp_is_spelled_as_its_binding_declares_it() {
        let spec = Spec::parse(include_str!("../../../spec/nativane.toml")).unwrap();
        let binding = csharp::generate(&spec);
        for kind in &spec.kinds {
            let ty = &kind.name;
            assert!(binding.contains(&format!("    public {ty} {ty}(")), "{ty}");
            for property in spec.properties_of(kind) {
                for setter in CSharp.setters(property) {
                    // After it come the place of the call, or nothing.
                    let setter = setter.trim_end_matches(')');
                    // A node that is no control has a narrower interface.
                    let narrow = setter.replace("INode", "IChild");
                    assert!(
                        [setter, &narrow]
                            .iter()
                            .any(|setter| binding.contains(&format!("    public {ty} {setter}"))),
                        "{ty} {setter}"
                    );
                }
            }
            for event in &kind.events {
                let (_, handler) = CSharp.handler(event);
                let name = CSharp.event_name(&event.name);
                let declared = format!("    public {ty} {name}({handler} handler, ");
                assert!(binding.contains(&declared), "{declared}");
            }
        }
        // These are written by hand, so the generated binding does not declare them.
        for (method, call) in [("content", "Content"), ("remove_content", "RemoveContent")] {
            let spelled = spell(&spec, &CSharp, &format!("{{do:{method}}}")).unwrap();
            assert_eq!(spelled, call);
        }
    }

    #[test]
    fn a_snippet_that_is_missing_or_not_ended_is_none() {
        assert_eq!(snippet(CODE, Some("c")), None);
        assert_eq!(snippet("// snippet: a\nx\n", Some("a")), None);
    }

    #[test]
    fn the_templates_name_their_sources() {
        let template = "{{snippet a.rs x}}\n{{kinds b.rs c.rs}}\n{{enums}}\n{{file d}}\n";
        let found: Vec<_> = sources(template).collect();
        assert_eq!(found, ["a.rs", "b.rs", "c.rs", "d"]);
    }

    #[test]
    fn the_note_comes_after_the_front_matter() {
        assert_eq!(
            with_note("---\nname: a\n---\n# A\n", NOTE),
            format!("---\nname: a\n---\n{NOTE}\n# A\n")
        );
        assert_eq!(with_note("# A\n", NOTE), format!("{NOTE}\n# A\n"));
    }
}
