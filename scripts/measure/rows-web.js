// What the measurements of the Table and of the List in headless Chromium share.
//
// The times are those that the UI thread of the page works, from the action until nothing
// is left to do, with all turns, style and layout. Chromium draws in other threads.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { chromium } = require('@playwright/test');
const serve = require('../web/serve.js');

const RUNS = 15;

// `window.look` says of what is drawn how many rows in view are empty, and how many are not
// where the bar has them.
const pageOf = (example, role, look) => `<!doctype html><meta charset="utf-8"><title>measure</title><body>
<script type="module">
const { default: init } = await import('/pkg/${example}.js');
// Each turn runs in one of these.
window.turns = [];
for (const name of ['queueMicrotask', 'setTimeout']) {
  const schedule = window[name].bind(window);
  window[name] = (task, ...rest) => schedule(() => {
    const start = performance.now();
    task();
    turns.push(performance.now() - start);
  }, ...rest);
  window[name + 'Quietly'] = schedule;
}
window.before = performance.now();
await init();
window.root = document.querySelector('nativane-app').shadowRoot;
window.frames = (n) => new Promise((done) => {
  const next = () => (n-- > 0 ? requestAnimationFrame(next) : done());
  next();
});
await frames(1);
window.view = root.querySelector('[role=${role}]');
window.opened = performance.now() - before;
window.press = (text) => [...root.querySelectorAll('button')].find((b) => b.textContent === text).click();
window.look = ${look};
// Scrolls once every so many pictures and looks at each that is drawn. Returns how many
// pictures there were, how many of them had empty rows, how many of these came one after the
// other at most, how many had rows that were late, and how many the browser left out.
window.scroll = async (count, to, every = 1) => {
  let [empty, row, most, late, leftOut, last] = [0, 0, 0, 0, 0, performance.now()];
  for (let n = 0; n < count * every; n++) {
    if (n % every === 0) to(n / every);
    // The callback of a picture runs after its scroll events and just before it is drawn,
    // so what is in view then is what is drawn. The next step is in a task after that:
    // one from the callback itself would be in the same picture, ahead of its rows.
    const [now, [missing, behind]] = await new Promise((done) => requestAnimationFrame((now) => {
      const seen = look();
      setTimeoutQuietly(() => done([now, seen]));
    }));
    row = missing > 0 ? row + 1 : 0;
    most = Math.max(most, row);
    if (missing > 0) empty++;
    if (behind > 0) late++;
    if (n > 0 && now - last > 25) leftOut++;
    last = now;
  }
  return [count * every, empty, most, late, leftOut];
};
</script>`;

const median = (values) => [...values].sort((a, b) => a - b)[values.length >> 1];
const ms = (value) => (value < 10 ? value.toFixed(1) : value.toFixed(0));

// Opens the example and hands `run` what it needs: the page, `measure(name, act, prepare)`,
// `press(text of a button)`, and `scrolls([name, code]...)`.
async function measureRows({ example, role, look, pkg, viewport = { width: 800, height: 600 } }, run) {
  const site = fs.mkdtempSync(path.join(os.tmpdir(), 'nativane-measure-'));
  fs.writeFileSync(path.join(site, 'index.html'), pageOf(example, role, look));
  process.env.NATIVANE_WEB_PKG = pkg;
  process.env.NATIVANE_WEB_TESTS = site;
  const stop = await serve();
  const browser = await chromium.launch();
  try {
    const opened = [];
    let tab;
    for (let n = 0; n < RUNS; n++) {
      await tab?.close();
      tab = await browser.newPage({ viewport });
      await tab.goto(process.env.NATIVANE_WEB_URL);
      await tab.waitForFunction(() => window.opened);
      opened.push(await tab.evaluate(() => window.opened));
    }
    const print = (name, times, more = '') =>
      console.log(`${name.padEnd(36)} ${ms(median(times))} ms, longest ${ms(Math.max(...times))} ms${more}`);
    print('opening, from the start', opened);
    const session = await tab.context().newCDPSession(tab);
    await session.send('Performance.enable');
    const busy = async () => {
      const { metrics } = await session.send('Performance.getMetrics');
      return metrics.find(({ name }) => name === 'TaskDuration').value * 1000;
    };
    // With the turns: how many there are at most, and how long the longest of a run is.
    const measure = async (name, act, prepare) => {
      const [times, longest] = [[], []];
      let most = 0;
      for (let n = 0; n < RUNS; n++) {
        await prepare?.(n);
        await tab.evaluate(async () => { await frames(12); turns.length = 0; });
        const before = await busy();
        await act(n);
        await tab.evaluate(() => frames(12));
        times.push(await busy() - before);
        const turns = await tab.evaluate(() => window.turns);
        longest.push(Math.max(0, ...turns));
        most = Math.max(most, turns.length);
      }
      print(name, times, `; at most ${most} turns, the longest ${ms(median(longest))} ms, at most ${ms(Math.max(...longest))} ms`);
    };
    const press = (text) => () => tab.evaluate((text) => press(text), text);
    const scrolls = async (moves) => {
      console.log('pictures, with empty rows, one after the other, with late rows, left out:');
      for (const [name, code] of moves) {
        console.log(`${name.padEnd(36)} ${(await tab.evaluate(code)).join(', ')}`);
      }
    };
    await tab.mouse.move(300, 300);
    await measure('nothing, which is in all of these', () => {});
    await run({ tab, measure, press, scrolls });
    console.log(`load ${os.loadavg()[0].toFixed(1)}`);
  } finally {
    await browser.close();
    await stop();
    fs.rmSync(site, { recursive: true, force: true });
  }
}

module.exports = (options, run) => measureRows(options, run).catch((error) => {
  console.error(error);
  process.exit(1);
});
