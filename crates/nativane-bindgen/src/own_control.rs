//! The guide on controls of your own as a file of the skill, one for each
//! language, so that a coding agent without a network has it (ADR 0032).
//!
//! It is made from the guide with its code put in ([`crate::guides::fill`]): the
//! text once, of each set of blocks only those of the language, and the platforms
//! under headings instead of `<details>`. A line of the guide that ends in
//! `<!-- for: cpp go -->` is only for these languages, and one that ends in
//! `<!-- guide only -->` is not in the skill. Links lead to the references next
//! to the file, or to GitHub.
//!
//! The parts in the text leave out what is around them in their files: what is
//! imported, how a control is made. This follows at the end, file by file, with a
//! line in the place of each part, so that the two together are whole files.

use std::io;

use crate::guides::{GUIDES, GuideError, resolve};
use crate::reference::fence;

/// The guide.
pub const GUIDE: &str = "docs/guides/own-control.md";

const REPOSITORY: &str = "https://github.com/ventrion/nativane/blob/main";

/// A language: the file of the skill, the name of the language there, what marks
/// it in the guide, the labels of its blocks, and the files of its control.
struct Language {
    path: &'static str,
    name: &'static str,
    mark: &'static str,
    labels: &'static [&'static str],
    files: &'static [&'static str],
}

const LANGUAGES: [Language; 6] = [
    Language {
        path: "skills/nativane/reference/own-control-rust.md",
        name: "Rust",
        mark: "rust",
        labels: &["Rust", "JavaScript"],
        files: &[
            "stars_gtk.rs",
            "stars_win32.rs",
            "stars_appkit.rs",
            "stars_web.rs",
            "stars_web.js",
        ],
    },
    Language {
        path: "skills/nativane/reference/own-control-cpp.md",
        name: "C++",
        mark: "cpp",
        labels: &["C++", "C++ and Go"],
        files: &["stars.h", "stars_gtk.c", "stars_win32.c", "stars_appkit.m"],
    },
    Language {
        path: "skills/nativane/reference/own-control-python.md",
        name: "Python",
        mark: "python",
        labels: &["Python"],
        files: &["stars_gtk.py", "stars_win32.py", "stars_appkit.py"],
    },
    Language {
        path: "skills/nativane/reference/own-control-go.md",
        name: "Go",
        mark: "go",
        labels: &["Go", "C++ and Go"],
        files: &[
            "stars.h",
            "stars.go",
            "stars_gtk.go",
            "stars_gtk.c",
            "stars_win32.go",
            "stars_win32.c",
            "stars_appkit.go",
            "stars_appkit.m",
        ],
    },
    Language {
        path: "skills/nativane/reference/own-control-typescript.md",
        name: "TypeScript",
        mark: "typescript",
        labels: &["TypeScript", "C++ and Go"],
        files: &[
            "stars.h",
            "stars.ts",
            "stars_gtk.c",
            "stars_win32.c",
            "stars_appkit.m",
        ],
    },
    Language {
        path: "skills/nativane/reference/own-control-csharp.md",
        name: "C#",
        mark: "csharp",
        labels: &["C#", "C++ and Go"],
        files: &[
            "stars.h",
            "Stars.cs",
            "stars_gtk.c",
            "stars_win32.c",
            "stars_appkit.m",
        ],
    },
];

/// The files of the skill, each with its path, from the filled `guide`. `read`
/// gets the content of a file of the repository.
pub fn generate(
    guide: &str,
    read: &dyn Fn(&str) -> io::Result<String>,
) -> Result<Vec<(&'static str, String)>, GuideError> {
    LANGUAGES
        .iter()
        .map(|language| {
            let mut out = text(guide, language);
            appendix(&mut out, language, read)?;
            Ok((language.path, out))
        })
        .collect()
}

/// The guide with what is for this language.
fn text(guide: &str, language: &Language) -> String {
    let mut out = String::new();
    // The heading of a platform, written once it has something under it.
    let mut platform: Option<String> = None;
    // Whether the block after a label is for another language.
    let mut skip = false;
    let mut is_left_out = false;
    let mut lines = guide.lines();
    while let Some(line) = lines.next() {
        if line.starts_with("## ") {
            is_left_out = line == "## Where to read on";
        }
        if is_left_out {
            continue;
        }
        if line.starts_with("```") {
            let block: Vec<&str> = std::iter::once(line)
                .chain(lines.by_ref().scan(true, |is_open, line| {
                    let was_open = *is_open;
                    *is_open = line != "```";
                    was_open.then_some(line)
                }))
                .collect();
            if !std::mem::take(&mut skip) {
                if let Some(platform) = platform.take() {
                    push(&mut out, &platform);
                    push(&mut out, "");
                }
                for line in block {
                    out.push_str(line);
                    out.push('\n');
                }
            }
            continue;
        }
        if let Some(name) = line
            .strip_prefix("<summary>")
            .and_then(|rest| rest.strip_suffix("</summary>"))
        {
            platform = Some(format!("### {name}"));
        } else if line == "<details>" || line == "</details>" {
            platform = None;
        } else if let Some(label) = line.strip_prefix("**").and_then(|l| l.strip_suffix("**")) {
            // The fence says the language.
            skip = !language.labels.contains(&label);
        } else if let Some(line) = for_language(line, language.mark) {
            push(&mut out, &links(line));
        }
    }
    let note = format!(
        "<!-- Generated from {GUIDE}. Do not edit. -->\n\nThis is the {} of the guide. The \
         [reference]({}.md) has the rest of the API.\n",
        language.name, language.mark
    );
    out.replacen('\n', &format!("\n\n{note}"), 1)
}

