import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import type { APIRoute } from 'astro';
import { SHOWCASE } from '../../lib/showcase.ts';

const types: Record<string, string> = { webp: 'image/webp', jpg: 'image/jpeg', mp4: 'video/mp4' };

export function getStaticPaths() {
  if (!existsSync(SHOWCASE)) return [];
  return (readdirSync(SHOWCASE, { recursive: true }) as string[])
    .filter((file) => file.split('.').pop()! in types)
    .map((file) => ({ params: { file } }));
}

export const GET: APIRoute = ({ params }) =>
  new Response(readFileSync(join(SHOWCASE, params.file!)), {
    headers: { 'content-type': types[params.file!.split('.').pop()!]! },
  });
