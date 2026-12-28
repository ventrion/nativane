// A Message as a modal `dialog` element with buttons of its own: how it looks, what
// answers it, and that it is answered once.
const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const owner = ['Window', { name: 'window', title: 'Files' },
  ['Column', { name: 'column', padding: [16, 16, 16, 16], gap: 8, align: 'start' },
    ['TextInput', { name: 'note', accessible_label: 'Note' }],
    ['Button', { name: 'delete', text: 'Delete…' }],
  ]];

const three = { title: 'Save the changes?', text: 'They are lost otherwise.',
  confirm: 'Save', reject: "Don't save", cancel: 'Cancel' };

async function start(page, options) {
  await load(page, options);
  await mount(page, owner, options);
  await call(page, 'on', '@delete', 'click');
}

// Opens a Message over the window, whose answers are logged.
async function ask(page, name, properties) {
  await page.evaluate(async ([name, properties]) => {
    ids[name] = build(app, ['Message', properties]);
    app.open(ids[name], ids.window);
    await turns();
  }, [name, properties]);
  for (const answer of ['confirm', 'reject', 'cancel']) {
    await call(page, 'on', `@${name}`, answer);
  }
}

const message = (page) => page.getByRole('alertdialog');
const button = (page, name) => message(page).getByRole('button', { name, exact: true });

test('a Message has a name, a description and the buttons with a text', async ({ page }) => {
  await start(page);
  await ask(page, 'ask', three);
  const element = page.getByRole('alertdialog', { name: three.title });
  await expect(element).toBeVisible();
  await expect(element).toHaveAccessibleDescription(three.text);
  expect(await element.evaluate((e) => e.matches(':modal'))).toBe(true);
  // The one that confirms is the last, and has the focus.
  await expect(element.getByRole('button')).toHaveText(['Cancel', "Don't save", 'Save']);
  await expect(button(page, 'Save')).toBeFocused();

  // It changes while it is open.
  await set(page, 'ask', 'confirm', 'Save (5)');
  await set(page, 'ask', 'reject', '');
  await expect(element.getByRole('button')).toHaveText(['Cancel', 'Save (5)']);
  await expect(button(page, 'Save (5)')).toBeFocused();
  await set(page, 'ask', 'accessible_description', 'Another');
  await expect(element).toHaveAccessibleDescription('Another');
  await set(page, 'ask', 'accessible_description', '');
  await expect(element).toHaveAccessibleDescription(three.text);
  await set(page, 'ask', 'accessible_label', 'Name');
  await expect(page.getByRole('alertdialog', { name: 'Name' })).toBeVisible();
});

test('texts are shown as they are, and long ones keep the buttons in view', async ({ page }) => {
  await start(page);
  const text = 'One &amp; _two_\n<b>three</b>  && four';
  await ask(page, 'ask', { ...three, title: '<i>R&D_plan</i>', text });
  const shown = message(page).locator('.nv-text');
  expect(await shown.evaluate((e) => e.innerText)).toBe(text);
  await expect(message(page).getByRole('heading')).toHaveText('<i>R&D_plan</i>');
  await set(page, 'ask', 'text', 'A long line of words. '.repeat(400) + 'x'.repeat(2000));
  await set(page, 'ask', 'title', 'Title '.repeat(40));
  const { height } = page.viewportSize();
  const box = await message(page).boundingBox();
  expect(box.y).toBeGreaterThanOrEqual(0);
  expect(box.y + box.height).toBeLessThanOrEqual(height);
  expect(box.width).toBeLessThanOrEqual(480);
  await expect(button(page, 'Save')).toBeInViewport({ ratio: 1 });
  const { frame, content } = await observe(page, 'ask');
  expect(content[0]).toBeLessThanOrEqual(frame[2] + 1);
});

test('the first answer counts and gives the focus back', async ({ page }) => {
  await start(page);
  await call(page, 'focus', '@note');
  for (const [name, answer] of [['Save', 'confirm'], ["Don't save", 'reject'], ['Cancel', 'cancel']]) {
    await ask(page, answer, three);
    await button(page, name).click();
    expect(await log(page)).toEqual([`${answer} ${answer}`]);
    await expect(message(page)).toHaveCount(0);
    expect((await observe(page, 'note')).focused).toBe(true);
  }
  // The second click finds no Message any more, and falls on the window.
  await ask(page, 'twice', three);
  await button(page, 'Save').dblclick();
  expect(await log(page)).toEqual(['confirm twice']);
});

