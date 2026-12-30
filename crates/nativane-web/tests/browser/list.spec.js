// A List in a browser: which rows are elements and can be reached, the scroll bar over more
// rows than a browser has room for, the keys, and what a row keeps while others come and
// go. What holds on every platform is in the conformance suite.
const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const ROW = 40;

// A List of `count` records in 400 by 400 pixels, between two inputs. A row is a Row with
// an input, a Slider and a Button, which have the names `text0`, `level0` and `button0`. A
// fourth is a ScrollView `view0` in which there is only a long text, or a RadioGroup
// `choice0`.
async function start(page, { count = 1000, row = {}, list = {}, body, into, sorted = false, fourth = '' } = {}) {
  await load(page, { body });
  await mount(page, ['Window', {}, ['Column', { name: 'column', align: 'start' },
    ['TextInput', { name: 'before', accessible_label: 'Before' }],
    ['List', { name: 'list', accessible_label: 'Tasks', width: 400, height: 400, row_height: ROW, ...list }],
    ['TextInput', { name: 'after', accessible_label: 'After' }],
  ]], { into });
  await page.evaluate(async ([count, row, sorted, fourth]) => {
    // The records in their order, if that is not their number.
    window.order = sorted ? Array.from({ length: count }, (_, n) => n) : undefined;
    window.rows = (count) => app.list_records(ids.list, count, (n, list) => {
      build(app, ['Row', { name: `row${n}`, align: 'center', ...row },
        ['TextInput', { name: `text${n}`, accessible_label: `Text ${n}`, width: 100 }],
        ['Slider', { name: `level${n}`, accessible_label: `Level ${n}`, width: 100 }],
        ['Button', { name: `button${n}`, text: `Delete ${n}` }],
        ...(fourth === 'ScrollView' ? [['ScrollView', { name: `view${n}`, axis: 'horizontal', width: 80 },
          ['Label', { text: `Long text ${n} `.repeat(10) }]]] : []),
        ...(fourth === 'RadioGroup' ? [['RadioGroup', { name: `choice${n}`, options: [`Yes ${n}`, 'No'] }]] : [])],
      list);
      app.on(ids[`button${n}`], 'click');
    }, order && ((place) => order[place]));
    rows(count);
    await turns();
  }, [count, row, sorted, fourth]);
  await settled(page);
}

// Until no turn has anything left to do, also none that the browser brings about by
// saying with its next picture that it is scrolled.
const settled = (page) => page.evaluate(async () => {
  await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  let before;
  for (let same = 0; same < 4;) {
    await turns();
    const now = document.querySelector('nativane-app').shadowRoot.innerHTML;
    same = now === before ? same + 1 : 0;
    before = now;
  }
});

const list = (page) => page.getByRole('list', { name: 'Tasks', includeHidden: true });

// What the user sees of the rows: the text of the button of each that is in view.
const seen = (page) => list(page).evaluate((list) => {
  const { top, bottom } = list.getBoundingClientRect();
  return [...list.querySelectorAll('[role=listitem]')]
    .map((row) => [row, row.getBoundingClientRect()])
    .filter(([, box]) => box.bottom > top + 1 && box.top < bottom - 1)
    .sort(([, a], [, b]) => a.top - b.top)
    .map(([row]) => Number(row.querySelector('button').textContent.slice(7)));
});
const numbers = (from, count = 10) => Array.from({ length: count }, (_, n) => from + n);

const scrollTo = (page, position) => list(page).evaluate(async (list, position) => {
  list.scrollTop = position < 0 ? list.scrollHeight : position;
  await new Promise((done) => requestAnimationFrame(() => setTimeout(done)));
}, position);

const position = (page) => list(page).evaluate((list) => list.scrollTop);

const focused = (page) => page.evaluate(() => {
  const active = document.activeElement?.shadowRoot?.activeElement;
  return active && (active.ariaLabel || active.textContent);
});

const valueOf = (page, label) => page.getByLabel(label, { exact: true, includeHidden: true }).inputValue();

// What the browser says of the rows, in the order of the document.
const items = (page) => list(page).evaluate((list) =>
  [...list.querySelectorAll('[role=listitem]')].map((row) => ({
    place: +row.ariaPosInSet, of: +row.ariaSetSize, inert: row.inert,
  })));

