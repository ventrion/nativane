const { test, expect, load, mount, call, set, log, observe, expectFrame } = require('./helpers');

// A page that does what it can to change the layout of others.
const hostile = `
  button { margin: 8px; padding: 30px; min-width: 300px; }
  * { box-sizing: content-box !important; margin: 3px; line-height: 50px; letter-spacing: 4px; }
  *::before, *::after { content: "hostile"; }
  label { display: block !important; }
  input { width: 500px !important; border: 10px solid red; }
  div { padding: 17px !important; display: inline !important; }
  body { font-size: 40px; text-transform: uppercase; }
  nativane-app { margin: 50px !important; display: none !important; height: 7px !important; }
  nativane-app { direction: rtl !important; visibility: hidden !important; pointer-events: none !important; }
  html, body, main { direction: rtl; unicode-bidi: bidi-override; writing-mode: vertical-rl; }
  main { text-align: right; text-indent: 40px; white-space: nowrap; word-spacing: 20px; }
`;

// Every frame follows from explicit sizes by the rules of section 5.
const tree = [
  'Window',
  {},
  [
    'Column',
    { name: 'column', padding: [10, 10, 10, 10], gap: 8 },
    ['Button', { name: 'button', text: 'One', width: 100, height: 30 }],
    ['TextInput', { name: 'input', width: 120, height: 26 }],
    ['Checkbox', { name: 'checkbox', text: 'Check', width: 90, height: 20 }],
    ['Label', { name: 'label', text: 'text', width: 70, height: 20 }],
    [
      'Row',
      { name: 'row', width: 300, height: 40, gap: 10, justify: 'space_between', align: 'center' },
      ['Button', { name: 'a', width: 50, height: 20 }],
      ['Button', { name: 'b', width: 50, height: 30, align_self: 'end' }],
      ['Button', { name: 'c', width: 50, height: 20 }],
    ],
    ['Row', { name: 'grown', width: 200, height: 20 },
      ['Column', { name: 'one', grow: 1, width: 40, height: 20 }],
      ['Column', { name: 'three', grow: 3, width: 40, height: 20 }],
    ],
    ['Column', { name: 'ends', width: 200, align: 'end' },
      ['Column', { name: 'right', width: 40, height: 10 }],
      ['Column', { name: 'stretched', align_self: 'stretch', height: 10, max_width: 150 }],
      ['Column', { name: 'atleast', width: 10, min_width: 30, height: 40, max_height: 10 }],
    ],
  ],
];

const frames = {
  button: [10, 10, 100, 30],
  input: [10, 48, 120, 26],
  checkbox: [10, 82, 90, 20],
  label: [10, 110, 70, 20],
  row: [10, 138, 300, 40],
  a: [0, 10, 50, 20],
  b: [125, 10, 50, 30],
  c: [250, 10, 50, 20],
  grown: [10, 186, 200, 20],
  // 120 pixels are free: a quarter and three quarters of them.
  one: [0, 0, 70, 20],
  three: [70, 0, 130, 20],
  ends: [10, 214, 200, 30],
  right: [160, 0, 40, 10],
  stretched: [0, 10, 150, 10],
  atleast: [170, 20, 30, 10],
};

for (const [title, options, into] of [
  ['in the body', {}, undefined],
  ['in an element of a foreign page with hostile styles', {
    style: hostile,
    body: '<h1>Theirs</h1><main dir="rtl" id="app" style="width: 600px; height: 400px"></main><button id="theirs">x</button>',
  }, '#app'],
]) {
  test(`frames follow section 5 ${title}`, async ({ page }) => {
    await load(page, options);
    await mount(page, tree, { into });
    for (const [name, frame] of Object.entries(frames)) {
      expectFrame(await observe(page, name), frame);
    }
    const size = into ? [600, 400] : [1280, 720];
    expectFrame(await observe(page, 'window'), [0, 0, ...size]);
    // The only child of a Window fills it.
    expectFrame(await observe(page, 'column'), [0, 0, ...size]);
    expect((await observe(page, 'b')).at).toEqual([135, 148]);
  });
}

