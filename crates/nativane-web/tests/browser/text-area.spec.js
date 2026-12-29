// The TextArea, a `textarea` that the browser operates: what is typed and pasted,
// what the application writes, where it stays scrolled to, its size and the wheel.
const { test, expect, load, mount, call, set, log, observe, expectFrame } = require('./helpers');

async function start(page, properties = {}, then) {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { name: 'column', width: 300, height: 300 },
    ['TextInput', { name: 'line', accessible_label: 'Line' }],
    ['TextArea', { name: 'notes', accessible_label: 'Notes', ...properties }],
    ['Button', { name: 'go', text: 'Go', primary: true }],
  ]]);
  await call(page, 'on', '@notes', 'change', then);
  await call(page, 'on', '@go', 'click');
}

const notes = (page) => page.getByRole('textbox', { name: 'Notes' });
const caret = (page) => notes(page).evaluate((e) => [e.selectionStart, e.selectionEnd]);
const place = (page) => notes(page).evaluate((e) => [e.scrollLeft, e.scrollTop]);
const lines = (count) => Array.from({ length: count }, (_, n) => `line ${n}\n`).join('');

test('typing and Enter make lines, and Enter presses no button', async ({ page }) => {
  await start(page);
  await notes(page).click();
  await page.keyboard.type('a');
  await page.keyboard.press('Enter');
  await page.keyboard.type('b');
  await expect(notes(page)).toHaveValue('a\nb');
  expect(await log(page)).toEqual(['change notes a', 'change notes a\n', 'change notes a\nb']);
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'Go' })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(notes(page)).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(page.getByRole('textbox', { name: 'Line' })).toBeFocused();
  await expect(notes(page)).toHaveValue('a\nb');
});

test('a paste has line feeds alone', async ({ page }) => {
  await start(page, { value: 'xy' });
  await notes(page).focus();
  await notes(page).evaluate((e) => e.setSelectionRange(1, 1));
  await page.evaluate(() => {
    const shadow = document.querySelector('nativane-app').shadowRoot;
    shadow.activeElement.addEventListener('copy', (event) => {
      event.clipboardData.setData('text/plain', 'a\r\nb\rc\nd');
      event.preventDefault();
    }, { once: true });
  });
  await page.keyboard.press('Control+C');
  await page.keyboard.press('Control+V');
  await expect(notes(page)).toHaveValue('xa\nb\nc\ndy');
  expect(await log(page)).toEqual(['change notes xa\nb\nc\ndy']);
  expect(await caret(page)).toEqual([8, 8]);
});

test('what the application writes has line feeds alone and is not reported', async ({ page }) => {
  await start(page, { value: 'a\r\nb\rc' });
  await expect(notes(page)).toHaveValue('a\nb\nc');
  // The control has it already, so the selection stays.
  await notes(page).focus();
  await notes(page).evaluate((e) => e.setSelectionRange(1, 3));
  await set(page, 'notes', 'value', 'a\nb\r\nc');
  expect(await caret(page)).toEqual([1, 3]);
  await set(page, 'notes', 'value', '🙂\r\nb\r\nc');
  // As many characters from the start as it was, and the first one takes two units.
  expect(await caret(page)).toEqual([4, 4]);
  expect(await log(page)).toEqual([]);
  expect(await call(page, 'perform', '@notes', 'set_value', 'd\r\ne\r')).toBe('ok');
  await expect(notes(page)).toHaveValue('d\ne\n');
  expect(await log(page)).toEqual(['change notes d\ne\n']);
});

test('the caret and the place stay while a handler writes in capitals', async ({ page }) => {
  await start(page, { value: lines(300) }, 'uppercase');
  await notes(page).focus();
  await notes(page).evaluate((e) => e.setSelectionRange(1200, 1200));
  await page.keyboard.type('a');
  const at = await place(page);
  expect(at[1]).toBeGreaterThan(500);
  await page.keyboard.type('bc');
  expect(await caret(page)).toEqual([1203, 1203]);
  expect(await place(page)).toEqual(at);
  expect((await notes(page).inputValue()).slice(1200, 1203)).toBe('ABC');
  // Out of view of the caret, too.
  await notes(page).evaluate((e) => { e.scrollTop = 77; });
  await set(page, 'notes', 'value', `first\n${lines(200)}`);
  expect(await place(page)).toEqual([0, 77]);
  expect(await caret(page)).toEqual([1203, 1203]);
  await set(page, 'notes', 'value', 'short');
  expect(await place(page)).toEqual([0, 0]);
});

