// Dialogs as modal `dialog` elements: what has the focus, what is in front, and
// what a key does.
const { test, expect, load, mount, call, set, log, observe, expectFrame } = require('./helpers');

const owner = ['Window', { name: 'window', title: 'Files' },
  ['Column', { name: 'column', padding: [16, 16, 16, 16], gap: 8, align: 'start' },
    ['TextInput', { name: 'note', accessible_label: 'Note' }],
    ['Button', { name: 'below', text: 'Below' }],
    ['Button', { name: 'main', text: 'Main', primary: true }],
  ]];

async function start(page, options) {
  await load(page, options);
  await mount(page, owner, options);
  for (const button of ['below', 'main']) await call(page, 'on', `@${button}`, 'click');
}

// Builds a Dialog from a description, and opens it over the node `over`.
async function open(page, [name, properties, ...children], over = 'window') {
  await page.evaluate(
    async ([name, properties, children, over]) => {
      ids[name] = build(app, ['Dialog', properties, ...children]);
      app.open(ids[name], ids[over]);
      await turns();
    },
    [name, properties, children, over],
  );
}

const column = (...children) => ['Column', { padding: [12, 12, 12, 12], gap: 8 }, ...children];
const button = (name, properties = {}) => ['Button', { name, text: name, ...properties }];
const primary = (name) => button(name, { primary: true });

const focused = async (page, name) => (await observe(page, name)).focused;
const dialog = (page, title) => page.getByRole('dialog', { name: title });

async function listen(page, ...names) {
  for (const name of names) await call(page, 'on', `@${name}`, 'click');
}

// The buttons of an alert, "Cancel" first.
const alert = column(['Label', { text: 'Really?' }], button('cancel'), primary('delete'));

test('a Dialog is modal, shows its title and is named by it', async ({ page }) => {
  await start(page);
  await open(page, ['rename', { title: 'Rename', width: 320, height: 120 },
    column(['TextInput', { name: 'name' }], primary('ok'))]);
  const element = dialog(page, 'Rename');
  await expect(element).toBeVisible();
  await expect(element.getByRole('heading', { name: 'Rename' })).toBeVisible();
  expect(await element.evaluate((e) => e.matches(':modal'))).toBe(true);
  // Its size is that of the box of its child, under the title.
  expectFrame(await observe(page, 'rename'), [0, 0, 320, 120]);
  // In the middle of the page.
  const box = await element.boundingBox();
  const { width, height } = page.viewportSize();
  expect(Math.abs(box.x + box.width / 2 - width / 2)).toBeLessThan(2);
  expect(Math.abs(box.y + box.height / 2 - height / 2)).toBeLessThan(2);

  await set(page, 'rename', 'accessible_label', 'New name');
  await expect(dialog(page, 'New name')).toBeVisible();
  await set(page, 'rename', 'accessible_label', '');
  await set(page, 'rename', 'title', '');
  await expect(page.locator('.nv-title')).toBeHidden();
  expect(await page.locator('.nv-dialog').getAttribute('aria-labelledby')).toBeNull();
  // The title of a Dialog is not that of the page.
  expect(await page.title()).toBe('Files');
});

test('the primary button has a colour and its natural size', async ({ page }) => {
  await start(page);
  const background = (name) => page.getByRole('button', { name })
    .evaluate((e) => getComputedStyle(e).backgroundColor);
  expect(await background('Main')).toBe('rgb(0, 103, 216)');
  expect(await background('Below')).not.toBe('rgb(0, 103, 216)');
  const size = async () => (await observe(page, 'main')).frame.slice(2);
  const coloured = await size();
  await set(page, 'main', 'primary', false);
  expect(await size()).toEqual(coloured);
  expect(await background('Main')).toBe(await background('Below'));
});

