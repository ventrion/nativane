// The collections, with what several pages ask of them.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { getCollection } from 'astro:content';
import actions from '../data/actions.txt?raw';
import platforms from '../data/platforms.json';
import { GALLERY, slug } from './repo.ts';

export const all = async (name: any): Promise<any[]> =>
  (await getCollection(name)).map((entry: any) => ({ id: entry.id, ...entry.data }));

export const api = async (): Promise<any> => (await all('api'))[0];
// Once, as Astro warns of each look into an empty collection.
let pictures: Promise<any> | undefined;
export const gallery = (): Promise<any> => (pictures ??= all('gallery').then(([found]) => found));

/** The guides, in the order in which their README tells of them. */
export async function guides(): Promise<any[]> {
  const found = await all('guides');
  const readme = found.find((guide) => guide.file.endsWith('README.md')).body;
  const place = (guide: any) => {
    const at = readme.indexOf(`](${guide.file.split('/').at(-1)})`);
    if (at < 0) throw new Error(`docs/guides/README.md does not name ${guide.file}`);
    return at;
  };
  return found
    .filter((guide) => !guide.file.endsWith('README.md'))
    .sort((a, b) => place(a) - place(b));
}

// The programs of the guides, one picture for each platform and look. They are
// not of the gallery, whose list each run writes anew.
const guidesTaken = join(dirname(GALLERY), 'guides');
export const guideFiles: string[] = existsSync(guidesTaken)
  ? readdirSync(guidesTaken, { recursive: true, encoding: 'utf8' }).filter((file) => file.endsWith('.png'))
  : [];
export function guidePictures(name: string) {
  const picture = (id: string, scheme: string) => {
    const file = `${name}/${id}-${scheme}.png`;
    if (!guideFiles.includes(file)) return undefined;
    const header = readFileSync(join(guidesTaken, file)).subarray(16, 24);
    return { file: `guides/${file}`, width: header.readUInt32BE(0), height: header.readUInt32BE(4) };
  };
  return platforms.flatMap((platform) => {
    const light = picture(platform.id, 'light');
    return light ? [{ platform, light, dark: picture(platform.id, 'dark') }] : [];
  });
}

export const kindUrl = (name: string) => `/docs/controls/${slug(name)}/`;

/** The commands of the inspection that act on a kind. */
export const commandsOf = (kind: string): string[] =>
  actions
    .split('\n')
    .map((line) => line.split(/\s+/))
    .filter((words) => words.slice(1).includes(kind))
    .map((words) => words[0]!);

/** The properties of a kind: its own, then those of each group that it has. */
export function propertiesOf(data: any, kind: any): { group: any; properties: any[] }[] {
  const byKey = (keys: string[]) => keys.map((key) => data.properties.find((p: any) => p.key === key));
  return [
    { group: null, properties: byKey(kind.properties) },
    ...kind.groups.map((name: string) => {
      const group = data.groups.find((g: any) => g.name === name);
      return { group, properties: byKey(group.properties) };
    }),
  ];
}

/** The decisions whose text names a kind as code, or a name such as `TextInput` at all. */
export function decisionsAbout(data: any, records: any[], kind: string): any[] {
  const pattern = /[a-z][A-Z]/.test(kind)
    ? new RegExp(`\\b${kind}s?\\b`)
    : new RegExp(`\`${kind}\``);
  return data.decisions.filter((decision: any) =>
    pattern.test(records.find((r) => r.file === decision.file).body),
  );
}