// Where the caret can go no further, a browser would scroll what is around the text. The
// scroll position of the view is not looked at after a key that moves the caret: a browser
// brings that to the middle.
test('Page Up and Page Down stay with the text, also at its ends', async ({ page }) => {
  // Else the browser scrolls in many small steps.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await load(page);
  await mount(page, ['Window', { height: 200 }, ['ScrollView', { grow: 1 },
    ['Column', {},
      ['Label', { text: 'Above', height: 100 }],
      ['TextArea', { name: 'notes', accessible_label: 'Notes', width: 200 }],
      ['Label', { text: 'Below', height: 1000 }],
    ]]]);
  await notes(page).focus();
  const view = page.locator('.nv-scroller');
  const start = 50;
  // Two pictures: a scroll that a key caused has begun by then.
  const settled = () => page.evaluate(() => new Promise((done) => {
    requestAnimationFrame(() => requestAnimationFrame(done));
  }));
  const press = async (key, from) => {
    await view.evaluate((e, top) => { e.scrollTop = top; }, start);
    await notes(page).evaluate((e, range) => e.setSelectionRange(...range), from);
    await settled();
    await page.keyboard.press(key);
    await settled();
    return caret(page);
  };
  const scrolled = () => view.evaluate((e) => e.scrollTop);
  for (const value of ['', 'one line', 'one\ntwo\nthree']) {
    await set(page, 'notes', 'value', value);
    const end = value.length;
    expect(await press('PageDown', [0, 0])).toEqual([end, end]);
    expect(await press('PageUp', [end, end])).toEqual([0, 0]);
    for (const [key, from, to] of [
      ['PageDown', [end, end], [end, end]],
      ['PageUp', [0, 0], [0, 0]],
      ['Shift+PageDown', [end, end], [end, end]],
      ['Shift+PageUp', [0, 0], [0, 0]],
      ['PageDown', [0, end, 'forward'], [end, end]],
      ['PageUp', [0, end, 'backward'], [0, 0]],
      ['Shift+PageDown', [0, end, 'forward'], [0, end]],
      ['Shift+PageUp', [0, end, 'backward'], [0, end]],
    ]) {
      expect([key, from, await press(key, from), await scrolled()])
        .toEqual([key, from, to, start]);
    }
  }
  // The caret is at the end already, and the text can still be scrolled to it.
  await set(page, 'notes', 'value', lines(100));
  const end = lines(100).length;
  await notes(page).evaluate((e) => { e.scrollTop = 0; });
  await press('PageDown', [end, end]);
  await expect.poll(async () => (await place(page))[1]).toBeGreaterThan(0);
});

test('it stays scrolled when it is hidden or moved', async ({ page }) => {
  await start(page, { value: lines(300) });
  await notes(page).evaluate((e) => { e.scrollTop = 555; });
  await set(page, 'notes', 'visible', false);
  await set(page, 'notes', 'visible', true);
  expect(await place(page)).toEqual([0, 555]);
  await call(page, 'insert', '@column', '@notes', 0);
  expect(await place(page)).toEqual([0, 555]);
});

test('undo ends at a value of the application, as in a TextInput', async ({ page }) => {
  await start(page);
  for (const [name, label] of [['notes', 'Notes'], ['line', 'Line']]) {
    const field = page.getByRole('textbox', { name: label });
    await field.focus();
    await page.keyboard.type('ab');
    await set(page, name, 'value', 'abc');
    await page.keyboard.press('Control+Z');
    await expect(field).toHaveValue('abc');
  }
});

test('a composition survives, and a value of the application ends it', async ({ page }) => {
  await start(page, {}, 'write-back');
  await notes(page).focus();
  await page.keyboard.press('Enter');
  const session = await page.context().newCDPSession(page);
  const compose = (text) => session.send('Input.imeSetComposition', {
    text, selectionStart: text.length, selectionEnd: text.length,
  });
  await compose('に');
  await compose('にほ');
  // Each step replaces the composed text, so the composition is still there.
  await expect(notes(page)).toHaveValue('\nにほ');
  await session.send('Input.insertText', { text: '日本' });
  await expect(notes(page)).toHaveValue('\n日本');
  await compose('に');
  await set(page, 'notes', 'value', 'new\n');
  await expect(notes(page)).toHaveValue('new\n');
  await page.keyboard.type('x');
  await expect(notes(page)).toHaveValue('new\nx');
});

