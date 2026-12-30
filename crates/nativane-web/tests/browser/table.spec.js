// A Table: the rows as elements, the scroll bar over more rows than a browser has room
// for, the keys and the pointer, and the columns. What holds on every platform is in the
// conformance suite.
const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const ROW = 28;
const HEADER = 28;

// A Table of `count` records with the columns, and a handler that takes the selection over.
async function start(page, { count = 1000, columns, around, style, ...properties } = {}) {
  await load(page, { style });
  const table = ['Table', { name: 'table', accessible_label: 'Files', width: 400, height: 280 + HEADER, ...properties },
    ...(columns ?? [
      ['TableColumn', { name: 'name', text: 'Name', grow: 1 }],
      ['TableColumn', { name: 'size', text: 'Size', width: 90, text_align: 'end' }],
    ])];
  await mount(page, ['Window', {}, around ? around(table) : ['Column', { name: 'column' }, table]]);
  await page.evaluate(async (count) => {
    app.on(ids.table, 'change', 'write-back');
    app.on(ids.table, 'submit');
    app.records(ids.table, count, (n) => [`File ${n}`, `${n} kB`]);
    await turns();
  }, count);
}

const grid = (page) => page.getByRole('grid', { name: 'Files' });

// What the user sees of the rows: the text of the first cell of each that is in view,
// with `*` where it is selected.
const seen = (page) => grid(page).evaluate((grid) => {
  const { top, height } = grid.getBoundingClientRect();
  const end = top + grid.clientHeight;
  return [...grid.querySelectorAll('[role=rowgroup] [role=row]')]
    .map((row) => [row, row.getBoundingClientRect()])
    .filter(([, box]) => box.bottom > top + 28 + 1 && box.top < end - 1 && height > 0)
    .sort(([, a], [, b]) => a.top - b.top)
    .map(([row]) => (row.ariaSelected === 'true' ? '*' : '') + row.firstChild.textContent);
});

const files = (from, count) => Array.from({ length: count }, (_, n) => `File ${from + n}`);

const scrollTo = (page, position) => grid(page).evaluate(async (grid, position) => {
  grid.scrollTop = position < 0 ? grid.scrollHeight : position;
  await new Promise((done) => requestAnimationFrame(() => setTimeout(done)));
}, position);

const row = (page, n) => page.getByRole('row', { name: `File ${n} `, exact: false }).filter({ hasText: `${n} kB` }).first();

// The row that a screen reader is on.
const active = (page) => grid(page).evaluate((grid) => {
  const id = grid.getAttribute('aria-activedescendant');
  const row = id && grid.getRootNode().getElementById(id);
  return row && [row.ariaRowIndex, row.firstChild.textContent];
});

test('only the rows in view and some around them are elements', async ({ page }) => {
  await start(page, { count: 100000 });
  expect(await seen(page)).toEqual(files(0, 10));
  const elements = () => grid(page).evaluate((grid) => grid.querySelectorAll('*').length);
  expect(await elements()).toBeLessThan(120);
  for (const at of [5, 300, 40000]) {
    await scrollTo(page, at * ROW);
    expect(await seen(page)).toEqual(files(at, 10));
  }
  await scrollTo(page, -1);
  expect(await seen(page)).toEqual(files(99990, 10));
  expect(await elements()).toBeLessThan(180);
  // In the order of the rows, each with its place.
  const places = await grid(page).evaluate((grid) => [...grid.querySelectorAll('[role=row]')].map((row) => +row.ariaRowIndex));
  expect(places).toEqual([...places].sort((a, b) => a - b));
  expect(places.at(-1)).toBe(100001);
  await expect(grid(page)).toHaveAttribute('aria-rowcount', '100001');
  await expect(grid(page)).toHaveAttribute('aria-colcount', '2');
});

