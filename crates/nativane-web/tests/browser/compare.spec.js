// The core's layout equals Chromium's (architecture, section 5). More trees:
//
//   NATIVANE_COMPARE_TREES=5000 NATIVANE_COMPARE_SEEDS=1,2,3,4 scripts/check.sh web
//
// NATIVANE_COMPARE_REPORT sets how many of the differing trees are shrunk and
// shown.
const { test, expect } = require('@playwright/test');

const trees = Number(process.env.NATIVANE_COMPARE_TREES ?? 500);
const seeds = (process.env.NATIVANE_COMPARE_SEEDS ?? '1,2,3,4').split(',').map(Number);
const report = Number(process.env.NATIVANE_COMPARE_REPORT ?? 3);

async function load(page) {
  await page.goto('/');
  await page.evaluate(async () => {
    window.compare = await import('/compare.js');
    await window.compare.load();
  });
}

/** What differs in each tree, or null. */
const compare = (page, list) => page.evaluate((list) => window.compare.compare(list), list);

// The text metric first: without it, nothing below says anything. The natural
// width is the max-content width, the smallest one the min-content width.
test('a label is as wide and as high in both', async ({ page }) => {
  await load(page);
  const texts = [
    '', ' ', 'a', 'abc de', '  abc  de  ', 'ab cdefgh i', 'a\nbcd ef', 'ab\n', '\n\nabc', 'abc  \n  de   ',
  ];
  const list = [];
  for (const text of texts) {
    for (const wrap of [true, false]) {
      const label = ['Label', { text, wrap }];
      list.push(['Window', {}, label]);
      for (let width = 0; width <= 100; width += 4) list.push(['Window', { width }, label]);
    }
  }
  const differing = (await compare(page, list)).flatMap((difference, i) =>
    difference ? [{ tree: list[i], ...difference }] : [],
  );
  expect(differing.slice(0, 3)).toEqual([]);
});

// Trees that differed before the core gave Taffy other input.
const fixed = {
  'an item that cannot grow keeps its min_width before space is shared': [
    'Window', {}, ['Column', { align: 'stretch' },
      ['Row', {}, ['Column', { min_width: 1 }], ['Column', { grow: 0.25 }]],
      ['Row', { width: 2 }]],
  ],
  'a box does not shrink below its padding': [
    'Window', { width: 0 }, ['Row', { justify: 'end' },
      ['Column', { shrink: 0 }, ['Label', { text: 'de ab' }]],
      ['Row', { min_width: 0, padding: [0, 0, 0, 1] }, ['Checkbox', {}]]],
  ],
  'at its smallest width a Row holds every item at its limit': [
    'Window', { width: 0 }, ['Row', {},
      ['Column', { shrink: 0.7 }, ['Label', { text: ' abc abcd abcdefghi a' }]],
      ['Row', { max_width: 0 }, ['Checkbox', {}]]],
  ],
  'a max_width below a min_width does not stop an item from growing': [
    'Window', { width: 300 }, ['Row', {},
      ['Column', { width: 100, max_width: 50, min_width: 120, grow: 0.25, shrink: 0 }],
      ['Column', { width: 10, grow: 0.25 }]],
  ],
  'a max_height below a min_height does not stop an item from growing': [
    'Window', { height: 100 }, ['Column', {},
      ['Column', { height: 40, max_height: 20, min_height: 50, grow: 0.25, shrink: 0 }],
      ['Column', { height: 10, grow: 0.25 }]],
  ],
};

for (const [what, tree] of Object.entries(fixed)) {
  test(what, async ({ page }) => {
    await load(page);
    expect(await compare(page, [tree])).toEqual([null]);
  });
}

// What section 5 leaves open, with the frame of one node in both. `node` counts
// in the order of the tree, the Window first.
const rounded = {
  'a share that ends exactly on zero': {
    tree: ['Window', {}, ['Row', { width: 83 },
      ['Column', { width: 81, shrink: 0.1 }],
      ['Column', { width: 99, shrink: 0.5 }],
      ['Column', { width: 95, shrink: 0 }]]],
    node: 2,
    core: [0, 0, 61.8, 0],
    chromium: [0, 0, 64.8, 0],
  },
  'limits that fill a line exactly': {
    tree: ['Window', {}, ['Row', { width: 72 },
      ['Column', { width: 168, shrink: 0.7, min_width: 72 }],
      ['Column', { width: 16, min_width: 0, max_width: 0 }]]],
    node: 2,
    core: [0, 0, 89.6, 0],
    chromium: [0, 0, 72, 0],
  },
  'a text a hair wider than its Label': {
    tree: ['Window', { width: 0 }, ['Row', {},
      ['Row', { shrink: 0.1 }, ['Label', { min_width: 63.75, shrink: 0.5, text: 'ab ab ab' }]]]],
    node: 3,
    core: [0, 0, 63.99, 32],
    chromium: [0, 0, 64, 16],
  },
};

for (const [what, { tree, node, ...expected }] of Object.entries(rounded)) {
  test(`rounding decides ${what}`, async ({ page }) => {
    await load(page);
    const [difference] = await compare(page, [tree]);
    for (const [engine, frame] of Object.entries(expected)) {
      frame.forEach((value, i) => expect(difference?.[engine][node][i], `${engine} ${i}`).toBeCloseTo(value, 1));
    }
    expect(await page.evaluate(([t, d]) => window.compare.isRounding(t, d), [tree, difference])).toBe(true);
  });
}

for (const seed of seeds) {
  test(`the core lays out ${trees} random trees of seed ${seed} as Chromium does`, async ({ page }) => {
    test.setTimeout(30_000 + trees * 50);
    await load(page);
    const result = await page.evaluate(
      ([seed, trees, report]) => window.compare.run(seed, trees, report),
      [seed, trees, report],
    );
    if (result.rounding) console.log(`seed ${seed}: ${result.rounding} trees differ by rounding, which section 5 leaves open`);
    expect(result.differ, `seed ${seed}: the smallest of the differing trees\n\n${result.smallest.join('\n\n')}`)
      .toBe(0);
    // Rounding is rare. More of it would be a difference that hides as it.
    expect(result.rounding).toBeLessThanOrEqual(Math.ceil(trees / 1000));
  });
}

// Containers only: the controls of a page have the sizes of its fonts.
test('the web backend lays containers out as the core does', async ({ page }) => {
  await load(page);
  const result = await page.evaluate(() => window.compare.runWeb(1, 200));
  expect(result).toEqual({ compared: 200, failed: null });
});