test('Escape closes the Dialog around it, and Enter is a new line there', async ({ page }) => {
  await start(page);
  await page.evaluate(async () => {
    const node = (kind) => app.create(kind);
    ids.dialog = node('Dialog');
    ids.inner = node('Column');
    ids.text = node('TextArea');
    ids.save = node('Button');
    app.insert(ids.dialog, ids.inner, 0);
    app.insert(ids.inner, ids.text, 0);
    app.insert(ids.inner, ids.save, 1);
    app.set(ids.save, 'primary', true);
    app.set(ids.text, 'accessible_label', 'Inside');
    app.on(ids.save, 'click');
    app.on(ids.dialog, 'closed');
    app.open(ids.dialog, ids.window);
  });
  const inside = page.getByRole('textbox', { name: 'Inside' });
  await inside.click();
  await page.keyboard.press('Enter');
  await expect(inside).toHaveValue('\n');
  expect(await log(page)).toEqual([]);
  await page.keyboard.press('Escape');
  expect(await log(page)).toEqual(['closed dialog']);
});

test('it is four lines high and as wide as a TextInput, whatever is in it', async ({ page }) => {
  await start(page);
  const [, , width, lineHeight] = (await observe(page, 'line')).frame;
  const natural = (await observe(page, 'notes')).frame;
  expect(natural[2]).toBeCloseTo(width, 1);
  const shows = async (count) => {
    await set(page, 'notes', 'value', 'x\n'.repeat(count - 1));
    return notes(page).evaluate((e) => e.scrollHeight <= e.clientHeight);
  };
  expect(await shows(4)).toBe(true);
  expect(await shows(5)).toBe(false);
  await set(page, 'notes', 'value', 'a long line with many words in it\n'.repeat(40));
  expect((await observe(page, 'notes')).frame).toEqual(natural);
  expect(await notes(page).evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
  await set(page, 'notes', 'wrap', false);
  expect((await observe(page, 'notes')).frame).toEqual(natural);
  expect(await notes(page).evaluate((e) => e.scrollWidth > e.clientWidth)).toBe(true);
  // Smaller than a line and larger: the control has the frame, and what is below follows.
  for (const [w, h] of [[200, 10], [40, 60], [250, 150]]) {
    await set(page, 'notes', 'width', w);
    await set(page, 'notes', 'height', h);
    const observed = await observe(page, 'notes');
    expectFrame(observed, [0, lineHeight, w, h]);
    expect(observed.content).toEqual(observed.frame.slice(2));
    expect((await observe(page, 'go')).frame[1]).toBeCloseTo(lineHeight + h, 1);
  }
});

test('the wheel stays at the end of the text, and goes on where nothing scrolls', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', { height: 200 }, ['ScrollView', { name: 'view', grow: 1 },
    ['Column', {},
      ['TextArea', { name: 'notes', accessible_label: 'Notes', value: lines(100), width: 200 }],
      ['Label', { text: 'Below', height: 1000 }],
    ]]]);
  const top = async () => (await notes(page).boundingBox()).y;
  const before = await top();
  await notes(page).hover();
  await page.mouse.wheel(0, 100);
  await expect.poll(async () => (await place(page))[1]).toBeGreaterThan(0);
  expect(await top()).toBe(before);
  const end = await notes(page).evaluate((e) => {
    e.scrollTop = e.scrollHeight;
    window.wheels = 0;
    e.addEventListener('wheel', () => { window.wheels += 1; });
    return e.scrollTop;
  });
  // A new series: a browser keeps one with what it began to scroll.
  await page.mouse.move(300, 10);
  await notes(page).hover();
  await page.mouse.wheel(0, 100);
  await page.waitForFunction(() => window.wheels > 0);
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  expect([await top(), (await place(page))[1]]).toEqual([before, end]);

  await set(page, 'notes', 'value', 'short');
  await page.mouse.wheel(0, 100);
  await expect.poll(top).toBeLessThan(before);
});

test('a disabled one is not edited, and still shows all of its text', async ({ page }) => {
  await start(page, { value: lines(100), enabled: false });
  await expect(notes(page)).toBeDisabled();
  expect(await call(page, 'perform', '@notes', 'set_value', 'x')).not.toBe('ok');
  await notes(page).hover();
  await page.mouse.wheel(0, 100);
  await expect.poll(async () => (await place(page))[1]).toBeGreaterThan(0);
  expect(await log(page)).toEqual([]);
});
