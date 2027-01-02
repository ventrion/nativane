//! What the site of the project shows about the API and the repository, as one
//! value that is written as `api.json` (`cargo xtask site-data`).
//!
//! Names, signatures, defaults and code samples are those of the references of
//! the skill: they come from the same functions. A map by language has the keys
//! of [`crate::notes::LANGUAGES`].

use std::collections::BTreeMap;
use std::io;

use serde::Serialize;

use super::{
    CSharp, Cpp, FILES, Go, METHODS, Page, Python, ReferenceError, Rust, Spelling, TypeScript,
    directive, methods_of, note, spell,
};
use crate::rust::snake;
use crate::{Children, Kind, Spec, Type};

/// The version of the form of `api.json`, raised when a reader has to change.
pub const FORMAT: u32 = 1;

/// The same thing as each language has it, by the name of the language.
pub type ByLanguage<T> = BTreeMap<&'static str, T>;

/// The whole of `api.json`.
#[derive(Clone, Debug, Serialize)]
pub struct Api {
    /// [`FORMAT`].
    pub format: u32,
    /// The revision that the caller has named, such as a commit.
    pub revision: Option<String>,
    /// The version of the C ABI.
    pub abi: String,
    /// The widget kinds, in the order of the spec, as are all lists from it.
    pub kinds: Vec<KindData>,
    /// The properties that kinds refer to by their keys.
    pub properties: Vec<PropertyData>,
    /// Named lists of properties that several kinds share.
    pub groups: Vec<GroupData>,
    /// Every event. What the handler of one gets depends on the kind.
    pub events: Vec<Named>,
    /// The methods that are neither a property nor an event.
    pub methods: Vec<MethodData>,
    /// The enums and their values.
    pub enums: Vec<EnumData>,
    /// The methods of the records that a Table or a List shows.
    pub records: Vec<RecordMethod>,
    /// The features a backend may or may not have.
    pub capabilities: Vec<Named>,
    /// The decision records.
    pub decisions: Vec<Decision>,
    /// The types of issue that the inspection finds.
    pub issues: Vec<IssueData>,
    /// The commands of the inspection.
    pub commands: Vec<Command>,
    /// The versions that the languages and platforms ask for, by name.
    pub versions: BTreeMap<String, String>,
}

/// Something with a name and a line of documentation.
#[derive(Clone, Debug, Serialize)]
pub struct Named {
    /// Its name in the spec.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
}

/// A widget kind.
#[derive(Clone, Debug, Serialize)]
pub struct KindData {
    /// Name in PascalCase.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// `none`, `one` or `any`.
    pub children: &'static str,
    /// Whether its control can take the keyboard focus.
    pub focusable: bool,
    /// Whether it is shown over another window, by opening it.
    pub opened: bool,
    /// The only kinds that it can be in; empty if there is no such limit.
    pub only_in: Vec<String>,
    /// The groups of shared properties that it has.
    pub groups: Vec<String>,
    /// The keys of its own properties, outside those groups.
    pub properties: Vec<String>,
    /// The events that it emits.
    pub events: Vec<KindEventData>,
    /// The names of its [`MethodData`].
    pub methods: Vec<&'static str>,
    /// What `docs/reference/kinds/<Kind>.md` says.
    pub notes: Vec<Note>,
    /// How each language makes it, and a sample.
    pub languages: ByLanguage<KindSpelling>,
}

/// Part of the notes on a kind.
#[derive(Clone, Debug, Serialize)]
pub struct Note {
    /// The language or platform that alone it holds for.
    pub only: Option<String>,
    /// Its Markdown, spelled for each language that has it.
    pub languages: ByLanguage<String>,
}

/// A kind in one language.
#[derive(Clone, Debug, Serialize)]
pub struct KindSpelling {
    /// The call that makes one.
    pub constructor: String,
    /// The type of the handle.
    pub handle: String,
    /// The code of the reference.
    pub sample: Sample,
}

/// Code from a file that the checks compile and run.
#[derive(Clone, Debug, Serialize)]
pub struct Sample {
    /// The file, relative to the root of the repository.
    pub file: String,
    /// The code.
    pub code: String,
}

/// An event as one kind emits it.
#[derive(Clone, Debug, Serialize)]
pub struct KindEventData {
    /// The name of the event.
    pub name: String,
    /// What the handler gets, if it gets something.
    pub payload: Option<Named>,
    /// The method that sets the handler, and what the handler is.
    pub languages: ByLanguage<Handler>,
}