test('rows in view and around it are elements, and only those in view can be reached', async ({ page }) => {
  await start(page, { count: 100000 });
  for (const at of [0, 5, 300, 40000, 99990]) {
    await scrollTo(page, at * ROW);
    await expect.poll(() => seen(page)).toEqual(numbers(at));
    await settled(page);
    const all = await items(page);
    expect(all.length).toBeLessThanOrEqual(50);
    expect(all.filter((item) => !item.inert).map((item) => item.place)).toEqual(numbers(at + 1));
    // In the order of the rows, in which Tab and a screen reader find them.
    const places = all.map((item) => item.place);
    expect(places).toEqual([...places].sort((a, b) => a - b));
    expect(new Set(all.map((item) => item.of))).toEqual(new Set([100000]));
  }
  expect(await log(page)).toEqual([]);
});

test('Tab goes through the rows in view and leaves the List, both ways', async ({ page }) => {
  await start(page);
  await scrollTo(page, 100 * ROW);
  await settled(page);
  await page.getByLabel('Before').focus();
  await page.keyboard.press('Tab');
  expect(await focused(page)).toBe('Tasks');
  for (const n of numbers(100)) {
    for (const name of [`Text ${n}`, `Level ${n}`, `Delete ${n}`]) {
      await page.keyboard.press('Tab');
      expect(await focused(page)).toBe(name);
    }
  }
  await page.keyboard.press('Tab');
  expect(await focused(page)).toBe('After');
  await page.keyboard.press('Shift+Tab');
  expect(await focused(page)).toBe('Delete 109');
  for (let step = 0; step < 30; step++) await page.keyboard.press('Shift+Tab');
  expect(await focused(page)).toBe('Tasks');
  expect(await position(page)).toBe(100 * ROW);
});

for (const align of ['center', 'start']) {
  test(`Tab leaves a List whose controls are higher than its rows, aligned to the ${align}`, async ({ page }) => {
    // Else each control would bring a part of the next row into view, to the last record.
    await start(page, { row: { align }, list: { row_height: 14, height: 140 } });
    await scrollTo(page, 100 * 14);
    await settled(page);
    await page.getByLabel('Before').focus();
    for (let step = 0; step < 31; step++) await page.keyboard.press('Tab');
    expect(await focused(page)).toBe('Delete 109');
    await page.keyboard.press('Tab');
    expect(await focused(page)).toBe('After');
    for (let step = 0; step < 30; step++) await page.keyboard.press('Shift+Tab');
    expect(await focused(page)).toBe('Text 100');
    await page.keyboard.press('Shift+Tab');
    expect(await focused(page)).toBe('Tasks');
    expect(await position(page)).toBe(100 * 14);
    // Nor does the row itself scroll what sticks out of it.
    // Where the browser has scrolled one to show what has the focus, it is put back when
    // the browser says so, with its next picture.
    const inside = () => list(page).evaluate((list) =>
      [...new Set([...list.querySelectorAll('[role=listitem]')].map((row) => row.scrollTop))]);
    await expect.poll(inside).toEqual([0]);
    // The same for the core, which scrolls no further than the row.
    expect(await call(page, 'perform', '@button110', 'scroll_to')).toBe('ok');
    expect(await position(page)).toBe(101 * 14);
    expect(await call(page, 'perform', '@button110', 'focus')).toBe('ok');
    expect(await position(page)).toBe(101 * 14);
  });
}

for (const [what, count, height] of [['', 100000, ROW], [' where the bar stands for more than there is room for', 100000, 300]]) {
  test(`the row with the focus stays, and Tab goes on in it${what}`, async ({ page }) => {
    await start(page, { count, list: { row_height: height } });
    // In the middle, so that neither end of the box is its place by chance.
    expect(await call(page, 'perform', '@list', 'scroll_to_key', 'k30000')).toBe('ok');
    await settled(page);
    await page.getByLabel('Text 30000', { exact: true }).focus();
    await page.keyboard.type('kept');
    expect(await call(page, 'perform', '@list', 'scroll_to_key', 'k70000')).toBe('ok');
    await settled(page);
    expect(await focused(page)).toBe('Text 30000');
    expect((await seen(page)).includes(70000)).toBe(true);
    expect((await items(page)).filter((item) => !item.inert).map((item) => item.place)[0]).toBe(30001);
    expect(await valueOf(page, 'Text 30000')).toBe('kept');
    // On in the row, which comes back, and not in one that is in view.
    await page.keyboard.press('Tab');
    expect(await focused(page)).toBe('Level 30000');
    await expect.poll(() => seen(page)).toContain(30000);
    await settled(page);
    expect(await focused(page)).toBe('Level 30000');
    // Nor does typing in one that is out of view lead to another row.
    expect(await call(page, 'perform', '@list', 'scroll_to_key', 'k70000')).toBe('ok');
    await page.keyboard.press('Shift+Tab');
    await expect.poll(() => seen(page)).toContain(30000);
    expect(await call(page, 'perform', '@list', 'scroll_to_key', 'k70000')).toBe('ok');
    await settled(page);
    await page.keyboard.press('End');
    await page.keyboard.type('!');
    await expect.poll(() => seen(page)).toContain(30000);
    // The row was there before, so it is seen before Nativane knows of the view. One
    // that moves back until then is none to it, and the row stays.
    await settled(page);
    expect(await valueOf(page, 'Text 30000')).toBe('kept!');
    // Without the focus it goes.
    await page.getByLabel('Before').focus();
    expect(await call(page, 'perform', '@list', 'scroll_to_key', 'k70000')).toBe('ok');
    await settled(page);
    expect((await items(page))[0].place).toBeGreaterThan(60000);
    expect(await log(page)).toEqual([]);
  });
}

