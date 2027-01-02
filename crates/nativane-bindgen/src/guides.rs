//! The guides in `docs/guides`: Markdown written by hand, into which the
//! generator copies code from programs that the checks build and test.
//!
//! Each guide `<name>.md` has its program in the languages of the
//! bindings, `<name>/guide_<name>.<extension>`. Between a line `<!-- code -->`
//! or `<!-- code: NAME -->` and the line `<!-- end code -->` the generator puts
//! that code in each language, one block after the other under the name of the
//! language: the whole program, or the lines between `snippet: NAME` and
//! `end: NAME`. Code of these languages is nowhere else in a guide.
//!
//! A guide that cannot have a language yet says so with a line
//! `<!-- without: TypeScript -->`, and then has the others. Without that line a
//! missing program is an error.
//!
//! With `<!-- code from first -->` or `<!-- code: NAME from first -->` the code
//! is that of a second program, `guide_<name>_first`. With `<!-- code: NAME of
//! PATH PATH PATH PATH PATH -->` the code is that of files of the repository,
//! one for each language of the guide in the order above, such as an example that the checks
//! test already; a guide whose code comes from there has no program of its own.
//! Between `<!-- file: NAME
//! -->` and `<!-- end file -->` the generator puts the whole file
//! `<name>/NAME`, such as a transcript of the command `nativane`, which the
//! checks compare with what it prints.
//!
//! What each platform has in a file of its own comes from `<!-- platforms: NAME
//! from FILE -->` to `<!-- end platforms -->`: the lines `NAME` of the files
//! `<name>/FILE_gtk.rs`, `FILE_gtk.c` and so on ([`PLATFORMS`]). There is one
//! `<details>` for each platform, with the platform in its `<summary>`, so that
//! the reader opens the one that matters. In it are the blocks, each under the
//! names of the languages that it is for. C++ and Go share one in C, or in
//! Objective-C on macOS. A language without a file for the platform is left out, but for
//! Rust and C, which have one on each.
//!
//! `README.md` is the table of contents: between `<!-- contents -->` and
//! `<!-- end contents -->` the generator lists the guides in the order of
//! [`ORDER`], each with its title and the sentence of its line
//! `<!-- summary: ... -->`.
//!
//! The links of a guide to files and headings of the repository must lead
//! somewhere.

use std::collections::BTreeMap;
use std::io;

use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use thiserror::Error;

use crate::reference::{fence, snippet};

/// Where the guides are.
pub const GUIDES: &str = "docs/guides";

/// The languages in the order in which a guide shows them: the name, the
/// extension of the program, and the language of its blocks.
const LANGUAGES: [(&str, &str, &str); 6] = [
    ("Rust", "rs", "rust"),
    ("C++", "cpp", "cpp"),
    ("Python", "py", "python"),
    ("Go", "go", "go"),
    ("TypeScript", "ts", "ts"),
    ("C#", "cs", "csharp"),
];

/// A platform: its name, that in the names of files, and its languages, each with
/// the extension of the file.
type Platform = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// The platforms in the order in which a guide shows them.
const PLATFORMS: [Platform; 4] = [
    (
        "Linux, GTK4",
        "gtk",
        &[("Rust", "rs"), ("C++ and Go", "c"), ("Python", "py")],
    ),
    (
        "Windows, Win32",
        "win32",
        &[("Rust", "rs"), ("C++ and Go", "c"), ("Python", "py")],
    ),
    (
        "macOS, AppKit",
        "appkit",
        &[("Rust", "rs"), ("C++ and Go", "m"), ("Python", "py")],
    ),
    ("Browser", "web", &[("Rust", "rs"), ("JavaScript", "js")]),
];

/// The guides in the order in which the contents list them.
pub const ORDER: [&str; 9] = [
    "form",
    "records",
    "list",
    "document",
    "thread",
    "embedding",
    "own-control",
    "3d",
    "check",
];

/// The table of contents, which is no guide.
pub const CONTENTS: &str = "README.md";

