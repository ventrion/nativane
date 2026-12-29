// Tabs: which page the browser shows, where the keys and the focus go, and what assistive
// technology is told, which the conformance suite cannot read.
const { test, expect, load, mount, call, set, log, observe, expectFrame } = require('./helpers');

const pageOf = (name, i, ...more) => ['Tab', { name: `tab${i}`, text: name },
  ['Column', { name: `page${i}` }, ['TextInput', { name: `input${i}`, accessible_label: `Input ${name}` }], ...more]];

const form = (names, properties = {}) => ['Window', {}, ['Column', { name: 'column' },
  ['Button', { name: 'above', text: 'Above' }],
  ['Tabs', { name: 'tabs', accessible_label: 'Settings', ...properties }, ...names.map((name, i) => pageOf(name, i))],
  ['Button', { name: 'below', text: 'Below' }],
  ['Button', { name: 'ok', text: 'OK', primary: true }],
]];

async function start(page, names = ['One', 'Two', 'Three'], properties = {}) {
  await load(page);
  await mount(page, form(names, properties));
  await call(page, 'on', '@tabs', 'change');
  await call(page, 'on', '@ok', 'click');
}

const list = (page) => page.getByRole('tablist', { name: 'Settings' });
const tab = (page, name) => list(page).getByRole('tab', { name, exact: true });
const button = (page, name) => page.getByRole('button', { name, exact: true });
const input = (page, name) => page.getByRole('textbox', { name: `Input ${name}`, exact: true });

/** The one page that can be seen, and whose tab says that it is chosen. */
async function shown(page) {
  const panels = page.getByRole('tabpanel');
  const chosen = page.getByRole('tab', { selected: true });
  if (await panels.count() === 0) return null;
  await expect(panels).toHaveCount(1);
  await expect(chosen).toHaveCount(1);
  const name = await chosen.textContent();
  await expect(page.getByRole('tabpanel', { name, exact: true })).toBeVisible();
  return name;
}

test('the page that the value names is shown, and all lie in the same place', async ({ page }) => {
  await start(page);
  await set(page, 'page2', 'width', 300);
  await set(page, 'page2', 'height', 150);
  const { frame } = await observe(page, 'tabs');
  const row = await list(page).evaluate((row) => row.getBoundingClientRect().height);
  expect(frame.slice(2)).toEqual([302, 152 + row]);
  for (const [i, [value, name]] of [['', 'One'], ['Two', 'Two'], ['Three', 'Three'], ['Four', 'One']].entries()) {
    await set(page, 'tabs', 'value', value);
    expect(await shown(page), value).toBe(name);
    expect((await observe(page, 'tabs')).frame).toEqual(frame);
    const place = ['tab0', 'tab1', 'tab2', 'tab0'][i];
    expectFrame(await observe(page, place), [1, row + 1, 300, 150]);
    expect(await observe(page, place === 'tab1' ? 'input0' : 'input1')).toBeNull();
  }
  expect(await log(page)).toEqual([]);
});

test('a click chooses a page once and gives the tabs the focus', async ({ page }) => {
  await start(page);
  await set(page, 'tab2', 'enabled', false);
  for (const before of [button(page, 'Above'), input(page, 'One')]) {
    await set(page, 'tabs', 'value', 'One');
    await before.focus();
    await tab(page, 'Two').click();
    expect(await log(page)).toEqual(['change tabs Two']);
    expect(await shown(page)).toBe('Two');
    await expect(tab(page, 'Two')).toBeFocused();
    expect((await observe(page, 'tabs')).focused).toBe(true);
    expect((await observe(page, 'tab1')).focused).toBe(false);
  }
  await tab(page, 'Two').click();
  await input(page, 'Two').focus();
  await tab(page, 'Three').click({ force: true });
  await expect(input(page, 'Two')).toBeFocused();
  await expect(tab(page, 'Three')).toBeDisabled();
  await tab(page, 'One').hover();
  await page.mouse.wheel(0, 100);
  expect(await log(page)).toEqual([]);
  expect(await shown(page)).toBe('Two');
  await set(page, 'tabs', 'enabled', false);
  await tab(page, 'One').click({ force: true });
  expect(await log(page)).toEqual([]);
  await set(page, 'tabs', 'enabled', true);
  await tab(page, 'One').click();
  expect(await log(page)).toEqual(['change tabs One']);
});

