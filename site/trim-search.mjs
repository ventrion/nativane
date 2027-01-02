// Pagefind writes interfaces of its own for a search beside the search. The pages have
// theirs, and these would give others more works to name: Svelte, pako and mark.js.
import { readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = process.env.NATIVANE_SITE_OUT ?? fileURLToPath(new URL('../target/site', import.meta.url));
for (const file of readdirSync(join(site, 'pagefind'))) {
  if (/-(ui|highlight)\./.test(file)) rmSync(join(site, 'pagefind', file));
}
