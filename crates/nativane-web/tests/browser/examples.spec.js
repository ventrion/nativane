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

test('an application that cannot start says so in the console', async ({ page }) => {
  await page.goto('/');
  const message = page.waitForEvent('console', (message) => message.type() === 'error');
  await page.evaluate(() => document.body.remove());
  // What it does with the result of `main` is up to wasm-bindgen.
  await start(page, 'counter').catch(() => {});
  expect((await message).text()).toContain('nativane: the application cannot start:');
});