test('the keys pass over pages that are disabled or hidden, and tab goes into the page', async ({ page }) => {
  await start(page, ['A', 'B', 'C', 'D', 'E']);
  await set(page, 'tab0', 'enabled', false);
  await set(page, 'tab2', 'visible', false);
  await set(page, 'tab4', 'enabled', false);
  // The application may show one that is disabled, and the keys lead away.
  expect(await shown(page)).toBe('A');
  await button(page, 'Above').focus();
  await page.keyboard.press('Tab');
  await expect(tab(page, 'A')).toBeFocused();
  for (const [key, name] of [['ArrowRight', 'B'], ['ArrowRight', 'D'], ['ArrowRight', 'B'], ['ArrowLeft', 'D'],
    ['Home', 'B'], ['End', 'D']]) {
    await page.keyboard.press(key);
    await expect(tab(page, name), key).toBeFocused();
    expect(await log(page), key).toEqual([`change tabs ${name}`]);
    expect(await shown(page), key).toBe(name);
  }
  // Neither does anything to the tab, and Enter is for the primary button.
  await page.keyboard.press(' ');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Control+ArrowLeft');
  expect(await log(page)).toEqual([]);
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['click ok']);
  for (const next of [input(page, 'D'), button(page, 'Below')]) {
    await page.keyboard.press('Tab');
    await expect(next).toBeFocused();
  }
  for (const next of [input(page, 'D'), tab(page, 'D'), button(page, 'Above')]) {
    await page.keyboard.press('Shift+Tab');
    await expect(next).toBeFocused();
  }
});

test('the focus of a page goes to the tabs only when another one is shown', async ({ page }) => {
  await start(page);
  await input(page, 'One').focus();
  await set(page, 'tabs', 'value', 'Two');
  await expect(tab(page, 'Two')).toBeFocused();
  // A page that moves and stays shown keeps it.
  await input(page, 'Two').focus();
  await call(page, 'insert', '@tabs', '@tab1', 0);
  await expect(input(page, 'Two')).toBeFocused();
  expect(await shown(page)).toBe('Two');
  // Now the first one is shown, and the move shows another.
  await set(page, 'tabs', 'value', '');
  await expect(input(page, 'Two')).toBeFocused();
  await call(page, 'insert', '@tabs', '@tab1', 2);
  expect(await shown(page)).toBe('One');
  await expect(tab(page, 'One')).toBeFocused();
  // Nobody inherits it from what the application takes away.
  const nobody = () => page.evaluate(() => new Promise((resolve) => {
    requestAnimationFrame(() => setTimeout(() => resolve(document.activeElement === document.body)));
  }));
  await input(page, 'One').focus();
  await set(page, 'tab0', 'enabled', false);
  expect(await nobody()).toBe(true);
  await set(page, 'tab0', 'enabled', true);
  await input(page, 'One').focus();
  await set(page, 'tab0', 'visible', false);
  expect(await nobody()).toBe(true);
  expect(await shown(page)).toBe('Three');
  await input(page, 'Three').focus();
  await call(page, 'destroy', '@tab2');
  expect(await nobody()).toBe(true);
  await set(page, 'tab1', 'visible', false);
  expect(await shown(page)).toBeNull();
  expect(await call(page, 'perform', '@tabs', 'focus')).toContain('no page');
  expect(await log(page)).toEqual([]);
});

