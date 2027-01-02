//! The notes on each kind, `docs/reference/kinds/<Kind>.md`, and the state of
//! the project, `docs/state.md`: what the references, the skill, the README and
//! the site say alike.
//!
//! A note is what holds in every language. What is special in one language or on
//! one platform stands between `<!-- only NAME -->` and `<!-- end only -->`,
//! where `NAME` is one of [`LANGUAGES`] or [`PLATFORMS`]. Names of the API are
//! written as the spec has them and spelled for each language: `{on:change}` is
//! the method of an event, `{set:selection}` that of a property, and
//! `{do:scroll_to}` one of the other methods.

/// Where the notes are: one file for each kind.
pub const NOTES: &str = "docs/reference/kinds";

/// The state of the project.
pub const STATE: &str = "docs/state.md";

/// The languages of the references.
pub const LANGUAGES: [&str; 6] = ["rust", "cpp", "python", "go", "typescript", "csharp"];

/// The platforms, each with the languages that have it.
pub const PLATFORMS: [(&str, &[&str]); 4] = [
    ("linux", &LANGUAGES),
    ("windows", &LANGUAGES),
    ("macos", &LANGUAGES),
    ("web", &["rust"]),
];

/// The sections of the state, by the names that templates use, with their headings.
pub const SECTIONS: [(&str, &str); 4] = [
    ("works", "Works"),
    ("not-there", "Not there"),
    ("not-tried", "Not tried"),
    ("next", "Next"),
];

/// The marks in the README between which the state is put.
pub const README_MARKS: (&str, &str) = ("<!-- state: begin -->", "<!-- state: end -->");

/// Part of a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// The language or platform that alone it holds for.
    pub only: Option<String>,
    /// Its paragraphs, with the names of the API not yet spelled.
    pub text: String,
}

impl Part {
    /// Whether the reference of the language has it.
    pub fn is_for(&self, language: &str) -> bool {
        match self.only.as_deref() {
            None => true,
            Some(only) => {
                only == language
                    || PLATFORMS
                        .iter()
                        .any(|(name, has)| *name == only && has.contains(&language))
            }
        }
    }
}

/// The parts of a note, or what is wrong with it.
pub fn parts(text: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut only: Option<String> = None;
    let mut lines: Vec<&str> = Vec::new();
    let mut end = |only: &Option<String>, lines: &mut Vec<&str>| {
        let text = lines.join("\n").trim().to_owned();
        lines.clear();
        if !text.is_empty() {
            parts.push(Part {
                only: only.clone(),
                text,
            });
        }
    };
    for line in text.lines() {
        let mark = line
            .strip_prefix("<!-- ")
            .and_then(|rest| rest.strip_suffix(" -->"));
        match mark {
            Some("end only") if only.is_some() => {
                end(&only, &mut lines);
                only = None;
            }
            Some(mark) => {
                let name = mark.strip_prefix("only ").filter(|name| {
                    LANGUAGES.contains(name) || PLATFORMS.iter().any(|(p, _)| p == name)
                });
                let Some(name) = name.filter(|_| only.is_none()) else {
                    return Err(format!("unknown or misplaced mark `{line}`"));
                };
                end(&only, &mut lines);
                only = Some(name.to_owned());
            }
            None => lines.push(line),
        }
    }
    if only.is_some() {
        return Err("`<!-- end only -->` is missing".to_owned());
    }
    end(&only, &mut lines);
    if !parts.iter().any(|part| part.only.is_none()) {
        return Err("there is no note for all languages".to_owned());
    }
    Ok(parts)
}

/// The text of a section of the state, or `None` if it has none.
pub fn section(state: &str, name: &str) -> Option<String> {
    let (_, heading) = SECTIONS.iter().find(|(key, _)| *key == name)?;
    let heading = format!("## {heading}");
    let text: Vec<_> = state
        .lines()
        .skip_while(|line| *line != heading)
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .collect();
    let text = text.join("\n").trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// The README with the state put between its marks, or what is missing. The
/// links of the state, which lies in `docs/`, are made to hold at the root.
pub fn readme(readme: &str, state: &str) -> Result<String, String> {
    let (begin, end) = README_MARKS;
    let (before, rest) = readme
        .split_once(begin)
        .ok_or_else(|| format!("the line `{begin}` is missing"))?;
    let (_, after) = rest
        .split_once(end)
        .ok_or_else(|| format!("the line `{end}` is missing"))?;
    let of = |name: &str| section(state, name).ok_or_else(|| format!("{STATE} lacks `{name}`"));
    let text = format!(
        "**Works:**\n\n{}\n\n**Not there:**\n\n{}\n\n**Next:**\n\n{}\n\n{}",
        of("works")?,
        of("not-there")?,
        of("next")?,
        of("not-tried")?,
    );
    let text = from_the_root(&text);
    Ok(format!("{before}{begin}\n\n{text}\n\n{end}{after}"))
}

/// The links of a text in `docs/` as a text at the root writes them.
fn from_the_root(text: &str) -> String {
    let mut parts = text.split("](");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str("](");
        match part.strip_prefix("../") {
            Some(rest) => out.push_str(rest),
            None => {
                if !part.starts_with('#') && !part.starts_with("https:") {
                    out.push_str("docs/");
                }
                out.push_str(part);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_has_what_holds_for_all_and_what_holds_for_one() {
        let text = "All.\n\n<!-- only web -->\nWeb.\n<!-- end only -->\n\n<!-- only go -->\nGo.\n\
                    <!-- end only -->\n";
        let found = parts(text).unwrap();
        let of = |language| {
            let found = found.iter().filter(|part| part.is_for(language));
            found.map(|part| part.text.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(of("rust"), ["All.", "Web."]);
        assert_eq!(of("go"), ["All.", "Go."]);
        assert_eq!(of("cpp"), ["All."]);
    }

    #[test]
    fn a_note_that_is_empty_or_wrongly_marked_is_refused() {
        for text in [
            "",
            "<!-- only web -->\nWeb.\n<!-- end only -->\n",
            "All.\n<!-- only amiga -->\nx\n<!-- end only -->\n",
            "All.\n<!-- only web -->\nx\n",
            "All.\n<!-- end only -->\n",
        ] {
            assert!(parts(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn the_readme_takes_the_state_between_its_marks() {
        let state = "# State\n\n## Works\n\n- [a](../a.md) [b](b.md#c) [d](https://d.dev)\n\n\
                     ## Not there\n\n- b\n\n## Not tried\n\nc\n\n## Next\n\n- d\n";
        let (begin, end) = README_MARKS;
        let old = format!("top\n{begin}\nold\n{end}\nbottom\n");
        let new = readme(&old, state).unwrap();
        assert!(new.starts_with("top\n") && new.ends_with("\nbottom\n"));
        let links = "- [a](a.md) [b](docs/b.md#c) [d](https://d.dev)";
        assert!(new.contains(links) && !new.contains("old"), "{new}");
        assert_eq!(readme(&new, state).unwrap(), new);
        assert!(readme("top\n", state).is_err());
        assert!(readme(&old, "## Works\n\n- a\n").is_err());
    }
}
