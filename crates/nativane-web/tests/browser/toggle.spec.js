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