for (const count of [1_000_000, 100_000_000]) {
  test(`the wheel, the bar and the keys reach every one of ${count} rows`, async ({ page }) => {
    await start(page, { count });
    await row(page, 0).hover();
    // A step of the wheel is as long as with few rows, also after the bar was moved.
    await page.mouse.wheel(0, 3 * ROW);
    await expect.poll(() => seen(page)).toEqual(files(3, 10));
    await grid(page).evaluate((grid) => { grid.scrollTop = (grid.scrollHeight - grid.clientHeight) / 2; });
    const first = async () => Number((await seen(page))[0].slice(5));
    await expect.poll(first).toBeGreaterThan(count * 0.499);
    const middle = await first();
    expect(middle).toBeLessThan(count * 0.501);
    for (let step = 1; step <= 5; step++) {
      await page.mouse.wheel(0, 8 * ROW);
      await expect.poll(first).toBe(middle + step * 8);
    }
    // The bar is where it belongs once the user has stopped.
    await expect.poll(() => grid(page).evaluate((grid) => grid.scrollTop / (grid.scrollHeight - grid.clientHeight)))
      .toBeCloseTo((middle + 40) / count, 3);
    await scrollTo(page, -1);
    expect(await seen(page)).toEqual(files(count - 10, 10));
    await page.mouse.wheel(0, -2 * ROW);
    await expect.poll(() => seen(page)).toEqual(files(count - 12, 10));
    await scrollTo(page, 0);
    expect(await seen(page)).toEqual(files(0, 10));
    await grid(page).focus();
    await page.keyboard.press('End');
    await expect.poll(() => seen(page)).toEqual([...files(count - 10, 9), `*File ${count - 1}`]);
    for (let n = 0; n < 12; n++) await page.keyboard.press('ArrowUp');
    await expect.poll(first).toBe(count - 13);
    await page.keyboard.press('Home');
    await expect.poll(() => seen(page)).toEqual(['*File 0', ...files(1, 9)]);
    expect(await log(page)).not.toContainEqual(expect.stringContaining('error'));
  });
}

test('texts are text, on one line, and cut off with an ellipsis', async ({ page }) => {
  await start(page, { count: 3 });
  await page.evaluate(async () => {
    const texts = ['<img src=x onerror="window.hurt = 1"><b>bold</b>', 'one\r\ntwo\nthree', 'long '.repeat(500)];
    app.records(ids.table, 3, (n) => [texts[n]]);
    app.set(ids.name, 'text', '<i>Name</i>\nand more');
    await turns();
  });
  const cells = page.getByRole('gridcell');
  await expect(cells.nth(0)).toHaveText('<img src=x onerror="window.hurt = 1"><b>bold</b>');
  await expect(cells.nth(2)).toHaveText('one two three');
  await expect(page.getByRole('columnheader').first()).toHaveText('<i>Name</i> and more');
  expect(await page.evaluate(() => window.hurt)).toBeUndefined();
  expect(await grid(page).evaluate((grid) => grid.querySelectorAll('img, b, i').length)).toBe(0);
  const long = await cells.nth(4).evaluate((cell) => [cell.scrollWidth > cell.clientWidth, getComputedStyle(cell).textOverflow]);
  expect(long).toEqual([true, 'ellipsis']);
  const heights = await page.getByRole('row').evaluateAll((rows) => rows.map((row) => row.getBoundingClientRect().height));
  expect(new Set(heights)).toEqual(new Set([ROW]));
});

test('clicks select rows', async ({ page }) => {
  await start(page);
  await row(page, 2).click();
  expect(await log(page)).toEqual(['change table k2']);
  // Not again, and without `multiple` the keys that are held add none.
  await row(page, 2).click();
  await row(page, 4).click({ modifiers: ['Shift'] });
  await row(page, 5).click({ modifiers: ['Control'] });
  await row(page, 5).click({ modifiers: ['Control'] });
  expect(await log(page)).toEqual(['change table k4', 'change table k5', 'change table ']);
  await expect(grid(page)).toBeFocused();

  await set(page, 'table', 'multiple', true);
  await expect(grid(page)).toHaveAttribute('aria-multiselectable', 'true');
  await row(page, 2).click();
  await row(page, 5).click({ modifiers: ['Shift'] });
  await row(page, 4).click({ modifiers: ['Control'] });
  await row(page, 8).click({ modifiers: ['Meta'] });
  await row(page, 9).click({ modifiers: ['Control', 'Shift'] });
  await row(page, 1).click({ modifiers: ['Shift'] });
  expect(await log(page)).toEqual([
    'change table k2', 'change table k2,k3,k4,k5', 'change table k2,k3,k5', 'change table k2,k3,k5,k8',
    'change table k2,k3,k5,k8,k9', 'change table k1..k8 (8)',
  ]);
  expect((await seen(page)).slice(0, 3)).toEqual(['File 0', '*File 1', '*File 2']);
  // The button on the right selects nothing.
  await row(page, 0).click({ button: 'right' });
  expect(await log(page)).toEqual([]);
});