/// The handler of an event in one language.
#[derive(Clone, Debug, Serialize)]
pub struct Handler {
    /// Such as `on_change(handler)`.
    pub method: String,
    /// The type of the handler.
    pub handler: String,
}

/// A property.
#[derive(Clone, Debug, Serialize)]
pub struct PropertyData {
    /// What groups and kinds refer to it by.
    pub key: String,
    /// What the API calls it, in snake_case.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// `bool`, `f64`, `string`, `length`, `insets`, `strings`, `bytes` or the
    /// name of an enum.
    #[serde(rename = "type")]
    pub ty: String,
    /// The smallest number allowed.
    pub min: Option<f64>,
    /// How each language sets it.
    pub languages: ByLanguage<PropertySpelling>,
}

/// A property in one language.
#[derive(Clone, Debug, Serialize)]
pub struct PropertySpelling {
    /// The signatures of the methods that set it.
    pub setters: Vec<String>,
    /// The value of a new node, as Markdown.
    pub default: String,
}

/// A named list of properties.
#[derive(Clone, Debug, Serialize)]
pub struct GroupData {
    /// Name in snake_case.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// The keys of the properties.
    pub properties: Vec<String>,
}

/// A method that is neither a property nor an event.
#[derive(Clone, Debug, Serialize)]
pub struct MethodData {
    /// The name that kinds refer to it by.
    pub name: &'static str,
    /// What it does, as Markdown.
    pub doc: &'static str,
    /// The kinds that have it.
    pub kinds: Vec<String>,
    /// What a call of it looks like.
    pub languages: ByLanguage<&'static str>,
}

/// An enum.
#[derive(Clone, Debug, Serialize)]
pub struct EnumData {
    /// Name in PascalCase.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// The values.
    pub values: Vec<ValueData>,
}

/// A value of an enum.
#[derive(Clone, Debug, Serialize)]
pub struct ValueData {
    /// Name in snake_case.
    pub name: String,
    /// One line of documentation.
    pub doc: String,
    /// How each language writes it.
    pub languages: ByLanguage<String>,
}

/// A method of the records.
#[derive(Clone, Debug, Serialize)]
pub struct RecordMethod {
    /// What it is called here, the same for all languages.
    pub name: &'static str,
    /// The call and what it does in each language, from the table of the reference.
    pub languages: ByLanguage<Call>,
}

/// A call and what it does.
#[derive(Clone, Debug, Serialize)]
pub struct Call {
    /// The call.
    pub signature: String,
    /// What it does, as Markdown.
    pub doc: String,
}

/// A decision record.
#[derive(Clone, Debug, Serialize)]
pub struct Decision {
    /// Its number.
    pub number: u32,
    /// Its heading.
    pub title: String,
    /// Its file, relative to the root of the repository.
    pub file: String,
}

/// A type of issue.
#[derive(Clone, Debug, Serialize)]
pub struct IssueData {
    /// As the inspection names it.
    #[serde(rename = "type")]
    pub ty: String,
    /// When it is found.
    pub doc: String,
    /// What to do, from the skill. Given empty, and filled by [`api`].
    pub advice: String,
}

/// A command of the inspection.
#[derive(Clone, Debug, Serialize)]
pub struct Command {
    /// Its name after `nativane`.
    pub name: String,
    /// One line about it.
    pub about: String,
    /// What `--help` says.
    pub help: String,
}

/// What the site needs that the caller finds in the repository.
#[derive(Clone, Debug, Default)]
pub struct Repository {
    /// The revision, if the caller names one.
    pub revision: Option<String>,
    /// The decision records.
    pub decisions: Vec<Decision>,
    /// The types of issue, still without advice.
    pub issues: Vec<IssueData>,
    /// The commands of the inspection.
    pub commands: Vec<Command>,
    /// The versions asked for.
    pub versions: BTreeMap<String, String>,
}

/// The names of the methods of the records, in the order of the tables.
const RECORDS: [&str; 11] = [
    "get",
    "put",
    "insert",
    "update",
    "remove",
    "sort",
    "keep_sorted",
    "set",
    "all",
    "map",
    "selected",
];

/// The languages, in the order of [`FILES`] after the skill.
const SPELLINGS: [&dyn Spelling; 6] = [&Rust, &Cpp, &Python, &Go, &TypeScript, &CSharp];

