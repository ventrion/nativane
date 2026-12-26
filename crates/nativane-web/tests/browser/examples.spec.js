// The examples of the crate `nativane`: the source that also runs with GTK4 and
// without a screen, here as a page.
const { test, expect } = require('@playwright/test');

const start = (page, name) =>
  page.evaluate(async (name) => (await import(`/pkg/${name}.js`)).default(), name);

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
  const issues = () =>
    page.evaluate(async () => {
      const request = { jsonrpc: '2.0', id: 1, method: 'issues' };
      const answer = await window.__nativane__(JSON.stringify(request));
      return JSON.parse(answer).result.issues.map(({ type, id }) => `${id}: ${type}`).sort();
    });
  await expect.poll(issues).toEqual(['intro: text_clipped', 'terms: duplicate_id']);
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
  expect((await field.boundingBox()).height).toBeLessThan(box.height + 100 - 10);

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
  expect(await field.getAttribute('dots')).toBe('0');
});
