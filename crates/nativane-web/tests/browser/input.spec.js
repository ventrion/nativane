const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const form = ['Window', {}, ['Column', { name: 'column', gap: 8 },
  ['TextInput', { name: 'input' }],
  ['Checkbox', { name: 'checkbox', text: 'Agree' }],
  ['Button', { name: 'button', text: 'Send' }],
  ['Row', { name: 'row' }, ['Button', { name: 'nested', text: 'Nested' }]],
]];

async function start(page, options = {}) {
  await load(page, options);
  await mount(page, form, options);
  await call(page, 'on', '@input', 'change');
  await call(page, 'on', '@input', 'submit');
  await call(page, 'on', '@checkbox', 'change');
  await call(page, 'on', '@button', 'click');
  await call(page, 'on', '@nested', 'click');
}

const text = (page) => page.locator('input[type=text]');
const box = (page) => page.locator('input[type=checkbox]');
const caret = (input) => input.evaluate((element) => [element.selectionStart, element.selectionEnd]);

test('the mouse and the keyboard reach the handlers', async ({ page }) => {
  await start(page);
  await page.getByRole('button', { name: 'Send' }).click();
  await text(page).click();
  await page.keyboard.type('ab');
  await page.keyboard.press('Enter');
  // A click on the text of a Checkbox belongs to its input.
  await page.getByText('Agree').click();
  await page.getByRole('button', { name: 'Nested' }).press('Space');
  expect(await log(page)).toEqual([
    'click button', 'change input a', 'change input ab', 'submit input',
    'change checkbox true', 'click nested',
  ]);
});

test('the tab order is that of the tree', async ({ page }) => {
  await start(page);
  await call(page, 'insert', '@column', '@button', 0);
  const focused = () => page.evaluate(() => {
    const element = document.querySelector('nativane-app').shadowRoot.activeElement;
    return element && (element.localName === 'button' ? element.textContent : element.type);
  });
  const order = [];
  for (let i = 0; i < 4; i += 1) {
    await page.keyboard.press('Tab');
    order.push(await focused());
  }
  expect(order).toEqual(['Send', 'text', 'checkbox', 'Nested']);
  expect((await observe(page, 'nested')).focused).toBe(true);
  expect((await observe(page, 'input')).focused).toBe(false);
});

test('disabled is inherited, also by a node that moves', async ({ page }) => {
  await start(page);
  const nested = page.getByRole('button', { name: 'Nested' });
  const send = page.getByRole('button', { name: 'Send' });
  await set(page, 'row', 'enabled', false);
  await expect(nested).toBeDisabled();
  await expect(send).toBeEnabled();
  await call(page, 'append', '@row', '@button');
  await expect(send).toBeDisabled();
  await call(page, 'append', '@column', '@nested');
  await expect(nested).toBeEnabled();
  await set(page, 'column', 'enabled', false);
  await expect(text(page)).toBeDisabled();
  await expect(box(page)).toBeDisabled();
  // Playwright would wait for them to be enabled; the user just clicks.
  await page.getByText('Agree').click({ force: true });
  await send.click({ force: true });
  await set(page, 'column', 'enabled', true);
  // Its own row still is.
  await expect(send).toBeDisabled();
  await set(page, 'row', 'enabled', true);
  await expect(send).toBeEnabled();
  await expect(box(page)).not.toBeChecked();
  expect(await log(page)).toEqual([]);
});

test('the caret stays when the application sets what the input holds', async ({ page }) => {
  await start(page);
  await call(page, 'on', '@input', 'change', 'write-back');
  await text(page).click();
  await page.keyboard.type('abc');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.type('X');
  await expect(text(page)).toHaveValue('abXc');
  expect(await caret(text(page))).toEqual([3, 3]);
  await set(page, 'input', 'value', 'abXc');
  expect(await caret(text(page))).toEqual([3, 3]);
  // Another value keeps the caret at its distance from the start, and a
  // selection collapses to it.
  await set(page, 'input', 'value', 'other');
  await expect(text(page)).toHaveValue('other');
  expect(await caret(text(page))).toEqual([3, 3]);
  await page.keyboard.press('Shift+ArrowLeft');
  await set(page, 'input', 'value', 'longer value');
  expect(await caret(text(page))).toEqual([2, 2]);
  await set(page, 'input', 'value', 'x');
  expect(await caret(text(page))).toEqual([1, 1]);
  expect((await log(page)).at(-1)).toBe('change input abXc');
});