/// Puts the data together. `read` gets the content of a file by its path from
/// the root of the repository.
pub fn api(
    spec: &Spec,
    read: &dyn Fn(&str) -> io::Result<String>,
    repository: Repository,
) -> Result<Api, ReferenceError> {
    let pages: Vec<Page<'_>> = SPELLINGS
        .iter()
        .zip(&FILES[1..])
        .map(|(language, (template, _))| Page {
            spec,
            read,
            template,
            language: Some(*language),
        })
        .collect();
    let skill = Page {
        spec,
        read,
        template: FILES[0].0,
        language: None,
    };
    let kinds = kinds(spec, &pages)?;
    let by_language = |spelled: &dyn Fn(&dyn Spelling) -> String| -> ByLanguage<String> {
        SPELLINGS
            .iter()
            .map(|language| (language.id(), spelled(*language)))
            .collect()
    };
    let properties = spec
        .properties
        .iter()
        .map(|property| PropertyData {
            key: property.key.clone(),
            name: property.name.clone(),
            doc: property.doc.clone(),
            ty: type_name(&property.ty),
            min: property.min,
            languages: SPELLINGS
                .iter()
                .map(|language| {
                    let spelling = PropertySpelling {
                        setters: language.setters(property),
                        default: language.default(property),
                    };
                    (language.id(), spelling)
                })
                .collect(),
        })
        .collect();
    let methods = METHODS
        .iter()
        .map(|(name, doc)| MethodData {
            name,
            doc,
            kinds: spec
                .kinds
                .iter()
                .filter(|kind| methods_of(kind).contains(name))
                .map(|kind| kind.name.clone())
                .collect(),
            languages: SPELLINGS
                .iter()
                .filter(|language| language.has(name))
                .map(|language| (language.id(), language.method(name)))
                .collect(),
        })
        .filter(|method| !method.kinds.is_empty())
        .collect();
    let enums = spec
        .enums
        .iter()
        .map(|e| EnumData {
            name: e.name.clone(),
            doc: e.doc.clone(),
            values: e
                .values
                .iter()
                .map(|value| ValueData {
                    name: value.name.clone(),
                    doc: value.doc.clone(),
                    languages: by_language(&|language| language.value(e, value)),
                })
                .collect(),
        })
        .collect();
    let template = skill.file(skill.template)?;
    let advice: BTreeMap<_, _> = rows(&template, "| Issue | What to do |").collect();
    let mut issues = repository.issues;
    for issue in &mut issues {
        let found = advice.get(&format!("`{}`", issue.ty));
        let missing = || skill.error(format!("no advice for the issue `{}`", issue.ty));
        issue.advice = found.ok_or_else(missing)?.clone();
    }
    Ok(Api {
        format: FORMAT,
        revision: repository.revision,
        abi: format!("{}.{}", spec.abi.major, spec.abi.minor),
        kinds,
        properties,
        groups: spec
            .groups
            .iter()
            .map(|group| GroupData {
                name: group.name.clone(),
                doc: group.doc.clone(),
                properties: group.properties.clone(),
            })
            .collect(),
        events: spec
            .events
            .iter()
            .map(|event| Named {
                name: event.name.clone(),
                doc: event.doc.clone(),
            })
            .collect(),
        methods,
        enums,
        records: records(&pages)?,
        capabilities: spec
            .capabilities
            .iter()
            .map(|capability| Named {
                name: capability.name.clone(),
                doc: capability.doc.clone(),
            })
            .collect(),
        decisions: repository.decisions,
        issues,
        commands: repository.commands,
        versions: repository.versions,
    })
}