test('the focus in the row of tabs stays there, at the tab of the page that is shown', async ({ page }) => {
  await start(page, ['One', 'Two', 'Three', 'Two']);
  const hasFocus = async (name) => {
    await expect(tab(page, name).first()).toBeFocused();
    await expect(tab(page, name).first()).toHaveAttribute('aria-selected', 'true');
    expect((await observe(page, 'tabs')).focused).toBe(true);
  };
  await tab(page, 'One').focus();
  await set(page, 'tabs', 'value', 'Two');
  await hasFocus('Two');
  // Neither key goes back to where the focus was.
  await page.keyboard.press(' ');
  expect(await log(page)).toEqual([]);
  await page.keyboard.press('Tab');
  await expect(input(page, 'Two').first()).toBeFocused();
  // The second one of a name is never shown.
  await tab(page, 'Two').nth(1).click();
  await hasFocus('Two');
  await call(page, 'destroy', '@tab3');
  await log(page);
  // The one that is shown first moves, is hidden and goes.
  await set(page, 'tabs', 'value', '');
  await hasFocus('One');
  await call(page, 'insert', '@tabs', '@tab0', 2);
  await hasFocus('Two');
  await set(page, 'tab1', 'visible', false);
  await hasFocus('Three');
  await call(page, 'destroy', '@tab2');
  await hasFocus('One');
  // Also at the tab of a page that is disabled, which moves and is still shown.
  await set(page, 'tab1', 'visible', true);
  await set(page, 'tabs', 'value', 'One');
  await set(page, 'tab0', 'enabled', false);
  await hasFocus('One');
  await call(page, 'insert', '@tabs', '@tab0', 0);
  await hasFocus('One');
  expect(await log(page)).toEqual([]);
  // Not if they cannot take it, and it does not come back.
  await call(page, 'destroy', '@tab0');
  await hasFocus('Two');
  await set(page, 'tab1', 'visible', false);
  await expect.poll(async () => (await observe(page, 'tabs')).focused).toBe(false);
  await set(page, 'tab1', 'visible', true);
  expect((await observe(page, 'tabs')).focused).toBe(false);
  await tab(page, 'Two').focus();
  await set(page, 'tabs', 'enabled', false);
  await expect.poll(async () => (await observe(page, 'tabs')).focused).toBe(false);
});

test('a row that is too narrow scrolls, and shows the tab of its page', async ({ page }) => {
  await start(page, ['Appearance', 'Notifications', 'Accounts', 'Privacy'], { width: 150 });
  const isInView = (name) => tab(page, name).evaluate((tab) => {
    const [own, row] = [tab, tab.parentElement].map((element) => element.getBoundingClientRect());
    return own.left >= row.left - 1 && own.right <= row.right + 1;
  });
  expect((await observe(page, 'tabs')).frame[2]).toBe(150);
  expect(await isInView('Privacy')).toBe(false);
  await tab(page, 'Appearance').hover();
  await page.mouse.wheel(0, 1000);
  await expect.poll(() => isInView('Privacy')).toBe(true);
  expect(await log(page)).toEqual([]);
  await set(page, 'tabs', 'value', 'Accounts');
  expect(await isInView('Accounts')).toBe(true);
  await set(page, 'tabs', 'value', 'Appearance');
  expect(await isInView('Appearance')).toBe(true);
  // And when its place or its text is another.
  await call(page, 'insert', '@tabs', '@tab0', 3);
  expect(await shown(page)).toBe('Appearance');
  expect(await isInView('Appearance')).toBe(true);
  await set(page, 'tab1', 'text', 'Notifications and much more');
  expect(await isInView('Appearance')).toBe(true);
  await set(page, 'tab1', 'visible', false);
  await set(page, 'tab1', 'visible', true);
  expect(await isInView('Appearance')).toBe(true);
  await call(page, 'insert', '@tabs', '@tab0', 0);
  expect(await isInView('Appearance')).toBe(true);
  await set(page, 'tab1', 'text', 'Notifications');
  // Also when it gets narrower.
  await set(page, 'tabs', 'width', 600);
  await set(page, 'tabs', 'value', 'Privacy');
  // A browser tells of a size only when it has shown it.
  await page.evaluate(() => new Promise((resolve) => { requestAnimationFrame(() => setTimeout(resolve)); }));
  await set(page, 'tabs', 'width', 150);
  await expect.poll(() => isInView('Privacy')).toBe(true);
  // By nature all tabs have room, and no more.
  await set(page, 'tabs', 'width', 'auto');
  const last = await tab(page, 'Privacy').evaluate((tab) => tab.getBoundingClientRect().right);
  const row = await list(page).evaluate((row) => row.getBoundingClientRect().right);
  expect(Math.abs(last - row)).toBeLessThan(1);
});

