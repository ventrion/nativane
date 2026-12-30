// A Slider, an `input` of the type range whose keys are not the browser's, and
// a ProgressBar.
const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const volume = ['Window', {}, ['Column', { name: 'column', width: 216, align: 'stretch' },
  ['Slider', { name: 'volume', accessible_label: 'Volume', value: 30 }],
  ['ProgressBar', { name: 'done', accessible_label: 'Done', value: 60 }],
  ['ProgressBar', { name: 'busy', accessible_label: 'Busy', indeterminate: true }],
]];

async function start(page, then) {
  await load(page);
  await mount(page, volume);
  await call(page, 'on', '@volume', 'change', then);
}

const slider = (page) => page.getByRole('slider', { name: 'Volume' });

// The values the change events of the Slider had.
async function changes(page) {
  return (await log(page)).map((line) => Number(line.replace('change volume ', '')));
}

test('the keys move a Slider by steps, by tenths and to its limits', async ({ page }) => {
  await start(page);
  await slider(page).focus();
  expect((await observe(page, 'volume')).focused).toBe(true);
  for (const key of ['ArrowRight', 'ArrowUp', 'ArrowLeft', 'ArrowDown', 'PageUp', 'PageDown',
    'End', 'ArrowRight', 'Home', 'PageDown']) {
    await slider(page).press(key);
  }
  expect(await changes(page)).toEqual([31, 32, 31, 30, 40, 30, 100, 0]);
  await expect(slider(page)).toHaveValue('0');
});

test('a Slider goes by its step, and to a maximum between two steps', async ({ page }) => {
  await start(page);
  await set(page, 'volume', 'step', 0.3);
  await set(page, 'volume', 'maximum', 1);
  await set(page, 'volume', 'value', 0);
  await slider(page).focus();
  for (const key of ['ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowLeft']) {
    await slider(page).press(key);
  }
  expect(await changes(page)).toEqual([0.3, 0.6, 0.9, 1, 0.9]);
});

test('dragging a Slider reports each value it passes', async ({ page }) => {
  await start(page);
  await set(page, 'volume', 'step', 25);
  const { x, y, width, height } = await slider(page).boundingBox();
  expect(width).toBe(216);
  const at = (part) => page.mouse.move(x + 8 + (width - 16) * part, y + height / 2, { steps: 1 });
  await at(0.3);
  await page.mouse.down();
  await at(0.3);
  await at(0.45);
  await at(0.55);
  await at(1);
  await at(0.7);
  await page.mouse.up();
  expect(await changes(page)).toEqual([50, 100, 75]);
  await expect(slider(page)).toHaveValue('75');
});

test('a value outside the limits is shown as the nearest and not reported', async ({ page }) => {
  await start(page);
  await set(page, 'volume', 'value', 250);
  await expect(slider(page)).toHaveValue('100');
  await set(page, 'volume', 'maximum', 300);
  await expect(slider(page)).toHaveValue('250');
  await set(page, 'volume', 'minimum', 400);
  await expect(slider(page)).toHaveValue('400');
  await slider(page).focus();
  await slider(page).press('ArrowRight');
  await slider(page).press('ArrowLeft');
  expect(await log(page)).toEqual([]);
});

test('what the user chose stays when the limits or the step change', async ({ page }) => {
  await start(page);
  await slider(page).focus();
  await slider(page).press('End');
  for (const [property, value] of [['maximum', 200], ['minimum', -50], ['step', 5]]) {
    await set(page, 'volume', property, value);
    await expect(slider(page)).toHaveValue('100');
  }
  await slider(page).press('ArrowLeft');
  expect(await changes(page)).toEqual([100, 95]);
  // What the application says still counts.
  await set(page, 'volume', 'value', 250);
  await expect(slider(page)).toHaveValue('200');
  await set(page, 'volume', 'maximum', 300);
  await expect(slider(page)).toHaveValue('250');
});

test('the wheel does not move a Slider but scrolls the view it is in', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', { height: 200 }, ['ScrollView', { name: 'view', grow: 1 },
    ['Column', {},
      ['Slider', { name: 'volume', accessible_label: 'Volume', value: 30, width: 200 }],
      ['Label', { text: 'Below', height: 1000 }],
    ]]]);
  await call(page, 'on', '@volume', 'change');
  await slider(page).focus();
  await slider(page).hover();
  const before = (await slider(page).boundingBox()).y;
  await page.mouse.wheel(0, 100);
  await expect.poll(async () => (await slider(page).boundingBox()).y).toBeLessThan(before);
  await expect(slider(page)).toHaveValue('30');
  expect(await log(page)).toEqual([]);
});

