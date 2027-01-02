// Whole: every page of docs/proposals/website.md has its content. The lists
// come from the data that `cargo xtask site-data` writes from the API spec, and
// from the files of the site and the repository. A finding names the page and
// the file.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import * as repo from '../src/lib/repo.ts';
import { unpublished } from '../src/lib/packages.ts';
import { SHOWCASE } from '../src/lib/showcase.ts';
import { has, html, pages, report } from './pages.ts';

// `scripts/site-media.sh fetch` brings them. Without them the pictures are marked
// places, which is good enough to work on a text: NATIVANE_SITE_PICTURES=optional.
const PICTURES_REQUIRED = process.env.NATIVANE_SITE_PICTURES !== 'optional';

const json = (path: string) => JSON.parse(readFileSync(path, 'utf8'));
const data = (name: string) => json(join(repo.ROOT, 'site/src/data', name));
const api = json(repo.DATA);
const languages: { id: string; name: string; setup: string }[] = data('languages.json');
const platforms: { id: string; name: string; system: string }[] = data('platforms.json');
const groups: { name: string; kinds: string[] }[] = data('groups.json');
const gallery = existsSync(repo.GALLERY) ? json(repo.GALLERY) : null;

const findings: string[] = [];
const find = (page: string, file: string, what: string) => findings.push(`${page}: ${file}: ${what}`);

/** The page, or an empty text and a finding. */
function page(url: string, file: string): string {
  if (has(url)) return html(url);
  find(url, file, 'the page is not there');
  return '';
}

const inEveryLanguage = (url: string, file: string, has: (id: string) => unknown, what: string) => {
  for (const language of languages) {
    if (!has(language.id)) find(url, file, `${what} lacks ${language.name}`);
  }
};

function pictures(url: string, kind: string, state?: string) {
  const file = 'site/gallery/';
  if (!gallery) return;
  for (const platform of platforms) {
    const matches = (e: any) => e.kind === kind && (!state || e.state === state) && e.platform === platform.id;
    if (gallery.missing.some(matches)) continue;
    for (const scheme of ['light', 'dark']) {
      if (!gallery.pictures.some((p: any) => matches(p) && p.scheme === scheme)) {
        find(url, file, `no ${scheme} picture of ${state ?? kind} on ${platform.name}, and no reason`);
      }
    }
  }
}
if (PICTURES_REQUIRED && !gallery) {
  find('/docs/controls/', 'target/site-pictures/gallery.json', 'there are no pictures: run scripts/site-pictures.sh');
}

// The languages of the data are those of the site.
for (const kind of api.kinds) {
  for (const id of Object.keys(kind.languages)) {
    if (!languages.some((l) => l.id === id)) {
      find('/docs/start/', 'site/src/data/languages.json', `the language ${id} is not listed`);
    }
  }
}

// ---- the controls ----
const overview = page('/docs/controls/', 'site/src/pages/docs/controls/index.astro');
for (const kind of api.kinds) {
  const url = `/docs/controls/${repo.slug(kind.name)}/`;
  const notes = `docs/reference/kinds/${kind.name}.md`;
  if (!repo.exists(notes) || !kind.notes.length) find(url, notes, 'the notes are not there');
  if (!groups.some((group) => group.kinds.includes(kind.name))) {
    find('/docs/controls/', 'site/src/data/groups.json', `${kind.name} is in no group`);
  }
  inEveryLanguage(url, 'crates/nativane-bindgen/src/samples.rs', (id) => kind.languages[id]?.sample?.code, `a sample of ${kind.name}`);
  const text = page(url, 'spec/nativane.toml');
  if (text) inEveryLanguage(url, notes, (id) => text.includes(`data-lang="${id}"`), 'the page');
  if (overview && !overview.includes(`href="${url}"`)) find('/docs/controls/', 'site/src/data/groups.json', `no link to ${kind.name}`);
  pictures(url, kind.name);
}
for (const group of groups) {
  for (const name of group.kinds) {
    if (!api.kinds.some((k: any) => k.name === name)) {
      find('/docs/controls/', 'site/src/data/groups.json', `${name} is no kind`);
    }
  }
}