test('shift and tab bring the row of tabs into view, also of tabs that cover it', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['ScrollView', { name: 'view', height: 100 },
    ['Tabs', { name: 'tabs', accessible_label: 'Settings', height: 400 }, pageOf('One', 0)]]]);
  await input(page, 'One').focus();
  const scroll = (to) => page.evaluate((to) => {
    const scroller = document.querySelector('nativane-app').shadowRoot.querySelector('.nv-scroller');
    if (to !== null) scroller.scrollTop = to;
    return scroller.scrollTop;
  }, to ?? null);
  await scroll(150);
  await page.keyboard.press('Shift+Tab');
  await expect(tab(page, 'One')).toBeFocused();
  await expect(tab(page, 'One')).toBeInViewport({ ratio: 1 });
  expect(await scroll()).toBeLessThan(40);
});

test('nothing sticks out of tabs that are too small, nor of a page', async ({ page }) => {
  await start(page);
  await set(page, 'tabs', 'width', 40);
  await set(page, 'tabs', 'height', 20);
  const { frame, content } = await observe(page, 'tabs');
  expect(frame.slice(2)).toEqual([40, 20]);
  expect(content).toEqual([40, 20]);
  const isOf = (x, y) => page.evaluate(([x, y]) => {
    const { shadowRoot } = document.querySelector('nativane-app');
    return shadowRoot.elementFromPoint(x, y)?.closest('.nv-tabs') !== null;
  }, [x, y]);
  expect(await isOf(frame[0] + 10, frame[1] + 10)).toBe(true);
  expect(await isOf(frame[0] + 50, frame[1] + 10)).toBe(false);
  expect(await isOf(frame[0] + 10, frame[1] + 24)).toBe(false);
});

test('screen readers hear a list of tabs with their names, and the page with that of its tab', async ({ page }) => {
  await start(page);
  await set(page, 'tab1', 'accessible_label', 'The second one');
  await set(page, 'tab1', 'accessible_description', 'Rarely');
  await set(page, 'tab2', 'visible', false);
  await set(page, 'tabs', 'value', 'Two');
  await expect(tab(page, 'The second one')).toHaveAccessibleDescription('Rarely');
  await expect(page.getByRole('tabpanel', { name: 'The second one', exact: true })).toBeVisible();
  await expect(list(page).getByRole('tab')).toHaveCount(2);
  // The browser counts them itself.
  const cdp = await page.context().newCDPSession(page);
  const { nodes } = await cdp.send('Accessibility.getFullAXTree');
  const tabs = nodes.filter((node) => node.role?.value === 'tab' && !node.ignored);
  expect(tabs.map((node) => node.name.value)).toEqual(['One', 'The second one']);
  const hidden = nodes.filter((node) => node.role?.value === 'textbox' && !node.ignored);
  expect(hidden.map((node) => node.name.value)).toEqual(['Input Two']);
});