test('the keys select rows and keep them in view', async ({ page }) => {
  await start(page, { multiple: true });
  await grid(page).focus();
  // The first key chooses the row that the focus came to.
  expect(await active(page)).toEqual(['2', 'File 0']);
  const press = async (key) => {
    await page.keyboard.press(key);
    return log(page);
  };
  expect(await press('ArrowDown')).toEqual(['change table k0']);
  expect(await press('ArrowDown')).toEqual(['change table k1']);
  expect(await active(page)).toEqual(['3', 'File 1']);
  expect(await press('Shift+ArrowDown')).toEqual(['change table k1,k2']);
  expect(await press('Shift+ArrowUp')).toEqual(['change table k1']);
  expect(await press('PageDown')).toEqual(['change table k10']);
  expect(await seen(page)).toEqual([...files(1, 9), '*File 10']);
  expect(await press('PageUp')).toEqual(['change table k1']);
  // Goes to a row without selecting it, which Space then does.
  expect(await press('Control+ArrowDown')).toEqual([]);
  expect(await active(page)).toEqual(['4', 'File 2']);
  expect(await press('Control+ArrowDown')).toEqual([]);
  expect(await press('Control+Space')).toEqual(['change table k1,k3']);
  expect(await press('Control+Space')).toEqual(['change table k1']);
  expect(await press('Space')).toEqual(['change table k3']);
  expect(await press('Shift+End')).toEqual(['change table k3..k999 (997)']);
  expect(await seen(page)).toEqual(files(990, 10).map((name) => `*${name}`));
  expect(await press('Home')).toEqual(['change table k0']);
  expect(await press('ArrowUp')).toEqual([]);
  expect(await press('Control+a')).toEqual(['change table k0..k999 (1000)']);
  expect(await press('Meta+a')).toEqual([]);
  await set(page, 'table', 'multiple', false);
  await press('End');
  expect(await press('Control+a')).toEqual([]);
});

test('the active row keeps its element while it is out of view', async ({ page }) => {
  await start(page, { count: 100000 });
  await row(page, 3).click();
  const element = await grid(page).evaluateHandle((grid) =>
    grid.getRootNode().getElementById(grid.getAttribute('aria-activedescendant')));
  const isSame = () => element.evaluate((element) => {
    const grid = element.closest('[role=grid]');
    return [element.isConnected && element.id === grid?.getAttribute('aria-activedescendant'),
      element.ariaRowIndex, element.firstChild.textContent, element.ariaSelected];
  });
  for (const at of [30, 50000, 20, 0]) {
    await scrollTo(page, at * ROW);
    expect(await seen(page)).toContain(`${at === 0 ? '' : ''}File ${at + 5}`);
    expect(await isSame()).toEqual([true, '5', 'File 3', 'true']);
  }
  await expect(grid(page)).toBeFocused();
  await scrollTo(page, 50000 * ROW);
  await page.keyboard.press('ArrowDown');
  expect(await seen(page)).toContain('*File 4');
  // Without its row there is another one.
  await page.evaluate(async () => { app.reset_records(ids.table, 2); await turns(); });
  expect(await active(page)).toEqual(['3', 'File 1']);
  await page.evaluate(async () => { app.reset_records(ids.table, 0); await turns(); });
  expect(await active(page)).toBeNull();
  await page.keyboard.press('ArrowDown');
});

