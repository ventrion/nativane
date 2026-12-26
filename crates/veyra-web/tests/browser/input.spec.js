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
    const element = document.querySelector('veyra-app').shadowRoot.activeElement;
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
  // A different value is written, and the browser puts the caret at its end.
  await set(page, 'input', 'value', 'other');
  await expect(text(page)).toHaveValue('other');
  expect(await caret(text(page))).toEqual([5, 5]);
  expect((await log(page)).at(-1)).toBe('change input abXc');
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
  await expect(page.locator('veyra-app')).toHaveCount(0);
  expect(await page.evaluate(() => listenersOfVeyra())).toBe(0);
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
    const root = document.querySelector('veyra-app').shadowRoot;
    root.addEventListener('focusout', () => {
      root.querySelector('.vy-row button').click();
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
