// The examples of the crate `nativane`: the source that also runs with GTK4 and
// without a screen, here as a page.
const { test, expect } = require('@playwright/test');

const start = (page, name) =>
  page.evaluate(async (name) => (await import(`/pkg/${name}.js`)).default(), name);

const ask = (page, method, params) =>
  page.evaluate(async (request) => {
    const answer = await window.__nativane__(JSON.stringify(request));
    return JSON.parse(answer).result;
  }, { jsonrpc: '2.0', id: 1, method, params });

test('the counter counts', async ({ page }, info) => {
  await page.goto('/');
  await start(page, 'counter');
  expect(await page.title()).toBe('Counter');
  const increment = page.getByRole('button', { name: 'Increment' });
  await increment.click();
  await increment.click();
  await expect(page.getByText('Count: 2')).toBeVisible();
  await page.getByRole('button', { name: 'Reset' }).click();
  await expect(page.getByText('Count: 0')).toBeVisible();
  await page.screenshot({ path: info.outputPath('counter.png'), clip: { x: 0, y: 0, width: 360, height: 160 } });
});

test('the form greets whoever accepts the terms', async ({ page }, info) => {
  await page.goto('/');
  await start(page, 'form');
  const name = page.getByRole('textbox', { name: 'Name' });
  const submit = page.getByRole('button', { name: 'Sign up' });
  await expect(name).toBeFocused();
  await page.keyboard.type('Ada');
  await page.keyboard.press('Enter');
  await expect(submit).toBeDisabled();
  await page.getByText('I accept the terms').click();
  await submit.click();
  await expect(page.getByText('Welcome, Ada!')).toBeVisible();
  await name.fill('Grace');
  await name.press('Enter');
  await expect(page.getByText('Welcome, Grace!')).toBeVisible();
  await expect(name).toHaveValue('Grace');
  await page.screenshot({ path: info.outputPath('form.png'), clip: { x: 0, y: 0, width: 360, height: 220 } });
});

// The example `signup` is `form` with two defects on purpose, which its source
// does not mention; crates/nativane/tests/examples.rs says why.
test('the sign up has its two defects', async ({ page }) => {
  await page.goto('/');
  await page.evaluate(() => (window.NATIVANE_INSPECT = '1'));
  await start(page, 'signup');
  // The first answer is right already.
  const { issues } = await ask(page, 'issues');
  const found = issues.map(({ type, id }) => `${id}: ${type}`).sort();
  expect(found).toEqual(['intro: text_clipped', 'terms: duplicate_id']);
});