// The Slider with the handle at `from`, and the mouse button down on it.
async function grab(page, from) {
  const { x, y, width, height } = await slider(page).boundingBox();
  const at = (part) => page.mouse.move(x + 8 + (width - 16) * part, y + height / 2, { steps: 1 });
  await at(from);
  await page.mouse.down();
  return at;
}

for (const [how, property] of [['disabled', 'enabled'], ['hidden', 'visible']]) {
  test(`a drag ends where the Slider is ${how}`, async ({ page }) => {
    await start(page);
    const at = await grab(page, 0.3);
    await at(0.5);
    expect(await changes(page)).toEqual([50]);
    await set(page, 'volume', property, false);
    await at(0.8);
    await page.mouse.up();
    expect(await changes(page)).toEqual([]);
    await set(page, 'volume', property, true);
    await expect(slider(page)).toHaveValue('50');
    await slider(page).press('ArrowRight');
    expect(await changes(page)).toEqual([51]);
  });
}

test('a Slider can go during a drag', async ({ page }) => {
  await start(page);
  const at = await grab(page, 0.3);
  await at(0.5);
  expect(await changes(page)).toEqual([50]);
  await call(page, 'destroy', '@volume');
  await at(0.8);
  await page.mouse.up();
  expect(await log(page)).toEqual([]);
});

test('a value can be corrected during a drag', async ({ page }) => {
  await start(page, 'at-most-50');
  const at = await grab(page, 0.3);
  await at(0.8);
  await expect(slider(page)).toHaveValue('50');
  await at(0.9);
  await page.mouse.up();
  await expect(slider(page)).toHaveValue('50');
  const seen = await changes(page);
  expect(seen.length).toBe(2);
  expect(seen.every((value) => value > 70)).toBe(true);
});

test('set_value takes a number to the next step and refuses one outside', async ({ page }) => {
  await start(page);
  expect(await call(page, 'perform', '@volume', 'set_value', 41.6)).toBe('ok');
  await expect(slider(page)).toHaveValue('42');
  expect(await call(page, 'perform', '@volume', 'set_value', 42)).toBe('ok');
  expect(await call(page, 'perform', '@volume', 'set_value', 101)).toContain('outside the limits');
  await set(page, 'column', 'enabled', false);
  await expect(slider(page)).toBeDisabled();
  expect(await call(page, 'perform', '@volume', 'set_value', 1)).toContain('disabled');
  expect(await changes(page)).toEqual([42]);
});

test('a handler that writes the value back keeps the Slider where it is', async ({ page }) => {
  await start(page, 'write-back');
  await slider(page).focus();
  await slider(page).press('ArrowRight');
  await slider(page).press('ArrowRight');
  await expect(slider(page)).toHaveValue('32');
  expect(await changes(page)).toEqual([31, 32]);
});

test('a ProgressBar shows its value, or that it runs', async ({ page }) => {
  await start(page);
  const done = page.getByRole('progressbar', { name: 'Done' });
  const busy = page.getByRole('progressbar', { name: 'Busy' });
  const position = (bar) => bar.evaluate((element) => element.position);
  expect(await position(done)).toBeCloseTo(0.6);
  expect(await position(busy)).toBe(-1);
  await set(page, 'done', 'maximum', 30);
  expect(await position(done)).toBe(1);
  await set(page, 'done', 'maximum', 0);
  expect(await position(done)).toBe(0);
  await set(page, 'busy', 'indeterminate', false);
  expect(await position(busy)).toBe(0);
  await expect(done).not.toBeFocused();
});

test('both are 160 wide of themselves and take the width they are given', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { align: 'start' },
    ['Slider', { name: 'volume' }],
    ['ProgressBar', { name: 'done' }],
    ['Slider', { name: 'narrow', width: 40, height: 60 }],
    ['ProgressBar', { name: 'thin', width: 40, height: 60 }],
  ]]);
  const size = async (name) => (await observe(page, name)).frame.slice(2);
  expect((await size('volume'))[0]).toBe(160);
  expect((await size('done'))[0]).toBe(160);
  expect(await size('narrow')).toEqual([40, 60]);
  expect(await size('thin')).toEqual([40, 60]);
  const bar = await page.locator('progress').nth(1).boundingBox();
  expect(bar.width).toBe(40);
  expect(bar.height).toBeLessThan(30);
});
