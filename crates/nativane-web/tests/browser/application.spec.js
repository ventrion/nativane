const { test, expect, load, mount, call, set, log } = require('./helpers');

const markup = '<img src=x onerror="window.injected = true">';

test('text is never inserted as HTML', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', { title: markup, accessible_description: markup }, ['Column',
    { accessible_label: markup, accessible_description: markup },
    ['Label', { text: markup, accessible_label: markup }],
    ['Button', { text: markup, accessible_description: markup }],
    ['TextInput', { value: markup, placeholder: markup, id: markup }],
    ['Checkbox', { text: markup }],
  ]]);
  await expect(page.getByRole('button', { name: markup })).toHaveText(markup);
  await expect(page.locator('input[type=text]')).toHaveValue(markup);
  await expect(page.getByRole('checkbox', { name: markup })).toBeVisible();
  expect(await page.title()).toBe(markup);
  expect(await page.evaluate(() => [
    window.injected,
    document.querySelector('nativane-app').shadowRoot.querySelectorAll('img').length,
  ])).toEqual([undefined, 0]);
});

test('every kind has its accessible name and description', async ({ page }) => {
  await load(page);
  const named = (name) => ({
    name, accessible_label: `${name} label`, accessible_description: `${name} description`,
  });
  await mount(page, ['Window', { ...named('window'), title: 'Title' }, ['Column', named('column'),
    ['Row', named('row')],
    ['Label', { ...named('label'), text: 'text' }],
    ['Button', { ...named('button'), text: 'text' }],
    ['TextInput', named('input')],
    ['Checkbox', { ...named('checkbox'), text: 'text' }],
    ['NativeHost', { ...named('host'), width: 10, height: 10 }],
    ['TextInput', { placeholder: 'Search' }],
    ['Checkbox', { text: 'Plain' }],
  ]]);
  for (const [role, name] of [
    ['region', 'window'], ['group', 'column'], ['group', 'row'], ['group', 'label'],
    ['button', 'button'], ['textbox', 'input'], ['checkbox', 'checkbox'], ['group', 'host'],
  ]) {
    const element = page.getByRole(role, { name: `${name} label`, exact: true });
    await expect(element).toHaveCount(1);
    await expect(element).toHaveAccessibleDescription(`${name} description`);
  }
  await expect(page.getByRole('textbox', { name: 'Search' })).toHaveCount(1);
  await expect(page.getByRole('checkbox', { name: 'Plain' })).toHaveCount(1);

  await set(page, 'window', 'accessible_label', '');
  await expect(page.getByRole('region', { name: 'Title' })).toHaveCount(1);
  await set(page, 'label', 'accessible_label', '');
  await set(page, 'label', 'accessible_description', '');
  await expect(page.locator('.vy-label')).not.toHaveAttribute('role');
  await expect(page.locator('.vy-label')).not.toHaveAttribute('aria-describedby');
});

test('destroyed nodes and unmounted applications leave no listener', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['Row', { name: 'row' }, ['Button'], ['TextInput'], ['Checkbox']],
    ['Button'],
  ]]);
  const listeners = () => page.evaluate(() => listenersOfNativane());
  // click; input, keydown, blur and two of a composition; change; the other click.
  expect(await listeners()).toBe(8);
  await call(page, 'detach', '@row');
  expect(await listeners()).toBe(8);
  await call(page, 'destroy', '@row');
  expect(await listeners()).toBe(1);
  await call(page, 'unmount');
  expect(await listeners()).toBe(0);
  expect(await call(page, 'finished')).toBe(true);
  await call(page, 'unmount');
});

test('a handler may destroy its button, or unmount the application', async ({ page }) => {
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['Button', { name: 'once', text: 'Once' }],
    ['Button', { name: 'quit', text: 'Quit' }],
  ]]);
  await call(page, 'on', '@once', 'click', 'destroy');
  await call(page, 'on', '@quit', 'click', 'unmount');
  await page.getByRole('button', { name: 'Once' }).click();
  await expect(page.getByRole('button', { name: 'Once' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Quit' }).click();
  await expect(page.locator('nativane-app')).toHaveCount(0);
  expect(await page.evaluate(() => listenersOfNativane())).toBe(0);
  expect(errors).toEqual([]);
});

test('changes show after a turn, together and before the next paint', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Label', { name: 'label', text: 'before' }]]);
  const seen = await page.evaluate(async () => {
    const root = document.querySelector('nativane-app').shadowRoot;
    const label = root.querySelector('.vy-label');
    const texts = [];
    new MutationObserver(() => texts.push(label.textContent))
      .observe(label, { childList: true });
    app.set(ids.label, 'text', 'between');
    app.set(ids.label, 'text', 'after');
    const atOnce = label.textContent;
    // A microtask: nothing can have been painted in between.
    await new Promise((resolve) => queueMicrotask(resolve));
    return [atOnce, label.textContent, texts];
  });
  expect(seen).toEqual(['before', 'after', ['after']]);
});

test('a callback that posts itself leaves the page responsive', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column']]);
  const during = await page.evaluate(async () => {
    app.post_repeatedly();
    await new Promise((resolve) => setTimeout(resolve));
    return app.posted();
  });
  expect(during).toBeLessThan(200);
  await expect.poll(() => page.evaluate(() => app.posted())).toBe(200);
});

test('errors of a turn reach the console and the callback', async ({ page }) => {
  const messages = [];
  page.on('console', (message) => messages.push(`${message.type()} ${message.text()}`));
  await load(page);
  await mount(page, ['Window', {}, ['Column']]);
  await call(page, 'never_settle');
  expect(await log(page)).toEqual([expect.stringContaining('did not settle')]);
  expect(messages).toEqual([expect.stringMatching(/^error nativane: .*did not settle/)]);
});

test('several applications on one page do not disturb each other', async ({ page }) => {
  await load(page, { body: '<div id="a"></div><div id="b"></div>' });
  await page.evaluate(async () => {
    window.apps = ['#a', '#b'].map((selector) => {
      const app = new Fixture(document.querySelector(selector));
      window.ids = {};
      build(app, ['Window', { title: selector }, ['Button', { name: 'button', text: selector }]]);
      app.on(ids.button, 'click');
      return app;
    });
    await turns();
  });
  const logged = () => page.evaluate(async () => (await turns(), apps.map((app) => app.log().length)));
  await page.getByRole('button', { name: '#b' }).click();
  await page.getByRole('button', { name: '#a' }).click();
  await page.getByRole('button', { name: '#a' }).click();
  expect(await logged()).toEqual([2, 1]);
  await page.evaluate(() => apps[0].unmount());
  await expect(page.getByRole('button', { name: '#a' })).toHaveCount(0);
  await page.getByRole('button', { name: '#b' }).click();
  expect(await logged()).toEqual([0, 1]);
});

test('a second window is refused', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column']]);
  await expect(call(page, 'create', 'Window')).rejects.toThrow('multiple_windows');
});

test('the counter counts', async ({ page }, info) => {
  await page.goto('/');
  await page.evaluate(async () => (await import('/pkg/counter.js')).default());
  await page.getByRole('textbox', { name: 'Step' }).fill('5');
  await page.getByRole('button', { name: 'Add' }).click();
  await page.getByRole('button', { name: 'Add' }).click();
  await page.getByRole('button', { name: 'Subtract' }).click();
  await expect(page.getByText('Count: 5')).toBeVisible();
  await page.getByText('Lock the step').click();
  await expect(page.getByRole('textbox', { name: 'Step' })).toBeDisabled();
  await page.screenshot({ path: info.outputPath('counter.png'), clip: { x: 0, y: 0, width: 360, height: 160 } });
});