// ---- home ----
const home = page('/', 'site/src/pages/index.astro');
const example = (name: string) => repo.examples().find((e) => e.name === name);
for (const name of ['contacts', 'counter']) {
  if (!example(name)) find('/', `crates/nativane/examples/${name}.rs`, 'the example is not there');
}
inEveryLanguage('/', 'bindings/*/examples', (id) => example('counter')?.sources[id], 'the example counter');
// The applications of site/showcase, each on every system and in both looks.
const showcase = existsSync(join(SHOWCASE, 'showcase.json')) ? json(join(SHOWCASE, 'showcase.json')) : null;
if (showcase || PICTURES_REQUIRED) {
  const wanted = [
    ...['gtk', 'win32', 'appkit'].map((id) => `${id} tremor all`),
  ];
  for (const name of wanted.flatMap((w) => [`${w} light`, `${w} dark`])) {
    const isThere = (showcase ?? []).some(
      (p: any) => `${p.platform} ${p.program} ${p.scene} ${p.scheme}` === name,
    );
    if (!isThere) find('/', 'site/gallery/src/take/showcase.rs', `no picture ${name}`);
  }
}

// ---- start ----
page('/docs/start/', 'site/src/pages/docs/start/index.astro');
for (const language of languages) {
  const url = `/docs/start/${language.id}/`;
  const file = `skills/nativane/reference/${language.id}.md`;
  page(url, file);
  const setup = repo.sections(repo.document(file).body).find((s) => s.heading === language.setup);
  if (!setup) find(url, file, `no section "${language.setup}"`);
  for (const { system } of platforms) {
    if (system && setup && !setup.text.includes(system)) find(url, file, `no steps for ${system}`);
  }
}

// ---- guides ----
page('/docs/guides/', 'docs/guides/README.md');
for (const file of repo.files('docs/guides', '.md').filter((f) => !f.endsWith('README.md'))) {
  const url = `/docs/guides/${file.split('/').at(-1)!.replace('.md', '')}/`;
  page(url, file);
  const without = [...repo.read(file).matchAll(/<!-- without: (.*?) -->/g)].map((m) => m[1]);
  for (const [, block] of repo.read(file).matchAll(/<!-- code: ([^>]*)-->[\s\S]*?<!-- end code -->/g).map((m) => [m, m[0]] as const)) {
    const name = /<!-- code: (.*?) -->/.exec(block)![1];
    inEveryLanguage(url, file, (id) => {
      const language = languages.find((l) => l.id === id)!.name;
      return without.includes(language) || block.includes(`**${language}**`);
    }, `the code "${name}"`);
  }
}

// ---- beyond the controls ----
page('/docs/canvas/', 'docs/canvas.md');
page('/docs/browser/', 'extensions/browser/skills/nativane-browser/using.md');
page('/docs/extensions/', 'docs/extensions.md');
page('/docs/install-cpp/', 'docs/install-cpp.md');

// ---- reference: the same entries as that of the skill ----
page('/docs/reference/', 'site/src/pages/docs/reference/index.astro');
for (const language of languages) {
  const url = `/docs/reference/${language.id}/`;
  const file = `skills/nativane/reference/${language.id}.md`;
  const text = page(url, file);
  if (!text) continue;
  const bare = (s: string) => s.replace(/<[^>]*>|`/g, '').trim();
  const shown = [...text.matchAll(/<h([2-4])[^>]*>([\s\S]*?)<\/h\1>/g)].map((m) => `${m[1]} ${bare(m[2]!)}`);
  const written = [2, 3, 4].flatMap((level) =>
    headings(repo.read(file), level).map((h) => `${level} ${bare(h)}`),
  );
  for (const entry of written) if (!shown.includes(entry)) find(url, file, `lacks the entry "${entry.slice(2)}"`);
  if (shown.length !== written.length) find(url, file, `${shown.length} entries, the reference has ${written.length}`);
}
function headings(text: string, level: number): string[] {
  let fence = false;
  return text.split('\n').flatMap((line) => {
    if (line.startsWith('```')) fence = !fence;
    return !fence && line.startsWith(`${'#'.repeat(level)} `) ? [line.slice(level + 1)] : [];
  });
}