test('Enter and a double click submit what is selected', async ({ page }) => {
  await start(page, { multiple: true });
  await grid(page).focus();
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual([]);
  await row(page, 1).dblclick();
  expect(await log(page)).toEqual(['change table k1', 'submit table']);
  await page.keyboard.press('Enter');
  await page.keyboard.press('Shift+Enter');
  expect(await log(page)).toEqual(['submit table']);
  // One that is held is one.
  await page.keyboard.down('Enter');
  await page.keyboard.down('Enter');
  await page.keyboard.down('Enter');
  await page.keyboard.up('Enter');
  expect(await log(page)).toEqual(['submit table']);
  // Its first click takes the row out, so it is selected again.
  await page.keyboard.down('Control');
  await row(page, 1).click();
  await row(page, 1).dblclick();
  await page.keyboard.up('Control');
  expect(await log(page)).toEqual(['change table ', 'change table k1', 'change table ', 'change table k1', 'submit table']);
  // Neither the header nor the empty place below the rows is a row.
  await page.evaluate(async () => { app.reset_records(ids.table, 2); await turns(); });
  await page.getByRole('columnheader').first().dblclick();
  await grid(page).dblclick({ position: { x: 50, y: 200 } });
  expect(await log(page)).toEqual([]);
});

test('Tab leaves the Table, and a disabled one is passed over', async ({ page }) => {
  await start(page, { around: (table) => ['Column', {}, ['Button', { name: 'before', text: 'Before' }], table,
    ['Button', { name: 'after', text: 'After' }]] });
  await page.getByRole('button', { name: 'Before' }).focus();
  await page.keyboard.press('Tab');
  await expect(grid(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'After' })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(grid(page)).toBeFocused();
  await set(page, 'table', 'enabled', false);
  await expect(grid(page)).not.toBeFocused();
  await expect(grid(page)).toHaveAttribute('aria-disabled', 'true');
  const box = await row(page, 2).boundingBox();
  await page.mouse.dblclick(box.x + 20, box.y + 10);
  await page.getByRole('button', { name: 'Before' }).focus();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'After' })).toBeFocused();
  expect(await log(page)).toEqual([]);
  await set(page, 'table', 'enabled', true);
  await row(page, 2).click();
  expect(await log(page)).toEqual(['change table k2']);
});

const widths = (page) => page.getByRole('columnheader').evaluateAll((headers) =>
  headers.map((header) => Math.round(header.getBoundingClientRect().width)));

const three = [
  ['TableColumn', { name: 'a', text: 'A' }],
  ['TableColumn', { name: 'b', text: 'B', grow: 1 }],
  ['TableColumn', { name: 'c', text: 'C', grow: 0.5 }],
];

// The edge of a column, for the pointer.
async function edge(page, name) {
  const box = await page.getByRole('columnheader', { name, exact: true }).boundingBox();
  return [box.x + box.width - 3, box.y + 10];
}

test('the edge of a column is dragged, and a double click gives its width back', async ({ page }) => {
  await start(page, { width: 600, columns: three });
  expect(await widths(page)).toEqual([120, 280, 200]);
  await call(page, 'on', '@b', 'click');
  let [x, y] = await edge(page, 'B');
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 100, y + 80);
  // Those before it stay, and those after it share what is left. The cells follow.
  expect(await widths(page)).toEqual([120, 180, 300]);
  const cell = await page.getByRole('row').nth(1).getByRole('gridcell').nth(1).boundingBox();
  expect(Math.round(cell.width)).toBe(180);
  await page.mouse.move(x - 1000, y);
  expect(await widths(page)).toEqual([120, 24, 456]);
  await page.mouse.move(x - 50, y);
  await page.mouse.up();
  await page.mouse.move(x - 200, y);
  expect(await widths(page)).toEqual([120, 230, 250]);
  [x, y] = await edge(page, 'B');
  await page.mouse.dblclick(x, y);
  expect(await widths(page)).toEqual([120, 280, 200]);
  // Wider than the Table: it scrolls sideways, and the headers with the rows.
  [x, y] = await edge(page, 'A');
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 400, y);
  await page.mouse.up();
  expect(await widths(page)).toEqual([520, 120, 120]);
  await grid(page).evaluate((grid) => { grid.scrollLeft = 1000; });
  expect((await page.getByRole('columnheader').last().boundingBox()).x).toBe((await page.getByRole('gridcell').nth(2).boundingBox()).x);
  await set(page, 'a', 'width', 100);
  expect(await widths(page)).toEqual([100, 293, 207]);
  // None of this was a click on a header.
  expect(await log(page)).toEqual([]);
});