// [what, handler, content, characters before the caret, keys, value, caret]
// with the caret as the browser counts it; `null` types at the end.
for (const [what, handler, content, before, keys, value, at] of [
  ['uppercasing at the end', 'uppercase', '', null, 'abc', 'ABC', 3],
  ['uppercasing in the middle', 'uppercase', 'AD', 1, 'bc', 'ABCD', 3],
  ['a filter at the end', 'digits', '', null, '1a2', '12', 2],
  ['a filter in the middle', 'digits', '12', 1, '3', '132', 2],
  ['a filter that drops what is typed', 'digits', '123', 1, 'a', '123', 2],
  ['a formatter at the end', 'thousands', '', null, '1234', '1,234', 5],
  ['a formatter in the middle', 'thousands', '234', 1, '1', '2,134', 2],
  ['uppercasing behind an emoji', 'uppercase', '\u{1F600}AC', 2, 'b', '\u{1F600}ABC', 4],
  // Two units that count as one character, and go.
  ['a filter that drops an emoji', 'digits', '123', 1, '\u{1F600}', '123', 2],
]) {
  test(`the caret follows its text through ${what}`, async ({ page }) => {
    await start(page);
    await call(page, 'on', '@input', 'change', handler);
    await set(page, 'input', 'value', content);
    await text(page).click();
    await page.keyboard.press(before === null ? 'End' : 'Home');
    for (let i = 0; i < (before ?? 0); i += 1) await page.keyboard.press('ArrowRight');
    for (const key of keys) {
      await page.keyboard.type(key);
      // Its turn has run before the next key.
      await page.evaluate(() => turns());
    }
    await expect(text(page)).toHaveValue(value);
    expect(await caret(text(page))).toEqual([at, at]);
  });
}

test('a rewritten value takes no focus, and keeps the caret of an input that moves', async ({ page }) => {
  await start(page);
  await set(page, 'input', 'value', 'abcd');
  await set(page, 'input', 'value', 'abcde');
  await expect(text(page)).not.toBeFocused();
  await text(page).click();
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowRight');
  // Both in one turn: the input is out of the document when it is written.
  await page.evaluate(async () => {
    app.insert(ids.column, ids.input, 2);
    app.set(ids.input, 'value', 'other');
    await turns();
  });
  await expect(text(page)).toBeFocused();
  expect(await caret(text(page))).toEqual([1, 1]);
});

test('a value the application changes on input replaces the content', async ({ page }) => {
  await start(page);
  await call(page, 'on', '@input', 'change', 'uppercase');
  await text(page).click();
  await page.keyboard.type('abc');
  await expect(text(page)).toHaveValue('ABC');
});

async function ime(page) {
  const session = await page.context().newCDPSession(page);
  return {
    compose: (content) => session.send('Input.imeSetComposition', {
      text: content, selectionStart: content.length, selectionEnd: content.length,
    }),
    commit: (content) => session.send('Input.insertText', { text: content }),
  };
}

test('a composition survives, and Enter does not submit during it', async ({ page }) => {
  await start(page);
  await call(page, 'on', '@input', 'change', 'write-back');
  await text(page).click();
  const input = await ime(page);
  await input.compose('に');
  await log(page);
  await input.compose('にほ');
  // Each step replaces the composed text, so the composition is still there.
  await expect(text(page)).toHaveValue('にほ');
  expect(await log(page)).toEqual(['change input にほ']);
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual([]);
  expect(await call(page, 'perform', '@input', 'submit')).toBe('an input method is composing in it');
  await input.commit('日本');
  await expect(text(page)).toHaveValue('日本');
  await log(page);
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['submit input']);
});

test('a value set during a composition wins, and Enter works again', async ({ page }) => {
  await start(page);
  await text(page).click();
  const input = await ime(page);
  await input.compose('に');
  await log(page);
  await set(page, 'input', 'value', 'reset');
  await expect(text(page)).toHaveValue('reset');
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['submit input']);
});

// The core removes line breaks from a TextInput; the browser does so from the
// value, but not from the placeholder.
test('a text input holds no line breaks', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['TextInput', { name: 'input', value: 'a\r\nb', placeholder: 'c\nd\r' }],
  ]]);
  await call(page, 'on', '@input', 'change');
  await expect(text(page)).toHaveValue('ab');
  expect(await text(page).getAttribute('placeholder')).toBe('cd');
  // The core holds what the control shows, so this is no change.
  expect(await call(page, 'perform', '@input', 'set_value', 'ab')).toBe('ok');
  expect(await log(page)).toEqual([]);
  expect(await call(page, 'perform', '@input', 'set_value', 'e\nf')).toBe('ok');
  await expect(text(page)).toHaveValue('ef');
  expect(await log(page)).toEqual(['change input ef']);
});

test('disabling an input ends its composition, also with no rendering in between', async ({ page }) => {
  await start(page);
  await text(page).click();
  await (await ime(page)).compose('に');
  await log(page);
  const after = await page.evaluate(async () => {
    const root = document.querySelector('nativane-app').shadowRoot;
    let ended = 0;
    root.querySelector('input[type=text]').addEventListener('compositionend', () => ended++);
    // A turn runs in a microtask, so the browser cannot render in between.
    const turn = () => new Promise((resolve) => queueMicrotask(resolve));
    app.set(ids.input, 'enabled', false);
    await turn();
    app.set(ids.input, 'enabled', true);
    await turn();
    return [ended, root.activeElement?.tagName ?? null];
  });
  expect(after).toEqual([1, null]);
  await text(page).click();
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['submit input']);
});

// The browser notices what is hidden or disabled when it next renders.
const rendered = (page) =>
  page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve))));

