// The programs that run in the pages, and the empty page that holds each.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { APIRoute } from 'astro';
import { PROGRAMS } from '../../lib/repo.ts';

const names = () =>
  existsSync(PROGRAMS)
    ? readdirSync(PROGRAMS, { withFileTypes: true })
        .filter((entry) => entry.isDirectory())
        .map((entry) => entry.name)
    : [];

export function getStaticPaths() {
  return names().flatMap((name) =>
    ['index.html', 'start.js', `${name}.js`, `${name}_bg.wasm`].map((file) => ({
      params: { file: `${name}/${file}` },
      props: { name, file },
    })),
  );
}

const types: Record<string, string> = {
  html: 'text/html; charset=utf-8',
  js: 'text/javascript',
  wasm: 'application/wasm',
};

export const GET: APIRoute = ({ props: { name, file } }) => {
  const page = `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<meta name="robots" content="noindex">
<title>${name}</title>
<body>
<script type="module" src="start.js"></script>
</html>
`;
  // The inspection is on, so that the page around it can ask the program.
  const start = `window.NATIVANE_INSPECT = '1';
const { default: init } = await import('./${name}.js');
await init();
parent.postMessage('started', location.origin);
`;
  const body =
    file === 'index.html' ? page : file === 'start.js' ? start : readFileSync(join(PROGRAMS, name, file));
  return new Response(body, { headers: { 'content-type': types[file.split('.').at(-1)!]! } });
};
