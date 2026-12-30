import type { APIRoute } from 'astro';
import { zipSync } from 'fflate';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { DATE, files, ROOT } from '../lib/repo.ts';

export const GET: APIRoute = () => {
  const paths = ['skills/nativane/SKILL.md', ...files('skills/nativane/reference', '.md')];
  // The date of the revision, so that the same revision gives the same file.
  const mtime = new Date(`${DATE}T12:00:00Z`);
  const entries = Object.fromEntries(
    [...paths, 'LICENSE'].map((path) => [
      path === 'LICENSE' ? 'nativane/LICENSE' : path.replace('skills/', ''),
      [new Uint8Array(readFileSync(join(ROOT, path))), { mtime }] as [Uint8Array, { mtime: Date }],
    ]),
  );
  return new Response(zipSync(entries) as BodyInit, { headers: { 'content-type': 'application/zip' } });
};
