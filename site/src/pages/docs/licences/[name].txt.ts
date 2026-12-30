import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { APIRoute } from 'astro';
import { PROGRAMS, ROOT } from '../../../lib/repo.ts';

const crates = () => {
  const list = join(PROGRAMS, 'crates.json');
  return existsSync(list) ? JSON.parse(readFileSync(list, 'utf8')) : [];
};

export function getStaticPaths() {
  const texts = crates().flatMap((crate: any) =>
    crate.files.map((file: string) => ({
      params: { name: `${crate.name}-${crate.version}-${file}` },
      props: { path: join(crate.directory, file) },
    })),
  );
  return [{ params: { name: 'nativane' }, props: { path: join(ROOT, 'LICENSE') } }, ...texts];
}

export const GET: APIRoute = ({ props }) =>
  new Response(readFileSync(props.path), { headers: { 'content-type': 'text/plain; charset=utf-8' } });
