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
    // To the option that is chosen now, or where it was.
    await expect(radio(page, value || 'One'), value).toBeFocused();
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

test('the focus finds the chosen option where the value comes after the options', async ({ page }) => {
  await start(page, 'One');
  await radio(page, 'One').focus();
  // In one turn, the options first.
  await page.evaluate(async () => {
    app.set(ids.sides, 'options', ['Four', 'Five']);
    app.set(ids.sides, 'value', 'Five');
    await turns();
  });
  await expect(radio(page, 'Five')).toBeFocused();
  expect(await checked(page)).toEqual(['Five']);
  expect(await log(page)).toEqual([]);
});

test('a choice made without the focus is where tab goes to', async ({ page }) => {
  await start(page, 'Two');
  await button(page, 'Above').focus();
  expect(await call(page, 'perform', '@sides', 'set_value', 'One')).toBe('ok');
  await expect(button(page, 'Above')).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(radio(page, 'One')).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(button(page, 'Below')).toBeFocused();
  // A click that gives no focus, as in Safari, and from behind.
  await radio(page, 'Three').evaluate((input) => input.click());
  await page.keyboard.press('Shift+Tab');
  await expect(radio(page, 'Three')).toBeFocused();
});

test('a focused group that moves and gets other options keeps the focus', async ({ page }) => {
  // With the button that had it and without, the move first and the options first.
  for (const [options, value, name] of [
    [['Two', 'One'], 'Two', 'Two'],
    [['Six'], 'One', 'Six'],
  ]) {
    for (const isMovedFirst of [true, false]) {
      await start(page, 'One', ['Three', 'One']);
      await radio(page, 'One').focus();
      await page.evaluate(async ([options, value, isMovedFirst]) => {
        const move = () => {
          app.detach(ids.sides);
          app.insert(ids.column, ids.sides, 0);
        };
        if (isMovedFirst) move();
        app.set(ids.sides, 'value', value);
        app.set(ids.sides, 'options', options);
        if (!isMovedFirst) move();
        await turns();
      }, [options, value, isMovedFirst]);
      await expect(radio(page, name), `${options} ${isMovedFirst}`).toBeFocused();
      expect((await observe(page, 'sides')).focused).toBe(true);
    }
  }
});

test('a group that is disabled or hidden loses the focus and takes it again later', async ({ page }) => {
  for (const property of ['enabled', 'visible']) {
    await start(page, 'Two');
    await radio(page, 'Two').focus();
    await set(page, 'sides', property, false);
    // By its element, as a hidden one has no role.
    await expect(page.locator('input[value=Two]'), property).not.toBeFocused();
    expect((await observe(page, 'sides'))?.focused ?? false, property).toBe(false);
    await set(page, 'sides', property, true);
    await button(page, 'Above').focus();
    await page.keyboard.press('Tab');
    await expect(radio(page, 'Two'), property).toBeFocused();
    expect(await log(page), property).toEqual([]);
  }
});

test('the text of a disabled option is grey, as that of a disabled Checkbox', async ({ page }) => {
  for (const media of [{ colorScheme: 'light' }, { colorScheme: 'dark' }, { forcedColors: 'active' }]) {
    const at = JSON.stringify(media);
    await page.emulateMedia(media);
    await load(page);
    await mount(page, ['Window', {}, ['Column', { name: 'column' },
      ['RadioGroup', { name: 'sides', options: ['One', 'Two'], value: 'One' }],
      ['Checkbox', { name: 'box', text: 'Box' }],
    ]]);
    const colors = () => Promise.all(['One', 'Two', 'Box'].map((text) =>
      page.getByText(text, { exact: true }).evaluate((element) => getComputedStyle(element).color)));
    const grey = await page.evaluate(() => {
      const probe = document.body.appendChild(document.createElement('i'));
      probe.style.color = 'GrayText';
      return getComputedStyle(probe).color;
    });
    const enabled = await colors();
    expect(enabled, at).not.toContain(grey);
    await set(page, 'column', 'enabled', false);
    expect(await colors(), at).toEqual([grey, grey, grey]);
    await set(page, 'column', 'enabled', true);
    expect(await colors(), at).toEqual(enabled);
  }
});

test('a Dialog gives its first focus to the option that tab goes to', async ({ page }) => {
  await start(page);
  await mount(page, ['Window', {}, ['Column', {}]]);
  await page.evaluate(async () => {
    ids.dialog = build(app, ['Dialog', {}, ['Column', {},
      ['RadioGroup', { name: 'empty' }],
      ['RadioGroup', { name: 'asked', options: ['Yes', 'No'], value: 'No' }],
      ['Button', { name: 'fine', text: 'Fine', primary: true }],
    ]]);
    app.open(ids.dialog, ids.window);
    await turns();
  });
  await expect(page.getByRole('radio', { name: 'No' })).toBeFocused();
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
