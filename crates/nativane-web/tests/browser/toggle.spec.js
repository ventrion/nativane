// A Toggle, which HTML has no element for, and a Separator.
const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const settings = ['Window', {}, ['Column', { name: 'column', width: 240, align: 'stretch' },
  ['Toggle', { name: 'dark', text: 'Dark mode' }],
  ['Separator', { name: 'line' }],
  ['Row', { name: 'row', height: 40 },
    ['Label', { text: 'ab' }], ['Separator', { name: 'upright' }], ['Label', { text: 'cd' }]],
  ['Toggle', { name: 'bare', accessible_label: 'Sound' }],
]];

async function start(page) {
  await load(page);
  await mount(page, settings);
  await call(page, 'on', '@dark', 'change');
}

test('a Toggle is a switch that its text names and switches', async ({ page }) => {
  await start(page);
  const dark = page.getByRole('switch', { name: 'Dark mode' });
  await expect(page.getByRole('switch', { name: 'Sound' })).toHaveCount(1);
  await dark.click();
  await expect(dark).toBeChecked();
  await page.getByText('Dark mode').click();
  await expect(dark).not.toBeChecked();
  await dark.press('Space');
  expect((await observe(page, 'dark')).focused).toBe(true);
  expect(await call(page, 'perform', '@dark', 'toggle')).toBe('ok');
  expect(await log(page)).toEqual([
    'change dark true', 'change dark false', 'change dark true', 'change dark false',
  ]);
  await set(page, 'column', 'enabled', false);
  await expect(dark).toBeDisabled();
});

test('the text is at the left and the switch at the right end', async ({ page }) => {
  await start(page);
  const at = (selector) => page.locator(selector).first().boundingBox();
  const [toggle, text, control] = await Promise.all(
    ['.nv-toggle', '.nv-toggle > span', '.nv-toggle > input'].map(at),
  );
  expect(toggle.width).toBe(240);
  expect(text.x).toBe(toggle.x);
  expect(control.x + control.width).toBe(toggle.x + toggle.width);
});

test('a Separator is a line across its container', async ({ page }) => {
  await start(page);
  const [flat, upright] = [page.getByRole('separator').first(), page.getByRole('separator').last()];
  const size = async (name) => {
    const { frame } = await observe(page, name);
    return frame.slice(2);
  };
  expect((await observe(page, 'line')).frame).toEqual([0, 20, 240, 1]);
  await expect(flat).not.toHaveAttribute('aria-orientation');
  expect(await size('upright')).toEqual([1, 40]);
  await expect(upright).toHaveAttribute('aria-orientation', 'vertical');
  // Moved into the Column, it is flat again.
  await call(page, 'insert', '@column', '@upright', 0);
  expect(await size('upright')).toEqual([240, 1]);
  await expect(page.getByRole('separator').first()).not.toHaveAttribute('aria-orientation');
});

// Which pixels of an element's picture differ from its first one.
async function ink(page, locator) {
  const picture = (await locator.screenshot()).toString('base64');
  return page.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const canvas = document.createElement('canvas');
    [canvas.width, canvas.height] = [image.width, image.height];
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0);
    const pixels = context.getImageData(0, 0, image.width, image.height).data;
    const at = (x, y) => pixels.slice(4 * (y * image.width + x), 4 * (y * image.width + x) + 3).join();
    const columns = new Set();
    const rows = new Set();
    let count = 0;
    for (let y = 0; y < image.height; y += 1) {
      for (let x = 0; x < image.width; x += 1) {
        if (at(x, y) !== at(0, 0)) {
          columns.add(x);
          rows.add(y);
          count += 1;
        }
      }
    }
    return { columns: [...columns], rows: [...rows], count };
  }, picture);
}

test('a thick Separator is a thin line in the middle of its frame', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { width: 240, align: 'stretch' },
    ['Separator', { name: 'high', height: 21 }],
    ['Row', { height: 16 }, ['Separator', { name: 'thick', width: 41 }]],
  ]]);
  const [flat, upright] = [page.getByRole('separator').first(), page.getByRole('separator').last()];
  expect((await observe(page, 'high')).frame.slice(2)).toEqual([240, 21]);
  expect((await observe(page, 'thick')).frame.slice(2)).toEqual([41, 16]);
  expect(await ink(page, flat)).toMatchObject({ rows: [10], count: 240 });
  expect(await ink(page, upright)).toMatchObject({ columns: [20], count: 16 });
});

test('a narrow Toggle keeps its switch at the right end', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { width: 150, align: 'stretch' },
    ['Toggle', { name: 'narrow', text: 'A setting with a name that has no room here' }],
  ]]);
  const at = (selector) => page.locator(selector).boundingBox();
  const [toggle, text, control] = await Promise.all(
    ['.nv-toggle', '.nv-toggle > span', '.nv-toggle > input'].map(at),
  );
  expect(toggle.width).toBe(150);
  expect(text.x).toBe(toggle.x);
  expect(control.x + control.width).toBe(toggle.x + toggle.width);
  expect(text.x + text.width).toBeLessThanOrEqual(control.x);
  // It is cut off, not drawn across the switch, and the inspection knows.
  await expect(page.locator('.nv-toggle > span')).toHaveCSS('overflow', 'hidden');
  expect((await observe(page, 'narrow')).content[0]).toBeGreaterThan(150);
});
