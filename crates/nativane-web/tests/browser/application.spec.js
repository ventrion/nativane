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
    ['Grid', named('grid')],
    ['Label', { ...named('label'), text: 'text' }],
    ['Button', { ...named('button'), text: 'text' }],
    ['TextInput', named('input')],
    ['Checkbox', { ...named('checkbox'), text: 'text' }],
    ['NativeHost', { ...named('host'), width: 10, height: 10 }],
    ['TextInput', { placeholder: 'Search' }],
    ['Checkbox', { text: 'Plain' }],
  ]]);
  for (const [role, name] of [
    ['region', 'window'], ['group', 'column'], ['group', 'row'], ['group', 'grid'], ['group', 'label'],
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
  await expect(page.locator('.nv-label')).not.toHaveAttribute('role');
  await expect(page.locator('.nv-label')).not.toHaveAttribute('aria-describedby');
});

test('a heading has the look and the role of one, also when its style changes', async ({ page }) => {
  // The rules of the page for its own headings do not count.
  await load(page, { style: 'h1, h2, label { color: red; font-size: 99px }' });
  await mount(page, ['Window', {}, ['Column', {},
    ['Label', { name: 'plain', text: 'Sound' }],
    ['Label', { name: 'heading', text: 'Volume', style: 'heading' }],
    ['Label', { name: 'title', text: 'Settings', style: 'title', accessible_label: 'All settings' }],
  ]]);
  const heading = (level, name) => page.getByRole('heading', { level, name, exact: true });
  const font = (element) => element.evaluate((e) => {
    const style = getComputedStyle(e);
    return [parseFloat(style.fontSize), style.fontWeight];
  });
  // The lines grow with the letters.
  const height = async (element) => (await element.boundingBox()).height;
  const plain = page.getByText('Sound');
  await expect(page.getByRole('heading')).toHaveCount(2);
  const [size, weight] = await font(plain);
  expect(weight).toBe('400');
  expect(await font(heading(2, 'Volume'))).toEqual([size * 1.5, '700']);
  expect(await font(heading(1, 'All settings'))).toEqual([size * 2, '700']);
  expect(await height(heading(2, 'Volume'))).toBeGreaterThanOrEqual(size * 1.5);
  expect(await height(heading(1, 'All settings'))).toBeGreaterThanOrEqual(size * 2);

  await set(page, 'plain', 'style', 'title');
  await set(page, 'heading', 'style', 'body');
  await set(page, 'title', 'style', 'heading');
  await expect(heading(1, 'Sound')).toHaveCount(1);
  expect(await font(heading(1, 'Sound'))).toEqual([size * 2, '700']);
  await expect(heading(2, 'All settings')).toHaveCount(1);
  await expect(page.getByRole('heading')).toHaveCount(2);
  expect(await font(page.getByText('Volume'))).toEqual([size, '400']);
  await expect(page.getByText('Volume')).not.toHaveAttribute('role');
  await expect(page.getByText('Volume')).not.toHaveAttribute('aria-level');
});

test('a Label names the control beside it, and a click on it goes there', async ({ page }) => {
  await load(page);
  const kinds = {
    TextInput: 'textbox', TextArea: 'textbox', Select: 'combobox', Slider: 'slider',
    Checkbox: 'checkbox', Toggle: 'switch', Button: 'button', ProgressBar: 'progressbar',
    RadioGroup: 'radiogroup', Table: 'grid', List: 'list', Tabs: 'tablist', Row: 'group',
    NativeHost: 'group', Image: 'img',
  };
  const texts = { Checkbox: { text: 'own' }, Toggle: { text: 'own' }, Button: { text: 'own' } };
  await mount(page, ['Window', {}, ['Column', { name: 'Column' }, ...Object.keys(kinds).flatMap((kind) => [
    ['Label', { name: `of${kind}`, text: `The ${kind}` }],
    [kind, { name: kind, ...texts[kind] }],
  ])]]);
  const named = (kind, name) => page.getByRole(kinds[kind], { name, exact: true });
  for (const kind of Object.keys(kinds)) {
    await set(page, `of${kind}`, 'names', `@${kind}`);
    await expect(named(kind, `The ${kind}`), kind).toHaveCount(1);
    await set(page, `of${kind}`, 'text', `That ${kind}`);
    await expect(named(kind, `That ${kind}`), kind).toHaveCount(1);
  }
  const of = (kind) => page.getByText(`That ${kind}`, { exact: true });
  await call(page, 'on', '@Button', 'click');
  await call(page, 'on', '@Checkbox', 'change');
  for (const kind of ['TextInput', 'TextArea', 'Select', 'Slider']) {
    await of(kind).click();
    await expect(named(kind, `That ${kind}`), kind).toBeFocused();
  }
  // A click on it is one on the box, and presses no button.
  await of('Checkbox').click();
  await expect(named('Checkbox', 'That Checkbox')).toBeChecked();
  await of('Button').click();
  expect(await log(page)).toEqual(['change Checkbox true']);

  // The name of the application wins, and comes back when that goes.
  await set(page, 'TextInput', 'accessible_label', 'Mine');
  await expect(named('TextInput', 'Mine')).toHaveCount(1);
  await set(page, 'TextInput', 'accessible_label', '');
  await expect(named('TextInput', 'That TextInput')).toHaveCount(1);
  // Hidden or out of the page, the Label still gives the name.
  await set(page, 'ofTextInput', 'visible', false);
  await expect(named('TextInput', 'That TextInput')).toHaveCount(1);
  await call(page, 'detach', '@ofTextInput');
  await set(page, 'ofTextInput', 'text', 'Away');
  await expect(named('TextInput', 'Away')).toHaveCount(1);
  // One goes, and another takes its place.
  await set(page, 'ofSlider', 'names', '@Column');
  await call(page, 'destroy', '@ofSelect');
  await expect(named('Select', 'That Select')).toHaveCount(0);
  await expect(named('Select', '')).toHaveCount(1);
  await set(page, 'ofTextArea', 'names', '@Select');
  await expect(named('Select', 'That TextArea')).toHaveCount(1);
  await expect(named('TextArea', 'That TextArea')).toHaveCount(0);
  await of('TextArea').click();
  await expect(named('Select', 'That TextArea')).toBeFocused();
});

