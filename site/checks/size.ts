// Small: the limits of docs/proposals/website.md, as sent with gzip.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';
import { PROGRAMS, ROOT } from '../src/lib/repo.ts';
import { DIST, fileOf, html, pages, report } from './pages.ts';

const KB = 1000;
const LIMITS = {
  page: 40,
  // A whole document on one page, to search with the browser, and a guide with
  // code for each platform.
  document: 100,
  scripts: 15,
  fonts: 60,
  // What is there before the reader scrolls: the earthquakes, and one window.
  firstPictures: 200,
  // All of the front page, on a screen with one pixel for a point.
  homePictures: 1000,
  pagePictures: 250,
  program: 450,
};
const isDocument = (url: string) => /^\/docs\/(reference\/.+|how\/architecture)\/$/.test(url);

const findings: string[] = [];
const sizes = new Map<string, number>();
const size = (url: string) => {
  let found = sizes.get(url);
  if (found === undefined) sizes.set(url, (found = gzipSync(readFileSync(fileOf(url))).length));
  return found;
};
const largest: Record<string, [number, string]> = {};
function limit(what: keyof typeof LIMITS, bytes: number, where: string) {
  if (bytes >= (largest[what]?.[0] ?? 0)) largest[what] = [bytes, where];
  if (bytes > LIMITS[what] * KB) {
    findings.push(`${where}: ${what} ${(bytes / KB).toFixed(1)} KB, at most ${LIMITS[what]}`);
  }
}

for (const url of pages()) {
  if (url.startsWith('/programs/')) continue;
  const text = html(url);
  const linked = (pattern: RegExp) => [...text.matchAll(pattern)].map((m) => m[1]!);
  const styles = linked(/<link rel="stylesheet" href="([^"]+)"/g);
  limit(isDocument(url) || text.includes('class="on-platform"') ? 'document' : 'page', [url, ...styles].reduce((sum, u) => sum + size(u), 0), url);
  const inline = [...text.matchAll(/<script(?![^>]*\ssrc=)[^>]*>([\s\S]*?)<\/script>/g)].map((m) => m[1]).join('');
  const scripts = linked(/<script[^>]*\ssrc="([^"]+)"/g).reduce((sum, u) => sum + size(u), 0);
  limit('scripts', scripts + gzipSync(inline).length, url);
  // A reader loads the light or the dark ones: the sources of the dark are not counted.
  const pictures = linked(/<img[^>]*\ssrc="([^"]+)"/g).reduce((sum, u) => sum + statSync(fileOf(u)).size, 0);
  if (url === '/') {
    const smallest = [...text.matchAll(/<img[^>]*>/g)].map(([image]) => {
      const set = /\ssrcset="([^" ]+) /.exec(image)?.[1];
      return statSync(fileOf(set ?? /\ssrc="([^"]+)"/.exec(image)![1]!)).size;
    });
    limit('homePictures', smallest.reduce((sum, bytes) => sum + bytes, 0), url);
    const windows = [...text.matchAll(/<picture[^>]*data-look="dark"[^>]*>[\s\S]*?srcset="([^" ]+) /g)];
    const largestWindow = Math.max(0, ...windows.map((found) => statSync(fileOf(found[1]!)).size));
    limit('firstPictures', largestWindow + statSync(fileOf('/showcase/quakes.webp')).size, url);
  }
  else if (/^\/docs\/controls\/.+/.test(url)) limit('pagePictures', pictures, url);
}

const walk = (directory: string): string[] =>
  readdirSync(directory, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? walk(join(directory, entry.name)) : [join(directory, entry.name)],
  );
const fonts = walk(DIST).filter((f) => /\.(woff2?|ttf|otf)$/.test(f));
limit('fonts', fonts.reduce((sum, f) => sum + statSync(f).size, 0), 'all fonts');

// The programs, and no path of the machine that has built them.
const paths = [ROOT, homedir(), '/home/', '/Users/', '\\Users\\'];
for (const name of ['contacts', 'counter']) {
  const files = [`${name}.js`, `${name}_bg.wasm`].map((f) => join(PROGRAMS, name, f));
  if (!files.every((f) => existsSync(f))) {
    findings.push(`/programs/${name}/: not built: run scripts/site-programs.sh`);
    continue;
  }
  limit('program', files.reduce((sum, f) => sum + gzipSync(readFileSync(f)).length, 0), name);
  for (const file of files) {
    const content = readFileSync(file);
    for (const path of paths) {
      if (content.includes(path)) findings.push(`${name}: ${file.split('/').at(-1)} has the path ${path}`);
    }
  }
}

for (const [what, [bytes, where]] of Object.entries(largest)) {
  console.log(`small: largest ${what}: ${(bytes / KB).toFixed(1)} KB (${where})`);
}
report('small', [...new Set(findings)]);