const BEGIN_CONTENTS: &str = "<!-- contents -->";
const END_CONTENTS: &str = "<!-- end contents -->";
const SUMMARY: &str = "<!-- summary:";
const WITHOUT: &str = "<!-- without:";
const BEGIN_FILE: &str = "<!-- file:";
const END_FILE: &str = "<!-- end file -->";

const BEGIN_PLATFORMS: &str = "<!-- platforms:";
const END_PLATFORMS: &str = "<!-- end platforms -->";

const BEGIN: &str = "<!-- code";
const END: &str = "<!-- end code -->";

/// Why a guide is not as it has to be.
#[derive(Debug, Error)]
#[error("{path}: {message}")]
pub struct GuideError {
    /// The guide.
    pub path: String,
    /// What is wrong.
    pub message: String,
}

fn error(path: &str, message: impl Into<String>) -> GuideError {
    GuideError {
        path: path.to_owned(),
        message: message.into(),
    }
}

/// The guide at `path`, such as `docs/guides/form.md`, with its code put in
/// anew. `read` gets the content of a file of the repository.
pub fn fill(
    path: &str,
    text: &str,
    read: &dyn Fn(&str) -> io::Result<String>,
) -> Result<String, GuideError> {
    let name = path
        .rsplit('/')
        .next()
        .and_then(|file| file.strip_suffix(".md"))
        .ok_or_else(|| error(path, "a guide is a file <name>.md"))?;
    let languages = languages(path, text)?;
    let programs = |suffix: &str| -> Result<Vec<(String, String)>, GuideError> {
        languages
            .iter()
            .map(|(language, extension, _)| {
                let program = name.replace('-', "_");
                let program = format!("{GUIDES}/{name}/guide_{program}{suffix}.{extension}");
                let code = read(&program)
                    .map_err(|e| error(path, format!("it lacks {language}: {program}: {e}")))?;
                Ok((program, code))
            })
            .collect()
    };
    let mut out = String::new();
    let mut lines = text.lines();
    let mut has_program = false;
    while let Some(line) = lines.next() {
        out.push_str(line);
        out.push('\n');
        if let Some(mark) = line.strip_prefix(BEGIN_FILE) {
            let file = mark
                .strip_suffix("-->")
                .map(str::trim)
                .ok_or_else(|| error(path, format!("unknown line `{line}`")))?;
            let file = format!("{GUIDES}/{name}/{file}");
            let content = read(&file).map_err(|e| error(path, format!("{file}: {e}")))?;
            if !lines.by_ref().any(|line| line == END_FILE) {
                return Err(error(path, format!("`{line}` has no `{END_FILE}`")));
            }
            out.push('\n');
            fence(&mut out, &file, &content);
            out.push('\n');
            out.push_str(END_FILE);
            out.push('\n');
            continue;
        }
        if let Some(mark) = line.strip_prefix(BEGIN_PLATFORMS) {
            let (part, file) = mark
                .strip_suffix("-->")
                .and_then(|mark| mark.split_once(" from "))
                .ok_or_else(|| error(path, format!("unknown line `{line}`")))?;
            let file = format!("{GUIDES}/{name}/{}", file.trim());
            if !lines.by_ref().any(|line| line == END_PLATFORMS) {
                return Err(error(path, format!("`{line}` has no `{END_PLATFORMS}`")));
            }
            platforms(&mut out, path, part.trim(), &file, read)?;
            continue;
        }
        let Some(mark) = line.strip_prefix(BEGIN) else {
            if line == END || line == END_FILE || line == END_PLATFORMS {
                return Err(error(
                    path,
                    format!("`{line}` without a line that begins it"),
                ));
            }
            continue;
        };
        let unknown = || error(path, format!("unknown line `{line}`"));
        let mark = mark
            .strip_suffix("-->")
            .map(str::trim)
            .ok_or_else(unknown)?;
        let (mark, of) = match mark.split_once(" of ") {
            Some((mark, of)) => (mark.trim(), Some(of)),
            None => (mark, None),
        };
        let (mark, from) = match mark.split_once("from ") {
            Some((mark, from)) => (mark.trim(), Some(from)),
            None => (mark, None),
        };
        let part = match mark {
            "" => None,
            named if named.starts_with(':') => Some(named[1..].trim()),
            _ => return Err(unknown()),
        };
        has_program |= of.is_some() || part.is_none() && from.is_none();
        let programs = match (of, from) {
            (Some(of), None) => files(path, of, &languages, read)?,
            (None, Some(from)) => programs(&format!("_{from}"))?,
            (None, None) => programs("")?,
            (Some(_), Some(_)) => return Err(unknown()),
        };

        // What was there is replaced.
        if !lines.by_ref().any(|line| line == END) {
            return Err(error(path, format!("`{line}` has no `{END}`")));
        }
        for ((language, _, _), (program, code)) in languages.iter().zip(&programs) {
            let code = snippet(code, part).ok_or_else(|| {
                let part = part.unwrap_or_default();
                error(
                    path,
                    format!("{program} has no `snippet: {part}` with its `end: {part}`"),
                )
            })?;
            out.push_str(&format!("\n**{language}**\n\n"));
            fence(&mut out, program, &code);
        }
        out.push('\n');
        out.push_str(END);
        out.push('\n');
    }
    if !has_program {
        return Err(error(
            path,
            format!("it lacks the whole program: `{BEGIN} -->`"),
        ));
    }
    check_code(path, &out)?;
    Ok(out)
}