test('a click on a Label goes to a control with a name of its own too', async ({ page }) => {
  await load(page);
  const roles = { TextInput: 'textbox', Checkbox: 'checkbox' };
  // The name of the application comes after the Label, or was there before.
  for (const [kind, isFirst] of [
    ['TextInput', false], ['TextInput', true], ['Checkbox', false], ['Checkbox', true],
  ]) {
    const own = isFirst ? { accessible_label: 'Mine' } : {};
    await mount(page, ['Window', {}, ['Column', {},
      ['Label', { name: 'label', text: 'City' }],
      [kind, { name: 'control', ...own }],
      ['Button', { name: 'other', text: 'Other' }],
    ]]);
    const label = page.getByText('City', { exact: true });
    const named = (name) => page.getByRole(roles[kind], { name, exact: true });
    let isChecked = false;
    const clickGoes = async (name) => {
      await page.getByRole('button').click();
      await label.click();
      isChecked = !isChecked;
      if (kind === 'TextInput') await expect(named(name), kind).toBeFocused();
      else await expect(named(name), kind).toBeChecked({ checked: isChecked });
    };
    await set(page, 'label', 'names', '@control');
    if (!isFirst) {
      await clickGoes('City');
      await set(page, 'control', 'accessible_label', 'Mine');
    }
    await clickGoes('Mine');
    await expect(named('Mine')).not.toHaveAttribute('aria-labelledby');
    await set(page, 'control', 'accessible_label', '');
    await clickGoes('City');
    await set(page, 'control', 'accessible_label', 'Mine');
    await clickGoes('Mine');
    // It names something else, and the click no longer goes here.
    await set(page, 'label', 'names', '@other');
    await expect(label).not.toHaveAttribute('for');
    await set(page, 'label', 'names', '@control');
    await clickGoes('Mine');
    await call(page, 'destroy', '@label');
    await expect(named('Mine')).toHaveCount(1);
    await set(page, 'control', 'accessible_label', '');
    await expect(named('')).toHaveCount(1);
    await call(page, 'unmount');
  }
});

test('a Label without a text leaves a control the name that it has', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {}, ...['Button', 'Checkbox'].flatMap((kind) => [
    ['Label', { name: `of${kind}` }],
    [kind, { name: kind, text: 'own' }],
  ])]]);
  for (const kind of ['Button', 'Checkbox']) {
    const named = (name) => page.getByRole(kind.toLowerCase(), { name, exact: true });
    await set(page, `of${kind}`, 'names', `@${kind}`);
    await expect(named('own'), kind).toHaveCount(1);
    await expect(named('own'), kind).not.toHaveAttribute('aria-labelledby');
    await set(page, `of${kind}`, 'text', 'City');
    await expect(named('City'), kind).toHaveCount(1);
    await set(page, `of${kind}`, 'text', '');
    await expect(named('own'), kind).not.toHaveAttribute('aria-labelledby');
  }
});

test('destroyed nodes and unmounted applications leave no listener', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['Row', { name: 'row' }, ['Button'], ['TextInput'], ['Checkbox']],
    ['Button'],
  ]]);
  const listeners = () => page.evaluate(() => listenersOfNativane());
  // click and keydown; input, keydown, blur and two of a composition; change;
  // the two of the other button.
  expect(await listeners()).toBe(10);
  await call(page, 'detach', '@row');
  expect(await listeners()).toBe(10);
  await call(page, 'destroy', '@row');
  expect(await listeners()).toBe(2);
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
    const label = root.querySelector('.nv-label');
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

// A page has no clock that ends the turn before.
test('no number of batches of posted callbacks is too much for a turn', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { name: 'column', visible: false }]]);
  await call(page, 'post_batches', '@column');
  expect(await page.evaluate(() => app.posted())).toBe(150);
  expect(await log(page)).toEqual([]);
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