// Ways to end a composition without the browser saying so: the input leaves the
// document, is hidden or disabled, or gets another value.
for (const [what, interrupt] of [
  ['the input is moved to another place', (page) => call(page, 'insert', '@column', '@input', 2)],
  ['the input is detached and appended again', async (page) => {
    await call(page, 'detach', '@input');
    await call(page, 'append', '@column', '@input');
  }],
  ['a container of the input is moved', (page) => call(page, 'insert', '@column', '@inner', 2)],
  ['the input is hidden for a while', async (page) => {
    await set(page, 'inner', 'visible', false);
    await rendered(page);
    await set(page, 'inner', 'visible', true);
  }],
  ['the input is disabled for a while', async (page) => {
    await set(page, 'inner', 'enabled', false);
    await rendered(page);
    await set(page, 'inner', 'enabled', true);
  }],
  ['the page moves the element of the application', (page) => page.evaluate(() => {
    document.body.append(document.querySelector('nativane-app'));
  })],
  ['the page hides the application for a while', async (page) => {
    const display = (value) => page.evaluate((value) => {
      document.body.style.display = value;
    }, value);
    await display('none');
    await rendered(page);
    await display('');
  }],
  ['perform sets a value', async (page) => {
    expect(await call(page, 'perform', '@input', 'set_value', 'set')).toBe('ok');
  }],
]) {
  test(`Enter submits after ${what} during a composition`, async ({ page }) => {
    await load(page);
    const nested = what.startsWith('a container') || what.includes('for a while');
    const input = ['TextInput', { name: 'input' }];
    await mount(page, ['Window', {}, ['Column', { name: 'column' },
      nested ? ['Column', { name: 'inner' }, input] : input,
      ['Button'],
      ['Button'],
    ]]);
    await call(page, 'on', '@input', 'submit');
    await text(page).click();
    await (await ime(page)).compose('に');
    await interrupt(page);
    await text(page).click();
    await page.keyboard.type('z');
    await page.keyboard.press('Enter');
    expect(await log(page)).toEqual(['submit input']);
    expect(await call(page, 'perform', '@input', 'submit')).toBe('ok');
  });
}

test('perform acts through the element, once', async ({ page }) => {
  await start(page);
  expect(await call(page, 'perform', '@button', 'click')).toBe('ok');
  expect(await call(page, 'perform', '@checkbox', 'toggle')).toBe('ok');
  expect(await call(page, 'perform', '@checkbox', 'click')).toBe('ok');
  expect(await call(page, 'perform', '@input', 'set_value', 'typed')).toBe('ok');
  expect(await call(page, 'perform', '@input', 'submit')).toBe('ok');
  expect(await log(page)).toEqual([
    'click button', 'change checkbox true', 'change checkbox false', 'change input typed', 'submit input',
  ]);
  await expect(text(page)).toHaveValue('typed');
  await expect(box(page)).not.toBeChecked();
  expect(await call(page, 'perform', '@input', 'focus')).toBe('ok');
  expect((await observe(page, 'input')).focused).toBe(true);
  expect(await call(page, 'perform', '@column', 'click')).toContain('support');
  await set(page, 'button', 'enabled', false);
  expect(await call(page, 'perform', '@button', 'click')).toContain('disabled');
});

test('closing the window ends the application', async ({ page }) => {
  await start(page);
  await call(page, 'on', '@window', 'closed');
  expect(await call(page, 'perform', '@window', 'close')).toBe('ok');
  expect(await log(page)).toEqual(['closed window']);
  await expect(page.locator('nativane-app')).toHaveCount(0);
  expect(await page.evaluate(() => listenersOfNativane())).toBe(0);
});

test('setting a value from the application emits nothing', async ({ page }) => {
  await start(page);
  await set(page, 'input', 'value', 'set');
  await set(page, 'checkbox', 'checked', true);
  await expect(box(page)).toBeChecked();
  await expect(text(page)).toHaveValue('set');
  expect(await log(page)).toEqual([]);
});

test('input that arrives while the backend works is held, not lost', async ({ page }) => {
  await start(page);
  // Removing the focused button makes a listener of the page run during apply,
  // and what it does reaches our listeners there.
  await page.getByRole('button', { name: 'Send' }).focus();
  await page.evaluate(() => {
    const root = document.querySelector('nativane-app').shadowRoot;
    root.addEventListener('focusout', () => {
      root.querySelector('.nv-row button').click();
      root.querySelector('input[type=checkbox]').click();
    }, { once: true });
  });
  await call(page, 'destroy', '@button');
  expect(await log(page)).toEqual(['click nested', 'change checkbox true']);
});

test('nothing submits a form around the application', async ({ page }) => {
  await start(page, { body: '<form action="/sent"><div id="app"></div></form>', into: '#app' });
  const url = page.url();
  await page.getByRole('button', { name: 'Send' }).click();
  await text(page).press('Enter');
  expect(await log(page)).toEqual(['click button', 'submit input']);
  expect(page.url()).toBe(url);
});
