// The programs with the chart and the stars of extensions/canvas in a page, operated as
// extensions/canvas/tests/programs.rs operates them: by an agent through the inspection, and
// by a user with the mouse and the keys. axe finds no fault in either.
const { readFileSync } = require('node:fs');
const { test, expect } = require('@playwright/test');

const axe = readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8');

async function start(page, program) {
  await page.goto('/');
  await page.evaluate(async (program) => {
    window.NATIVANE_INSPECT = '1';
    await (await import(`/pkg/${program}.js`)).default();
  }, program);
}

const ask = (page, method, params) =>
  page.evaluate(
    async (request) => JSON.parse(await window.__nativane__(request)),
    JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
  );

const node = async (page, target) => (await ask(page, 'node', { target })).result;
const act = (page, target, action, value) => ask(page, 'action', { target, action, value });
const parts = async (page, target) => (await node(page, target)).parts ?? [];

async function shows(page, canvas, value, words) {
  await expect.poll(async () => (await node(page, 'words')).properties.text).toBe(words);
  await expect.poll(async () => (await node(page, canvas)).properties.value).toBe(value);
}

const hasNoIssues = async (page) => expect((await ask(page, 'issues')).result.issues).toEqual([]);

async function hasNoFault(page, scheme) {
  await page.emulateMedia({ colorScheme: scheme });
  await page.addScriptTag({ content: axe });
  const faults = await page.evaluate(async () => {
    const result = await window.axe.run('nativane-app', {
      runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'],
      // The page is the application, which has no landmarks or heading of its own.
      rules: { region: { enabled: false }, 'page-has-heading-one': { enabled: false } },
    });
    return result.violations.map((fault) => `${fault.id}: ${fault.nodes.map((one) => one.target).join(', ')}`);
  });
  expect(faults).toEqual([]);
}

const names = async (page, target) => (await parts(page, target)).map((part) => `${part.name}: ${part.text}`);

test('an agent operates the chart', async ({ page }) => {
  await start(page, 'chart');
  await shows(page, 'sales', 'Mar', 'Mar: 82');
  expect((await node(page, 'sales')).properties.kind_name).toBe('Canvas');
  const wide = 268 / 4 - 8;
  const bar = (at, sold) => [at * (wide + 8), 90 - sold, wide, sold];
  await expect.poll(async () => (await parts(page, 'sales')).map((part) => part.frame))
    .toEqual([bar(0, 40), bar(1, 65), bar(2, 82), bar(3, 54)]);
  expect(await names(page, 'sales')).toEqual(['Jan: Jan: 40', 'Feb: Feb: 65', 'Mar: Mar: 82', 'Apr: Apr: 54']);
  await hasNoIssues(page);
  await hasNoFault(page, 'light');
  await hasNoFault(page, 'dark');

  await act(page, 'sales', 'set_value', 'Apr');
  await shows(page, 'sales', 'Apr', 'Apr: 54');
  await act(page, 'sales', 'click', 'Jan');
  await shows(page, 'sales', 'Jan', 'Jan: 40');
  expect((await act(page, 'sales', 'click', 'Dec')).error.message).toContain('there is no part "Dec"');
  await shows(page, 'sales', 'Jan', 'Jan: 40');

  // The bars glide, and end exactly there.
  await act(page, 'halve', 'click');
  await shows(page, 'sales', 'Jan', 'Jan: 20');
  await expect.poll(async () => (await parts(page, 'sales'))[2].frame).toEqual(bar(2, 41));
});

test('an agent operates the stars', async ({ page }) => {
  await start(page, 'stars');
  await shows(page, 'rating', '3', '3 stars');
  await expect.poll(() => names(page, 'rating'))
    .toEqual(['1: 1 star', '2: 2 stars', '3: 3 stars', '4: 4 stars', '5: 5 stars']);
  await hasNoIssues(page);
  await hasNoFault(page, 'light');
  await hasNoFault(page, 'dark');
  await act(page, 'rating', 'click', '5');
  await shows(page, 'rating', '5', '5 stars');
  await act(page, 'none', 'click');
  await shows(page, 'rating', '0', '0 stars');
  await act(page, 'open', 'toggle');
  await expect.poll(async () => (await act(page, 'rating', 'click', '1')).error).toBeTruthy();
  await shows(page, 'rating', '0', '0 stars');
  // Disabled.
  await hasNoFault(page, 'light');
});

