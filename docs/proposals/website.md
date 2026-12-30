# The website, nativane.dev

A proposal. It says what pages the site has, where each of them gets its content, which check fails when something is missing, how it is built and published, and what a visitor loads. The design is chosen among three prototypes in `site/prototypes/`, which are deleted after that. Terms are those of [CONTEXT.md](../../CONTEXT.md).

## In short

1. **The site is a view of the repository.** The spec, the references, the examples, the reports and the decisions are its content. What a page says and the repository does not know is a mistake.
2. **A page exists because an entry exists.** A new kind in `spec/nativane.toml` makes a page. If its picture, its code or its notes are missing, the check fails and names the file.
3. **The site reads what the reference reads.** `cargo xtask gen` fills the templates of `docs/reference/` today. The same functions write the data for the site, so the skill, the references and the site cannot differ.
4. **Every merge to `main` publishes it.** Nothing is published by hand.

## The pages

"Missing" is what the check finds. Each finding stops the build and names the page and the file.

| Page | What it is for | Its content comes from | Missing |
|---|---|---|---|
| `/` | In half a minute: what it is, how it looks on each system, how the code looks, how far it is | the examples `contacts` and `counter`, the pictures, the state, the measurements | a picture, an example in one of the four languages, a part of the state |
| `/start/` | Choose a system and a language | `scripts/reference-setup.sh`, `scripts/windows/reference-setup.ps1` | a combination of system and language without steps |
| `/start/<language>/` (4) | From nothing to a running window, on each system | "Depend on it" of the reference, and the example `tasks` | a language of the bindings without a page |
| `/controls/` | All kinds with a picture, in groups | the spec, `gallery.json` | a kind that is in no group |
| `/controls/<kind>/` (29 now) | One kind: what it is, pictures of each platform, code in four languages, what to know, properties, events, methods, commands of the inspection, decisions | the spec, `gallery.json`, the samples of `nativane-bindgen`, the notes (below) | a picture of a platform that has the kind, a sample in a language, the notes |
| `/guides/<name>/` (about 10) | One task: a form, many records, menus, files, work in another thread, a widget of the platform, checking an application | `docs/guides/<name>.md`, new, with code from files that the checks compile and run | code in one of the four languages, a link that leads nowhere |
| `/reference/<language>/` (4) | The whole API of one language on one page, to search with the browser | the same data as `skills/nativane/reference/<language>.md` | it differs from the reference |
| `/inspect/` | What a running program can be asked, with a program that runs in the page | `docs/reference/session/*.txt`, the help of the command, `docs/reference/mcp.json` | a command or a type of issue that the page does not name |
| `/inspect/protocol/` | The format of the messages | `docs/inspection.schema.json` | |
| `/agents/` | The skill: what it is, how an agent gets it, what the trial showed | `skills/nativane/SKILL.md`, `docs/acceptance-m4.md` | |
| `/examples/<name>/` | The larger examples: pictures, source, and live in the browser where that is possible | `crates/nativane/examples/` | an example without a line about it |
| `/how/` | How it is built, for people who want to know before they trust it | sections 1 and 2 of `docs/architecture.md` | |
| `/how/architecture/` | The whole document | `docs/architecture.md` | |
| `/how/decisions/`, `/how/decisions/<number>/` (31 now) | Why it is like this | `docs/adr/*.md` | a number that is missing or there twice |
| `/measurements/` | Start, memory and size on each system, with the machine and the method | the files of the measuring program (below) | a program or a system without a number and without a reason |
| `/state/` | What works, what is not there, what was not tried, what comes next | `docs/state.md` (below) | a part of the four |
| `/licences/` | Our licence, those of the fonts and of the crates in the programs that run in the pages | `LICENSE`, the font files, `cargo metadata` | a font without its licence |
| `/404.html` | A search field and the list of the kinds | the spec | |

