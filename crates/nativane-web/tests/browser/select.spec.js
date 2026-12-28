// A Select: what the `select` element shows, which the conformance suite cannot
// read, and what a browser does by itself.
const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const LONG = 'An option that is much longer than all of the others';

const form = (value) => ['Window', {}, ['Column', { name: 'column' },
  ['Select', { name: 'paper', accessible_label: 'Paper', options: ['A4', 'Letter'], value }],
]];

async function start(page, value = 'Letter') {
  await load(page);
  await mount(page, form(value));
  await call(page, 'on', '@paper', 'change');
}

const paper = (page) => page.getByRole('combobox', { name: 'Paper' });

// The text that the user reads in the control, and its position.
const shown = (page) => paper(page).evaluate((select) =>
  [select.selectedIndex, select.selectedOptions[0]?.label ?? '']);

test('the select shows the option that is the value', async ({ page }) => {
  await start(page);
  expect(await shown(page)).toEqual([1, 'Letter']);
  // Not among the options, then one of them again.
  await set(page, 'paper', 'value', 'A5');
  expect(await shown(page)).toEqual([-1, '']);
  await set(page, 'paper', 'options', ['A5', 'Letter']);
  expect(await shown(page)).toEqual([0, 'A5']);
  // Without its option, and with it again, wherever that is now.
  await set(page, 'paper', 'options', ['A4', 'Letter']);
  expect(await shown(page)).toEqual([-1, '']);
  await set(page, 'paper', 'options', ['Legal', 'A4', 'A5']);
  expect(await shown(page)).toEqual([2, 'A5']);
  // Both in one turn, in either order.
  await page.evaluate(async () => {
    app.set(ids.paper, 'value', 'Two');
    app.set(ids.paper, 'options', ['One', 'Two']);
    await turns();
  });
  expect(await shown(page)).toEqual([1, 'Two']);
  await page.evaluate(async () => {
    app.set(ids.paper, 'options', ['Three', 'Four']);
    app.set(ids.paper, 'value', 'Four');
    await turns();
  });
  expect(await shown(page)).toEqual([1, 'Four']);
  await set(page, 'paper', 'value', '');
  expect(await shown(page)).toEqual([-1, '']);
  await set(page, 'paper', 'options', []);
  expect(await shown(page)).toEqual([-1, '']);
  await set(page, 'paper', 'options', ['A  4', ' B ']);
  await set(page, 'paper', 'value', ' B ');
  expect(await shown(page)).toEqual([1, ' B ']);
  await expect(paper(page).locator('option')).toHaveCount(2);
  expect(await log(page)).toEqual([]);
});

test('a choice that a handler undoes is undone in the select', async ({ page }) => {
  await start(page);
  await page.evaluate(() => {
    app.on_call(ids.paper, 'change', () => app.set(ids.paper, 'value', 'Letter'));
  });
  await paper(page).selectOption('A4');
  await page.evaluate(() => turns());
  expect(await shown(page)).toEqual([1, 'Letter']);
});

// The user's choice is looked up among new options, also before the application
// has heard of it.
test('a choice is kept when the options change before it is handled', async ({ page }) => {
  await start(page);
  const chooseThen = (text, options) => paper(page).evaluate(async (select, [text, options]) => {
    select.value = text;
    app.set(ids.paper, 'options', options);
    select.dispatchEvent(new Event('change'));
    await turns();
  }, [text, options]);
  await chooseThen('A4', ['Letter', 'A4', 'Legal']);
  expect(await shown(page)).toEqual([1, 'A4']);
  expect(await log(page)).toEqual(['change paper A4']);
  // The chosen option has just gone: the choice still counts, and nothing is
  // shown until the option is back.
  await chooseThen('Legal', ['A4', 'Letter']);
  expect(await shown(page)).toEqual([-1, '']);
  expect(await log(page)).toEqual(['change paper Legal']);
  await set(page, 'paper', 'options', ['Letter', 'Legal']);
  expect(await shown(page)).toEqual([1, 'Legal']);
  expect(await log(page)).toEqual([]);
});

