// A RadioGroup: what its radio buttons show, where the keys go and what
// assistive technology is told, which the conformance suite cannot read.
const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const form = (value, options = ['One', 'Two', 'Three']) => ['Window', {}, ['Column', { name: 'column' },
  ['Button', { name: 'above', text: 'Above' }],
  ['RadioGroup', { name: 'sides', accessible_label: 'Sides', options, value }],
  ['Button', { name: 'below', text: 'Below' }],
  ['Button', { name: 'ok', text: 'OK', primary: true }],
]];

async function start(page, value = 'Two', options = undefined) {
  await load(page);
  await mount(page, form(value, options));
  await call(page, 'on', '@sides', 'change');
  await call(page, 'on', '@ok', 'click');
}

const group = (page) => page.getByRole('radiogroup', { name: 'Sides' });
const radio = (page, name) => group(page).getByRole('radio', { name, exact: true });
const button = (page, name) => page.getByRole('button', { name, exact: true });

// The options that show their dot.
const checked = (page) => group(page).evaluate((group) =>
  [...group.querySelectorAll('input')].filter((input) => input.checked).map((input) => input.value));

test('the group shows the option that is the value, and none without one', async ({ page }) => {
  await start(page);
  expect(await checked(page)).toEqual(['Two']);
  for (const [value, shown] of [['', []], ['One', ['One']], ['Four', []], ['Three', ['Three']]]) {
    await set(page, 'sides', 'value', value);
    expect(await checked(page), value).toEqual(shown);
  }
  // Without its option, and with it again, wherever that is now.
  await set(page, 'sides', 'options', ['One', 'Two']);
  expect(await checked(page)).toEqual([]);
  await set(page, 'sides', 'options', ['Three', 'One']);
  expect(await checked(page)).toEqual(['Three']);
  await set(page, 'sides', 'options', []);
  await expect(group(page).getByRole('radio')).toHaveCount(0);
  await set(page, 'sides', 'options', ['A  4', ' B ']);
  await set(page, 'sides', 'value', ' B ');
  expect(await checked(page)).toEqual([' B ']);
  expect(await log(page)).toEqual([]);
});

test('a click chooses once, and a handler can undo it', async ({ page }) => {
  await start(page);
  await radio(page, 'One').click();
  expect(await log(page)).toEqual(['change sides One']);
  await radio(page, 'One').click();
  expect(await log(page)).toEqual([]);
  // The text is part of the option.
  await group(page).getByText('Three').click();
  expect(await log(page)).toEqual(['change sides Three']);
  await page.evaluate(() => {
    app.on_call(ids.sides, 'change', () => app.set(ids.sides, 'value', 'Two'));
  });
  await radio(page, 'One').click();
  await page.evaluate(() => turns());
  expect(await checked(page)).toEqual(['Two']);
});

test('tab goes to the chosen option or the first one, and on out of the group', async ({ page }) => {
  for (const [value, name] of [['Two', 'Two'], ['', 'One'], ['Four', 'One']]) {
    await start(page, value);
    await button(page, 'Above').focus();
    await page.keyboard.press('Tab');
    await expect(radio(page, name), value).toBeFocused();
    expect((await observe(page, 'sides')).focused).toBe(true);
    await page.keyboard.press('Tab');
    await expect(button(page, 'Below'), value).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(radio(page, name), value).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(button(page, 'Above'), value).toBeFocused();
    // The same one as Tab.
    await call(page, 'perform', '@sides', 'focus');
    await expect(radio(page, name), value).toBeFocused();
    expect(await log(page), value).toEqual([]);
  }
});

test('the arrows choose and wrap around, space chooses and enter presses the primary button', async ({ page }) => {
  await start(page, '');
  await button(page, 'Above').focus();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['click ok']);
  expect(await checked(page)).toEqual([]);
  await page.keyboard.press(' ');
  expect(await log(page)).toEqual(['change sides One']);
  await page.keyboard.press(' ');
  expect(await log(page)).toEqual([]);
  for (const [key, name] of [['ArrowDown', 'Two'], ['ArrowRight', 'Three'], ['ArrowDown', 'One'],
    ['ArrowUp', 'Three'], ['ArrowLeft', 'Two']]) {
    await page.keyboard.press(key);
    await expect(radio(page, name), key).toBeFocused();
    expect(await checked(page), key).toEqual([name]);
    expect(await log(page), key).toEqual([`change sides ${name}`]);
  }
});

test('tab leaves the group also from an option that the application no longer chooses', async ({ page }) => {
  for (const value of ['Three', '']) {
    await start(page, 'One');
    await radio(page, 'One').focus();
    await set(page, 'sides', 'value', value);
    await page.keyboard.press('Tab');
    await expect(button(page, 'Below'), value).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(radio(page, value || 'One'), value).toBeFocused();
  }
});

