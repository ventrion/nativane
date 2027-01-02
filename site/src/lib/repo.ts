// The repository as the site reads it, at build time and in the checks.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

/** The root of the repository: the build and the checks run in `site/`. */
export const ROOT = resolve(process.cwd(), '..');
export const GITHUB = 'https://github.com/ventrion/nativane';

export const DATA = process.env.NATIVANE_SITE_DATA ?? join(ROOT, 'site/.data/api.json');
export const GALLERY =
  process.env.NATIVANE_SITE_GALLERY ?? join(ROOT, 'target/site-pictures/gallery.json');
export const PROGRAMS = join(ROOT, 'target/site-programs');

export const read = (path: string): string => readFileSync(join(ROOT, path), 'utf8');
export const exists = (path: string): boolean => existsSync(join(ROOT, path));
export const files = (directory: string, ending: string): string[] =>
  readdirSync(join(ROOT, directory))
    .filter((name) => name.endsWith(ending))
    .sort()
    .map((name) => `${directory}/${name}`);

const git = (...args: string[]) =>
  execFileSync('git', ['-C', ROOT, ...args], { encoding: 'utf8' }).trim();

export const REVISION = git('rev-parse', 'HEAD');
export const DATE = git('log', '-1', '--format=%cs', REVISION);

/** `TextInput` as `text-input`, as in the addresses. */
export const slug = (name: string): string =>
  name.replace(/(?<=[a-z0-9])(?=[A-Z])/g, '-').toLowerCase();

/** The title of a document: its first heading, and the text after it. */
export function document(path: string): { file: string; title: string; body: string } {
  const text = read(path);
  const found = /^# (.+)$/m.exec(text);
  if (!found) throw new Error(`${path}: no heading`);
  return { file: path, title: found[1]!, body: text.slice(found.index + found[0].length) };
}

/** The parts of a document under its headings of a level, by their text. */
export function sections(body: string, level = 2): { heading: string; text: string }[] {
  const marks = '#'.repeat(level);
  const parts: { heading: string; lines: string[] }[] = [];
  let fence = false;
  for (const line of body.split('\n')) {
    if (line.startsWith('```')) fence = !fence;
    const heading = !fence && line.startsWith(`${marks} `);
    if (heading) parts.push({ heading: line.slice(level + 1).trim(), lines: [] });
    else if (!fence && new RegExp(`^#{1,${level - 1}} `).test(line) && level > 1) {
      parts.push({ heading: '', lines: [] });
    } else parts.at(-1)?.lines.push(line);
  }
  return parts
    .filter((part) => part.heading)
    .map((part) => ({ heading: part.heading, text: part.lines.join('\n').trim() }));
}

export function section(body: string, heading: string, file: string, level = 2): string {
  const found = sections(body, level).find((part) => part.heading === heading);
  if (!found) throw new Error(`${file}: no section "${heading}"`);
  return found.text;
}

/** What a Rust file says about itself in the comment at its top. */
export function about(path: string): string {
  const lines = read(path).split('\n');
  const end = lines.findIndex((line) => !line.startsWith('//!'));
  return lines
    .slice(0, end)
    .map((line) => line.slice(3).trim())
    .join(' ')
    .trim();
}

export type Example = { name: string; about: string; sources: Record<string, string> };

/** The examples of the crate and the same program in the bindings, where there is one. */
export function examples(): Example[] {
  return files('crates/nativane/examples', '.rs').map((path) => {
    const name = path.split('/').at(-1)!.replace('.rs', '');
    const candidates: Record<string, string> = {
      rust: path,
      cpp: `bindings/cpp/examples/${name}.cpp`,
      python: `bindings/python/examples/${name}.py`,
      go: `bindings/go/examples/${name}/main.go`,
      typescript: `bindings/typescript/examples/${name}.ts`,
      csharp: `bindings/csharp/examples/${name}/Program.cs`,
    };
    return {
      name,
      about: about(path),
      sources: Object.fromEntries(Object.entries(candidates).filter(([, file]) => exists(file))),
    };
  });
}
