// How long a Table with 100,000 records takes in headless Chromium, and whether its rows
// are ever seen without their texts. `scripts/measure/run.sh table-web` runs it on
// scripts/measure/table_web.rs.
//
// The times are those that the UI thread of the page works, from the action until nothing
// is left to do, with all turns, style and layout. Chromium draws in other threads.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { chromium } = require('@playwright/test');
const serve = require('../web/serve.js');

const RUNS = 15;

const page = `<!doctype html><meta charset="utf-8"><title>measure</title><body>
<script type="module">
const { default: init } = await import('/pkg/measure-table-web.js');
window.before = performance.now();
await init();
window.root = document.querySelector('nativane-app').shadowRoot;
window.frames = (n) => new Promise((done) => {
  const next = () => (n-- > 0 ? requestAnimationFrame(next) : done());
  next();
});
await frames(1);
window.grid = root.querySelector('[role=grid]');
window.opened = performance.now() - before;
window.press = (text) => [...root.querySelectorAll('button')].find((b) => b.textContent === text).click();
// Of the rows in view: how many have no text yet, and how many are not where the position
// of the bar has them, as they have not followed it. Both rows are 28 px high and all rows
// fit into the browser, so there the row n is 28 * n px below the header, less the position.
window.look = () => {
  const { top, bottom } = grid.getBoundingClientRect();
  const rows = [...grid.querySelectorAll('[role=rowgroup] [role=row]')]
    .map((row) => [row, row.getBoundingClientRect()])
    .filter(([, box]) => box.bottom > top + 29 && box.top < bottom - 1);
  const missing = Math.max(0, Math.floor((bottom - top - 28) / 28) - rows.length);
  const late = rows.filter(([row, box]) =>
    Math.abs(box.top - top - 28 - ((row.ariaRowIndex - 2) * 28 - grid.scrollTop)) > 1);
  return [missing + rows.filter(([row]) => !row.firstChild.textContent).length, late.length];
};
// Scrolls once for each picture and looks at what is drawn. Returns how many pictures there
// were, how many of them had rows without texts, how many had rows that were late, and how
// many the browser left out.
window.scroll = async (count, to) => {
  let [empty, late, leftOut, last] = [0, 0, 0, performance.now()];
  for (let n = 0; n < count; n++) {
    to(n);
    // The callback of a picture runs after its scroll events and just before it is drawn,
    // so what is in view then is what is drawn. The next step is in a task after that:
    // one from the callback itself would be in the same picture, ahead of its rows.
    const [now, [missing, behind]] = await new Promise((done) => requestAnimationFrame((now) => {
      const seen = look();
      setTimeout(() => done([now, seen]));
    }));
    if (missing > 0) empty++;
    if (behind > 0) late++;
    if (n > 0 && now - last > 25) leftOut++;
    last = now;
  }
  return [count, empty, late, leftOut];
};
</script>`;

const median = (values) => [...values].sort((a, b) => a - b)[values.length >> 1];
const ms = (value) => (value < 10 ? value.toFixed(1) : value.toFixed(0));

async function main() {
  const site = fs.mkdtempSync(path.join(os.tmpdir(), 'nativane-measure-'));
  fs.writeFileSync(path.join(site, 'index.html'), page);
  process.env.NATIVANE_WEB_PKG = process.argv[2];
  process.env.NATIVANE_WEB_TESTS = site;
  const stop = await serve();
  const browser = await chromium.launch();
  try {
    const opened = [];
    let tab;
    for (let n = 0; n < RUNS; n++) {
      await tab?.close();
      tab = await browser.newPage({ viewport: { width: 800, height: 600 } });
      await tab.goto(process.env.NATIVANE_WEB_URL);
      await tab.waitForFunction(() => window.opened);
      opened.push(await tab.evaluate(() => window.opened));
    }
    const print = (name, times) => console.log(`${name.padEnd(36)} ${ms(median(times))} ms, longest ${ms(Math.max(...times))} ms`);
    print('opening, from the start', opened);
    const session = await tab.context().newCDPSession(tab);
    await session.send('Performance.enable');
    const busy = async () => {
      const { metrics } = await session.send('Performance.getMetrics');
      return metrics.find(({ name }) => name === 'TaskDuration').value * 1000;
    };
    const measure = async (name, act, prepare) => {
      const times = [];
      for (let n = 0; n < RUNS; n++) {
        await prepare?.(n);
        await tab.evaluate(() => frames(3));
        const before = await busy();
        await act(n);
        await tab.evaluate(() => frames(3));
        times.push(await busy() - before);
      }
      print(name, times);
    };
    const press = (text) => () => tab.evaluate((text) => press(text), text);
    await tab.mouse.move(300, 300);
    await measure('nothing, which is in all of these', () => {});
    await measure('a step of the wheel', () => tab.mouse.wheel(0, 100));
    await measure('the bar to another place', (n) => tab.evaluate((n) => { grid.scrollTop = ((n * 7919) % 100000) * 28; }, n));
    await tab.evaluate(() => { grid.scrollTop = 0; });
    await measure('one changed record', press('change'));
    await measure('a new record at the front', press('insert'));
    const first = () => tab.mouse.click(300, 100);
    await first();
    await measure('Ctrl+A', () => tab.keyboard.press('Control+a'), first);
    await measure('one selected after all', first, () => tab.keyboard.press('Control+a'));
    await measure('sorting by a number', press('number'));
    await measure('sorting by a text', press('text'));
    await tab.keyboard.press('Control+a');
    await measure('sorting by a number, all selected', press('number'));
    console.log('pictures, with rows without texts, with late rows, left out:');
    for (const [name, code] of [
      ['a wheel of 100 px a picture', 'scroll(300, () => { grid.scrollTop += 100; })'],
      ['a wheel of 1000 px a picture', 'scroll(300, () => { grid.scrollTop += 1000; })'],
      ['a page a picture', 'scroll(300, () => { grid.scrollTop += 560; })'],
      ['the bar, 1000 rows a picture', 'scroll(99, (n) => { grid.scrollTop = n * 28000; })'],
    ]) {
      console.log(`${name.padEnd(36)} ${(await tab.evaluate(code)).join(', ')}`);
    }
    console.log(`load ${os.loadavg()[0].toFixed(1)}`);
    if (process.argv[3]) {
      for (const scheme of ['light', 'dark']) {
        await tab.emulateMedia({ colorScheme: scheme });
        await tab.evaluate(async () => { grid.scrollTop = 0; await frames(3); });
        await tab.mouse.click(300, 40);
        await tab.evaluate(() => frames(3));
        await tab.screenshot({ path: path.join(process.argv[3], `web-${scheme}.png`) });
      }
      await tab.emulateMedia({ colorScheme: 'light' });
      await tab.evaluate(async () => { grid.scrollTop = 50000 * 28; await frames(3); });
      await tab.mouse.click(300, 100);
      await tab.keyboard.down('Shift');
      await tab.mouse.click(300, 160);
      await tab.keyboard.up('Shift');
      await tab.keyboard.down('Control');
      await tab.mouse.click(300, 300);
      await tab.keyboard.up('Control');
      await tab.evaluate(() => frames(3));
      await tab.screenshot({ path: path.join(process.argv[3], 'web-middle.png') });
    }
  } finally {
    await browser.close();
    await stop();
    fs.rmSync(site, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