test('a drag ends when the columns are others or the Table goes', async ({ page }) => {
  await start(page, { width: 600, columns: three });
  for (const change of [
    () => page.evaluate(async () => { ids.d = app.create('TableColumn'); app.append(ids.table, ids.d); await turns(); }),
    () => call(page, 'destroy', '@d'),
    () => set(page, 'c', 'visible', false),
    () => set(page, 'c', 'visible', true),
    () => set(page, 'table', 'enabled', false).then(() => set(page, 'table', 'enabled', true)),
    () => set(page, 'table', 'visible', false).then(() => set(page, 'table', 'visible', true)),
  ]) {
    const [x, y] = await edge(page, 'A');
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 10, y);
    await change();
    const before = await widths(page);
    await page.mouse.move(x + 60, y);
    expect(await widths(page), String(change)).toEqual(before);
    await page.mouse.up();
  }
  const [x, y] = await edge(page, 'A');
  await page.mouse.move(x, y);
  await page.mouse.down();
  await call(page, 'destroy', '@table');
  await page.mouse.move(x + 60, y);
  await page.mouse.up();
  expect(await log(page)).toEqual([]);
});

test('a header reacts only if somebody hears it', async ({ page }) => {
  await start(page);
  const name = page.getByRole('columnheader', { name: 'Name' });
  await name.click();
  await call(page, 'on', '@name', 'click');
  await name.click();
  await name.evaluate((header) => header.click());
  expect(await log(page)).toEqual(['click name', 'click name']);
  await expect(name).not.toHaveAttribute('aria-sort');
  await set(page, 'name', 'sort', 'descending');
  await expect(name).toHaveAttribute('aria-sort', 'descending');
  expect(await name.evaluate((header) => getComputedStyle(header, '::after').content)).toContain('▼');
  await set(page, 'name', 'accessible_label', 'File name');
  await expect(page.getByRole('columnheader', { name: 'File name' })).toHaveCount(1);
});

const box = (page, name) => observe(page, name).then(({ frame }) => frame);

test('its size by nature, and in frames that are smaller and larger', async ({ page }) => {
  await start(page, { width: null, height: null, around: (table) => ['Row', { name: 'row', align: 'start' }, table,
    ['Label', { name: 'label', text: 'Next' }]] });
  expect(await box(page, 'table')).toEqual([0, 0, 210, HEADER + 10 * ROW]);
  expect((await box(page, 'label'))[0]).toBe(210);
  const around = (width, height) => page.evaluate(async ([width, height]) => {
    app.set(ids.row, 'width', width);
    app.set(ids.row, 'height', height);
    app.set(ids.table, 'align_self', height === null ? 'auto' : 'stretch');
    await turns();
  }, [width, height]);
  // It gives way before the text next to it, and what it is asked for holds.
  await around(100, 50);
  let [, , width, height] = await box(page, 'table');
  expect([width < 100, height]).toEqual([true, 50]);
  expect(await seen(page)).toEqual(['File 0']);
  await around(100, 20);
  expect((await box(page, 'table'))[3]).toBe(20);
  await set(page, 'table', 'grow', 1);
  await around(800, 700);
  [, , width, height] = await box(page, 'table');
  expect([width > 700, height]).toEqual([true, 700]);
  await expect.poll(() => seen(page)).toEqual(files(0, 24));
  // Rows end where they end.
  await page.evaluate(async () => { app.reset_records(ids.table, 3); await turns(); });
  expect(await seen(page)).toEqual(files(0, 3));
});

test('a column that is around a Table gives way with it', async ({ page }) => {
  await start(page, { width: null, height: null, around: (table) => ['Column', { height: 200 },
    ['Column', { name: 'inner' }, table], ['Button', { name: 'button', text: 'Below', shrink: 0 }]] });
  const button = await box(page, 'button');
  expect(button[1] + button[3]).toBe(200);
  expect((await box(page, 'table'))[3]).toBe(button[1]);
});

test('at its end a Table keeps the wheel, and one with nothing to scroll does not', async ({ page }) => {
  await start(page, { count: 30, around: (table) => ['ScrollView', { name: 'view' }, ['Column', {},
    table, ['Button', { height: 2000 }]]] });
  const outer = () => page.locator('.nv-scroller').evaluate((view) => view.scrollTop);
  await row(page, 1).hover();
  await page.mouse.wheel(0, 2 * ROW);
  await expect.poll(() => seen(page)).toEqual(files(2, 10));
  await scrollTo(page, -1);
  // The wheel has no answer to wait for: what comes after it shows that it came.
  for (let n = 0; n < 3; n++) {
    await page.mouse.wheel(0, 300);
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  }
  expect(await outer()).toBe(0);
  await page.evaluate(async () => { app.reset_records(ids.table, 4); await turns(); });
  await page.mouse.wheel(0, 200);
  await expect.poll(outer).toBeGreaterThan(0);
});