test('Enter confirms or presses the button with the focus, and Escape cancels', async ({ page }) => {
  await start(page);
  await ask(page, 'one', three);
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['confirm one']);
  await ask(page, 'two', three);
  await page.keyboard.press('Shift+Tab');
  await expect(button(page, "Don't save")).toBeFocused();
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['reject two']);
  await ask(page, 'three', three);
  await page.keyboard.press('Escape');
  expect(await log(page)).toEqual(['cancel three']);
  // With nothing focused in it.
  await ask(page, 'four', three);
  await page.evaluate(() => document.querySelector('nativane-app').shadowRoot.activeElement.blur());
  await page.keyboard.press('Enter');
  expect(await log(page)).toEqual(['confirm four']);

  // The only button is also that for Escape, and of two the user has to choose one,
  // also where the browser insists on the second Escape.
  await ask(page, 'five', { title: 'Done' });
  await page.keyboard.press('Escape');
  expect(await log(page)).toEqual(['confirm five']);
  await ask(page, 'six', { title: 'Sure?', confirm: 'Yes', reject: 'No' });
  for (let time = 0; time < 3; time += 1) await page.keyboard.press('Escape');
  expect(await log(page)).toEqual([]);
  await expect(message(page)).toBeVisible();
});

test('a key that is held down does not answer the Message that it has opened', async ({ page }) => {
  await start(page);
  for (const key of ['Enter', 'Space']) {
    await call(page, 'focus', '@delete');
    await page.keyboard.down(key);
    if (key === 'Enter') expect(await log(page)).toEqual(['click delete']);
    await ask(page, key, { title: 'Delete it?', confirm: 'Delete', cancel: 'Cancel' });
    await expect(button(page, 'Delete')).toBeFocused();
    for (let time = 0; time < 3; time += 1) await page.keyboard.down(key);
    await page.keyboard.up(key);
    expect(await log(page), key).toEqual([]);
    await expect(message(page)).toBeVisible();
    // Pressed anew, it does.
    await page.keyboard.press(key);
    expect(await log(page), key).toEqual([`confirm ${key}`]);
  }
});

test('an Escape that is held down does not answer the Message that comes next', async ({ page }) => {
  await start(page);
  await ask(page, 'one', three);
  await page.keyboard.down('Escape');
  expect(await log(page)).toEqual(['cancel one']);
  await ask(page, 'two', three);
  for (let time = 0; time < 3; time += 1) await page.keyboard.down('Escape');
  await page.keyboard.up('Escape');
  expect(await log(page)).toEqual([]);
  await expect(message(page)).toBeVisible();
  await page.keyboard.press('Escape');
  expect(await log(page)).toEqual(['cancel two']);
});

// The pointer goes down and comes up where it is, as the first or the second click of
// a double click.
async function click(page, count) {
  await page.mouse.down({ clickCount: count });
  await page.mouse.up({ clickCount: count });
}

async function pointAt(page, locator) {
  const box = await locator.boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
}

test('the second click of a double click presses nothing that has come since', async ({ page }) => {
  await start(page);
  // The first click answers a question, and the next one has a button in the same place.
  await ask(page, 'first', three);
  await pointAt(page, button(page, 'Save'));
  await click(page, 1);
  expect(await log(page)).toEqual(['confirm first']);
  await ask(page, 'second', three);
  await click(page, 2);
  await click(page, 3);
  expect(await log(page)).toEqual([]);
  await expect(message(page)).toBeVisible();
  // One that starts here does, and so does the keyboard.
  await click(page, 1);
  expect(await log(page)).toEqual(['confirm second']);

  // The first click falls on the window, where a question then comes.
  await ask(page, 'third', three);
  await pointAt(page, button(page, 'Save'));
  await page.keyboard.press('Escape');
  await log(page);
  await click(page, 1);
  await ask(page, 'fourth', three);
  await click(page, 2);
  expect(await log(page)).toEqual([]);
  await click(page, 1);
  expect(await log(page)).toEqual(['confirm fourth']);
});

test('the second click of a double click presses nothing below a Message', async ({ page }) => {
  await start(page);
  await set(page, 'delete', 'align_self', 'stretch');
  await set(page, 'delete', 'height', 600);
  await ask(page, 'ask', three);
  await pointAt(page, button(page, 'Save'));
  await click(page, 1);
  expect(await log(page)).toEqual(['confirm ask']);
  await click(page, 2);
  expect(await log(page)).toEqual([]);
  // Within the window, two clicks are two clicks.
  await click(page, 1);
  await click(page, 2);
  expect(await log(page)).toEqual(['click delete', 'click delete']);
});

test('an action goes through the button, and the window behind is refused', async ({ page }) => {
  await start(page);
  await ask(page, 'ask', { ...three, reject: '' });
  expect(await call(page, 'perform', '@delete', 'click')).toContain('Message');
  expect(await call(page, 'perform', '@ask', 'answer', 'reject')).toContain('no button reject');
  await page.evaluate(() => {
    const root = document.querySelector('nativane-app').shadowRoot;
    window.clicks = [];
    root.addEventListener('click', (event) => window.clicks.push(event.target.textContent));
  });
  expect(await call(page, 'perform', '@ask', 'answer', 'cancel')).toBe('ok');
  expect(await page.evaluate(() => window.clicks)).toEqual(['Cancel']);
  expect(await log(page)).toEqual(['cancel ask']);
});
