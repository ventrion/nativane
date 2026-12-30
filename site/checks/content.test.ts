// A kind that is added to a copy of the data makes the check of the content
// fail and name what is missing.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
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