/// The languages that a guide has: all but those that it says it is without.
fn languages(
    path: &str,
    text: &str,
) -> Result<Vec<(&'static str, &'static str, &'static str)>, GuideError> {
    let mut languages = LANGUAGES.to_vec();
    for line in text.lines() {
        let Some(mark) = line.strip_prefix(WITHOUT) else {
            continue;
        };
        let without = mark.strip_suffix("-->").map(str::trim);
        let place = languages
            .iter()
            .position(|(language, _, _)| Some(*language) == without)
            .ok_or_else(|| error(path, format!("unknown line `{line}`")))?;
        languages.remove(place);
    }
    Ok(languages)
}

/// The files of a mark with `of`, one for each of the `languages`.
fn files(
    path: &str,
    of: &str,
    languages: &[(&str, &str, &str)],
    read: &dyn Fn(&str) -> io::Result<String>,
) -> Result<Vec<(String, String)>, GuideError> {
    let files: Vec<&str> = of.split_whitespace().collect();
    if files.len() != languages.len() {
        let message = format!("`of {of}` does not name one file for each language");
        return Err(error(path, message));
    }
    languages
        .iter()
        .zip(files)
        .map(|((language, _, _), file)| {
            let code =
                read(file).map_err(|e| error(path, format!("it lacks {language}: {file}: {e}")))?;
            Ok((file.to_owned(), code))
        })
        .collect()
}

/// The files of the repository that the marks of a guide with `of` name.
pub fn sources(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter_map(|line| line.strip_prefix(BEGIN)?.strip_suffix("-->"))
        .filter_map(|mark| mark.split_once(" of "))
        .flat_map(|(_, of)| of.split_whitespace())
}

/// The lines `part` of the files of each platform, `file` with the name of the
/// platform and an extension.
fn platforms(
    out: &mut String,
    path: &str,
    part: &str,
    file: &str,
    read: &dyn Fn(&str) -> io::Result<String>,
) -> Result<(), GuideError> {
    for (platform, short, languages) in PLATFORMS {
        out.push_str(&format!("\n<details>\n<summary>{platform}</summary>\n\n"));
        let mut is_empty = true;
        for (language, extension) in languages {
            let file = format!("{file}_{short}.{extension}");
            let code = match read(&file) {
                Err(e)
                    if e.kind() == io::ErrorKind::NotFound
                        && ["Python", "JavaScript"].contains(language) =>
                {
                    continue;
                }
                code => code.map_err(|e| error(path, format!("{file}: {e}")))?,
            };
            match snippet(&code, Some(part)) {
                Some(code) => {
                    out.push_str(&format!("**{language}**\n\n"));
                    fence(out, &file, &code);
                    out.push('\n');
                    is_empty = false;
                }
                // In a browser Rust and JavaScript have a part each.
                None if short == "web" => {}
                None => {
                    let message = format!("{file} has no `snippet: {part}` with its `end: {part}`");
                    return Err(error(path, message));
                }
            }
        }
        if is_empty {
            let message = format!("{file}_{short} has no `snippet: {part}`");
            return Err(error(path, message));
        }
        out.push_str("</details>\n");
    }
    out.push_str(&format!("\n{END_PLATFORMS}\n"));
    Ok(())
}