test('what is scrolled on a page stays while it is not shown', async ({ page }) => {
  await load(page);
  const long = (name) => ['ScrollView', { name, height: 60 }, ['Column', { height: 400 }]];
  await mount(page, ['Window', {}, ['Column', { name: 'column' }, ['Tabs', { name: 'tabs' },
    ['Tab', { text: 'One' }, long('view')], ['Tab', { text: 'Two' }, ['Label', { text: 'x' }]]]]]);
  const position = (to) => page.evaluate((to) => {
    const scroller = document.querySelector('nativane-app').shadowRoot.querySelector('.nv-scroller');
    if (to !== null) scroller.scrollTop = to;
    return scroller.scrollTop;
  }, to ?? null);
  await position(100);
  await set(page, 'tabs', 'value', 'Two');
  // Hidden as a whole in between, which has the browser forget it.
  await set(page, 'column', 'visible', false);
  await set(page, 'column', 'visible', true);
  await set(page, 'tabs', 'value', 'One');
  expect(await position()).toBe(100);
});

test('a page in a page of tabs has its own keys, and goes with the outer one', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Tabs', { name: 'outer', accessible_label: 'Outer' },
    ['Tab', { text: 'A' }, ['Column', {}, ['Tabs', { name: 'inner', accessible_label: 'Settings' }, pageOf('One', 0), pageOf('Two', 1)]]],
    ['Tab', { text: 'B' }, ['Label', { text: 'b' }]]]]);
  await call(page, 'on', '@inner', 'change');
  await call(page, 'on', '@outer', 'change');
  await tab(page, 'One').focus();
  await page.keyboard.press('ArrowRight');
  expect(await log(page)).toEqual(['change inner Two']);
  await input(page, 'Two').focus();
  await set(page, 'outer', 'value', 'B');
  await expect(page.getByRole('tab', { name: 'B', exact: true })).toBeFocused();
  await expect(page.getByRole('tabpanel')).toHaveCount(1);
  await set(page, 'outer', 'value', 'A');
  await expect(input(page, 'Two')).toBeVisible();
});

test('a dialog gives its first focus to the tabs in it, and not to a page that is hidden', async ({ page }) => {
  await start(page);
  await page.evaluate(async () => {
    ids.dialog = build(app, ['Dialog', { title: 'Dialog' }]);
    app.append(ids.dialog, ids.tabs);
    app.set(ids.tabs, 'value', 'Two');
    app.open(ids.dialog, ids.window);
    await turns();
  });
  await expect(tab(page, 'Two')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  expect(await log(page)).toEqual(['change tabs Three']);
});

test('an element in a native host waits on a page that is not shown, whatever its style says', async ({ page }) => {
  await start(page);
  await page.evaluate(async () => {
    ids.host = app.create('NativeHost');
    app.append(ids.page1, ids.host);
    const element = document.createElement('button');
    element.textContent = 'Foreign';
    element.style.cssText = 'visibility:visible;width:200px;height:90px';
    app.attach(ids.host, element);
    await turns();
  });
  // It counts for the size all the same.
  expect((await observe(page, 'tabs')).frame[3]).toBeGreaterThan(120);
  const foreign = page.locator('button', { hasText: 'Foreign' });
  const isReached = () => foreign.evaluate((foreign) => {
    foreign.focus();
    const { left, top } = foreign.getBoundingClientRect();
    return [document.activeElement === foreign, document.elementFromPoint(left + 5, top + 5) === foreign];
  });
  expect(await isReached()).toEqual([false, false]);
  await set(page, 'tabs', 'value', 'Two');
  expect(await isReached()).toEqual([true, true]);
  // The focus of the foreign element is that of the tabs, too.
  await set(page, 'tabs', 'value', 'One');
  await expect(tab(page, 'One')).toBeFocused();
});

test('a composition ends when its page goes', async ({ page }) => {
  await start(page);
  await input(page, 'One').focus();
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Input.imeSetComposition', { text: 'né', selectionStart: 2, selectionEnd: 2 });
  await set(page, 'tabs', 'value', 'Two');
  await set(page, 'tabs', 'value', 'One');
  await input(page, 'One').focus();
  expect(await call(page, 'perform', '@input0', 'submit')).toBe('ok');
});
