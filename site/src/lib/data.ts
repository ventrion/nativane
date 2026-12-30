// The collections, with what several pages ask of them.
import { getCollection } from 'astro:content';
import actions from '../data/actions.txt?raw';
import { slug } from './repo.ts';

export const all = async (name: any): Promise<any[]> =>
  (await getCollection(name)).map((entry: any) => ({ id: entry.id, ...entry.data }));

export const api = async (): Promise<any> => (await all('api'))[0];
// Once, as Astro warns of each look into an empty collection.
let pictures: Promise<any> | undefined;
export const gallery = (): Promise<any> => (pictures ??= all('gallery').then(([found]) => found));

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