// Without menus and files, the buttons do what is left.
test('the contacts are edited with the buttons', async ({ page, context }, info) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.setViewportSize({ width: 720, height: 420 });
  await page.goto('/');
  await start(page, 'contacts');
  await expect(page.getByText('3 people')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save' })).toBeHidden();
  await expect(page.getByRole('button', { name: 'Open…' })).toBeHidden();
  const name = page.getByRole('textbox', { name: 'Name', exact: true });
  await expect(name).toBeDisabled();
  await page.getByRole('gridcell', { name: 'Ada Lovelace' }).click();
  await expect(name).toHaveValue('Ada Lovelace');
  await expect(page.getByRole('img', { name: 'Picture of Ada Lovelace' })).toBeVisible();
  await page.getByRole('button', { name: 'Copy address' }).click();
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toBe('Ada Lovelace\nLondon\nUnited Kingdom');
  await page.screenshot({ path: info.outputPath('contacts.png') });
  await page.getByRole('button', { name: 'New' }).click();
  await expect(name).toBeFocused();
  await page.keyboard.type('Alan Turing');
  await expect(page.getByText('4 people')).toBeVisible();
  await expect(page.getByRole('gridcell', { name: 'Alan Turing' })).toBeVisible();
  await page.getByRole('tab', { name: 'Phones' }).click();
  await page.getByRole('button', { name: 'Add a number' }).click();
  await page.getByRole('textbox', { name: 'Phone number' }).fill('+44 161 275 6000');
  await page.getByRole('button', { name: 'Remove' }).click();
  await expect(page.getByRole('textbox', { name: 'Phone number' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Delete' }).click();
  await expect(page.getByText('3 people')).toBeVisible();
});

// As often as the variable NATIVANE_TRIES says.
test('the first answer after the start and after an action is right', async ({ page }) => {
  const tries = Number(process.env.NATIVANE_TRIES ?? 4);
  test.setTimeout(10_000 + 500 * tries);
  for (let round = 0; round < tries; round++) {
    await page.goto('/');
    // All in one go, so that the browser has no reason to draw in between.
    const [first, main, name, after] = await page.evaluate(async () => {
      window.NATIVANE_INSPECT = '1';
      const ask = async (method, params) => {
        const request = { jsonrpc: '2.0', id: 1, method, params };
        return JSON.parse(await window.__nativane__(JSON.stringify(request))).result;
      };
      await (await import('/pkg/signup.js')).default();
      const first = [await ask('issues'), await ask('node', { target: 'main' })];
      const action = { target: 'name', action: 'set_value', value: 'Ada' };
      const { node } = await ask('action', action);
      return [...first, node, await ask('issues')];
    });
    expect(first.issues.map(({ type }) => type).sort()).toEqual(['duplicate_id', 'text_clipped']);
    expect(main.frame[2]).toBeGreaterThan(100);
    expect(main).not.toHaveProperty('outdated');
    expect(name.frame[2]).toBeGreaterThan(10);
    expect(after).toEqual(first);
  }
});

test('work in a future shows its progress and can be cancelled', async ({ page }, info) => {
  await page.goto('/');
  await start(page, 'progress');
  const status = (text) => page.getByText(text, { exact: true });
  const [begin, cancel] = [page.getByRole('button', { name: 'Start' }), page.getByRole('button', { name: 'Cancel' })];
  await expect(cancel).toBeDisabled();
  await begin.click();
  await expect(begin).toBeDisabled();
  await cancel.click();
  await expect(status('Cancelled')).toBeVisible();
  await expect(begin).toBeEnabled();
  await begin.click();
  await expect(page.getByText(/^[1-9]\d* %$/)).toBeVisible();
  await page.screenshot({ path: info.outputPath('progress.png'), clip: { x: 0, y: 0, width: 360, height: 140 } });
  await expect(status('Done')).toBeVisible();
  await expect(cancel).toBeDisabled();
});

test('an application that cannot start says so in the console', async ({ page }) => {
  await page.goto('/');
  const message = page.waitForEvent('console', (message) => message.type() === 'error');
  await page.evaluate(() => document.body.remove());
  // What it does with the result of `main` is up to wasm-bindgen.
  await start(page, 'counter').catch(() => {});
  expect((await message).text()).toContain('nativane: the application cannot start:');
});

test('the dots are drawn in a field that follows the layout', async ({ page }, info) => {
  await page.setViewportSize({ width: 360, height: 300 });
  await page.goto('/');
  await start(page, 'dots');
  const field = page.locator('dot-field');
  const [help, clear] = [page.getByRole('checkbox'), page.getByRole('button', { name: 'Clear' })];
  const box = await field.boundingBox();
  expect(box.width).toBe(360 - 2 * 16);
  await page.setViewportSize({ width: 460, height: 400 });
  expect(await field.boundingBox()).toEqual({ ...box, width: box.width + 100, height: box.height + 100 });
  await help.click();
  await expect.poll(async () => (await field.boundingBox()).height).toBeLessThan(box.height + 100 - 10);

  // It is between the Checkbox and the Button in the tab order.
  await page.keyboard.press('Tab');
  await expect(field).toBeFocused();
  await page.keyboard.press('Space');
  await expect(page.getByText('Dots: 4')).toBeVisible();
  await field.click();
  await expect(page.getByText('Dots: 5')).toBeVisible();
  // The canvas has as many pixels as its box, and dots in it.
  const dots = await field.evaluate((element) => {
    const canvas = element.shadowRoot.querySelector('canvas');
    const pixel = canvas.getContext('2d').getImageData(100, 20, 1, 1).data;
    return [canvas.width === element.clientWidth, canvas.height === element.clientHeight, pixel[3]];
  });
  expect(dots).toEqual([true, true, 255]);
  await page.screenshot({ path: info.outputPath('dots.png') });

  await page.keyboard.press('Tab');
  await expect(clear).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(field).toBeFocused();
  await clear.click();
  await expect(page.getByText('Dots: 0')).toBeVisible();
  await expect(field).toHaveAttribute('dots', '0');
});

test('the stars of the guide are rated with the mouse and the keys', async ({ page }, info) => {
  await page.setViewportSize({ width: 320, height: 220 });
  await page.goto('/');
  await start(page, 'guide_own_control');
  const stars = page.getByRole('slider', { name: 'Rating' });
  const [lock, clear] = [page.getByRole('checkbox'), page.getByRole('button', { name: 'Clear' })];
  const look = () => stars.evaluate((element) => element.shadowRoot.querySelector('canvas').toDataURL());
  await expect(page.getByText('3 stars')).toBeVisible();
  await expect(stars).toHaveAttribute('aria-valuetext', '3 of 5');
  expect(await stars.boundingBox()).toMatchObject({ width: 136, height: 24 });
  // In the colour of its style, which it does not have before it is in its place.
  const colors = () => stars.evaluate((element) => {
    const context = element.shadowRoot.querySelector('canvas').getContext('2d');
    const [red, green, blue] = context.getImageData(12, 12, 1, 1).data;
    return [`rgb(${red}, ${green}, ${blue})`, getComputedStyle(element).color];
  });
  await expect.poll(async () => {
    const [drawn, wanted] = await colors();
    return drawn === wanted;
  }).toBe(true);
  const three = await look();
  await page.screenshot({ path: info.outputPath('light.png') });

  await stars.click({ position: { x: 100, y: 12 } });
  await expect(page.getByText('4 stars')).toBeVisible();
  await expect(stars).toBeFocused();
  await expect.poll(look).not.toBe(three);
  for (const [key, text] of [['ArrowRight', '5 stars'], ['ArrowRight', '5 stars'],
    ['Home', 'No stars'], ['1', '1 star'], ['End', '5 stars'], ['3', '3 stars']]) {
    await page.keyboard.press(key);
    await expect(page.getByText(text)).toBeVisible();
  }
  // A star is filled little by little, and is then as if it had always been.
  await expect.poll(look).toBe(three);
  // The keys that it has no use for go on.
  await page.keyboard.press('Tab');
  await expect(lock).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(stars).toBeFocused();

  // It has other colours when it is disabled, and when the page is dark.
  await lock.click();
  await expect.poll(look).not.toBe(three);
  await page.screenshot({ path: info.outputPath('locked.png') });
  await page.mouse.click(30, 60);
  await expect(page.getByText('3 stars')).toBeVisible();
  await lock.click();
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.screenshot({ path: info.outputPath('dark.png') });
  await clear.click();
  await expect(page.getByText('No stars')).toBeVisible();
  await expect(stars).toHaveAttribute('aria-valuenow', '0');
});

test('the stars of the guide are filled one after the other, and then nothing runs', async ({ page }) => {
  await page.addInitScript(() => {
    window.asked = 0;
    const ask = window.requestAnimationFrame;
    window.requestAnimationFrame = (next) => { window.asked += 1; return ask.call(window, next); };
  });
  await page.goto('/');
  await start(page, 'guide_own_control');
  const stars = page.getByRole('slider', { name: 'Rating' });
  await expect(page.getByText('3 stars')).toBeVisible();
  // How much of the last star is filled in each picture until `count` have been taken.
  const press = (key, count) => stars.evaluate(async (element, [pressed, wanted]) => {
    const context = element.shadowRoot.querySelector('canvas').getContext('2d');
    element.focus();
    const before = window.asked;
    element.dispatchEvent(new KeyboardEvent('keydown', { key: pressed }));
    const alphas = [];
    for (let at = 0; at < wanted; at += 1) {
      const { promise, resolve } = Promise.withResolvers();
      setTimeout(resolve, 5);
      await promise;
      alphas.push(context.getImageData(4 * 28 + 12, 12, 1, 1).data[3]);
      if (alphas.at(-1) === 255) break;
    }
    return { alphas, asked: window.asked - before };
  }, [key, count]);

  const filled = await press('End', 1000);
  expect(filled.alphas.at(-1)).toBe(255);
  expect(filled.alphas[0]).toBeLessThan(255);
  expect(filled.asked).toBeGreaterThan(1);
  // At the end it asks for no more pictures.
  expect((await press('End', 1)).asked).toBe(0);

  await stars.press('3');
  await expect(page.getByText('3 stars')).toBeVisible();
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect.poll(async () => (await press('3', 1)).alphas[0]).toBe(0);
  const atOnce = await press('End', 1);
  expect(atOnce).toEqual({ alphas: [255], asked: 0 });
});

test('the stars of the guide have the pixels of the screen', async ({ browser }) => {
  const context = await browser.newContext({ deviceScaleFactor: 2 });
  const page = await context.newPage();
  await page.goto('/');
  await start(page, 'guide_own_control');
  const size = await page.locator('own-stars').evaluate((element) => {
    const canvas = element.shadowRoot.querySelector('canvas');
    return [canvas.width, canvas.height];
  });
  expect(size).toEqual([272, 48]);
  await context.close();
});