/// The table of contents at `path` with its list made anew from `guides`, each
/// with its path and its text.
pub fn contents(path: &str, text: &str, guides: &[(String, String)]) -> Result<String, GuideError> {
    let mut entries = Vec::new();
    for (guide, content) in guides {
        let file = guide.rsplit('/').next().unwrap_or(guide);
        let name = file.strip_suffix(".md").unwrap_or(file);
        let place = ORDER
            .iter()
            .position(|listed| *listed == name)
            .ok_or_else(|| error(guide, "it has no place in `guides::ORDER`"))?;
        let title = content
            .lines()
            .find_map(|line| line.strip_prefix("# "))
            .ok_or_else(|| error(guide, "it has no title"))?;
        let summary = content
            .lines()
            .find_map(|line| line.strip_prefix(SUMMARY)?.strip_suffix("-->"))
            .ok_or_else(|| error(guide, format!("it lacks a line `{SUMMARY} ... -->`")))?;
        entries.push((place, format!("- [{title}]({file}): {}\n", summary.trim())));
    }
    entries.sort();

    let lacks = |mark: &str| error(path, format!("it lacks the line `{mark}`"));
    let (before, rest) = text
        .split_once(&format!("{BEGIN_CONTENTS}\n"))
        .ok_or_else(|| lacks(BEGIN_CONTENTS))?;
    let (_, after) = rest
        .split_once(END_CONTENTS)
        .ok_or_else(|| lacks(END_CONTENTS))?;
    let list: String = entries.into_iter().map(|(_, entry)| entry).collect();
    Ok(format!(
        "{before}{BEGIN_CONTENTS}\n\n{list}\n{END_CONTENTS}{after}"
    ))
}

/// Fails for code of one of the languages that no program has.
fn check_code(path: &str, text: &str) -> Result<(), GuideError> {
    let mut inside = false;
    for line in text.lines() {
        if [BEGIN, BEGIN_PLATFORMS, BEGIN_FILE]
            .iter()
            .any(|mark| line.starts_with(mark))
        {
            inside = true;
        } else if [END, END_PLATFORMS, END_FILE].contains(&line) {
            inside = false;
        } else if let Some(info) = line.trim_start().strip_prefix("```")
            && !inside
            && LANGUAGES
                .iter()
                .any(|(_, _, fenced)| *fenced == info.trim())
        {
            let message = format!("the code of `{line}` is written into the guide");
            return Err(error(path, message));
        }
    }
    Ok(())
}

/// Fails for a link of the text to a file or a heading of the repository that
/// does not exist. `read` gets the content of a file, and `exists` says whether
/// there is a file or a directory.
pub fn check_links(
    path: &str,
    text: &str,
    read: &dyn Fn(&str) -> io::Result<String>,
    exists: &dyn Fn(&str) -> bool,
) -> Result<(), GuideError> {
    for link in links(text) {
        if link.contains("://") || link.starts_with("mailto:") {
            continue;
        }
        let dead = |why: &str| error(path, format!("the link `{link}` is dead: {why}"));
        let (file, heading) = match link.split_once('#') {
            Some((file, heading)) => (file, Some(heading)),
            None => (link.as_str(), None),
        };
        let target = if file.is_empty() {
            path.to_owned()
        } else {
            resolve(path, file).ok_or_else(|| dead("it leaves the repository"))?
        };
        if !file.is_empty() && !exists(&target) {
            return Err(dead("there is no such file"));
        }
        let Some(heading) = heading else { continue };
        let found = if target == path {
            text.to_owned()
        } else {
            read(&target).map_err(|e| dead(&e.to_string()))?
        };
        if !anchors(&found).iter().any(|anchor| anchor == heading) {
            return Err(dead("there is no such heading"));
        }
    }
    Ok(())
}

