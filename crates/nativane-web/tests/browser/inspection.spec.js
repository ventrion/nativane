// `window.__nativane__` of the crate `nativane`: section 7 of the architecture
// document. The application is that of the conformance suite, which is built with
// the inspection and does the rest through it.
const { test, expect } = require('@playwright/test');

async function start(page, { program = 'nativane-conformance', scenario = 'closing', before = () => {} } = {}) {
  await page.goto(`/?scenario=${scenario}`);
  await page.evaluate(before);
  await page.evaluate(async (name) => (await import(`/pkg/${name}.js`)).default(), program);
}

const switchOn = () => {
  window.NATIVANE_INSPECT = '1';
};

const isThere = (page) => page.evaluate(() => '__nativane__' in window);

// Sends messages at once and returns the answers.
const ask = async (page, ...messages) =>
  (await page.evaluate((all) => Promise.all(all.map((m) => window.__nativane__(m))), messages)).map(JSON.parse);

const request = (id, method, params) => JSON.stringify({ jsonrpc: '2.0', id, method, params });
const close = (id, target) => request(id, 'action', { target, action: 'close' });

test('the inspection is off unless the page switches it on', async ({ page }) => {
  await start(page);
  await expect(page.getByRole('checkbox', { name: 'Unsaved' })).toBeVisible();
  expect(await isThere(page)).toBe(false);
  // Another value does not count, nor does an element with this name.
  for (const before of [
    () => (window.NATIVANE_INSPECT = '0'),
    () => document.body.insertAdjacentHTML('beforeend', '<a id="NATIVANE_INSPECT" href="1">1</a>'),
  ]) {
    await start(page, { before });
    await expect(page.getByRole('checkbox', { name: 'Unsaved' })).toBeVisible();
    expect(await isThere(page)).toBe(false);
  }
});

test('a build without the feature has no inspection', async ({ page }) => {
  await start(page, { program: 'counter', before: switchOn });
  await expect(page.getByText('Count: 0')).toBeVisible();
  expect(await isThere(page)).toBe(false);
});

test('it takes and returns the messages of the protocol', async ({ page }) => {
  await start(page, { before: switchOn });
  const [tree, wrong, unreadable, none] = await ask(page, request(7, 'tree'), request('a', 'node'), '{', 7);
  expect(tree).toMatchObject({ jsonrpc: '2.0', id: 7, result: { backend: 'web', capabilities: ['native_host'] } });
  expect(tree.result.roots.map((root) => root.path)).toEqual(['main']);
  expect(wrong).toMatchObject({ id: 'a', error: { code: -32602 } });
  expect(unreadable).toMatchObject({ id: null, error: { code: -32700 } });
  expect(none).toMatchObject({ id: null, error: { code: -32700 } });
});

test('the page decides the size, so resize says what to do instead', async ({ page }) => {
  await start(page, { scenario: 'window', before: switchOn });
  const resize = (id, value) => request(id, 'action', { target: 'main', action: 'resize', value });
  const [refused, wrong] = await ask(page, resize(1, '300x200'), resize(2, '300'));
  expect(refused.error).toMatchObject({ code: -32003, data: { reason: 'unsupported' } });
  expect(refused.error.message).toContain('the page decides the size');
  expect(refused.error.message).toContain('setViewportSize');
  expect(wrong.error.code).toBe(-32602);
  // What it says to do does it.
  const width = async () => (await ask(page, request(3, 'node', { target: 'main' })))[0].result.frame[2];
  const before = await width();
  await page.setViewportSize({ width: 320, height: 400 });
  expect(await width()).toBeLessThan(before);
});

test('it goes with the application', async ({ page }) => {
  await start(page, { before: switchOn });
  await page.evaluate(() => (window.kept = window.__nativane__));
  // The first window makes way for the second and last one. What comes after
  // that is answered all the same.
  const [first, last, late] = await ask(page, close(1, 'main'), close(2, 'next'), request(3, 'tree'));
  expect(first.result).toEqual({ node: null });
  expect(last.result).toEqual({ node: null });
  expect(late).toMatchObject({ id: 3, error: { code: -32005 } });
  expect(await isThere(page)).toBe(false);
  const later = await page.evaluate((message) => window.kept(message), request(4, 'tree'));
  expect(JSON.parse(later)).toMatchObject({ id: 4, error: { code: -32005 } });
});

test('a second application on the page cannot take the name', async ({ page }) => {
  await start(page, { before: switchOn });
  await page.evaluate(() => (window.kept = window.__nativane__));
  const message = page.waitForEvent('console', (message) => message.type() === 'error');
  // The module starts only once, but another address is another module.
  await page.evaluate(async () => (await import('/pkg/nativane-conformance.js?2')).default()).catch(() => {});
  expect((await message).text()).toContain('window.__nativane__ is in use already');
  await expect(page.locator('nativane-app')).toHaveCount(1);
  expect(await page.evaluate(() => window.kept === window.__nativane__)).toBe(true);
});
