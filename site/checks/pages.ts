// The built site, as the checks read it.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { ROOT } from '../src/lib/repo.ts';

export const DIST = process.env.NATIVANE_SITE_OUT ?? join(ROOT, 'target/site');

/** The file of an address: `/docs/state/` is `state/index.html`. */
export const fileOf = (url: string): string =>
  join(DIST, decodeURIComponent(url), url.endsWith('/') ? 'index.html' : '');

export const has = (url: string): boolean => {
  const file = fileOf(url);
  return existsSync(file) && statSync(file).isFile();
};
export const html = (url: string): string => readFileSync(fileOf(url), 'utf8');

/** The addresses of all pages. */
export function pages(directory = ''): string[] {
  return readdirSync(join(DIST, directory), { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) return entry.name === 'pagefind' ? [] : pages(path);
    if (!entry.name.endsWith('.html')) return [];
    return [entry.name === 'index.html' ? `/${directory}${directory ? '/' : ''}` : `/${path}`];
  });
}

/** Prints what a check has found and ends with a failure if that is something. */
export function report(check: string, findings: string[]): void {
  for (const finding of findings) console.error(`${check}: ${finding}`);
  if (findings.length) {
    console.error(`${check}: ${findings.length} finding(s)`);
    process.exit(1);
  }
  console.log(`${check}: ok`);
}
