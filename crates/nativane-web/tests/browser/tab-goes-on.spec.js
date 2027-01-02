// Where Tab goes on once the control with the focus cannot have it any more: from the place
// where it was, and the focus is nowhere until then. The browser does all of it.
const { test, expect, load, mount, call, set, observe } = require('./helpers');

const FIELDS = ['first', 'before', 'after', 'last'];

const LOSSES = {
  disabled: (page) => set(page, 'lost', 'enabled', false),
  hidden: (page) => set(page, 'lost', 'visible', false),
  destroyed: (page) => call(page, 'destroy', '@lost'),
  'disabled around it': (page) => set(page, 'group', 'enabled', false),
  'hidden around it': (page) => set(page, 'group', 'visible', false),
  'destroyed around it': (page) => call(page, 'destroy', '@group'),
  'detached around it': (page) => call(page, 'detach', '@group'),
};

// A page with fields, and one more of `kind` between them, in a group, with the focus.
async function start(page, kind) {
  const field = (name) => ['TextInput', { name }];
  await load(page);
  await mount(page, ['Window', {}, ['Column', { name: 'column' },
    field('first'), field('before'),
    ['Column', { name: 'group' }, [kind, kind === 'Button' ? { name: 'lost', text: 'Start' } : { name: 'lost' }]],
    field('after'), field('last')]]);
  await call(page, 'focus', '@lost');
  expect((await observe(page, 'lost')).focused).toBe(true);
}

async function focused(page) {
  for (const name of FIELDS) {
    if ((await observe(page, name)).focused) return name;
  }
  return 'nobody';
}

for (const kind of ['Button', 'TextInput']) {
  for (const [how, lose] of Object.entries(LOSSES)) {
    for (const [key, target] of [['Tab', 'after'], ['Shift+Tab', 'before']]) {
      test(`${key} goes on from a ${kind} that was ${how}`, async ({ page }) => {
        await start(page, kind);
        await lose(page);
        expect(await focused(page)).toBe('nobody');
        await page.keyboard.press(key);
        expect(await focused(page)).toBe(target);
      });
    }
  }
}

for (const [key, target] of [['Tab', 'after'], ['Shift+Tab', 'first']]) {
  test(`${key} goes on from there after a Dialog that came and went`, async ({ page }) => {
    await start(page, 'Button');
    await call(page, 'focus', '@before');
    await set(page, 'before', 'enabled', false);
    await set(page, 'lost', 'enabled', false);
    await page.evaluate(async () => {
      const field = (name) => ['TextInput', { name }];
      build(app, ['Dialog', { name: 'dialog' }, ['Column', {}, field('one'), field('two'), field('three')]]);
      app.open(ids.dialog, ids.window);
      await turns();
    });
    expect((await observe(page, 'one')).focused).toBe(true);
    await call(page, 'focus', '@two');
    await set(page, 'two', 'visible', false);
    await page.keyboard.press('Tab');
    expect((await observe(page, 'three')).focused).toBe(true);
    await call(page, 'destroy', '@dialog');
    expect(await focused(page)).toBe('nobody');
    await page.keyboard.press(key);
    expect(await focused(page)).toBe(target);
  });
}

// A List of 1000 rows with two fields in each, of which 5 are in view.
async function startList(page) {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['TextInput', { name: 'before' }],
    ['List', { name: 'list', accessible_label: 'Tasks', width: 300, height: 200, row_height: 40 }],
    ['TextInput', { name: 'after' }]]]);
  await page.evaluate(async () => {
    app.list_records(ids.list, 1000, (n, list) => build(app, ['Row', {},
      ['TextInput', { name: `one${n}` }], ['TextInput', { name: `two${n}` }]], list));
    await turns();
  });
  await expect.poll(async () => (await observe(page, 'two4'))?.at[1] > 0).toBe(true);
}

const hasFocus = (page, name) => expect.poll(async () => (await observe(page, name))?.focused).toBe(true);

test('in a List Tab goes on in the rows', async ({ page }) => {
  await startList(page);
  for (const [lost, back, forward] of [['one0', 'list', 'two0'], ['two1', 'one1', 'one2'], ['two4', 'one4', 'after']]) {
    for (const [key, target] of [['Shift+Tab', back], ['Tab', forward]]) {
      await call(page, 'focus', `@${lost}`);
      await hasFocus(page, lost);
      await set(page, lost, 'enabled', false);
      await page.keyboard.press(key);
      await hasFocus(page, target);
      await set(page, lost, 'enabled', true);
    }
  }
});

for (const [key, target] of [['Shift+Tab', 'list'], ['Tab', 'one500']]) {
  test(`${key} goes on in view from a row that is far away`, async ({ page }) => {
    await startList(page);
    await call(page, 'focus', '@two0');
    await set(page, 'two0', 'enabled', false);
    await page.getByRole('list', { name: 'Tasks' }).evaluate((list) => { list.scrollTop = 500 * 40; });
    await expect.poll(async () => page.evaluate(() => ids.one500 !== undefined)).toBe(true);
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await page.keyboard.press(key);
    await hasFocus(page, target);
  });
}