// What the page hides or takes out of use stays so.
for (const [how, container] of [
  ['hidden', 'style="visibility: hidden; pointer-events: none"'],
  ['only invisible', 'style="visibility: hidden"'],
  ['only closed to the pointer', 'style="pointer-events: none"'],
  ['inert by its style', 'style="interactivity: inert"'],
  ['inert by its attribute', 'inert'],
]) {
  test(`an application in a container that is ${how} stays so`, async ({ page }) => {
    await load(page, { body: `<div ${container}><div id="app" style="height: 100px"></div></div>` });
    await mount(page, ['Window', {}, ['Column', {}, ['Button', { name: 'button', text: 'ours' }]]], { into: '#app' });
    await call(page, 'on', '@button', 'click');
    const box = await page.locator('button').boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    expect(await log(page)).toEqual([]);
    if (how.includes('visib') || how === 'hidden') {
      await expect(page.locator('button')).toBeHidden();
      expect(await observe(page, 'button')).toBeNull();
    }
    // An action does only what the user can do, and `pointer-events` leaves
    // the keyboard.
    if (how !== 'only closed to the pointer') {
      expect(await call(page, 'perform', '@button', 'click')).toContain('not shown');
      expect(await log(page)).toEqual([]);
    }
  });
}

// How a page switches an application off: `inert` on a container. A disabled
// `<fieldset>` does not reach into the shadow root.
test('the page switches an application off with inert, and on again', async ({ page }) => {
  await load(page, { body: '<fieldset disabled><div id="outer"><div id="app" style="height: 100px"></div></div></fieldset>' });
  await mount(page, ['Window', { name: 'window' }, ['Column', {},
    ['Button', { name: 'button', text: 'ours' }],
    ['Checkbox', { name: 'checkbox', text: 'Agree' }],
    ['TextInput', { name: 'input' }],
  ]], { into: '#app' });
  await call(page, 'on', '@button', 'click');
  await call(page, 'on', '@checkbox', 'change');
  await call(page, 'on', '@input', 'change');
  await call(page, 'on', '@input', 'submit');
  await call(page, 'on', '@window', 'close_requested');
  const actions = [
    ['button', 'click'], ['checkbox', 'toggle'], ['checkbox', 'click'],
    ['input', 'set_value', 'typed'], ['input', 'submit'], ['input', 'focus'], ['window', 'close'],
  ];
  const inert = (on) => page.evaluate((on) => {
    document.getElementById('outer').inert = on;
  }, on);
  const click = async () => {
    const box = await page.locator('button').boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  };

  await inert(true);
  await click();
  for (const [name, ...action] of actions) {
    expect(await call(page, 'perform', `@${name}`, ...action), `${name} ${action}`).toContain('not shown');
  }
  expect(await log(page)).toEqual([]);

  // The fieldset alone takes nothing out of use.
  await inert(false);
  await click();
  expect(await call(page, 'perform', '@button', 'click')).toBe('ok');
  expect(await log(page)).toEqual(['click button', 'click button']);
});

// A modal dialog is not inert, whatever it is in.
test('perform acts in a modal dialog inside an inert container', async ({ page }) => {
  await load(page, { body: '<div inert><dialog><div id="app"></div></dialog></div>' });
  await mount(page, ['Window', {}, ['Column', {}, ['Button', { name: 'button', text: 'ours' }]]], { into: '#app' });
  await call(page, 'on', '@button', 'click');
  await page.evaluate(() => document.querySelector('dialog').showModal());
  await page.locator('button').click();
  expect(await call(page, 'perform', '@button', 'click')).toBe('ok');
  expect(await log(page)).toEqual(['click button', 'click button']);
});

test('a button does not shrink below its text', async ({ page }) => {
  await load(page);
  const button = (name) => ['Button', { name, text: 'A rather long label' }];
  await mount(page, ['Window', {}, ['Column', {},
    ['Row', { width: 500 }, button('free')],
    ['Row', { width: 60 }, button('narrow')],
  ]]);
  const natural = (await observe(page, 'free')).frame[2];
  expect(natural).toBeGreaterThan(100);
  expect((await observe(page, 'narrow')).frame[2]).toBeCloseTo(natural, 0);
});

test('the page keeps its own styles and title beside an embedded application', async ({ page }) => {
  await load(page, {
    style: 'button { margin: 8px }',
    body: '<button id="theirs">x</button><div id="app" style="height: 200px"></div>',
  });
  const before = await page.locator('#theirs').boundingBox();
  const title = await page.title();
  await mount(page, ['Window', { title: 'Embedded' }, ['Button', { text: 'ours' }]], { into: '#app' });
  expect(await page.locator('#theirs').boundingBox()).toEqual(before);
  expect(await page.title()).toBe(title);
  await expect(page.getByRole('region', { name: 'Embedded' })).toBeVisible();
  expect(await page.evaluate(() => [document.body.style.cssText, document.documentElement.style.cssText]))
    .toEqual(['', '']);
});

