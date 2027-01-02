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
