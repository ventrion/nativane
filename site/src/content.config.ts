// What the site is made of. Each collection has a schema, so that a field that
// is missing is an error with the name of the file.
import { existsSync, readFileSync } from 'node:fs';
import { defineCollection } from 'astro:content';
import { z } from 'astro/zod';
import * as repo from './lib/repo.ts';

const text = z.string().trim().min(1);
const byLanguage = z.record(z.string(), z.unknown());
const document = z.object({ file: text, title: text, body: text });

const json = (path: string) => JSON.parse(readFileSync(path, 'utf8'));
const documents = (paths: string[]) => () =>
  paths.map((path) => ({ id: path, ...repo.document(path) }));

const api = defineCollection({
  loader: () => [{ id: 'api', ...json(repo.DATA) }],
  schema: z.looseObject({
    format: z.literal(1),
    abi: text,
    kinds: z.array(
      z.looseObject({
        name: text,
        doc: text,
        groups: z.array(text),
        properties: z.array(text),
        events: z.array(z.looseObject({ name: text, languages: byLanguage })),
        methods: z.array(text),
        notes: z.array(z.looseObject({ only: text.nullable(), languages: byLanguage })),
        languages: byLanguage,
      }),
    ),
    properties: z.array(z.looseObject({ key: text, name: text, doc: text, languages: byLanguage })),
    groups: z.array(z.looseObject({ name: text, doc: text, properties: z.array(text) })),
    events: z.array(z.looseObject({ name: text, doc: text })),
    methods: z.array(z.looseObject({ name: text, doc: text, languages: byLanguage })),
    enums: z.array(z.looseObject({ name: text, doc: text, values: z.array(z.unknown()) })),
    records: z.array(z.looseObject({ name: text, languages: byLanguage })),
    decisions: z.array(z.looseObject({ number: z.number(), title: text, file: text })),
    issues: z.array(z.looseObject({ type: text, doc: text, advice: text })),
    commands: z.array(z.looseObject({ name: text, about: text, help: text })),
    versions: z.record(z.string(), text),
  }),
});

const notes = defineCollection({
  loader: () =>
    repo.files('docs/reference/kinds', '.md').map((path) => ({ id: path, body: repo.read(path) })),
  schema: z.object({ body: text }),
});

const guides = defineCollection({
  loader: documents(repo.files('docs/guides', '.md')),
  schema: document,
});

const state = defineCollection({
  loader: documents(['docs/state.md']),
  schema: document,
});

const architecture = defineCollection({
  loader: documents(['docs/architecture.md']),
  schema: document,
});

const decisions = defineCollection({
  loader: documents(repo.files('docs/adr', '.md')),
  schema: document,
});

const sessions = defineCollection({
  loader: () =>
    repo
      .files('docs/reference/session', '.txt')
      .map((path) => ({ id: path, body: repo.read(path) })),
  schema: z.object({ body: text }),
});

const numbers = z.record(z.string(), z.number());
const measurements = defineCollection({
  loader: () => [
    { id: 'measurements', ...json(`${repo.ROOT}/docs/acceptance-m4/measurements.json`) },
  ],
  schema: z.looseObject({
    revision: text,
    report: text,
    platforms: z.array(
      z.looseObject({
        platform: text,
        machine: text,
        toolchain: text,
        programs: z.array(
          z.looseObject({
            program: text,
            language: text.nullable(),
            startup_ms: z.object({ median: z.number(), min: z.number(), max: z.number() }),
            memory_mib: numbers,
            program_bytes: z.number(),
          }),
        ),
      }),
    ),
  }),
});

const picture = z.object({
  kind: text,
  state: text,
  platform: text,
  scheme: z.enum(['light', 'dark']),
  file: text,
  width: z.number().positive(),
  height: z.number().positive(),
  scale: z.number().positive(),
  alt: text,
  revision: text,
});

// Empty until there is a gallery.json; the pages mark the places.
const gallery = defineCollection({
  loader: () =>
    existsSync(repo.GALLERY)
      ? [{ id: 'gallery', ...json(repo.GALLERY) }]
      : [],
  schema: z.object({
    platforms: z.array(text),
    pictures: z.array(picture),
    missing: z.array(z.object({ kind: text, state: text, platform: text, reason: text })),
    failed: z.array(z.unknown()),
  }),
});

const examples = defineCollection({
  loader: () => repo.examples().map((example) => ({ id: example.name, ...example })),
  schema: z.object({ name: text, about: text, sources: z.record(z.string(), text) }),
});

export const collections = {
  api,
  notes,
  guides,
  state,
  architecture,
  decisions,
  sessions,
  measurements,
  gallery,
  examples,
};
