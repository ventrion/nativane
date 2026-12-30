// The skill as plain text, for agents that read addresses.
import type { APIRoute } from 'astro';
import { files, read } from '../../lib/repo.ts';

export function getStaticPaths() {
  return ['skills/nativane/SKILL.md', ...files('skills/nativane/reference', '.md')].map((path) => ({
    params: { file: path.replace('skills/nativane/', '') },
  }));
}

export const GET: APIRoute = ({ params }) =>
  new Response(read(`skills/nativane/${params.file}`), {
    headers: { 'content-type': 'text/markdown; charset=utf-8' },
  });