// A page cannot make the input of a user, so an agent is told where to click.
test('the place that the refusal of a press gives is right for page.mouse', async ({ page }) => {
  await start(page, 'stars');
  await shows(page, 'rating', '3', '3 stars');
  const refused = async (action, value) => {
    const { error } = await act(page, 'rating', action, value);
    expect(error, error?.message).toMatchObject({ code: -32003, data: { reason: 'unsupported' } });
    return error.message;
  };
  // Elsewhere in the page than its corner, as in the page of somebody else, and scrolled.
  await page.evaluate(() => {
    document.body.style.padding = '900px 0 900px 37px';
    window.scrollTo(0, 850);
  });
  const placeOf = async (value) => {
    const message = await refused('press', value);
    const place = message.match(/page\.mouse\.click\((-?[\d.]+), (-?[\d.]+)\)/);
    expect(place, message).toBeTruthy();
    return place.slice(1).map(Number);
  };
  await page.mouse.click(...await placeOf('5'));
  await shows(page, 'rating', '5', '5 stars');
  // By a place in the host, which is that of the part.
  const [x, y, width, height] = (await parts(page, 'rating')).find((part) => part.name === '2').frame;
  await page.mouse.click(...await placeOf(`${x + width / 2},${y + height / 2}`));
  await shows(page, 'rating', '2', '2 stars');
  // Scrolled, it is elsewhere, and the next answer says where.
  await page.evaluate(() => window.scrollTo(0, 0));
  expect(await refused('press', '4')).toContain('scroll to it and ask again');
  await page.evaluate(() => window.scrollTo(0, 850));
  await page.mouse.click(...await placeOf('4'));
  await shows(page, 'rating', '4', '4 stars');
  // The keys have no place.
  expect(await refused('key', 'Right')).toContain('page.keyboard.press');
});

test('a user operates the chart with the mouse and the keys', async ({ page }) => {
  await start(page, 'chart');
  await shows(page, 'sales', 'Mar', 'Mar: 82');
  const feb = await page.getByRole('radio', { name: 'Feb: 65' }).boundingBox();
  const [x, y] = [feb.x + feb.width / 2, feb.y + feb.height / 2];
  await page.mouse.click(x, y);
  await shows(page, 'sales', 'Feb', 'Feb: 65');
  // Above a bar is no part.
  await page.mouse.click(x, y - 45);
  for (const [key, words] of [
    ['ArrowRight', 'Mar: 82'], ['ArrowUp', 'Feb: 65'], ['ArrowLeft', 'Jan: 40'],
    // Around to the other end.
    ['ArrowLeft', 'Apr: 54'], ['ArrowRight', 'Jan: 40'],
    // None of its keys, nor of the primary button.
    ['End', 'Jan: 40'], ['Enter', 'Jan: 40'], ['ArrowDown', 'Feb: 65'],
  ]) {
    await page.keyboard.press(key);
    await shows(page, 'sales', words.slice(0, 3), words);
  }
  // Tab leaves it at once and comes back to the chosen part, whose neighbour is next.
  await page.keyboard.press('Tab');
  await page.keyboard.press('Space');
  await shows(page, 'sales', 'Feb', 'Feb: 32.5');
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('ArrowRight');
  await shows(page, 'sales', 'Mar', 'Mar: 41');
});

test('a user operates the stars with the keys', async ({ page }) => {
  await start(page, 'stars');
  await act(page, 'none', 'click');
  await shows(page, 'rating', '0', '0 stars');
  await act(page, 'rating', 'focus');
  // The first has the focus and is not chosen before the user says so.
  await expect(page.getByRole('radio', { name: '1 star' })).toBeFocused();
  await shows(page, 'rating', '0', '0 stars');
  await page.keyboard.press('Space');
  await shows(page, 'rating', '1', '1 star');
});