// ---- inspection ----
const inspect = page('/docs/inspect/', 'site/src/pages/docs/inspect/index.astro');
for (const command of api.commands) {
  if (inspect && !inspect.includes(`id="command-${command.name}"`)) find('/docs/inspect/', 'crates/nativane-cli', `the command ${command.name} is not named`);
}
for (const issue of api.issues) {
  if (inspect && !inspect.includes(`id="issue-${issue.type}"`)) find('/docs/inspect/', 'docs/inspection.schema.json', `the issue ${issue.type} is not named`);
}
if (!repo.files('docs/reference/session', '.txt').length) find('/docs/inspect/', 'docs/reference/session/', 'no session');
for (const line of repo.read('site/src/data/actions.txt').trim().split('\n')) {
  const [command] = line.split(' ');
  if (!api.commands.some((c: any) => c.name === command)) find('/docs/controls/', 'site/src/data/actions.txt', `${command} is no command`);
}
page('/docs/inspect/protocol/', 'docs/inspection.schema.json');

// ---- agents, examples, how ----
page('/docs/agents/', 'skills/nativane/SKILL.md');
page('/docs/examples/', 'crates/nativane/examples/');
for (const e of repo.examples()) {
  const file = `crates/nativane/examples/${e.name}.rs`;
  if (!e.about) find(`/docs/examples/${e.name}/`, file, 'no line about it: a comment with //! at its top');
  page(`/docs/examples/${e.name}/`, file);
}
page('/docs/how/', 'docs/architecture.md');
page('/docs/how/architecture/', 'docs/architecture.md');
page('/docs/how/decisions/', 'docs/adr/');
const numbers = repo.files('docs/adr', '.md').map((f) => Number(f.split('/').at(-1)!.split('-')[0]));
for (let number = 1; number <= Math.max(...numbers); number++) {
  const times = numbers.filter((n) => n === number).length;
  const url = `/docs/how/decisions/${number}/`;
  if (times !== 1) find(url, 'docs/adr/', `the number ${number} is there ${times} times`);
  else page(url, 'docs/adr/');
}

// ---- measurements ----
page('/docs/measurements/', 'docs/acceptance-m4/measurements.json');
const measurements = 'docs/acceptance-m4/measurements.json';
const measured = json(join(repo.ROOT, measurements)).platforms;
const programs = new Set<string>(measured.flatMap((p: any) => p.programs.map((q: any) => `${q.program}, ${q.language}`)));
for (const platform of platforms.filter((p) => p.system)) {
  const found = measured.find((m: any) => m.platform === platform.system.toLowerCase());
  for (const program of programs) {
    const entry = found?.programs.find((q: any) => `${q.program}, ${q.language}` === program);
    if (!entry?.startup_ms?.median || !Object.keys(entry.memory_mib ?? {}).length) {
      find('/docs/measurements/', measurements, `no numbers of ${program} on ${platform.system}`);
    }
  }
}

// ---- state ----
page('/docs/state/', 'docs/state.md');
const parts = repo.sections(repo.document('docs/state.md').body).filter((s) => s.text).map((s) => s.heading);
for (const part of ['Works', 'Not there', 'Not tried', 'Next']) {
  if (!parts.includes(part)) find('/docs/state/', 'docs/state.md', `no part "${part}"`);
}