test('an application in the body owns the page until it is unmounted', async ({ page }) => {
  await load(page);
  const style = () => page.evaluate(() => [
    getComputedStyle(document.body).margin,
    getComputedStyle(document.documentElement).colorScheme,
  ]);
  await mount(page, ['Window', { title: 'Mine' }, ['Column']]);
  expect(await page.title()).toBe('Mine');
  expect(await style()).toEqual(['0px', 'light dark']);
  await call(page, 'unmount');
  expect(await page.title()).toBe('nativane');
  expect(await style()).toEqual(['8px', 'normal']);
  await expect(page.locator('nativane-app')).toHaveCount(0);
});

// Two applications in the body share what the first one found.
for (const [order, first, second] of [['in the order of mounting', 0, 1], ['in the reverse order', 1, 0]]) {
  for (const margin of ['margin-left: 5px !important; margin-top: 7px', 'margin: var(--gap) !important']) {
    test(`two applications in the body give the page back, unmounted ${order}, with ${margin}`, async ({ page }) => {
      await load(page, { style: ':root { --gap: 3px }' });
      await page.evaluate((margin) => {
        document.body.style.cssText = margin;
        document.title = 'theirs';
      }, margin);
      const theirs = () => page.evaluate(() => [
        document.title,
        ['top', 'right', 'bottom', 'left'].map((side) => [
          document.body.style.getPropertyValue(`margin-${side}`),
          document.body.style.getPropertyPriority(`margin-${side}`),
        ]),
        document.body.style.margin,
        getComputedStyle(document.body).margin,
        getComputedStyle(document.documentElement).colorScheme,
      ]);
      const before = await theirs();
      await page.evaluate(async () => {
        window.apps = ['one', 'two'].map((title) => {
          const app = new Fixture();
          window.ids = {};
          build(app, ['Window', { title }]);
          return app;
        });
        await turns();
      });
      const unmount = (index) => page.evaluate((index) => apps[index].unmount(), index);
      await unmount(first);
      expect((await theirs()).slice(3)).toEqual(['0px', 'light dark']);
      await unmount(second);
      expect(await theirs()).toEqual(before);
    });
  }
}

test('the title is that of the application left that set one last', async ({ page }) => {
  await load(page);
  const theirs = await page.title();
  await page.evaluate(async () => {
    window.apps = [];
    window.windows = [];
    window.open = async (index, properties) => {
      apps[index] = new Fixture();
      window.ids = {};
      windows[index] = build(apps[index], ['Window', properties]);
      await turns();
    };
    for (const [index, properties] of [{ title: 'one' }, { title: 'two' }, {}].entries()) {
      await open(index, properties);
    }
  });
  const unmount = (index) => page.evaluate((index) => apps[index].unmount(), index);
  expect(await page.title()).toBe('two');
  await unmount(1);
  expect(await page.title()).toBe('one');

  await page.evaluate(async () => {
    await open(1, { title: 'two' });
    apps[0].set(windows[0], 'title', 'uno');
    await turns();
  });
  expect(await page.title()).toBe('uno');
  await unmount(0);
  expect(await page.title()).toBe('two');
  // The one that is left has set none.
  await unmount(1);
  expect(await page.title()).toBe(theirs);
  await unmount(2);
  expect(await page.title()).toBe(theirs);
});

test('a body that replaces another is owned too', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column']]);
  await page.evaluate(async () => {
    document.body = document.createElement('body');
    window.next = new Fixture();
    await turns();
  });
  const margin = () => page.evaluate(() => getComputedStyle(document.body).margin);
  expect(await margin()).toBe('0px');
  await call(page, 'unmount');
  await page.evaluate(() => next.unmount());
  expect(await margin()).toBe('8px');
});

test('colours follow the color-scheme of the element', async ({ page }) => {
  await load(page, { body: '<div id="app" style="color-scheme: dark"></div>' });
  await mount(page, ['Window', {}, ['Label', { text: 'text' }]], { into: '#app' });
  await expect(page.locator('.nv-label')).toHaveCSS('color', 'rgb(255, 255, 255)');
});

test('there is no absolute positioning and no canvas', async ({ page }) => {
  await load(page);
  await mount(page, tree);
  const found = await page.evaluate(() =>
    [...document.querySelector('nativane-app').shadowRoot.querySelectorAll('*')]
      .filter((element) => element.localName === 'canvas' || getComputedStyle(element).position !== 'static')
      .length);
  expect(found).toBe(0);
});