test('the wheel, the bar and the keys reach every row of more than there is room for', async ({ page }) => {
  const [count, row] = [100000, 300];
  await start(page, { count, list: { row_height: row, height: 600 } });
  await list(page).hover();
  await page.mouse.wheel(0, 3 * row);
  await expect.poll(() => seen(page)).toEqual([3, 4]);
  await list(page).evaluate((list) => { list.scrollTop = (list.scrollHeight - list.clientHeight) / 2; });
  const first = async () => (await seen(page))[0];
  await expect.poll(first).toBeGreaterThan(count * 0.499);
  await settled(page);
  const middle = await first();
  expect(middle).toBeLessThan(count * 0.501);
  for (let step = 1; step <= 5; step++) {
    await page.mouse.wheel(0, 2 * row);
    await expect.poll(first).toBe(middle + step * 2);
  }
  await list(page).focus();
  await page.keyboard.press('End');
  await expect.poll(() => seen(page)).toEqual([99998, 99999]);
  // The frames are those of the core, wherever the browser has them.
  await settled(page);
  expect((await observe(page, 'row99999')).frame.slice(0, 2)).toEqual([0, 99999 * row]);
  await page.keyboard.press('Home');
  await expect.poll(() => seen(page)).toEqual([0, 1]);
});

for (const [fourth, name, text] of [['ScrollView', 'view0', 'Long text 0'], ['RadioGroup', 'choice0', 'Yes 0']]) {
  test(`the row whose ${fourth} has the focus stays`, async ({ page }) => {
    await start(page, { fourth, list: fourth === 'RadioGroup' ? { row_height: 60 } : {} });
    // What the focus is in: of a RadioGroup an option, which is named by its label.
    const holds = () => page.evaluate(() => {
      const active = document.activeElement?.shadowRoot?.activeElement;
      return active && (active.closest('label') || active).textContent;
    });
    await page.getByLabel('Before').focus();
    for (let step = 0; step < 5; step++) await page.keyboard.press('Tab');
    expect(await holds()).toContain(text);
    expect((await observe(page, name)).focused).toBe(true);
    await scrollTo(page, 500 * ROW);
    await settled(page);
    expect(await holds()).toContain(text);
    expect((await observe(page, name)).focused).toBe(true);
  });
}

// As Page Down does where a browser does not scroll smoothly, in a view so high that this is
// more than a small step of the bar.
test('a step of less than one view is not taken for the bar', async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 2300 });
  const [count, row] = [100000, 200];
  await start(page, { count, list: { row_height: row, height: 2000 } });
  await list(page).evaluate((list) => { list.scrollTop = (list.scrollHeight - list.clientHeight) / 2; });
  const first = async () => (await seen(page))[0];
  await expect.poll(first).toBeGreaterThan(count * 0.499);
  await settled(page);
  const middle = await first();
  await list(page).evaluate((list) => { list.scrollTop += 9 * 200; });
  await settled(page);
  expect(await first()).toBe(middle + 9);
});

test('the List scrolls with the keys while it has the focus, and a control keeps its own', async ({ page }) => {
  await start(page);
  await list(page).focus();
  await page.keyboard.press('ArrowDown');
  await expect.poll(() => position(page)).toBeGreaterThan(0);
  await page.keyboard.press('PageDown');
  await expect.poll(() => position(page)).toBeGreaterThan(300);
  await page.keyboard.press('End');
  await expect.poll(() => seen(page)).toEqual(numbers(990));
  await page.keyboard.press('Home');
  await expect.poll(() => seen(page)).toEqual(numbers(0));
  await settled(page);
  await page.getByLabel('Level 3', { exact: true }).focus();
  await page.keyboard.press('End');
  expect(await valueOf(page, 'Level 3')).toBe('100');
  expect(await position(page)).toBe(0);
});

