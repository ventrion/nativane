import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { APIRoute } from 'astro';
import { gallery, guideFiles } from '../../lib/data.ts';
import { GALLERY } from '../../lib/repo.ts';

export async function getStaticPaths() {
  const found = await gallery();
  return [
    ...(found?.pictures ?? []).map((picture: any) => picture.file),
    ...guideFiles.map((file) => `guides/${file}`),
  ].map((file) => ({ params: { file } }));
}

export const GET: APIRoute = ({ params }) =>
  new Response(readFileSync(join(dirname(GALLERY), params.file!)), {
    headers: { 'content-type': 'image/png' },
  });
