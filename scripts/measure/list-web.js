// How long a List with 100,000 records takes in headless Chromium, whose rows are a check
// box, a Label and a Button, and whether its rows are ever seen empty.
// `scripts/measure/run.sh list-web` runs it on scripts/measure/list.rs, once with 25 and once
// with 40 rows in view.
const path = require('node:path');
const measureRows = require('./rows-web.js');

const [, , pkg, pictures] = process.argv;
const ROW = 24;

// How many of the rows in view are not there. None can be late, as the browser scrolls them.
const look = `() => {
  const { top, bottom } = view.getBoundingClientRect();
  const rows = [...view.querySelectorAll('[role=listitem]')]
    .map((row) => row.getBoundingClientRect())
    .filter((box) => box.bottom > top + 1 && box.top < bottom - 1);
  return [Math.max(0, Math.round((bottom - top) / ${ROW}) - rows.length), 0];
}`;

async function measureWith(inView) {
  console.log(`${inView} rows in view`);
  // The button to sort by is below the List.
  const viewport = { width: 800, height: inView * ROW + ROW };
  await measureRows({ example: 'measure-list', role: 'list', look, pkg, viewport }, async ({ tab, measure, press, scrolls }) => {
    await tab.evaluate((ROW) => { window.ROW = ROW; }, ROW);
    await measure('a step of the wheel, 3 rows', () => tab.mouse.wheel(0, 3 * ROW));
    await tab.evaluate(() => { view.scrollTop = 60000 * ROW; });
    await measure('Page Down', () => tab.evaluate(() => { view.scrollTop += view.clientHeight; }));
    await measure('the bar to another place', (n) => tab.evaluate((n) => { view.scrollTop = ((n * 7919) % 90000) * ROW; }, n));
    await tab.evaluate(() => { view.scrollTop = 0; });
    await measure('sorting', press('sort'));
    await scrolls([
      ['the wheel, 3 rows a picture', 'scroll(300, () => { view.scrollTop += 3 * ROW; })'],
      ['the wheel, 9 rows a picture', 'scroll(300, () => { view.scrollTop += 9 * ROW; })'],
      ['the wheel, 30 rows a picture', 'scroll(300, () => { view.scrollTop += 30 * ROW; })'],
      ['a page every 3 pictures', 'scroll(100, () => { view.scrollTop += view.clientHeight; }, 3)'],
      ['the bar to another place, every 15', 'scroll(15, (n) => { view.scrollTop = ((n * 7919) % 90000) * ROW; }, 15)'],
      ['the bar, 1000 rows a picture', 'scroll(99, (n) => { view.scrollTop = n * 1000 * ROW; })'],
    ]);
    if (!pictures || inView > 25) return;
    for (const [name, colorScheme, row] of [['light', 'light', 0], ['dark', 'dark', 0], ['middle', 'light', 50000]]) {
      await tab.emulateMedia({ colorScheme });
      await tab.evaluate(async (row) => { view.scrollTop = row * ROW + (row && 9); await frames(12); }, row);
      await tab.evaluate(() => { view.focus(); });
      await tab.keyboard.press('Tab');
      await tab.screenshot({ path: path.join(pictures, `web-${name}.png`) });
    }
  });
}

measureWith(25).then(() => measureWith(40));