/// The targets of the links and pictures.
pub fn links(text: &str) -> Vec<String> {
    Parser::new(text)
        .filter_map(|event| match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                Some(dest_url.into_string())
            }
            _ => None,
        })
        .collect()
}

/// The path of `file` as seen from the file `from`.
pub(crate) fn resolve(from: &str, file: &str) -> Option<String> {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in file.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// The names by which GitHub lets a link lead to the headings.
fn anchors(text: &str) -> Vec<String> {
    let mut seen = BTreeMap::new();
    let mut anchors = Vec::new();
    let mut heading: Option<String> = None;
    let mut in_block = false;
    for event in Parser::new(text) {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))) => in_block = true,
            Event::End(TagEnd::CodeBlock) => in_block = false,
            Event::Start(Tag::Heading { .. }) => heading = Some(String::new()),
            Event::Text(part) | Event::Code(part) if !in_block => {
                if let Some(heading) = &mut heading {
                    heading.push_str(&part);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                let Some(heading) = heading.take() else {
                    continue;
                };
                let slug: String = heading
                    .to_lowercase()
                    .chars()
                    .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
                    .map(|c| if c == ' ' { '-' } else { c })
                    .collect();
                let count = seen.entry(slug.clone()).or_insert(0);
                anchors.push(match *count {
                    0 => slug,
                    n => format!("{slug}-{n}"),
                });
                *count += 1;
            }
            _ => {}
        }
    }
    anchors
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "docs/guides/form.md";
    const GUIDE: &str = "# A form\n\n<!-- code: a -->\nold\n<!-- end code -->\n\n\
                         <!-- code -->\n<!-- end code -->\n";

    fn program(path: &str) -> io::Result<String> {
        let comment = if path.ends_with(".py") { "#" } else { "//" };
        Ok(format!(
            "{comment} snippet: a\nx in {path}\n{comment} end: a\nrest\n"
        ))
    }

    #[test]
    fn each_mark_gets_the_code_of_all_languages() {
        let filled = fill(PATH, GUIDE, &program).unwrap();
        assert!(!filled.contains("old"), "{filled}");
        let order = [
            "**Rust**",
            "**C++**",
            "**Python**",
            "**Go**",
            "**TypeScript**",
            "**C#**",
        ];
        let found: Vec<_> = order.map(|name| filled.find(name)).into();
        assert!(found.is_sorted() && found[0].is_some(), "{filled}");
        assert!(filled.contains("```go\nx in docs/guides/form/guide_form.go\n```"));
        assert!(filled.contains("```ts\nx in docs/guides/form/guide_form.ts\n```"));
        assert!(filled.contains("```csharp\nx in docs/guides/form/guide_form.cs\n```"));
        assert!(filled.contains("```python\nx in docs/guides/form/guide_form.py\nrest\n```"));
        assert_eq!(fill(PATH, &filled, &program).unwrap(), filled);
    }

    #[test]
    fn a_guide_without_a_language_or_with_a_mark_that_leads_nowhere_fails() {
        let without_go = |path: &str| match path.ends_with(".go") {
            true => Err(io::ErrorKind::NotFound.into()),
            false => program(path),
        };
        let message = fill(PATH, GUIDE, &without_go).unwrap_err().to_string();
        assert!(message.contains("lacks Go"), "{message}");

        let one_language = |path: &str| match path.ends_with(".go") {
            true => Ok("x\n".to_owned()),
            false => program(path),
        };
        let message = fill(PATH, GUIDE, &one_language).unwrap_err().to_string();
        assert!(
            message.contains("guide_form.go has no `snippet: a`"),
            "{message}"
        );

        for (guide, part) in [
            ("<!-- code -->\n", "has no `<!-- end code -->`"),
            ("<!-- end code -->\n", "without a line"),
            ("<!-- code a -->\n<!-- end code -->\n", "unknown line"),
            ("# A form\n", "lacks the whole program"),
            (
                "```rust\nfn main() {}\n```\n<!-- code -->\n<!-- end code -->\n",
                "written into the guide",
            ),
        ] {
            let message = fill(PATH, guide, &program).unwrap_err().to_string();
            assert!(message.contains(part), "{message}");
        }
    }

    #[test]
    fn a_guide_is_without_a_language_only_if_it_says_so() {
        let without_typescript = |path: &str| match path.ends_with(".ts") {
            true => Err(io::ErrorKind::NotFound.into()),
            false => program(path),
        };
        let message = fill(PATH, GUIDE, &without_typescript)
            .unwrap_err()
            .to_string();
        assert!(message.contains("lacks TypeScript"), "{message}");

        let guide = format!("<!-- without: TypeScript -->\n{GUIDE}");
        let filled = fill(PATH, &guide, &without_typescript).unwrap();
        assert!(filled.contains("**Go**"), "{filled}");
        assert!(!filled.contains("**TypeScript**"), "{filled}");
        assert_eq!(fill(PATH, &filled, &without_typescript).unwrap(), filled);

        // Files from elsewhere are one for each language that is left.
        let of = "<!-- without: TypeScript -->\n\
                  <!-- code: a of one.rs two.cpp three.py four.go six.cs -->\n<!-- end code -->\n";
        let filled = fill(PATH, of, &program).unwrap();
        assert!(filled.contains("```go\nx in four.go\n```"), "{filled}");

        let unknown = guide.replace("TypeScript", "Blood");
        let message = fill(PATH, &unknown, &program).unwrap_err().to_string();
        assert!(message.contains("unknown line"), "{message}");
    }

    #[test]
    fn a_mark_takes_a_second_program_or_a_whole_file() {
        let guide = "<!-- code -->\n<!-- end code -->\n<!-- code: a from first -->\n\
                     <!-- end code -->\n<!-- file: run.txt -->\nold\n<!-- end file -->\n\
                     <!-- file: more.rs -->\n<!-- end file -->\n";
        let filled = fill(PATH, guide, &program).unwrap();
        assert!(
            filled.contains("x in docs/guides/form/guide_form_first.py"),
            "{filled}"
        );
        assert!(filled.contains("```text\n// snippet: a\n"), "{filled}");
        assert!(filled.contains("x in docs/guides/form/run.txt"), "{filled}");
        assert!(filled.contains("```rust\n// snippet: a\nx in docs/guides/form/more.rs"));
        assert_eq!(fill(PATH, &filled, &program).unwrap(), filled);

        let message = fill(PATH, "<!-- file: a.txt -->\n", &program)
            .unwrap_err()
            .to_string();
        assert!(message.contains("has no `<!-- end file -->`"), "{message}");
    }

    #[test]
    fn a_mark_takes_files_from_elsewhere_instead_of_a_program() {
        let guide = "<!-- code: a of one.rs two.cpp three.py four.go five.ts six.cs -->\nold\n\
                     <!-- end code -->\n";
        let only = |path: &str| match path.contains("guide_") {
            true => Err(io::ErrorKind::NotFound.into()),
            false => program(path),
        };
        let filled = fill(PATH, guide, &only).unwrap();
        assert!(!filled.contains("old"), "{filled}");
        assert!(filled.contains("```python\nx in three.py\n```"), "{filled}");
        assert_eq!(fill(PATH, &filled, &only).unwrap(), filled);
        assert_eq!(
            sources(guide).collect::<Vec<_>>(),
            [
                "one.rs", "two.cpp", "three.py", "four.go", "five.ts", "six.cs"
            ]
        );

        let short = guide.replace(" six.cs", "");
        let message = fill(PATH, &short, &only).unwrap_err().to_string();
        assert!(message.contains("one file for each language"), "{message}");
    }

    #[test]
    fn a_mark_for_the_platforms_takes_the_files_of_each() {
        let guide = "<!-- code -->\n<!-- end code -->\n<!-- platforms: a from stars -->\n\
                     old\n<!-- end platforms -->\n";
        // In a browser the part is in one of the two files.
        let files = |path: &str| match path.ends_with("stars_web.rs") {
            true => Ok("nothing\n".to_owned()),
            false => program(path),
        };
        let filled = fill(PATH, guide, &files).unwrap();
        assert!(!filled.contains("old"), "{filled}");
        for part in [
            "<details>\n<summary>Linux, GTK4</summary>\n\n**Rust**\n\n```rust\n\
             x in docs/guides/form/stars_gtk.rs\n```\n\n**C++ and Go**\n\n```c\n",
            "```objc\nx in docs/guides/form/stars_appkit.m\n```\n\n**Python**\n",
            "<summary>Browser</summary>\n\n**JavaScript**\n\n```javascript\n\
             x in docs/guides/form/stars_web.js\n```\n\n</details>\n\n<!-- end platforms -->\n",
        ] {
            assert!(filled.contains(part), "{part}\n--- is not in\n{filled}");
        }
        assert_eq!(fill(PATH, &filled, &files).unwrap(), filled);

        // Not every language can do it on each platform, but Rust and C can.
        let lacks = |missing: &'static str| {
            move |path: &str| match path.ends_with(missing) {
                true => Err(io::ErrorKind::NotFound.into()),
                false => program(path),
            }
        };
        let filled = fill(PATH, guide, &lacks("win32.py")).unwrap();
        assert!(!filled.contains("stars_win32.py") && filled.contains("stars_gtk.py"));
        assert!(fill(PATH, guide, &lacks("win32.c")).is_err());

        let without_c = |path: &str| match path.ends_with(".c") {
            true => Ok("nothing\n".to_owned()),
            false => program(path),
        };
        let message = fill(PATH, guide, &without_c).unwrap_err().to_string();
        assert!(
            message.contains("stars_gtk.c has no `snippet: a`"),
            "{message}"
        );
        let open = guide.replace("<!-- end platforms -->\n", "");
        let message = fill(PATH, &open, &files).unwrap_err().to_string();
        assert!(
            message.contains("has no `<!-- end platforms -->`"),
            "{message}"
        );
    }

    #[test]
    fn the_contents_list_each_guide_in_order_with_its_summary() {
        let guide = |name: &str, title: &str| {
            let text = format!("# {title}\n\n<!-- summary: About {name}. -->\n");
            (format!("docs/guides/{name}.md"), text)
        };
        let guides = [guide("records", "Many"), guide("form", "A form")];
        let readme = "# Guides\n\n<!-- contents -->\nold\n<!-- end contents -->\nmore\n";
        let made = contents("docs/guides/README.md", readme, &guides).unwrap();
        assert_eq!(
            made,
            "# Guides\n\n<!-- contents -->\n\n- [A form](form.md): About form.\n\
             - [Many](records.md): About records.\n\n<!-- end contents -->\nmore\n"
        );
        for (guides, part) in [
            ([guide("other", "Other")], "no place"),
            (
                [("docs/guides/form.md".to_owned(), "# A\n".to_owned())],
                "summary",
            ),
        ] {
            let message = contents("docs/guides/README.md", readme, &guides)
                .unwrap_err()
                .to_string();
            assert!(message.contains(part), "{message}");
        }
    }

    #[test]
    fn a_dead_link_to_a_file_or_a_heading_fails() {
        let other = "# B\n## The `Grid`, and more\n## Twice\n## Twice\n```\n# not one\n```\n";
        let read = |_: &str| Ok(other.to_owned());
        let exists = |path: &str| ["docs/guides/b.md", "README.md"].contains(&path);
        let check = |text: &str| check_links(PATH, text, &read, &exists);

        check("[b](b.md) [r](../../README.md) [w](https://nativane.dev/x#y)").unwrap();
        check("[g](b.md#the-grid-and-more) [t](b.md#twice-1) [h](#a-form)\n\n# A form").unwrap();
        for link in [
            "c.md",
            "b.md#not-one",
            "b.md#twice-2",
            "#missing",
            "../../../x.md",
        ] {
            let message = check(&format!("[x]({link})")).unwrap_err().to_string();
            assert!(message.contains(link), "{message}");
        }
    }
}