for (const [scheme, backdrop] of [['light', 0.32], ['dark', 0.65]]) {
  test(`the page below is shaded in ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await start(page);
    await open(page, ['shade', { title: 'Shade' }, column(button('ok'))]);
    const colour = await dialog(page, 'Shade')
      .evaluate((e) => getComputedStyle(e, '::backdrop').backgroundColor);
    expect(Number(colour.match(/([\d.]+)\)$/)[1])).toBeCloseTo(backdrop, 2);
  });
}

test('the page below is inert', async ({ page }) => {
  await start(page);
  const below = await page.getByRole('button', { name: 'Below' }).boundingBox();
  await open(page, ['modal', { title: 'Modal', width: 40, height: 40 }, column(button('ok'))]);
  await listen(page, 'ok');
  await page.mouse.click(below.x + below.width / 2, below.y + below.height / 2);
  expect(await call(page, 'perform', '@below', 'click')).toContain('Dialog');
  expect(await log(page)).toEqual([]);
  expect(await call(page, 'perform', '@ok', 'click')).toBe('ok');
  expect(await log(page)).toEqual(['click ok']);
  await call(page, 'close', '@modal');
  await page.getByRole('button', { name: 'Below' }).click();
  expect(await log(page)).toEqual(['click below']);
});

test('the focus goes to the first control, and back', async ({ page }) => {
  await start(page);
  await call(page, 'focus', '@note');
  // A Button that has the focus presses itself, so the primary one gets it.
  await open(page, ['alert', { title: 'Alert' }, alert]);
  expect(await focused(page, 'delete')).toBe(true);
  expect(await focused(page, 'note')).toBe(false);
  expect(await focused(page, 'alert')).toBe(false);
  await call(page, 'close', '@alert');
  expect(await focused(page, 'note')).toBe(true);

  // Any other control takes it before the buttons.
  await open(page, ['rename', { title: 'Rename' },
    column(['TextInput', { name: 'name' }], button('cancel2'), primary('ok'))]);
  expect(await focused(page, 'name')).toBe(true);
  await call(page, 'destroy', '@rename');
  expect(await focused(page, 'note')).toBe(true);

  // Not to one that is disabled, and not to the primary one then.
  await open(page, ['disabled', { title: 'Disabled' },
    column(button('first', { enabled: false }), button('second'), button('third', { primary: true, enabled: false }))]);
  expect(await focused(page, 'second')).toBe(true);
});

test('the focus stays in the Dialog', async ({ page }) => {
  await start(page);
  await open(page, ['tab', { title: 'Tab' }, column(button('one'), button('two'))]);
  const seen = new Set();
  for (let press = 0; press < 6; press += 1) {
    await page.keyboard.press('Tab');
    seen.add(await page.evaluate(() => {
      const active = document.activeElement;
      if (active === document.body) return 'body';
      return active.shadowRoot?.activeElement?.textContent ?? 'outside';
    }));
  }
  // Chromium passes through the body on the way round, as through its own bars.
  expect([...seen].filter((name) => name !== 'body').sort()).toEqual(['one', 'two']);
});

test('Enter presses the primary button where no control takes it', async ({ page }) => {
  await start(page);
  await open(page, ['keys', { title: 'Keys' }, column(
    ['Checkbox', { name: 'box', text: 'box' }],
    ['Toggle', { name: 'switch', text: 'switch' }],
    ['Slider', { name: 'slider' }],
    ['TextInput', { name: 'input' }],
    ['Label', { text: 'some words' }],
    button('cancel'),
    primary('ok'))]);
  await listen(page, 'cancel', 'ok');
  for (const name of ['box', 'switch', 'slider']) await call(page, 'on', `@${name}`, 'change');
  for (const name of ['box', 'switch', 'slider', 'input']) {
    await call(page, 'focus', `@${name}`);
    await page.keyboard.press('Enter');
    expect(await log(page), name).toEqual(['click ok']);
  }
  // On nothing, which a click on words leaves behind.
  await page.getByText('some words').click();
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['click ok']);
  await page.evaluate(() => document.querySelector('nativane-app').shadowRoot.activeElement?.blur());
  expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['click ok']);

  // A button presses itself.
  await call(page, 'focus', '@cancel');
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['click cancel']);
  await call(page, 'focus', '@box');
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.press('Control+Enter');
  expect(await log(page)).toEqual([]);

  // A text input with a handler keeps it.
  await call(page, 'on', '@input', 'submit');
  await call(page, 'focus', '@input');
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['submit input']);
});

// The list of a `select` is no part of the page, and `:open` says whether it is there.
test('a Select keeps Enter and Escape while its list is open', async ({ page }) => {
  await start(page);
  await open(page, ['choice', { title: 'Choice' }, column(
    ['Select', { name: 'paper', options: ['A4', 'Letter'], value: 'A4' }], primary('ok'))]);
  await listen(page, 'ok');
  await call(page, 'on', '@paper', 'change');
  await call(page, 'on', '@choice', 'close_requested');
  expect(await focused(page, 'paper')).toBe(true);
  const list = page.locator('select:open');
  // Closed, it takes neither.
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['click ok']);
  await expect(list).toHaveCount(0);
  await page.keyboard.press('Escape');
  expect(await log(page)).toEqual(['close_requested choice']);

  await page.keyboard.press('Space');
  await expect(list).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(list).toHaveCount(0);
  expect(await log(page)).toEqual([]);
  await page.keyboard.press('Space');
  await expect(list).toHaveCount(1);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(list).toHaveCount(0);
  expect(await log(page)).toEqual(['change paper Letter']);
  // The next ones go to the Dialog again.
  await page.keyboard.press('Enter');
  await page.keyboard.press('Escape');
  expect(await log(page)).toEqual(['click ok', 'close_requested choice']);
});

test('a key that is held down counts once', async ({ page }) => {
  await start(page);
  await call(page, 'on', '@note', 'submit');
  const hold = async (key) => {
    for (let time = 0; time < 3; time += 1) await page.keyboard.down(key);
    await page.keyboard.up(key);
  };
  await call(page, 'focus', '@note');
  await hold('Enter');
  expect(await log(page)).toEqual(['submit note']);

  // The Dialog that the key has opened does not take it again.
  await open(page, ['rename', { title: 'Rename' },
    column(['TextInput', { name: 'name' }], primary('ok'))]);
  await listen(page, 'ok');
  await page.keyboard.down('Enter');
  expect(await log(page)).toEqual(['click ok']);
  await call(page, 'focus', '@name');
  await page.keyboard.down('Enter');
  await page.evaluate(() => document.querySelector('nativane-app').shadowRoot.activeElement.blur());
  await page.keyboard.down('Enter');
  await page.keyboard.up('Enter');
  expect(await log(page)).toEqual([]);
});

test('the second click of a double click presses no button of a Dialog that has come since', async ({ page }) => {
  await start(page);
  const click = async (clickCount) => {
    await page.mouse.down({ clickCount });
    await page.mouse.up({ clickCount });
  };
  // Where "delete" will be.
  await open(page, ['first', { title: 'Sure?' }, alert]);
  const box = await dialog(page, 'Sure?').getByRole('button', { name: 'delete' }).boundingBox();
  await call(page, 'perform', '@first', 'close');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await click(1);
  await open(page, ['alert', { title: 'Sure?' }, alert]);
  await listen(page, 'delete');
  await click(2);
  expect(await log(page)).toEqual([]);
  await click(1);
  expect(await log(page)).toEqual(['click delete']);
});

test('a held key presses no button again, also not in the Dialog that it has opened', async ({ page }) => {
  await start(page);
  await call(page, 'focus', '@below');
  // Enter presses when it goes down.
  await page.keyboard.down('Enter');
  expect(await log(page)).toEqual(['click below']);
  await open(page, ['alert', { title: 'Alert' }, alert]);
  await listen(page, 'cancel', 'delete');
  expect(await focused(page, 'delete')).toBe(true);
  for (let time = 0; time < 3; time += 1) await page.keyboard.down('Enter');
  await page.keyboard.up('Enter');
  expect(await log(page)).toEqual([]);
  // Held on the button itself, it presses once.
  for (let time = 0; time < 3; time += 1) await page.keyboard.down('Enter');
  await page.keyboard.up('Enter');
  expect(await log(page)).toEqual(['click delete']);
  await call(page, 'close', '@alert');

  // Space presses when it comes up. One that went down in the window below
  // and comes up in a Dialog presses nothing, also after it has repeated there.
  for (const [title, repeats] of [['Once', 0], ['Repeated', 3]]) {
    await call(page, 'focus', '@below');
    await page.keyboard.down('Space');
    await open(page, [title, { title }, column(button(`${title} cancel`), primary(`${title} ok`))]);
    await listen(page, `${title} ok`);
    expect(await focused(page, `${title} ok`)).toBe(true);
    for (let time = 0; time < repeats; time += 1) await page.keyboard.down('Space');
    await page.keyboard.up('Space');
    expect(await log(page), title).toEqual([]);
    // One that starts on the button presses it once, however long it is held.
    for (let time = 0; time < 3; time += 1) await page.keyboard.down('Space');
    await page.keyboard.up('Space');
    expect(await log(page), title).toEqual([`click ${title} ok`]);
    await call(page, 'close', `@${title}`);
  }
});

test('Enter on nothing in an application that is the page presses the button of its Window', async ({ page }) => {
  await start(page);
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['click main']);
});

test('Enter in a part of a page counts only while the focus is in the application', async ({ page }) => {
  await start(page, { body: '<div id="part" style="width: 400px; height: 300px"></div>', into: '#part' });
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual([]);
  await call(page, 'focus', '@note');
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['click main']);
});

test('Escape asks to close a Dialog, and the browser does not close it by itself', async ({ page }) => {
  await start(page);
  await call(page, 'on', '@window', 'close_requested');
  await call(page, 'focus', '@note');
  await page.keyboard.press('Escape');
  expect(await log(page)).toEqual([]);

  await open(page, ['kept', { title: 'Kept' }, column(['TextInput', { name: 'name' }])]);
  await call(page, 'on', '@kept', 'close_requested');
  const element = dialog(page, 'Kept');
  // Chromium closes a dialog on the second Escape, whatever `cancel` says.
  for (let time = 0; time < 3; time += 1) await page.keyboard.press('Escape');
  expect(await log(page)).toEqual(Array(3).fill('close_requested kept'));
  await page.evaluate(() => document.querySelector('nativane-app').shadowRoot.activeElement.blur());
  await page.keyboard.press('Escape');
  expect(await log(page)).toEqual(['close_requested kept']);
  await expect(element).toBeVisible();

  // Another way to ask, such as the back button of a phone.
  await element.evaluate((e) => e.requestClose());
  expect(await log(page)).toEqual(['close_requested kept']);
  await expect(element).toBeVisible();
  // Closed behind the back of the application.
  await element.evaluate((e) => e.close());
  await expect(element).toBeVisible();
  expect(await element.evaluate((e) => e.matches(':modal'))).toBe(true);
  expect(await log(page)).toEqual([]);

  // Held down, it asks once.
  for (let time = 0; time < 3; time += 1) await page.keyboard.down('Escape');
  await page.keyboard.up('Escape');
  expect(await log(page)).toEqual(['close_requested kept']);

  // Without a handler it closes.
  await open(page, ['plain', { title: 'Plain' }, column(button('ok'))]);
  await call(page, 'on', '@plain', 'closed');
  await page.keyboard.press('Escape');
  expect(await log(page)).toEqual(['closed plain']);
  await expect(dialog(page, 'Plain')).toHaveCount(0);
  expect(await focused(page, 'name')).toBe(true);
});

test('a Dialog follows its visibility and that of its owner', async ({ page }) => {
  await start(page);
  await set(page, 'window', 'visible', false);
  await open(page, ['first', { title: 'First' }, column(button('one'))]);
  await open(page, ['second', { title: 'Second' }, column(button('two'))], 'first');
  const shown = async (first, second) => {
    await expect(dialog(page, 'First')).toBeVisible({ visible: first });
    await expect(dialog(page, 'Second')).toBeVisible({ visible: second });
  };
  await shown(false, false);
  await set(page, 'window', 'visible', true);
  await shown(true, true);
  expect(await focused(page, 'two')).toBe(true);
  await set(page, 'first', 'visible', false);
  await shown(false, false);
  expect(await observe(page, 'two')).toBeNull();
  // Nothing is modal, so the window can be operated.
  expect(await call(page, 'perform', '@below', 'click')).toBe('ok');
  await set(page, 'first', 'visible', true);
  await shown(true, true);
  await set(page, 'second', 'visible', false);
  await shown(true, false);
  expect(await focused(page, 'one')).toBe(true);
});

// Whether the node's button is the one under the pointer in its place.
const isOnTop = (page, name) => page.getByRole('button', { name }).evaluate((e) => {
  const box = e.getBoundingClientRect();
  return e.getRootNode().elementFromPoint(box.x + box.width / 2, box.y + box.height / 2) === e;
});

test('a Dialog that is shown again stays behind the later ones', async ({ page }) => {
  await start(page);
  await call(page, 'focus', '@note');
  const size = { width: 200, height: 80 };
  await open(page, ['first', { title: 'First', ...size }, column(button('one'))]);
  await open(page, ['second', { title: 'Second', ...size }, column(button('two'))]);
  await set(page, 'first', 'visible', false);
  await set(page, 'first', 'visible', true);
  expect(await isOnTop(page, 'two')).toBe(true);
  expect(await focused(page, 'two')).toBe(true);
  expect(await call(page, 'perform', '@one', 'click')).toContain('Dialog');
  await call(page, 'close', '@second');
  expect(await focused(page, 'one')).toBe(true);
  await call(page, 'close', '@first');
  expect(await focused(page, 'note')).toBe(true);
});

test('a ScrollView in a Dialog keeps its position when the Dialog is shown again', async ({ page }) => {
  await start(page);
  const lines = Array.from({ length: 20 }, (_, line) => ['Label', { text: `line ${line}` }]);
  await open(page, ['long', { title: 'Long', height: 200 },
    column(['ScrollView', { name: 'view', grow: 1 }, ['Column', {}, ...lines]])]);
  const scroller = page.locator('.nv-scroller');
  await scroller.evaluate((e) => { e.scrollTop = 50; });
  await set(page, 'long', 'visible', false);
  await set(page, 'long', 'visible', true);
  expect(await scroller.evaluate((e) => e.scrollTop)).toBe(50);
  expectFrame(await observe(page, 'long'), [0, 0, (await observe(page, 'long')).frame[2], 200]);
});

test('a Dialog is never smaller than its content, and fits a page that is narrower', async ({ page }) => {
  await start(page);
  await open(page, ['small', { title: 'A title that is far longer than the Dialog is wide', width: 20, height: 20 },
    column(button('wide enough', {}), button('another'))]);
  const small = await observe(page, 'small');
  const wide = await observe(page, 'wide enough');
  expect(small.frame[2]).toBeCloseTo(wide.frame[2] + 24, 0);
  expect(small.frame[3]).toBeGreaterThan(2 * wide.frame[3]);
  await call(page, 'destroy', '@small');

  await open(page, ['broad', { title: 'Broad', width: 600 },
    column(['Label', { text: 'words that can wrap '.repeat(8), wrap: true }])]);
  await page.setViewportSize({ width: 320, height: 500 });
  const element = dialog(page, 'Broad');
  const box = await element.boundingBox();
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(320);
  // The content goes with the page.
  expect((await observe(page, 'broad')).frame[2]).toBeLessThanOrEqual(320);
  // What cannot get narrower is scrolled.
  await set(page, 'broad', 'width', 'auto');
  await open(page, ['rigid', { title: 'Rigid' }, column(button('x'.repeat(80)))]);
  const rigid = dialog(page, 'Rigid');
  expect((await rigid.boundingBox()).width).toBeLessThanOrEqual(320);
  expect(await rigid.evaluate((e) => e.scrollWidth > e.clientWidth)).toBe(true);
});

test('a widget of the page in a Dialog takes the focus, Enter and what it wants of Escape', async ({ page }) => {
  await start(page);
  await open(page, ['native', { title: 'Native' },
    column(['NativeHost', { name: 'host' }], primary('ok'))]);
  await listen(page, 'ok');
  await call(page, 'on', '@native', 'close_requested');
  await page.evaluate(async () => {
    const area = document.createElement('textarea');
    area.setAttribute('aria-label', 'Area');
    area.addEventListener('keydown', (event) => {
      if (event.key === 'Escape' && area.value) {
        event.preventDefault();
        area.value = '';
      }
    });
    app.attach(ids.host, area);
    await turns();
  });
  // The content came after the Dialog.
  await set(page, 'native', 'visible', false);
  await set(page, 'native', 'visible', true);
  expect(await focused(page, 'host')).toBe(true);
  const area = page.getByRole('textbox', { name: 'Area' });
  await area.pressSequentially('a');
  await area.press('Enter');
  await expect(area).toHaveValue('a\n');
  await area.press('Escape');
  await expect(area).toHaveValue('');
  expect(await log(page)).toEqual([]);
  await area.press('Escape');
  expect(await log(page)).toEqual(['close_requested native']);
});

test('the rest of a page is inert while an application in a part of it has a Dialog open', async ({ page }) => {
  const body = '<button id="page">Page</button><div id="part" style="width: 400px; height: 300px"></div>';
  await start(page, { body, into: '#part' });
  await page.evaluate(() => {
    window.pageClicks = 0;
    document.getElementById('page').addEventListener('click', () => { window.pageClicks += 1; });
  });
  const at = await page.locator('#page').boundingBox();
  const click = () => page.mouse.click(at.x + 5, at.y + 5);
  await open(page, ['modal', { title: 'Modal' }, column(button('ok'))]);
  await click();
  expect(await page.evaluate(() => window.pageClicks)).toBe(0);
  // Taking the application off the page frees it.
  await call(page, 'unmount');
  await click();
  expect(await page.evaluate(() => window.pageClicks)).toBe(1);
});

test('an application that the page hides has no modal Dialog, and takes no key for it', async ({ page }) => {
  const body = '<button id="page">Page</button>'
    + '<div id="router"><div id="part" style="width: 400px; height: 300px"></div></div>';
  await start(page, { body, into: '#part' });
  await page.evaluate(() => {
    window.pageClicks = 0;
    document.getElementById('page').addEventListener('click', () => { window.pageClicks += 1; });
  });
  await open(page, ['modal', { title: 'Modal' }, column(['TextInput', { name: 'name' }], primary('ok'))]);
  await listen(page, 'ok');
  await call(page, 'on', '@modal', 'close_requested');
  // Kept, as no selector finds what is taken out of the document.
  await page.evaluate(() => {
    window.kept = {
      router: document.getElementById('router'),
      part: document.getElementById('part'),
      dialog: document.querySelector('nativane-app').shadowRoot.querySelector('dialog'),
    };
  });
  const isOpen = () => page.evaluate(() => kept.dialog.open);
  const isModal = () => page.evaluate(() => kept.dialog.matches(':modal'));
  const keys = async () => {
    // The focus goes to the body, as the browser does it for what is hidden.
    await page.evaluate(() => document.querySelector('nativane-app')?.shadowRoot.activeElement?.blur());
    await page.keyboard.press('Enter');
    await page.keyboard.press('Escape');
    return log(page);
  };
  const clickPage = async () => {
    const at = await page.locator('#page').boundingBox();
    await page.mouse.click(at.x + 5, at.y + 5);
    return page.evaluate(() => window.pageClicks);
  };

  for (const [hide, show] of [
    ["kept.router.style.display = 'none'", "kept.router.style.display = ''"],
    ['kept.part.remove()', 'kept.router.append(kept.part)'],
  ]) {
    await page.evaluate(hide);
    // At once, while the Dialog may still be modal.
    expect(await keys(), hide).toEqual([]);
    // It is closed when the browser has seen that the element has no size.
    await expect.poll(isOpen, hide).toBe(false);
    await expect.poll(clickPage, hide).toBeGreaterThan(0);
    await page.evaluate(() => { window.pageClicks = 0; });
    await page.evaluate(show);
    await expect.poll(isModal, show).toBe(true);
    expect(await focused(page, 'name'), show).toBe(true);
    expect(await clickPage(), show).toBe(0);
  }
});

test('the Dialog that is in front of the page takes the keys, of whichever application', async ({ page }) => {
  await start(page);
  // A second application, mounted after the first, with a Window of its own.
  // Its nodes have names of their own, as their numbers are those of the first.
  await page.evaluate(async () => {
    window.second = new Fixture();
    window.buildSecond = (tree, parent) => {
      const first = window.ids;
      window.ids = window.others ??= {};
      const node = build(second, tree, parent);
      window.ids = first;
      return node;
    };
    const other = buildSecond(['Window', { name: 'window' },
      ['Column', {}, ['Button', { name: 'main', text: 'Other', primary: true }]]]);
    second.on(others.main, 'click');
    window.otherWindow = other;
    await turns();
  });
  const logs = async () => [await log(page), await page.evaluate(() => second.log())];
  const enter = async () => {
    await page.evaluate(() => {
      for (const element of document.querySelectorAll('nativane-app')) {
        element.shadowRoot.activeElement?.blur();
      }
    });
    await page.keyboard.press('Enter');
    return logs();
  };
  const openSecond = () => page.evaluate(async () => {
    window.secondDialog = buildSecond(['Dialog', { title: 'Second' },
      ['Column', {}, ['Button', { name: 'ok', text: 'second ok', primary: true }]]]);
    second.on(others.ok, 'click');
    second.open(secondDialog, otherWindow);
    await turns();
  });

  // The page is inert for the first one's Window too.
  await openSecond();
  const [first, other] = await enter();
  expect(first).toEqual([]);
  expect(other).toHaveLength(1);
  await page.evaluate(async () => { second.close(secondDialog); await turns(); });

  // Its Dialog is behind that of the second one, whose listener came later.
  await open(page, ['first', { title: 'First' }, column(primary('first ok'))]);
  await listen(page, 'first ok');
  await openSecond();
  const [behind, front] = await enter();
  expect(behind).toEqual([]);
  expect(front).toHaveLength(1);
  await page.evaluate(async () => { second.close(secondDialog); await turns(); });
  const [now, gone] = await enter();
  expect(now).toEqual(['click first ok']);
  expect(gone).toEqual([]);
});
