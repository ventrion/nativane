// The crates that are compiled into the programs of the pages, with their
// licences and the files that hold the texts: `node crates.mjs <out.json>`.
import { execFileSync } from 'node:child_process';
import { readdirSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const cargo = (...args) =>
  execFileSync('cargo', args, { cwd: root, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });

const target = 'wasm32-unknown-unknown';
// What is linked: no build scripts, macros or tests.
const linked = new Set(
  cargo(
    'tree', '--locked', '-p', 'nativane', '--features', 'inspect', '--target', target,
    '-e', 'normal,no-proc-macro', '--prefix', 'none', '-f', '{p}',
  )
    .split('\n')
    .map((line) => line.split(' ').slice(0, 2).join(' ')),
);
const metadata = JSON.parse(cargo('metadata', '--locked', '--format-version', '1'));
const crates = metadata.packages
  // Those of Nativane are under its licence.
  .filter((p) => p.source && linked.has(`${p.name} v${p.version}`))
  .map((p) => {
    const directory = dirname(p.manifest_path);
    return {
      name: p.name,
      version: p.version,
      license: p.license,
      directory,
      files: readdirSync(directory)
        .filter((file) => /^(licen[cs]e|copying|notice|unlicense)/i.test(file))
        .sort(),
    };
  })
  .sort((a, b) => a.name.localeCompare(b.name));
writeFileSync(process.argv[2], JSON.stringify(crates, null, 2) + '\n');