// ---- a word that runs into the next, as Astro drops the end of some lines ----
for (const url of pages().filter((u) => !u.startsWith('/programs/'))) {
  const text = html(url).replace(/<(script|style|pre)[\s\S]*?<\/\1>/g, '');
  for (const [found] of text.matchAll(/[^<>]{0,30}[a-z][.,;:]?<(?:code|a |time|strong)[^>]*>[^<]*/g)) {
    find(url, 'site/src/pages', `no space in "${found.replace(/<[^>]*>/g, '|')}"`);
  }
}

// ---- what a search engine and a card for a link show ----
if (PICTURES_REQUIRED) page('/showcase/preview.jpg', 'site/showcase/preview.js');
const said = new Map<string, string>();
for (const url of pages().filter((u) => !u.startsWith('/programs/') && !u.startsWith('/404'))) {
  const text = html(url);
  const title = /<title>([^<]*)<\/title>/.exec(text)?.[1]?.replace(/&[#\w]+;/g, '-') ?? '';
  const description = /<meta name="description" content="([^"]*)"/.exec(text)?.[1]?.replace(/&[#\w]+;/g, '-') ?? '';
  if (title.length < 25 || title.length > 70) find(url, 'its title', `${title.length} letters, 25 to 70 are meant: ${title}`);
  if (description.length < 70 || description.length > 210) find(url, 'its description', `${description.length} letters, 70 to 210 are meant: ${description}`);
  for (const [what, value] of [['title', title], ['description', description]] as const) {
    const other = said.get(`${what} ${value}`);
    if (other) find(url, `its ${what}`, `the same as that of ${other}`);
    said.set(`${what} ${value}`, url);
  }
}

// ---- nobody is told to install what is not there ----
for (const url of pages().filter((u) => !u.startsWith('/programs/'))) {
  const text = html(url)
    .replace(/<\/(?:td|th|p|li|div|pre|h\d)>/g, '\n')
    .replace(/<[^>]*>/g, '');
  for (const command of unpublished(text, data('packages.json'))) {
    find(url, 'site/src/data/packages.json', `"${command}" installs what is not published`);
  }
}

// ---- licences and the rest ----
page('/docs/licences/', 'LICENSE');
const fonts = (directory: string): string[] =>
  readdirSync(join(repo.ROOT, directory), { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? fonts(`${directory}/${entry.name}`) : /\.(woff2?|ttf|otf)$/.test(entry.name) ? [`${directory}/${entry.name}`] : [],
  );
for (const font of [...fonts('site/public'), ...fonts('site/src')]) {
  const licence = font.replace(/\.\w+$/, '.txt');
  if (!repo.exists(licence)) find('/docs/licences/', licence, `the licence of ${font} is not there`);
}
const list = join(repo.PROGRAMS, 'crates.json');
for (const crate of json(list)) {
  if (!crate.license) find('/docs/licences/', 'Cargo.lock', `${crate.name} names no licence`);
}
// What the site gives away of others goes with its licences: the file that the foot of each
// page links to, and none of the interfaces of Pagefind, which it does not name.
const others = page('/licences.txt', 'site/src/pages/licences.txt.ts');
const named = [/^Rust standard library [0-9]/m, /^compiler_builtins /m, /^Pagefind [0-9]/m, /^fflate,/m, /^Vite [0-9]/m];
for (const font of fonts('site/public')) named.push(new RegExp(`/${font.split('/').at(-1)}`));
for (const head of named) {
  if (others && !head.test(others)) find('/licences.txt', 'scripts/site-programs.sh', `nothing for ${head.source}`);
}
for (const file of ['pagefind-ui.js', 'pagefind-modular-ui.js', 'pagefind-component-ui.js', 'pagefind-highlight.js']) {
  if (has(`/pagefind/${file}`)) find('/licences.txt', 'site/trim-search.mjs', `/pagefind/${file} is there, and not named`);
}
for (const url of ['/404.html', '/skill.zip', '/llms.txt', '/sitemap.xml', '/robots.txt', '/favicon.svg']) {
  page(url, 'site/');
}

report('whole', findings);