// Where the List is once it has stopped: the same in 30 pictures, one after the other.
const rest = (page) => list(page).evaluate(async (list) => {
  let before;
  for (let same = 0; same < 30;) {
    await new Promise((done) => requestAnimationFrame(done));
    same = list.scrollTop === before ? same + 1 : 0;
    before = list.scrollTop;
  }
  return before;
});

test('Home and End hold while the List still moves for an earlier key', async ({ page }) => {
  await start(page);
  await list(page).focus();
  await page.keyboard.press('PageDown');
  await expect.poll(() => position(page)).toBeGreaterThan(0);
  await page.keyboard.press('Home');
  expect(await rest(page)).toBe(0);
  await page.keyboard.press('End');
  await expect.poll(() => seen(page)).toEqual(numbers(990));
  await page.keyboard.press('PageUp');
  await expect.poll(() => position(page)).toBeLessThan(1000 * ROW - 400);
  await page.keyboard.press('End');
  expect(await rest(page)).toBe(1000 * ROW - 400);
});

test('a text that an input method composes survives rows that come, go and move around it', async ({ page }) => {
  await start(page, { count: 100, sorted: true });
  const session = await page.context().newCDPSession(page);
  const compose = (text) => session.send('Input.imeSetComposition', {
    text, selectionStart: text.length, selectionEnd: text.length,
  });
  const input = page.getByLabel('Text 5', { exact: true });
  await input.focus();
  await compose('に');
  const reorder = (change) => page.evaluate(async (change) => {
    order = new Function('order', change)(order);
    app.reset_records(ids.list, order.length);
    await turns();
  }, change);
  for (const [change, place] of [
    ['return [200, 201, ...order]', 7],
    ['return order.filter((n) => n !== 0 && n !== 7)', 6],
    // It stays though all others move around it.
    ['return order.toReversed()', 93],
    ['return order.toReversed()', 6],
    ['return [5, ...order.filter((n) => n !== 5)]', 0],
  ]) {
    await reorder(change);
    await settled(page);
    expect(await focused(page)).toBe('Text 5');
    const places = (await items(page)).map((item) => item.place);
    expect(places).toEqual([...places].sort((a, b) => a - b));
    expect(places).toContain(place + 1);
    // Each step replaces the composed text, so the composition is still there.
    await compose('にほ');
    await expect(input).toHaveValue('にほ');
  }
  await session.send('Input.insertText', { text: '日本' });
  await expect(input).toHaveValue('日本');
});

test('a drag of a Slider goes on while a row comes above it', async ({ page }) => {
  await start(page, { count: 100, sorted: true });
  const box = await page.getByLabel('Level 2', { exact: true }).boundingBox();
  await page.mouse.move(box.x + 20, box.y + box.height / 2);
  await page.mouse.down();
  await page.evaluate(async () => {
    order = [200, ...order];
    app.reset_records(ids.list, order.length);
    await turns();
  });
  await page.mouse.move(box.x + 95, box.y + box.height / 2);
  await page.mouse.up();
  expect(Number(await valueOf(page, 'Level 2'))).toBeGreaterThan(80);
});

test('the wheel over a Slider, a Select or an input in a row scrolls the List alone', async ({ page }) => {
  await start(page);
  await page.evaluate(async () => {
    build(app, ['Select', { name: 'select', accessible_label: 'Choice', options: ['a', 'b', 'c'], value: 'a' }], ids.row1);
    await turns();
  });
  for (const [label, value] of [['Level 1', '0'], ['Choice', 'a'], ['Text 1', '']]) {
    await scrollTo(page, 0);
    const control = page.getByLabel(label, { exact: true });
    await control.focus();
    await control.hover();
    await page.mouse.wheel(0, 30);
    await expect.poll(() => position(page)).toBe(30);
    expect(await valueOf(page, label)).toBe(value);
  }
});

test('a page that shows the application only later gets the height of the rows then', async ({ page }) => {
  await start(page, {
    list: { row_height: 'auto' }, row: { min_height: 60 },
    body: '<div id="tab" style="display: none"><div id="app"></div></div>', into: '#app',
  });
  expect(await observe(page, 'row0')).toBeNull();
  await page.evaluate(() => { document.querySelector('#tab').style.display = ''; });
  await expect.poll(async () => (await items(page)).filter((item) => !item.inert).length).toBeLessThan(15);
  await settled(page);
  const { frame } = await observe(page, 'row1');
  expect(frame[1]).toBe(60);
  expect(frame[1]).toBe(frame[3]);
  // Hidden and shown again, it is where it was.
  await scrollTo(page, 50 * frame[1]);
  await settled(page);
  await page.evaluate(async () => {
    const { style } = document.querySelector('#tab');
    style.display = 'none';
    await new Promise((done) => requestAnimationFrame(() => setTimeout(done)));
    app.reset_records(ids.list, 1001);
    await turns();
    style.display = '';
  });
  await expect.poll(async () => (await seen(page))[0]).toBe(50);
});

