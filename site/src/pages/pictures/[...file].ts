import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { APIRoute } from 'astro';
import { gallery } from '../../lib/data.ts';
import { GALLERY } from '../../lib/repo.ts';

export async function getStaticPaths() {
  const found = await gallery();
  return (found?.pictures ?? []).map((picture: any) => ({ params: { file: picture.file } }));
}

export const GET: APIRoute = ({ params }) =>
  new Response(readFileSync(join(dirname(GALLERY), params.file!)), {
    headers: { 'content-type': 'image/png' },
  });