Beside the pages: `/skill.zip` and `/llms.txt`, which leads agents to the skill as plain text, `sitemap.xml`, `favicon.svg` and a picture for links for each kind of page.

The navigation has six places: Start, Controls, Guides, Reference, Inspection, State. The rest is reached from the foot of each page and by the search. The language that a reader has chosen stays chosen on all pages.

### What has to change in the repository for that

Four things are written twice today or are not data. Each is a small ticket before the pages that need it.

1. **`cargo xtask site-data`** writes `site/.data/api.json`: kinds, properties, events, methods and enums, each with the spelling, the signature and the sample of each language. It uses the functions of `nativane-bindgen` that fill `{{kinds}}` and `{{snippet}}` in the references. The file is not committed.
2. **Notes for each kind,** `docs/reference/kinds/<Kind>.md`: two to six sentences that hold in every language, such as "The Table does not sort". They stand in the four templates today, partly four times. The references take them from there too.
3. **`docs/state.md`** with the four parts of the state. The section "Where it stands" of the README, "What there is not" of the skill and the site are made from it.
4. **The measuring program writes a file** (`scripts/measure/` → `docs/acceptance-m4/measurements.json`) with the machine, the revision and the numbers. The tables of the report and the page come from it. Until then the site reads the tables of the report by their headings, and stops if one is gone.

## The check

`scripts/check.sh site`, a new part, runs where the others do and before each publication:

1. **Whole:** every row of the table above under "Missing". The rules are in one file, `site/checks/content.ts`, and take their lists from the spec. No kind, language or platform is named there. A kind that is `unfinished` for a platform, or that a browser does not have, needs the sentence that says so instead of the picture.
2. **Right:** all links and anchors inside the site lead somewhere. Links to files of the repository are checked against the revision that is built.
3. **Usable:** Playwright opens one page of each kind and all controls, at 390 and 1440 pixels, light and dark. It fails on a finding of axe-core for WCAG 2.2 AA, on a page wider than the screen, on an error of a script, and on **any request to another host**.
4. **Alive:** it starts the program that runs in the page, changes a field, and finds the new value in the tree.
5. **Small:** the limits below.
6. **Same:** the reference on the site has the same entries as the one of the skill.

axe-core (MPL 2.0) is a tool for the check and not part of the site.

## What a visitor loads

| | At most, as sent | In the prototypes |
|---|---|---|
| A page of text (HTML and CSS) | 40 KB | 8 to 12 KB |
| Fonts, all of the site, two families | 60 KB | Seam 45, Redline 33, Catalogue 121 |
| Scripts on any page | 15 KB | under 3 KB |
| Pictures of the home page | 200 KB before the reader scrolls, 1,000 KB in all, on a screen with one pixel for a point | 43 to 218 KB; Catalogue 411, of which one platform is loaded |
| Pictures of a control's page | 250 KB | 49 KB |
| The program that runs in the page | 450 KB, only after a click | 409 KB with the inspection |
| The search | nothing until the field is used, then about 100 KB | not in the prototypes |

The pictures of the prototypes have mostly one pixel for a point. Those of the new gallery have two, so the numbers will be higher, by my estimate three times; WebP without loss brings them down again. The reference of a language is an exception to the first row: it is 73 to 81 KB as Markdown, without compression.

## The build

- **Astro** with static output and components of our own, in `site/`. No framework for the browser: the few scripts (choice of the language, the seams or the tree on the home page, the start of the live program) are plain modules.
- **The content is read in Astro's collections** with a schema for each, so a field that is missing is an error with the name of the file.
- **Code is coloured at build time** with Shiki, which Astro brings along, with a theme of our own from the colours of the design. Nothing of it reaches the browser.
- **Pagefind** makes the index after the build. The kinds, properties and methods get a weight, so that "sort" finds the TableColumn before an essay.
- **Dark and light** follow the system. There is no switch: one more state to test, for something that the browser can do.
- **Without scripts** all pages can be read. All four languages are then shown one below the other.