test('the focus stays in a group with other options, on the chosen one', async ({ page }) => {
  await start(page, 'One');
  await radio(page, 'One').focus();
  for (const [options, value, name] of [
    [['Three', 'Two', 'One'], 'One', 'One'],
    [['Four', 'Five', 'One', 'Six'], 'One', 'One'],
    [['Four', 'Five'], 'Five', 'Five'],
    [['Six'], 'Five', 'Six'],
  ]) {
    await page.evaluate(async ([options, value]) => {
      app.set(ids.sides, 'value', value);
      app.set(ids.sides, 'options', options);
      await turns();
    }, [options, value]);
    await expect(radio(page, name), `${options}`).toBeFocused();
  }
  await set(page, 'sides', 'options', []);
  expect((await observe(page, 'sides')).focused).toBe(false);
  expect(await call(page, 'perform', '@sides', 'focus')).toContain('no options');
  await button(page, 'Above').focus();
  await page.keyboard.press('Tab');
  await expect(button(page, 'Below')).toBeFocused();
  expect(await log(page)).toEqual([]);
});

test('a disabled group takes nothing, also with options that come later', async ({ page }) => {
  await start(page, 'One');
  await set(page, 'column', 'enabled', false);
  await expect(radio(page, 'One')).toBeDisabled();
  await set(page, 'sides', 'options', ['One', 'Two', 'Three', 'Four']);
  await expect(radio(page, 'Four')).toBeDisabled();
  await set(page, 'column', 'enabled', true);
  await expect(radio(page, 'Four')).toBeEnabled();
});

test('two groups know nothing of each other, also in two applications', async ({ page }) => {
  await load(page, { body: '<div id="a"></div><div id="b"></div>' });
  const tree = ['Window', {}, ['Column', {},
    ['RadioGroup', { name: 'first', options: ['One', 'Two'], value: 'One' }],
    ['RadioGroup', { name: 'second', options: ['One', 'Two'], value: 'One' }],
  ]];
  await mount(page, tree, { into: '#a' });
  await page.evaluate(async (tree) => {
    window.other = new Fixture(document.querySelector('#b'));
    build(window.other, tree);
    await turns();
  }, tree);
  await page.locator('#a').getByRole('radio', { name: 'Two' }).nth(1).click();
  const all = await page.locator('input').evaluateAll((inputs) => inputs.map((i) => i.checked));
  expect(all).toEqual([true, false, false, true, true, false, true, false]);
});

test('the group has the name and each option its text and whether it is chosen', async ({ page }) => {
  await start(page);
  await set(page, 'sides', 'accessible_description', 'Of the paper');
  await expect(group(page)).toHaveAccessibleDescription('Of the paper');
  await expect(group(page)).toMatchAriaSnapshot(`
    - radiogroup "Sides":
      - radio "One"
      - text: One
      - radio "Two" [checked]
      - text: Two
      - radio "Three"
      - text: Three
  `);
  // The place of each follows from the name that they share.
  const names = await group(page).locator('input').evaluateAll((inputs) =>
    new Set(inputs.map((input) => input.name)).size);
  expect(names).toBe(1);
});

test('it is as large as its options, and a smaller one says so', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['RadioGroup', { name: 'natural', options: ['A4', 'A much longer option'] }],
    ['Checkbox', { name: 'box', text: 'A much longer option' }],
    ['RadioGroup', { name: 'none' }],
    ['RadioGroup', { name: 'narrow', options: ['A much longer option'], width: 40 }],
    ['RadioGroup', { name: 'low', options: ['A', 'B', 'C'], height: 10 }],
  ]]);
  const [natural, box, none, narrow, low] = await Promise.all(
    ['natural', 'box', 'none', 'narrow', 'low'].map((name) => observe(page, name)));
  expect(natural.frame[2]).toBe(box.frame[2]);
  expect(natural.frame[3]).toBeGreaterThan(1.8 * box.frame[3]);
  expect(natural.content).toEqual(natural.frame.slice(2));
  expect(none.frame.slice(2)).toEqual([0, 0]);
  expect(narrow.frame[2]).toBe(40);
  expect(narrow.content[0]).toBeGreaterThan(100);
  expect(low.frame[3]).toBe(10);
  expect(low.content[1]).toBeGreaterThan(40);
});

test('destroying a group leaves no listener behind', async ({ page }) => {
  await start(page);
  await call(page, 'destroy', '@sides');
  await expect(group(page)).toHaveCount(0);
  expect(await page.evaluate(() => listenersWhere((target) =>
    target instanceof Element && target.classList.contains('nv-radio-group')))).toBe(0);
});
