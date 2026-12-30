import type { APIRoute } from 'astro';
import { read } from '../lib/repo.ts';

export const GET: APIRoute = () =>
  new Response(read('docs/inspection.schema.json'), { headers: { 'content-type': 'application/json' } });
