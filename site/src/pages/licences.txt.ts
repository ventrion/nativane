// All that the site gives away of others, with the licences, in one file: what is compiled
// into the programs of the pages (scripts/site-programs.sh), and what the pages bring besides.
// Each text is read from where the thing itself comes from.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import type { APIRoute } from 'astro';
import { PROGRAMS, ROOT } from '../lib/repo.ts';

const modules = join(ROOT, 'site/node_modules');
const text = (path: string) => readFileSync(path, 'utf8').trim();

/** As scripts/release/licences.py writes an entry. */
const entry = (name: string, source: string, licence: string) =>
  ['='.repeat(78), name, source, '='.repeat(78), '', licence, ''].join('\n');

const version = (name: string): string => JSON.parse(text(join(modules, name, 'package.json'))).version;

/** The file `LICENSE` of a package of npm, which Pagefind has in a directory of that name. */
function licenceOf(name: string): string {
  const path = join(modules, name, 'LICENSE');
  return text(statSync(path).isDirectory() ? join(path, 'LICENSE') : path);
}

export const GET: APIRoute = () => {
  const programs = join(PROGRAMS, 'licences.txt');
  const fonts = join(ROOT, 'site/public/fonts');
  // Without what Vite has of others in its own program, which is not in the pages.
  const vite = text(join(modules, 'vite/LICENSE.md')).split(/^# Licenses of bundled dependencies/m)[0]!.trim();
  const parts = [
    existsSync(programs) ? text(programs) + '\n' : '',
    'The pages themselves bring these works of others.\n',
    ...readdirSync(fonts)
      .filter((file) => file.endsWith('.txt'))
      .sort()
      .map((file) => entry(`The font of /fonts/${file.replace('.txt', '.woff2')} (OFL-1.1)`, `/fonts/${file}`, text(join(fonts, file)))),
    entry(`Pagefind ${version('pagefind')}, the search (MIT)`, 'https://github.com/Pagefind/pagefind', licenceOf('pagefind')),
    entry('fflate, which the script of Pagefind has in it (MIT)', 'https://github.com/101arrowz/fflate', licenceOf('fflate')),
    entry(`Vite ${version('vite')}, whose loader is in the scripts of the pages (MIT)`, 'https://github.com/vitejs/vite', vite),
  ];
  return new Response(parts.join('\n'), { headers: { 'content-type': 'text/plain; charset=utf-8' } });
};
