// Sizes, startup time and memory of the builds that scripts/measure/run.sh has
// made, in headless Chromium.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const zlib = require('node:zlib');
const { chromium } = require('@playwright/test');
const serve = require('../web/serve.js');

const RUNS = 10;
const builds = process.argv[2];

// The page starts the application and asks for the tree, as a script of the
// page can, until the content of the window has a place.
const page = `<!doctype html><meta charset="utf-8"><title>counter</title><body>
<script type="module">
window.NATIVANE_INSPECT = '1';
const wasm = await (await import('/pkg/counter.js')).default();
const tree = JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tree' });
const placed = async () => JSON.parse(await window.__nativane__(tree)).result.roots[0]?.children[0]?.frame?.[2] > 0;
while (!(await placed())) await new Promise(requestAnimationFrame);
window.ready = { ms: performance.now(), wasm: wasm.memory.buffer.byteLength };
</script>`;

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return (sorted[(sorted.length - 1) >> 1] + sorted[sorted.length >> 1]) / 2;
};

async function once(browser, url) {
  // A context of its own has nothing cached.
  const context = await browser.newContext();
  const tab = await context.newPage();
  tab.on('pageerror', (error) => console.error(`${error}`));
  await tab.goto(url);
  const ready = await (await tab.waitForFunction(() => window.ready)).jsonValue();
  const session = await context.newCDPSession(tab);
  await session.send('HeapProfiler.collectGarbage');
  const { usedSize } = await session.send('Runtime.getHeapUsage');
  await context.close();
  return { ...ready, heap: usedSize };
}

async function main() {
  console.log('sizes in bytes: raw, gzip -9');
  const names = fs.readdirSync(builds, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort();
  for (const name of names) {
    for (const file of ['counter_bg.wasm', 'counter.js']) {
      const bytes = fs.readFileSync(path.join(builds, name, file));
      const packed = zlib.gzipSync(bytes, { level: 9 }).length;
      console.log(`  ${name.padEnd(24)} ${file.padEnd(16)} ${bytes.length} ${packed}`);
    }
  }
  const site = fs.mkdtempSync(path.join(os.tmpdir(), 'nativane-measure-'));
  fs.writeFileSync(path.join(site, 'index.html'), page);
  const browser = await chromium.launch();
  try {
    for (const name of names.filter((name) => name.endsWith('-inspect'))) {
      process.env.NATIVANE_WEB_PKG = path.join(builds, name);
      process.env.NATIVANE_WEB_TESTS = site;
      const stop = await serve();
      await once(browser, process.env.NATIVANE_WEB_URL);
      const load = os.loadavg()[0];
      const runs = [];
      for (let i = 0; i < RUNS; i++) runs.push(await once(browser, process.env.NATIVANE_WEB_URL));
      await stop();
      const of = (key) => median(runs.map((run) => run[key]));
      const times = runs.map((run) => run.ms);
      console.log(
        `${name}: startup median ${of('ms').toFixed(0)} ms ` +
          `(min ${Math.min(...times).toFixed(0)}, max ${Math.max(...times).toFixed(0)}); ` +
          `JavaScript heap ${(of('heap') / 1024 ** 2).toFixed(2)} MiB; ` +
          `wasm memory ${(of('wasm') / 1024 ** 2).toFixed(2)} MiB; ` +
          `load ${load.toFixed(2)} before, ${os.loadavg()[0].toFixed(2)} after`,
      );
    }
  } finally {
    await browser.close();
    fs.rmSync(site, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