/// The line without its mark, or `None` if it is not for the language.
fn for_language<'a>(line: &'a str, mark: &str) -> Option<&'a str> {
    let Some((before, comment)) = line.rsplit_once("<!--") else {
        return Some(line);
    };
    let comment = comment.strip_suffix("-->")?.trim();
    // A comment of its own is for the generator or the website.
    if before.is_empty() || comment == "guide only" {
        return None;
    }
    match comment.strip_prefix("for:") {
        Some(marks) if !marks.split_whitespace().any(|one| one == mark) => None,
        _ => Some(before.trim_end()),
    }
}

/// Adds a line, but never two empty ones.
fn push(out: &mut String, line: &str) {
    if !line.is_empty() || !out.ends_with("\n\n") {
        out.push_str(line);
        out.push('\n');
    }
}

/// The line with the links of the guide, as seen from the skill.
fn links(line: &str) -> String {
    let mut parts = line.split("](");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str("](");
        let Some((link, rest)) = part.split_once(')') else {
            out.push_str(part);
            continue;
        };
        if link.contains("://") || link.starts_with('#') {
            out.push_str(link);
        } else if let Some(reference) = link.strip_prefix("../../skills/nativane/reference/") {
            out.push_str(reference);
        } else {
            let (file, heading) = link.split_at(link.find('#').unwrap_or(link.len()));
            match resolve(GUIDE, file) {
                Some(file) => out.push_str(&format!("{REPOSITORY}/{file}{heading}")),
                None => out.push_str(link),
            }
        }
        out.push(')');
        out.push_str(rest);
    }
    out
}

/// What the files of the control have around the parts that the text shows.
fn appendix(
    out: &mut String,
    language: &Language,
    read: &dyn Fn(&str) -> io::Result<String>,
) -> Result<(), GuideError> {
    push(out, "");
    push(out, "## The rest of each file");
    push(out, "");
    push(
        out,
        "The parts above, put where a line below names them, make these files whole.",
    );
    for name in language.files {
        let path = format!("{GUIDES}/own-control/{name}");
        let code = read(&path).map_err(|error| GuideError {
            path: GUIDE.to_owned(),
            message: format!("{path}: {error}"),
        })?;
        push(out, "");
        push(out, &format!("### {name}"));
        push(out, "");
        fence(out, &path, &without_parts(&code));
    }
    Ok(())
}

/// The code with one line for each part between `snippet:` and `end:`.
fn without_parts(code: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for line in code.lines() {
        let comment = line.trim_start();
        let mark = comment
            .strip_prefix("//")
            .or_else(|| comment.strip_prefix('#'))
            .map(str::trim_start);
        if let Some(name) = mark.and_then(|mark| mark.strip_prefix("snippet:")) {
            if depth == 0 {
                let indent = &line[..line.len() - comment.len()];
                let start = &comment[..if comment.starts_with('#') { 1 } else { 2 }];
                push(
                    &mut out,
                    &format!("{indent}{start} (part: {})", name.trim()),
                );
            }
            depth += 1;
        } else if mark.is_some_and(|mark| mark.starts_with("end:")) {
            depth -= 1;
        } else if depth == 0 {
            push(&mut out, line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILLED: &str = "# A control\n\n<!-- summary: Stars. -->\n\nAll.\n\
        Only C. <!-- for: cpp go -->\nOnly here. <!-- guide only -->\n\
        [a](form.md) [b](../../skills/nativane/reference/go.md#x)\n\n<!-- code: a -->\n\n\
        **Rust**\n\n```rust\nin rust\n```\n\n**Python**\n\n```python\nin python\n```\n\n\
        <!-- end code -->\n\n<details>\n<summary>Browser</summary>\n\n**Rust**\n\n\
        ```rust\nin a browser\n```\n\n</details>\n\n## Where to read on\n\n- More.\n";

    fn files(_: &str) -> io::Result<String> {
        Ok(
            "import\n# snippet: widget\nthe widget\n# snippet: value\nv\n# end: value\n\
            # end: widget\nnew\n"
                .to_owned(),
        )
    }

    #[test]
    fn each_language_gets_the_text_and_its_own_code() {
        let made = generate(FILLED, &files).unwrap();
        let [(_, rust), _, (path, python), _, _, _] = &made[..] else {
            panic!("six files");
        };
        assert!(path.ends_with("own-control-python.md"));
        assert!(
            python.contains("in python") && !python.contains("in rust"),
            "{python}"
        );
        assert!(
            rust.contains("### Browser\n\n```rust\nin a browser"),
            "{rust}"
        );
        assert!(!python.contains("Browser"), "{python}");
        for gone in [
            "Only C.",
            "Only here",
            "<details>",
            "**Rust**",
            "summary",
            "More.",
        ] {
            assert!(!python.contains(gone), "{gone} in {python}");
        }
        assert!(made[1].1.contains("\nOnly C.\n"), "{}", made[1].1);
        assert!(
            python
                .contains("](https://github.com/ventrion/nativane/blob/main/docs/guides/form.md)")
        );
        assert!(python.contains("[b](go.md#x)"), "{python}");
        assert!(
            python.contains("### stars_gtk.py\n\n```python\nimport\n# (part: widget)\nnew\n```"),
            "{python}"
        );
    }
}