test('a List that moves while the page hides it keeps its place', async ({ page }) => {
  await start(page);
  await scrollTo(page, 500 * ROW);
  await page.evaluate(async () => {
    const frame = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    const other = app.create('Column');
    app.append(ids.column, other);
    await turns();
    await frame();
    document.body.style.display = 'none';
    await frame();
    app.detach(ids.list);
    app.append(other, ids.list);
    await turns();
    document.body.style.display = '';
    await frame();
  });
  expect(await seen(page)).toEqual(numbers(500));
});

test('a List that is moved, hidden or gets fewer rows keeps its place as far as it can', async ({ page }) => {
  await start(page);
  await scrollTo(page, 500 * ROW);
  await settled(page);
  await set(page, 'list', 'visible', false);
  await set(page, 'list', 'visible', true);
  await expect.poll(() => seen(page)).toEqual(numbers(500));
  await page.evaluate(async () => { app.append(ids.column, ids.list); await turns(); });
  await expect.poll(() => seen(page)).toEqual(numbers(500));
  await call(page, 'reset_records', '@list', 300);
  await expect.poll(() => seen(page)).toEqual(numbers(290));
  await call(page, 'reset_records', '@list', 0);
  await expect.poll(() => seen(page)).toEqual([]);
  expect(await items(page)).toEqual([]);
  expect(await log(page)).toEqual([]);
});

for (const zoom of [0.5, 0.9, 1.1, 1.75, 3]) {
  test(`only the rows in view count with a zoom of ${zoom}`, async ({ page }) => {
    await start(page, { body: `<div style="zoom: ${zoom}"><div id="app"></div></div>`, into: '#app' });
    await scrollTo(page, 100 * ROW);
    await settled(page);
    const reachable = (await items(page)).filter((item) => !item.inert);
    expect(reachable.map((item) => item.place)).toEqual(numbers(101));
    expect(await call(page, 'perform', '@list', 'scroll_to_key', 'k999')).toBe('ok');
    await expect.poll(async () => (await seen(page)).at(-1)).toBe(999);
  });
}

for (const [what, style] of [['a zoom of 1.75', 'zoom: 1.75'],
  ['a scale of one half', 'transform: scale(.5); transform-origin: top left']]) {
  test(`rows that are as high as by their nature are so with ${what}`, async ({ page }) => {
    const height = () => list(page).evaluate((list) =>
      list.querySelector('[role=listitem]').offsetHeight);
    await start(page, { list: { row_height: 'auto' } });
    const natural = await height();
    await start(page, { list: { row_height: 'auto' }, body: `<div style="${style}"><div id="app"></div></div>`, into: '#app' });
    // Zoomed, what is in a row is rounded to other pixels, by less than one of the layout.
    const [, y, , row] = (await observe(page, 'row3')).frame;
    expect(Math.abs(row - natural)).toBeLessThan(1);
    expect(Math.abs(await height() - row)).toBeLessThan(1);
    expect(y).toBeCloseTo(3 * row, 0);
    expect(await call(page, 'perform', '@button15', 'scroll_to')).toBe('ok');
    expect(Math.abs(await position(page) - (16 * row - 400))).toBeLessThan(2);
  });
}

test('a List that is disabled takes no focus, nor does what is in it', async ({ page }) => {
  await start(page);
  await list(page).focus();
  await set(page, 'list', 'enabled', false);
  expect(await focused(page)).toBeFalsy();
  await page.getByLabel('Before').focus();
  await page.keyboard.press('Tab');
  expect(await focused(page)).toBe('After');
  await set(page, 'list', 'enabled', true);
  await page.keyboard.press('Shift+Tab');
  expect(await focused(page)).toBe('Delete 9');
});

test('what a row has let go stays out of the page, and nothing listens to it', async ({ page }) => {
  await start(page);
  const before = await page.evaluate(() => listenersOfNativane());
  for (const at of [500, 100, 900, 0]) {
    await scrollTo(page, at * ROW);
    await settled(page);
  }
  expect(await page.evaluate(() => listenersOfNativane())).toBeLessThanOrEqual(before * 2);
  await page.evaluate(async () => { app.destroy(ids.list); await turns(); });
  // Those of the two inputs around it are left.
  const left = await page.evaluate(() => listenersOfNativane());
  expect(left).toBeLessThan(before / 5);
});