fn kinds(spec: &Spec, pages: &[Page<'_>]) -> Result<Vec<KindData>, ReferenceError> {
    // The code of the samples is in the files that `{{kinds ...}}` names.
    let mut texts = Vec::new();
    for page in pages {
        let template = page.file(page.template)?;
        let files = template
            .lines()
            .filter_map(directive)
            .find(|words| words.first() == Some(&"kinds"))
            .ok_or_else(|| page.error("there is no `{{kinds ...}}`".to_owned()))?;
        let files: Vec<String> = files[1..].iter().map(|file| (*file).to_owned()).collect();
        let found = files
            .iter()
            .map(|file| Ok((file.clone(), page.file(file)?)))
            .collect::<Result<Vec<_>, ReferenceError>>()?;
        texts.push(found);
    }
    spec.kinds
        .iter()
        .map(|kind| self::kind(spec, pages, &texts, kind))
        .collect()
}

fn kind(
    spec: &Spec,
    pages: &[Page<'_>],
    texts: &[Vec<(String, String)>],
    kind: &Kind,
) -> Result<KindData, ReferenceError> {
    let mut languages = ByLanguage::new();
    for (page, texts) in pages.iter().zip(texts) {
        let language = page.language()?;
        let texts: Vec<_> = texts
            .iter()
            .map(|(file, text)| (file.as_str(), text.clone()))
            .collect();
        let (file, code) = page.sample(&texts, kind)?;
        let spelling = KindSpelling {
            constructor: language.constructor(kind),
            handle: language.handle(kind),
            sample: Sample {
                file: file.to_owned(),
                code,
            },
        };
        languages.insert(language.id(), spelling);
    }
    let Some(first) = pages.first() else {
        unreachable!("there is a page for each of the languages");
    };
    let mut notes = Vec::new();
    for part in note(spec, first.read, kind)? {
        let mut spelled = ByLanguage::new();
        for language in SPELLINGS {
            if part.is_for(language.id()) {
                let text = spell(spec, language, &part.text)
                    .map_err(|message| super::note_error(kind, message))?;
                spelled.insert(language.id(), text);
            }
        }
        notes.push(Note {
            only: part.only,
            languages: spelled,
        });
    }
    let events = kind
        .events
        .iter()
        .map(|event| KindEventData {
            name: event.name.clone(),
            payload: event.payload.as_ref().map(|payload| Named {
                name: payload.name.clone(),
                doc: payload.doc.clone(),
            }),
            languages: SPELLINGS
                .iter()
                .map(|language| {
                    let (method, handler) = language.handler(event);
                    (language.id(), Handler { method, handler })
                })
                .collect(),
        })
        .collect();
    Ok(KindData {
        name: kind.name.clone(),
        doc: kind.doc.clone(),
        children: match kind.children {
            Children::None => "none",
            Children::One => "one",
            Children::Any => "any",
        },
        focusable: kind.focusable,
        opened: kind.owned,
        only_in: kind.only_in.clone(),
        groups: kind.groups.clone(),
        properties: kind.properties.clone(),
        events,
        methods: methods_of(kind),
        notes,
        languages,
    })
}

fn type_name(ty: &Type) -> String {
    match ty {
        Type::Enum(name) => name.clone(),
        other => snake(&format!("{other:?}")),
    }
}

/// The two cells of each row of the table with this head.
fn rows<'a>(text: &'a str, head: &'a str) -> impl Iterator<Item = (String, String)> + 'a {
    text.lines()
        .skip_while(move |line| *line != head)
        .skip(2)
        .map_while(|line| {
            let line = line.strip_prefix("| ")?.strip_suffix(" |")?;
            let (first, second) = line.split_once(" | ")?;
            let unescape = |cell: &str| cell.replace("\\|", "|");
            Some((unescape(first), unescape(second)))
        })
}

/// The table of the methods of the records of each reference.
fn records(pages: &[Page<'_>]) -> Result<Vec<RecordMethod>, ReferenceError> {
    let mut records: Vec<_> = RECORDS
        .iter()
        .map(|name| RecordMethod {
            name,
            languages: ByLanguage::new(),
        })
        .collect();
    for page in pages {
        let template = page.file(page.template)?;
        let found: Vec<_> = rows(&template, "| Method | What it does |").collect();
        let names_match = found.len() == RECORDS.len()
            && RECORDS
                .iter()
                .zip(&found)
                // Go writes a name of two words as `KeepSorted`.
                .all(|(name, (call, _))| {
                    let call = call.to_lowercase().replace('_', "");
                    // In C# the records are a list, which has `ToArray` from .NET.
                    call.contains(&name.replace('_', ""))
                        || (*name == "all" && call.contains("toarray"))
                });
        if !names_match {
            return Err(page.error(format!(
                "the table of the records does not have {}",
                RECORDS.join(", ")
            )));
        }
        let language = page.language()?.id();
        for (record, (signature, doc)) in records.iter_mut().zip(found) {
            let signature = signature.trim_matches('`').to_owned();
            record.languages.insert(language, Call { signature, doc });
        }
    }
    Ok(records)
}
