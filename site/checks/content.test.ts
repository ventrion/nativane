// A kind that is added to a copy of the data makes the check of the content
// fail and name what is missing.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { isPlanned, unpublished } from '../src/lib/packages.ts';
import { DATA } from '../src/lib/repo.ts';

test('a new kind of the spec is a finding until its page is whole', () => {
  const data = JSON.parse(readFileSync(DATA, 'utf8'));
  const kind = structuredClone(data.kinds[0]);
  kind.name = 'Gauge';
  kind.notes = [];
  delete kind.languages.go.sample;
  data.kinds.push(kind);
  const directory = mkdtempSync(join(tmpdir(), 'nativane-site-'));
  try {
    const copy = join(directory, 'api.json');
    writeFileSync(copy, JSON.stringify(data));
    const run = spawnSync(process.execPath, ['checks/content.ts'], {
      encoding: 'utf8',
      env: { ...process.env, NATIVANE_SITE_DATA: copy },
    });
    assert.equal(run.status, 1, run.stdout);
    for (const named of [
      'docs/reference/kinds/Gauge.md: the notes are not there',
      'Gauge is in no group',
      'a sample of Gauge lacks Go',
      '/docs/controls/gauge/: spec/nativane.toml: the page is not there',
    ]) {
      assert.ok(run.stderr.includes(named), `${named}\n${run.stderr}`);
    }
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});

test('a command for a package that is not published is a finding', () => {
  const rust = { language: 'rust', registry: 'crates.io', name: 'nativane', install: 'cargo add nativane', published: true };
  const go = { language: 'go', registry: 'pkg.go.dev', name: 'nativane', install: 'go get github.com/ventrion/nativane/bindings/go', published: true };
  const typescript = { language: 'typescript', registry: 'npm', name: 'nativane', install: 'npm install nativane', published: false };
  const csharp = { language: 'csharp', registry: 'NuGet', name: 'Nativane', install: 'dotnet add package Nativane --prerelease', published: true };
  const canvas = { ...rust, name: 'nativane-canvas', install: 'cargo add nativane-canvas', published: false };
  const text = `cargo add nativane
    cargo add nativane-canvas
    cargo install --locked nativane-cli.
    pip install nativane
    npm install --save-exact nativane@0.3.0
    npm install ../nativane/bindings/typescript
    npm install @nativane/canvas@0.3.0
    pip install pyobjc-framework-Cocoa
    go get github.com/ventrion/nativane/bindings/go@v0.2.0
    dotnet add package Nativane --prerelease
    dotnet add package Nativane.Drawing --prerelease
    go get github.com/ventrion/nativane/extensions/canvas/go`;
  assert.deepEqual(unpublished(text, [rust, go, typescript, csharp, canvas]), [
    'cargo add nativane-canvas',
    'pip install nativane',
    'npm install --save-exact nativane',
    'npm install @nativane/canvas',
    'dotnet add package Nativane.Drawing',
    'go get github.com/ventrion/nativane/extensions/canvas/go',
  ]);
  assert.ok(isPlanned('cargo add nativane-canvas', [rust, go, canvas]));
  const all = [rust, go, { ...canvas, published: true }];
  assert.ok(!unpublished(text, all).includes('cargo add nativane-canvas'));
  assert.ok(!isPlanned('cargo add nativane-canvas', all));
});