test('a choice with the pointer or the keyboard is a change', async ({ page }) => {
  await start(page, '');
  await paper(page).selectOption('A4');
  expect(await log(page)).toEqual(['change paper A4']);
  await paper(page).selectOption('A4');
  // The arrow keys choose in a closed select of this browser.
  await paper(page).press('ArrowDown');
  expect(await shown(page)).toEqual([1, 'Letter']);
  expect(await log(page)).toEqual(['change paper Letter']);
  expect((await observe(page, 'paper')).focused).toBe(true);
  await set(page, 'column', 'enabled', false);
  await expect(paper(page)).toBeDisabled();
});

// Chromium takes the option that the arrow keys have reached also when its
// list is left without a choice.
test('an open list changes nothing until an option is taken', async ({ page }) => {
  await start(page);
  const open = async () => {
    await paper(page).press('Space');
    await expect.poll(() => paper(page).evaluate((select) => select.matches(':open'))).toBe(true);
    await page.keyboard.press('ArrowDown');
  };
  const closed = () =>
    expect.poll(() => paper(page).evaluate((select) => select.matches(':open'))).toBe(false);
  await set(page, 'paper', 'value', 'A4');
  await open();
  expect(await log(page)).toEqual([]);
  await page.keyboard.press('Escape');
  await closed();
  expect(await shown(page)).toEqual([0, 'A4']);
  expect(await log(page)).toEqual([]);
  await open();
  await page.mouse.click(600, 400);
  await closed();
  expect(await shown(page)).toEqual([0, 'A4']);
  expect(await log(page)).toEqual([]);
  await open();
  await page.keyboard.press('Enter');
  await closed();
  expect(await shown(page)).toEqual([1, 'Letter']);
  expect(await log(page)).toEqual(['change paper Letter']);
  // With the list closed again, a key chooses at once.
  await paper(page).press('ArrowUp');
  expect(await log(page)).toEqual(['change paper A4']);
});

test('the wheel over a select scrolls the view around it', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', { height: 100 }, ['ScrollView', { name: 'view' },
    ['Column', {},
      ['Select', { name: 'paper', accessible_label: 'Paper', options: ['A4', 'Letter', 'Legal'],
        value: 'Letter' }],
      ['Column', { height: 900 }],
    ],
  ]]);
  await call(page, 'on', '@paper', 'change');
  await paper(page).focus();
  const box = await paper(page).boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, 40);
  const scroller = page.locator('.nv-scroller');
  await expect.poll(() => scroller.evaluate((element) => element.scrollTop)).toBeGreaterThan(0);
  expect(await shown(page)).toEqual([1, 'Letter']);
  expect(await log(page)).toEqual([]);
});

test('a select is as wide as its longest option, and a narrower one says so', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['Row', {},
      ['Select', { name: 'natural', accessible_label: 'a', options: ['A4', LONG], value: 'A4' }],
      ['Button', { name: 'beside', text: 'x' }],
    ],
    ['Select', { name: 'short', accessible_label: 'b', options: ['A4'], value: 'A4' }],
    ['Select', { name: 'narrow', accessible_label: 'c', options: ['A4', LONG], value: LONG,
      width: 80 }],
  ]]);
  const natural = (await observe(page, 'natural'));
  const short = await observe(page, 'short');
  expect(natural.frame[2]).toBeGreaterThan(short.frame[2] + 200);
  expect(natural.content[0]).toBe(natural.frame[2]);
  const beside = await observe(page, 'beside');
  for (const value of [LONG, '']) {
    await set(page, 'natural', 'value', value);
    expect(await observe(page, 'natural')).toEqual(natural);
    expect(await observe(page, 'beside')).toEqual(beside);
  }
  const narrow = await observe(page, 'narrow');
  expect(narrow.frame[2]).toBe(80);
  expect(narrow.content[0]).toBe(natural.frame[2]);
  // What measuring it has changed is as before.
  const styles = await page.locator('select').evaluateAll((selects) =>
    selects.map((select) => select.style.cssText));
  expect(styles).toEqual(['', '', '']);
});

test('destroying a select leaves no listener behind', async ({ page }) => {
  await start(page);
  await call(page, 'destroy', '@paper');
  await expect(paper(page)).toHaveCount(0);
  expect(await page.evaluate(() => listenersOfNativane())).toBe(0);
});
