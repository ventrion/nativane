// The crystal of the guide "Show 3D" in a browser, which WebGL 2 draws.
const { test, expect } = require('@playwright/test');

// Without a graphics card Chromium computes the picture itself. On ARM with Linux that ends its
// process at the first drawing, so there the driver of the system does it, which is Mesa.
const mesa = process.platform === 'linux' && process.arch === 'arm64';
test.use({ launchOptions: { args: mesa ? ['--use-angle=gl-egl', '--ignore-gpu-blocklist'] : [] } });

const start = (page, name) =>
  page.evaluate(async (name) => (await import(`/pkg/${name}.js`)).default(), name);

// A pixel in the middle of the crystal and one in a corner. The picture of a
// canvas with WebGL is there only until the browser has shown it, so this asks for a new one,
// and looks during the next few.
const crystal = (page) => page.locator('canvas').evaluate(async (canvas) => {
  const { promise, resolve } = Promise.withResolvers();
  const look = (left) => {
    const copy = new OffscreenCanvas(canvas.width, canvas.height).getContext('2d');
    copy.drawImage(canvas, 0, 0);
    const pixel = (x, y) => [...copy.getImageData(x, y, 1, 1).data];
    const seen = { middle: pixel(canvas.width / 2, canvas.height / 2), corner: pixel(2, 2) };
    if (seen.middle[3] > 0 || left === 0) resolve(seen);
    else requestAnimationFrame(() => look(left - 1));
  };
  canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }));
  canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft' }));
  requestAnimationFrame(() => look(4));
  return promise;
});

test('the crystal of the guide is turned by nodes, the mouse and the keys', async ({ page }, info) => {
  await page.setViewportSize({ width: 480, height: 280 });
  await page.goto('/');
  await start(page, 'guide_3d');
  const canvas = page.getByRole('img', { name: 'Crystal' });
  await expect(page.getByText('Turned by 20°')).toBeVisible();
  // As large as its place, and there is a picture of it.
  await expect.poll(() => canvas.boundingBox()).toMatchObject({ x: 16, y: 16, height: 248 });
  await expect.poll(async () => (await crystal(page)).middle[3]).toBe(255);
  const { middle: [red, green, blue], corner } = await crystal(page);
  expect(red).toBeGreaterThan(green);
  expect(green).toBeGreaterThan(blue);
  expect(corner).toEqual([0, 0, 0, 0]);
  const first = await canvas.screenshot({ path: info.outputPath('crystal.png') });
  await page.screenshot({ path: info.outputPath('light.png') });

  await page.getByRole('slider').fill('50');
  await expect(page.getByText('Turned by 50°')).toBeVisible();
  expect(await canvas.screenshot()).not.toEqual(first);
  await page.getByRole('combobox').selectOption('Sea');
  await expect.poll(async () => {
    const { middle } = await crystal(page);
    return middle[2] > middle[0];
  }).toBe(true);
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.screenshot({ path: info.outputPath('dark.png') });
  await page.emulateMedia({ colorScheme: 'light' });

  const { x, y } = await canvas.boundingBox();
  await page.mouse.move(x + 100, y + 100);
  await page.mouse.down();
  await page.mouse.move(x + 140, y + 100, { steps: 4 });
  await page.mouse.up();
  await expect(page.getByText('Turned by 70°')).toBeVisible();
  await expect(canvas).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByText('Turned by 75°')).toBeVisible();
  // The keys that it has no use for go on.
  await page.keyboard.press('Tab');
  await expect(page.getByRole('slider')).toBeFocused();
  await page.getByRole('combobox').selectOption('Amber');
  await page.getByRole('slider').fill('20');
  await expect(page.getByText('Turned by 20°')).toBeVisible();
  expect(await canvas.screenshot()).toEqual(first);
});

test('the crystal of the guide asks for pictures only while it turns and is seen', async ({ page }) => {
  await page.addInitScript(() => {
    window.asked = 0;
    const ask = window.requestAnimationFrame;
    window.requestAnimationFrame = (next) => { window.asked += 1; return ask.call(window, next); };
  });
  await page.goto('/');
  await start(page, 'guide_3d');
  const canvas = page.locator('canvas');
  const turns = page.getByRole('checkbox');
  // How many are asked for while the browser shows ten.
  const asked = () => page.evaluate(async () => {
    const { promise, resolve } = Promise.withResolvers();
    const before = window.asked;
    const count = (left) => (left === 0 ? resolve(window.asked - before - 10)
      : requestAnimationFrame(() => count(left - 1)));
    count(10);
    return promise;
  });
  await expect(page.getByText('Turned by 20°')).toBeVisible();
  await expect.poll(asked).toBe(0);
  await turns.check();
  await expect(page.getByText('Turned by')).not.toHaveText('Turned by 20°');
  expect(await asked()).toBeGreaterThan(5);
  // The application may hide it.
  await canvas.evaluate((element) => { element.style.display = 'none'; });
  await expect.poll(asked).toBe(0);
  const angle = await page.getByText('Turned by').textContent();
  await canvas.evaluate((element) => { element.style.display = ''; });
  await expect(page.getByText('Turned by')).not.toHaveText(angle);
  await turns.uncheck();
  await expect.poll(asked).toBe(0);
});

test('the crystal of the guide comes back when the browser has taken its context', async ({ page }) => {
  await page.goto('/');
  await start(page, 'guide_3d');
  await expect.poll(async () => (await crystal(page)).middle[3]).toBe(255);
  const canvas = page.locator('canvas');
  await canvas.evaluate((element) => {
    window.loss = element.getContext('webgl2').getExtension('WEBGL_lose_context');
    window.loss.loseContext();
  });
  await expect.poll(async () => (await crystal(page)).middle[3]).toBe(0);
  await page.getByRole('slider').fill('50');
  await expect(page.getByText('Turned by 50°')).toBeVisible();
  await canvas.evaluate(() => window.loss.restoreContext());
  await expect.poll(async () => (await crystal(page)).middle[3]).toBe(255);
});

test('the guide on 3D says so where there is no WebGL, and goes on', async ({ page }) => {
  await page.addInitScript(() => { HTMLCanvasElement.prototype.getContext = () => null; });
  await page.goto('/');
  await start(page, 'guide_3d');
  await expect(page.getByText('This browser shows no 3D.')).toBeVisible();
  await page.getByRole('slider').fill('50');
  await expect(page.getByText('Turned by 50°')).toBeVisible();
});

test('the crystal of the guide has the pixels of the screen', async ({ browser }) => {
  const context = await browser.newContext({ deviceScaleFactor: 2, viewport: { width: 480, height: 280 } });
  const page = await context.newPage();
  await page.goto('/');
  await start(page, 'guide_3d');
  const canvas = page.getByRole('img', { name: 'Crystal' });
  const size = () => canvas.evaluate((element) => [element.width, element.height]);
  const { width } = await canvas.boundingBox();
  await expect.poll(size).toEqual([width * 2, 496]);
  await page.setViewportSize({ width: 520, height: 320 });
  await expect.poll(size).toEqual([(width + 40) * 2, 576]);
  await context.close();
});