test('the keys bring the row into view in a ScrollView, too', async ({ page }) => {
  await page.setViewportSize({ width: 500, height: 200 });
  await start(page, { height: 500, around: (table) => ['ScrollView', {}, ['Column', {}, table]] });
  await grid(page).focus();
  for (let n = 0; n < 15; n++) await page.keyboard.press('ArrowDown');
  const line = await row(page, 14).boundingBox();
  expect(line.y).toBeGreaterThanOrEqual(0);
  expect(line.y + line.height).toBeLessThanOrEqual(200);
});

test('a position that the user scrolls to before the Table knows its new size holds', async ({ page }) => {
  await start(page, { count: 100 });
  for (const height of [200, 128]) {
    const [position, end] = await grid(page).evaluate(async (grid, height) => {
      app.set(ids.table, 'height', height);
      // The turn, and no picture yet, with which the browser would tell the new size.
      await new Promise((done) => queueMicrotask(done));
      grid.scrollTop = 100000;
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      return [grid.scrollTop, grid.scrollHeight - grid.clientHeight];
    }, height);
    expect([position, end]).toEqual([end, 100 * ROW + HEADER - height]);
  }
  expect((await seen(page)).at(-1)).toBe('File 99');
});

test('a Table that is hidden or moved keeps its position', async ({ page }) => {
  await start(page, { around: (table) => ['Column', { name: 'column' }, table, ['Column', { name: 'other' }]] });
  // Wider than the Table, so that there is a position sideways, too.
  await set(page, 'name', 'width', 800);
  const sideways = () => grid(page).evaluate((grid) => grid.scrollLeft);
  await scrollTo(page, 500 * ROW);
  await grid(page).evaluate((grid) => { grid.scrollLeft = 300; });
  await set(page, 'table', 'visible', false);
  await set(page, 'table', 'visible', true);
  expect(await seen(page)).toEqual(files(500, 10));
  expect(await sideways()).toBe(300);
  await page.evaluate(async () => { app.detach(ids.table); app.append(ids.other, ids.table); await turns(); });
  expect(await seen(page)).toEqual(files(500, 10));
  expect(await sideways()).toBe(300);
  // The page hides and shows the application.
  const frame = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const show = (display) => page.evaluate((display) => { document.querySelector('nativane-app').parentElement.style.display = display; }, display);
  await show('none');
  await frame();
  await show('');
  await frame();
  expect(await seen(page)).toEqual(files(500, 10));
  expect(await sideways()).toBe(300);
  // Scrolled by the user in the moment before it goes.
  await page.evaluate(async () => {
    const grid = document.querySelector('nativane-app').shadowRoot.querySelector('[role=grid]');
    grid.scrollTop = 600 * 28;
    grid.scrollLeft = 200;
    app.detach(ids.table);
    app.append(ids.column, ids.table);
    await turns();
  });
  // The texts of the rows that have come into view are asked for when the browser says
  // that it is scrolled, which it does with its next picture.
  await expect.poll(() => seen(page)).toEqual(files(600, 10));
  expect(await sideways()).toBe(200);
});

// How far the page lets the user be: it hides the application, also in the moment in which
// the user has scrolled, before any event has said so.
const hidePage = (page, meanwhile = () => {}, scrollTo) => page.evaluate(async ([meanwhile, scrollTo]) => {
  const frame = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  if (scrollTo !== undefined) document.querySelector('nativane-app').shadowRoot.querySelector('[role=grid]').scrollTop = scrollTo;
  document.body.style.display = 'none';
  await frame();
  await (0, eval)(`(${meanwhile})`)();
  document.body.style.display = '';
  await frame();
}, [meanwhile.toString(), scrollTo]);