### Publication

A workflow `site.yml`:

| When | What |
|---|---|
| a merge to `main` | data, WebAssembly, build, check, publication; all on Linux |
| a pull request that changes `site/`, `spec/`, `docs/`, `skills/` or an example | the same without the publication |
| a merge that changes a backend or the gallery | before that, `site-pictures.yml` makes the pictures of Windows and macOS anew |

The pictures have a key: the hash of `crates/`, `spec/` and `site/gallery/`. If there are pictures with this key, they are used. If the runner of a platform does not come, its last pictures stay, and the page says from which revision they are. So a change of a text needs no Mac.

**One objection to what was decided.** The frame says that the workflow publishes to the branch `gh-pages`. I recommend to hand the finished site to GitHub Pages as an artifact instead (`actions/deploy-pages`). Each publication on a branch adds pictures and WebAssembly to the history of the repository for good: at an estimated 5 MB each and some hundred merges, everybody who clones all branches loads a gigabyte or more. With the artifact nothing is stored, each publication names its revision, and going back is running an older one again. It needs one setting, which only the owner can change: Pages, Source, "GitHub Actions". The domain stays.

## What is left out on purpose

- **Trackers, cookies, fonts or scripts of others.** The site stores the choice of the language in the browser and sends nothing.
- **A blog and news.** Nobody has the task to write them, and an old one says that a project is dead. The commit and the date of the last publication are at the foot of each page.
- **Versions of the documentation.** Nothing is released. With the first release, `/` shows the release and `/next/` the state of `main`; the addresses above allow that.
- **Translations.** The site is English, as the project.
- **A comparison with other toolkits.** It would be out of date soon, and unfair without a trial of each. The page `/how/` says what Nativane is not: no look of its own, no markup, no drawing.
- **Quotes, logos of users, stars.** There are none to show honestly.
- **A playground for code.** The programs that run in the page are examples of the repository. Compiling Rust for a visitor needs a server.
- **C, as a fifth language on the pages of the controls.** The header is for authors of bindings, who find it from `/how/`.

## The designs

One mark and one word for all three: the letter n as a block with one opening, and four corners, each of a different kind, as each platform has its own. `site/prototypes/brand/` has both as SVG, drawn by hand. Nobody has searched the registers of trade marks for it.

| | Idea | What speaks against it |
|---|---|---|
| **Seam** | One window of one program, sewn together of four platforms. The seams go on down the page: four columns for four platforms and for four languages. | It needs pictures of the same content on all four platforms, and pages with less than four things to compare have to live without its best device. |
| **Redline** | A data sheet. The running program is measured in the page, and red is only what the inspection says. | It speaks first to people who know why they want that. The platforms come second, and the first window that one sees is that of the browser. |
| **Catalogue** | A catalogue of parts. The headline has two choices, the system and the language, and the whole site is shown for them. | One sees one platform at a time, so the point that they are the same program has to be read. It has the most pictures and the largest font file. |

**Recommendation: Seam,** with two parts of Redline: the drawing with notes on the page of each control, and the measured live program on `/inspect/`. Seam says what is special about Nativane in a picture that needs no text and that nobody can show who does not have it. Its four columns also carry the pages that follow, as most of them compare four platforms or four languages.

All three were checked at 360, 390, 720, 1100 and 1440 pixels, light and dark: each text has a contrast of at least 4.5 to 1 (3 to 1 if large), no page is wider than the screen, no text is smaller than 13 pixels, no request leaves the page. A screen reader has not been tried.

## Order of the work

1. The data (`xtask site-data`), Astro with the chosen design, the pages of the controls, the check for them, the workflow. This replaces the present page.
2. Start, reference, inspection with the live program, state, decisions, measurements, search.
3. The guides, one ticket for two or three, as they are new text with code in four languages.
4. The notes for each kind, `docs/state.md` and the file of the measurements can be done beside 1 and 2.