test('a label keeps spaces and empty lines, and wraps only if it may', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['Label', { name: 'empty' }],
    ['Label', { name: 'lines', text: 'a\n' }],
    ['Label', { name: 'spaced', text: 'a    a' }],
    ['Label', { name: 'single', text: 'a a' }],
    ['Label', { name: 'wrapped', text: 'word word word word', width: 60 }],
    ['Label', { name: 'unwrapped', text: 'word word word word', width: 60, wrap: false }],
  ]]);
  const height = async (name) => (await observe(page, name)).frame[3];
  const width = async (name) => (await observe(page, name)).frame[2];
  expect(await width('empty')).toBe(0);
  expect(await height('empty')).toBe(20);
  expect(await height('lines')).toBe(40);
  expect(await width('spaced')).toBeGreaterThan((await width('single')) + 8);
  expect(await height('wrapped')).toBeGreaterThanOrEqual(60);
  expect(await height('unwrapped')).toBe(20);
  expect((await observe(page, 'unwrapped')).content[0]).toBeGreaterThan(100);
});

test('invisible nodes take no space, and no gap', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { gap: 10 },
    ['Button', { height: 30 }],
    ['Row', { name: 'row', height: 30 }, ['Button', { name: 'inner' }]],
    ['Button', { name: 'last', height: 30 }],
  ]]);
  await set(page, 'row', 'visible', false);
  expect(await observe(page, 'row')).toBeNull();
  expect(await observe(page, 'inner')).toBeNull();
  expect((await observe(page, 'last')).frame[1]).toBe(40);
  await set(page, 'row', 'visible', true);
  expect((await observe(page, 'last')).frame[1]).toBe(80);
  await set(page, 'window', 'visible', false);
  expect(await observe(page, 'window')).toBeNull();
});

test('the tree can be reordered and moved, and keeps the focus', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { name: 'column' },
    ['TextInput', { name: 'input', value: 'hello', height: 30 }],
    ['Button', { height: 30 }],
    ['Row', { name: 'row' }],
  ]]);
  const input = page.locator('input');
  await input.click();
  await input.press('Home');
  await input.press('ArrowRight');
  await call(page, 'insert', '@column', '@input', 2);
  expect((await observe(page, 'input')).frame[1]).toBe(30);
  await expect(input).toBeFocused();
  await call(page, 'append', '@row', '@input');
  await page.keyboard.type('X');
  await expect(input).toHaveValue('hXello');
  await call(page, 'detach', '@input');
  await expect(input).toHaveCount(0);
  expect(await observe(page, 'input')).toBeNull();
});

test('only the child of a window has its grow and shrink set aside', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { name: 'column' }, ['Column', { name: 'inner', height: 10 }]]]);
  const factors = () => page.locator('.nv-column').last()
    .evaluate((element) => [element.style.flexGrow, element.style.flexShrink]);
  expect(await factors()).toEqual(['0', '1']);
  await call(page, 'detach', '@inner');
  await call(page, 'destroy', '@column');
  await call(page, 'append', '@window', '@inner');
  expect(await factors()).toEqual(['0', '0']);
});

// A Button and a TextInput have a border and a padding, which CSS leaves out
// when it shares space; section 5 counts them like the rest of the control.
test('a control with a border shares space by its whole size, and fills its frame', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['Row', { width: 440 },
      ['Button', { name: 'button', width: 300 }],
      ['Column', { width: 300 }]],
    ['Row', { width: 440 },
      ['TextInput', { name: 'input', width: 300 }],
      ['Column', { width: 300 }]],
    ['Row', { width: 300, height: 60, align: 'stretch' },
      ['Button', { name: 'high', width: 100 }],
      ['TextInput', { name: 'highInput', width: 100 }]],
    ['Column', { width: 300, align: 'stretch' },
      ['Button', { name: 'wide', height: 50 }],
      ['TextInput', { name: 'wideInput' }]],
    // Smaller than its border and padding, which it cannot be.
    ['Row', { width: 300 },
      ['Button', { name: 'none', width: 0, min_width: 0 }],
      ['Column', { name: 'beside', width: 10, height: 10 }]],
  ]]);
  // x, y, width and height; NaN stands for what is not of interest.
  const size = async (name) => (await observe(page, name)).frame.slice(2);
  expect((await size('button'))[0]).toBeCloseTo(220, 1);
  expect((await size('input'))[0]).toBeCloseTo(220, 1);
  for (const name of ['high', 'highInput']) expect(await size(name)).toEqual([100, 60]);
  expect(await size('wide')).toEqual([300, 50]);
  expect((await size('wideInput'))[0]).toBe(300);
  expect((await size('none'))[0]).toBeGreaterThan(0);
  expect((await observe(page, 'beside')).frame[0]).toBe(0);
});
