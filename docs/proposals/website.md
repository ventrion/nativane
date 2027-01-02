# The website, nativane.dev

What pages the site has, where each of them gets its content, which check fails when something is missing, how it is built and published, and what a visitor loads. Terms are those of [CONTEXT.md](../../CONTEXT.md).

## In short

1. **The front page is a showcase, the documentation is under `/docs/`.** The front page shows an application of real size on three systems, and what a coding agent can do with it. The documentation has a navigation of its own in the same design, so it can move to a name of its own later.
2. **The documentation is a view of the repository.** The spec, the references, the examples, the measurements and the decisions are its content. What a page says and the repository does not know is a mistake.
3. **A page exists because an entry exists.** A new kind in `spec/nativane.toml` makes a page. If its picture, its code or its notes are missing, the check fails and names the file.
4. **The site reads what the reference reads.** `cargo xtask gen` fills the templates of `docs/reference/` today. The same functions write the data for the site, so the skill, the references and the site cannot differ.
5. **Every merge to `main` publishes it.** Nothing is published by hand.

## The pages

"Missing" is what the check finds. Each finding stops the build and names the page and the file.

| Page | What it is for | Its content comes from | Missing |
|---|---|---|---|
| `/` | In half a minute: what it is, how it looks on each system, what an agent can do with it, how the code looks | Tremor (`site/showcase`), the example `counter`, the transcripts of the guide "Check an application", the pictures | a picture or the recording, the example in one of the four languages |
| `/docs/` | The entrance: where to begin, and all parts | the pages below | |
| `/docs/start/` | Choose a system and a language, and which packages there will be | `scripts/reference-setup.sh`, `scripts/windows/reference-setup.ps1`, `site/src/data/packages.json` | a combination of system and language without steps |
| `/docs/start/<language>/` (4) | From nothing to a running window, on each system | "Depend on it" of the reference, and the example `tasks` | a language of the bindings without a page |
| `/docs/controls/` | All kinds with a picture, in groups | the spec, `gallery.json` | a kind that is in no group |
| `/docs/controls/<kind>/` (29 now) | One kind: what it is, pictures of each platform, code in four languages, what to know, properties, events, methods, commands of the inspection, decisions | the spec, `gallery.json`, the samples of `nativane-bindgen`, the notes (below) | a picture of a platform that has the kind, a sample in a language, the notes |
| `/docs/guides/<name>/` (about 10) | One task: a form, many records, menus, files, work in another thread, a widget of the platform, checking an application | `docs/guides/<name>.md`, new, with code from files that the checks compile and run | code in one of the four languages, a link that leads nowhere |
| `/docs/canvas/` | The canvas: what it draws, how to add it, a chart | `docs/canvas.md` and `extensions/canvas/skills/nativane-canvas/making.md` | the page |
| `/docs/extensions/` | How to write a widget of one's own for all languages | `docs/extensions.md` | the page |
| `/docs/reference/<language>/` (4) | The whole API of one language on one page, to search with the browser | the same data as `skills/nativane/reference/<language>.md` | it differs from the reference |
| `/docs/inspect/` | What a running program can be asked, with a program that runs in the page | `docs/reference/session/*.txt`, the help of the command, `docs/reference/mcp.json` | a command or a type of issue that the page does not name |
| `/docs/inspect/protocol/` | The format of the messages | `docs/inspection.schema.json` | |
| `/docs/agents/` | The skill: what it is, and how an agent gets it | `skills/nativane/SKILL.md` | |
| `/docs/examples/<name>/` | The larger examples: pictures, source, and live in the browser where that is possible | `crates/nativane/examples/` | an example without a line about it |
| `/docs/how/` | How it is built, for people who want to know before they trust it | sections 1 and 2 of `docs/architecture.md` | |
| `/docs/how/architecture/` | The whole document | `docs/architecture.md` | |
| `/docs/how/decisions/`, `/docs/how/decisions/<number>/` (31 now) | Why it is like this | `docs/adr/*.md` | a number that is missing or there twice |
| `/docs/measurements/` | Start, memory and size on each system, with the machine and the method | the files of the measuring program (below) | a program or a system without a number and without a reason |
| `/docs/state/` | What works, what is not there, what was not tried, what comes next | `docs/state.md` (below) | a part of the four |
| `/docs/licences/` | Our licence, those of the fonts and of the crates in the programs that run in the pages | `LICENSE`, the font files, `cargo metadata` | a font without its licence; `/licences.txt` without the standard library of Rust |
| `/404.html` | A search field and the list of the kinds | the spec | |

Beside the pages: `/skill.zip`, `/llms.txt`, which leads agents to the skill as plain text, `/capabilities.json`, which says the same as data, `sitemap.xml`, `favicon.svg` and a picture for links for each kind of page.

The bar at the top has the search and the choice of the language. The list at the side has all pages of the documentation in groups. The language that a reader has chosen stays chosen on all pages.

**Guides with code for each platform** have a choice of the platform at each such block, which is remembered as that of the language is. It begins with the platform of the reader. `target/site-pictures/guides/<guide>/<platform>-light.png` and `-dark.png` are the pictures of its program. They are taken by hand and kept with the others in `site-media`.

**Packages.** `site/src/data/packages.json` has an entry for each language, and the page says "Not published yet" where `published` is `false`. The page and `/capabilities.json` follow that file. In every other page that is made of a document, the command for such a package is the same mark, and the check fails if a page still tells somebody to install a package of ours that is not published: anybody could have registered its name.

### What the site needs of the repository