test('what the user scrolls to in the moment before the page hides a Table holds', async ({ page }) => {
  await start(page);
  await scrollTo(page, 500 * ROW);
  await hidePage(page, undefined, 600 * ROW);
  await expect.poll(() => seen(page)).toEqual(files(600, 10));
  // Also with other rows while it is hidden.
  await hidePage(page, async () => {
    app.records(ids.table, 900, (n) => [`File ${n}`, `${n} kB`]);
    await turns();
  }, 700 * ROW);
  await expect.poll(() => seen(page)).toEqual(files(700, 10));
});

test('a Table that moves while the page hides it keeps how far down it is', async ({ page }) => {
  await start(page, { around: (table) => ['Column', { name: 'column' }, table, ['Column', { name: 'other' }]] });
  await scrollTo(page, 500 * ROW);
  await hidePage(page, async () => {
    app.detach(ids.table);
    app.append(ids.other, ids.table);
    await turns();
  });
  expect(await seen(page)).toEqual(files(500, 10));
});

test('nothing of a Table is left when it goes', async ({ page }) => {
  // The observers that watch something.
  await page.addInitScript(() => {
    const watching = new Set();
    const { observe, disconnect } = ResizeObserver.prototype;
    ResizeObserver.prototype.observe = function (...args) {
      watching.add(this);
      return observe.apply(this, args);
    };
    ResizeObserver.prototype.disconnect = function () {
      watching.delete(this);
      return disconnect.apply(this);
    };
    window.observersOfAll = () => watching.size;
  });
  await start(page);
  await call(page, 'on', '@name', 'click');
  // Also those on elements that are no longer in the page.
  const left = () => page.evaluate(() => [
    listenersWhere((target) => /\bnv-(grid|rows|header|grip)\b/.test(target.className)),
    observersOfAll(),
  ]);
  const [listeners, observers] = await left();
  // Of the grid, its rows, and each column and its edge.
  expect(listeners).toBeGreaterThanOrEqual(12);
  await call(page, 'destroy', '@table');
  await expect(grid(page)).toHaveCount(0);
  expect(await left()).toEqual([0, observers - 1]);
  await page.evaluate(() => app.unmount());
  expect(await page.evaluate(() => document.querySelectorAll('nativane-app').length)).toBe(0);
});

// Records that can move as they do when an application sorts them: at first the record n
// is at the place n.
const sortable = (page, count = 1000) => page.evaluate(async (count) => {
  window.shift = 0;
  window.count = count;
  app.records(ids.table, count, (n) => [`File ${n}`, `${n} kB`], (place) => (place + shift) % count);
  await turns();
}, count);

// Has every record be `down` places further down than at first; the last ones come first.
const moveDown = (page, down) => page.evaluate(async (down) => {
  window.shift = (count - down) % count;
  app.reset_records(ids.table, count);
  await turns();
}, down);

test('Shift extends from a selection that the program has made', async ({ page }) => {
  await start(page, { multiple: true });
  await set(page, 'table', 'selection', ['k3']);
  await row(page, 6).click({ modifiers: ['Shift'] });
  expect(await log(page)).toEqual(['change table k3,k4,k5,k6']);
  // After a choice of the user, too: what the program selects is where it begins then.
  await row(page, 8).click();
  await set(page, 'table', 'selection', ['k3']);
  await row(page, 5).click({ modifiers: ['Shift'] });
  expect(await log(page)).toEqual(['change table k8', 'change table k3,k4,k5']);
});

test('the keys begin at what the program selects until the user has gone to a row', async ({ page }) => {
  await start(page, { multiple: true });
  await grid(page).focus();
  await set(page, 'table', 'selection', ['k3']);
  expect(await active(page)).toEqual(['5', 'File 3']);
  await page.keyboard.press('Shift+ArrowDown');
  expect(await log(page)).toEqual(['change table k3,k4']);
  // Then they stay where the user is.
  await set(page, 'table', 'selection', ['k1']);
  await page.keyboard.press('ArrowDown');
  expect(await log(page)).toEqual(['change table k5']);
});

