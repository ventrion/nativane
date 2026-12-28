// How long a Table with 100,000 records takes in headless Chromium, and whether its rows
// are ever seen without their texts. `scripts/measure/run.sh table-web` runs it on
// scripts/measure/table_web.rs.
const path = require('node:path');
const measureRows = require('./rows-web.js');

const [, , pkg, pictures] = process.argv;

// Of the rows in view: how many have no text yet, and how many are not where the position
// of the bar has them, as they have not followed it. Both rows are 28 px high and all rows
// fit into the browser, so there the row n is 28 * n px below the header, less the position.
const look = `() => {
  const { top, bottom } = view.getBoundingClientRect();
  const rows = [...view.querySelectorAll('[role=rowgroup] [role=row]')]
    .map((row) => [row, row.getBoundingClientRect()])
    .filter(([, box]) => box.bottom > top + 29 && box.top < bottom - 1);
  const missing = Math.max(0, Math.floor((bottom - top - 28) / 28) - rows.length);
  const late = rows.filter(([row, box]) =>
    Math.abs(box.top - top - 28 - ((row.ariaRowIndex - 2) * 28 - view.scrollTop)) > 1);
  return [missing + rows.filter(([row]) => !row.firstChild.textContent).length, late.length];
}`;

measureRows({ example: 'measure-table-web', role: 'grid', look, pkg }, async ({ tab, measure, press, scrolls }) => {
  await measure('a step of the wheel', () => tab.mouse.wheel(0, 100));
  await measure('the bar to another place', (n) => tab.evaluate((n) => { view.scrollTop = ((n * 7919) % 100000) * 28; }, n));
  await tab.evaluate(() => { view.scrollTop = 0; });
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
  await scrolls([
    ['a wheel of 100 px a picture', 'scroll(300, () => { view.scrollTop += 100; })'],
    ['a wheel of 1000 px a picture', 'scroll(300, () => { view.scrollTop += 1000; })'],
    ['a page a picture', 'scroll(300, () => { view.scrollTop += 560; })'],
    ['the bar, 1000 rows a picture', 'scroll(99, (n) => { view.scrollTop = n * 28000; })'],
  ]);
  if (!pictures) return;
  for (const scheme of ['light', 'dark']) {
    await tab.emulateMedia({ colorScheme: scheme });
    await tab.evaluate(async () => { view.scrollTop = 0; await frames(3); });
    await tab.mouse.click(300, 40);
    await tab.evaluate(() => frames(3));
    await tab.screenshot({ path: path.join(pictures, `web-${scheme}.png`) });
  }
  await tab.emulateMedia({ colorScheme: 'light' });
  await tab.evaluate(async () => { view.scrollTop = 50000 * 28; await frames(3); });
  await tab.mouse.click(300, 100);
  await tab.keyboard.down('Shift');
  await tab.mouse.click(300, 160);
  await tab.keyboard.up('Shift');
  await tab.keyboard.down('Control');
  await tab.mouse.click(300, 300);
  await tab.keyboard.up('Control');
  await tab.evaluate(() => frames(3));
  await tab.screenshot({ path: path.join(pictures, 'web-middle.png') });
});