1. **`cargo xtask site-data`** writes `site/.data/api.json`: kinds, properties, events, methods and enums, each with the spelling, the signature and the sample of each language. It uses the functions of `nativane-bindgen` that fill `{{kinds}}` and `{{snippet}}` in the references. The file is not committed.
2. **Notes for each kind,** `docs/reference/kinds/<Kind>.md`: two to six sentences that hold in every language, such as "The Table does not sort". The references take them from there too.
3. **`docs/state.md`** with the four parts of the state. The section "Where it stands" of the README, "What there is not" of the skill and the site are made from it.
4. **The measuring program writes a file** (`scripts/measure/` → `docs/acceptance-m4/measurements.json`) with the machine, the revision and the numbers. The tables of the report and the page come from it.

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

| | At most, as sent |
|---|---|
| A page of text (HTML and CSS) | 40 KB |
| A whole document on one page: a reference, the architecture, a guide with code for each platform | 120 KB |
| Fonts, all of the site, two families | 60 KB |
| Scripts on any page | 15 KB |
| Pictures of the front page | 200 KB before the reader scrolls, 1,000 KB in all, on a screen with one pixel for a point |
| Pictures of a control's page | 250 KB |
| The program that runs in the page | 460 KB, only after a click |
| The search | nothing until the field is used, then 150 KB |

`site/checks/size.ts` and `browser.ts` have these limits.

## The build

- **Astro** with static output and components of our own, in `site/`. No framework for the browser: the few scripts (choice of the language, the seams or the tree on the home page, the start of the live program) are plain modules.
- **The content is read in Astro's collections** with a schema for each, so a field that is missing is an error with the name of the file.
- **Code is coloured at build time** with Shiki, which Astro brings along, with a theme of our own from the colours of the design. Nothing of it reaches the browser.
- **`overrides` in `site/package.json`.** `sharp` is a stub, because the site resizes no picture. For `svgo`, which Astro brings along and which this build does not run, `css-select` and `css-what` are one major version ahead of what it asks for, since 2027-01-01: the versions that it asks for, and the `domutils` under them, have security alerts, and no release of svgo or of Astro 7 had the repaired ones. Both overrides go when svgo asks for such versions itself.
- **Pagefind** makes the index after the build. The kinds, properties and methods get a weight, so that "sort" finds the TableColumn before an essay.
- **Dark and light** follow the system. There is no switch: one more state to test, for something that the browser can do.
- **Without scripts** all pages can be read. All four languages are then shown one below the other.

### Publication

A workflow `site.yml`:

| When | What |
|---|---|
| a merge to `main` | data, WebAssembly, build, check, publication; all on Linux |
| a pull request that changes `site/`, `spec/`, `docs/`, `skills/` or an example | the same without the publication |

**The pictures are not made by the build.** They come from three systems, so they are kept in the branch `site-media`: one commit without history, which replaces the one before. `scripts/site-media.sh fetch` brings them into `target/`, which the workflow does before the check, and `scripts/site-media.sh store` puts new ones there. A change of a text therefore needs no Mac. Without pictures the check fails; `NATIVANE_SITE_PICTURES=optional` lets it pass on a machine where somebody works on a text.

New pictures, after a change of a control or of Tremor:

1. `scripts/site-pictures.sh` and `scripts/site-showcase.sh` on Linux, `gh workflow run site-pictures.yml` for Windows and macOS.
2. `nativane-gallery update <new directory> target/site-pictures` puts those of Windows and macOS among the others and keeps what the run lacks, such as the dialogs from a person's Mac, and `site/showcase/publish.py` the files of Tremor.
3. `node site/showcase/preview.js` for the card that a chat shows for a link.
4. `scripts/site-media.sh store`.

**The finished site goes to GitHub Pages as an artifact** (`actions/deploy-pages`), not through the branch `gh-pages`, as was decided on 2026-12-30. Nothing of it is stored in the repository, whose history therefore does not grow with each publication, the workflow needs no right to write to the repository, each publication names its revision, and going back is running an older one again. It needs the setting Pages, Source, "GitHub Actions". The domain is a setting there as well and stays.

## What is left out on purpose

- **Trackers, cookies, fonts or scripts of others.** The site stores the choice of the language in the browser and sends nothing.
- **A blog and news.** Nobody has the task to write them, and an old one says that a project is dead. The commit and the date of the last publication are at the foot of each page.
- **Versions of the documentation.** Nothing is released. With the first release, `/` shows the release and `/next/` the state of `main`; the addresses above allow that.
- **Translations.** The site is English, as the project.
- **A comparison with other toolkits.** It would be out of date soon, and unfair without a trial of each. The page `/docs/how/` says what Nativane is not: no look of its own, no markup, no drawing.
- **Quotes, logos of users, stars.** There are none to show honestly.
- **A playground for code.** The programs that run in the page are examples of the repository. Compiling Rust for a visitor needs a server.
- **C, as a fifth language on the pages of the controls.** The header is for authors of bindings, who find it from `/docs/how/`.

## The design

The front page is dark, as the light at its top is that of 89,878 earthquakes, the data of Tremor. The documentation has the same type, colours and mark on light or dark ground, as the system of the reader wants it.

- **Colours and type** are in `site/src/styles/brand.css`, for both. `front.css` and `site.css` have what only one of them needs.
- **Type:** Schibsted Grotesk and Red Hat Mono, both under the Open Font License, whose texts are beside the files.
- **Tremor** is an application of the repository and not a drawing: its pictures and its recording are taken from the running program. [site/showcase/README.md](../../site/showcase/README.md) says where its data are from.