test('after a sort the keys and Shift go on from the record, not from its place', async ({ page }) => {
  await start(page, { multiple: true });
  await sortable(page);
  await row(page, 2).click();
  await moveDown(page, 38);
  await scrollTo(page, 35 * ROW);
  await row(page, 4).click({ modifiers: ['Shift'] });
  expect(await log(page)).toEqual(['change table k2', 'change table k2,k3,k4']);
  await row(page, 2).click();
  await moveDown(page, 0);
  await page.keyboard.press('ArrowDown');
  expect(await log(page)).toEqual(['change table k2', 'change table k3']);
  // Another selected record at the place where Shift began is not where it began.
  await row(page, 1).click();
  await row(page, 3).click({ modifiers: ['Shift'] });
  await moveDown(page, 999);
  await row(page, 5).click({ modifiers: ['Shift'] });
  expect(await log(page)).toEqual(['change table k1', 'change table k1,k2,k3', 'change table k1,k2,k3,k4,k5']);
});

test('records that move while a row is pressed do not make a double click open another', async ({ page }) => {
  await start(page);
  await sortable(page);
  const box = await row(page, 2).boundingBox();
  await page.mouse.move(box.x + 20, box.y + 10);
  await page.mouse.down();
  await page.mouse.up();
  await page.mouse.down({ clickCount: 2 });
  await moveDown(page, 38);
  await page.mouse.up({ clickCount: 2 });
  expect(await log(page)).toEqual(['change table k2', 'submit table']);
});

test('the first arrow after an empty Table chooses the first row', async ({ page }) => {
  await start(page);
  await grid(page).focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  expect(await log(page)).toEqual(['change table k0', 'change table k1']);
  const records = (count) => page.evaluate(async (count) => {
    app.reset_records(ids.table, count);
    await turns();
  }, count);
  await set(page, 'table', 'selection', []);
  await records(0);
  await records(5);
  await page.keyboard.press('ArrowDown');
  expect(await log(page)).toEqual(['change table k0']);
  // With a selection, the keys go on from it.
  await records(0);
  await set(page, 'table', 'selection', ['k3']);
  await records(5);
  await page.keyboard.press('ArrowDown');
  expect(await log(page)).toEqual(['change table k4']);
});

test('the row that a screen reader is on keeps no texts of former records', async ({ page }) => {
  await start(page, { count: 100000 });
  await sortable(page, 100000);
  await row(page, 3).click();
  await scrollTo(page, 50000 * ROW);
  expect(await active(page)).toEqual(['5', 'File 3']);
  // Other texts for every record.
  await page.evaluate(async () => {
    app.records(ids.table, 100000, (n) => [`New ${n}`], (place) => (place + shift) % count);
    await turns();
  });
  expect(await active(page)).toEqual(['5', '']);
  await scrollTo(page, 0);
  expect(await active(page)).toEqual(['5', 'New 3']);
  // Sorted, it goes with its record.
  await scrollTo(page, 50000 * ROW);
  await moveDown(page, 38);
  expect(await active(page)).toEqual(['43', '']);
});

test('with forced colours a selected row has the colours of a selection, also with the focus', async ({ page }) => {
  await page.emulateMedia({ forcedColors: 'active' });
  await start(page, { count: 20 });
  // What the browser makes of the system colours.
  const system = (...names) => page.evaluate((names) => names.map((name) => {
    const probe = document.body.appendChild(document.createElement('div'));
    probe.style.cssText = `forced-color-adjust: none; color: ${name}`;
    const { color } = getComputedStyle(probe);
    probe.remove();
    return color;
  }), names);
  const colours = () => grid(page).evaluate((grid) => {
    const style = getComputedStyle(grid.querySelector('[aria-selected=true]'));
    return [style.backgroundColor, style.color];
  });
  for (const colorScheme of ['light', 'dark']) {
    await page.emulateMedia({ forcedColors: 'active', colorScheme });
    const selected = await system('Highlight', 'HighlightText');
    // With the pointer, with the keys, and without the focus.
    await row(page, 2).click();
    await expect(grid(page)).toBeFocused();
    expect(await colours(), colorScheme).toEqual(selected);
    await page.keyboard.press('ArrowDown');
    expect(await colours(), colorScheme).toEqual(selected);
    await grid(page).evaluate((grid) => grid.blur());
    expect(await colours(), colorScheme).toEqual(selected);
    await set(page, 'table', 'enabled', false);
    expect(await colours(), colorScheme).toEqual(await system('GrayText', 'Canvas'));
    await set(page, 'table', 'enabled', true);
  }
});
