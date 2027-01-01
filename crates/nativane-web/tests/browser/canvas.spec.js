// The canvas of extensions/canvas in the browser, section 11 of the architecture document,
// "The canvas". The scenarios are those of extensions/canvas/tests/web/fixture.rs.
const { test, expect } = require('@playwright/test');

async function start(page, scenario, { program = 'canvas_fixture', style = '', before = () => {} } = {}) {
  await page.goto('/');
  await page.evaluate(before);
  await page.evaluate(
    async ([program, scenario, style]) => {
      document.head.insertAdjacentHTML('beforeend', `<style>:root { color-scheme: light dark } ${style}</style>`);
      window.SCENARIO = scenario;
      window.NATIVANE_INSPECT = '1';
      await (await import(`/pkg/${program}.js`)).default();
    },
    [program, scenario, style],
  );
}

// The element of a canvas, which the NativeHost holds.
const widget = (page) => page.locator('nativane-app > div[slot]').first();

const frames = (page, count = 3) =>
  page.evaluate(async (count) => {
    const request = window.plainFrame ?? window.requestAnimationFrame.bind(window);
    for (let at = 0; at < count; at++) await new Promise(request);
  }, count);

// What the screen shows of the canvas, and so many pixels around it: `at(x, y)` is the
// colour at a place of the canvas, in its logical pixels.
async function picture(page, around = 10) {
  await frames(page, 2);
  const room = await widget(page).boundingBox();
  const clip = { x: room.x - around, y: room.y - around, width: room.width + 2 * around, height: room.height + 2 * around };
  const shot = await page.screenshot({ clip, scale: 'device' });
  const { width, data } = await page.evaluate(async (png) => {
    const bitmap = await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob());
    const context = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d');
    context.drawImage(bitmap, 0, 0);
    return { width: bitmap.width, data: Array.from(context.getImageData(0, 0, bitmap.width, bitmap.height).data) };
  }, shot.toString('base64'));
  const scale = width / clip.width;
  const pixel = (column, row) => data.slice((row * width + column) * 4, (row * width + column) * 4 + 3);
  return {
    at: (x, y) => pixel(Math.floor((x + around) * scale), Math.floor((y + around) * scale)),
    // The left, upper, right and lower edge of all pixels that are so, in logical pixels.
    where(is) {
      let found = [Infinity, Infinity, -Infinity, -Infinity];
      for (let row = 0; row < data.length / 4 / width; row++) {
        for (let column = 0; column < width; column++) {
          if (!is(pixel(column, row))) continue;
          const [x, y] = [column / scale - around, row / scale - around];
          found = [Math.min(found[0], x), Math.min(found[1], y), Math.max(found[2], x + 1 / scale), Math.max(found[3], y + 1 / scale)];
        }
      }
      return found;
    },
  };
}

function expectColor(found, expected, what) {
  const near = expected.every((part, at) => Math.abs(found[at] - part) <= 3);
  expect(near, `${what}: ${found} is not ${expected}`).toBe(true);
}

// A colour as the page has it, such as a system colour, over its background.
const computed = (page, color) =>
  page.evaluate((color) => {
    const probe = document.body.appendChild(document.createElement('span'));
    probe.style.cssText = `forced-color-adjust: none; color: ${color}`;
    const found = getComputedStyle(probe).color;
    probe.style.color = 'Canvas';
    const back = getComputedStyle(probe).color.match(/[\d.]+/g).slice(0, 3).map(Number);
    probe.remove();
    const [red, green, blue, alpha = 1] = found.match(/[\d.]+/g).map(Number);
    return [red, green, blue].map((part, at) => Math.round(part * alpha + back[at] * (1 - alpha)));
  }, color);

// A font of the machine that is wider than that of a Label.
const LATE_FONT = require('node:child_process').execFileSync('fc-match', ['-f', '%{file}', 'monospace'], { encoding: 'utf8' });
const WHITE = [255, 255, 255];
const RED = [255, 0, 0];
const BLUE = [0, 0, 255];
const GREEN = [0, 255, 0];

const over = (color, alpha, back) => color.map((part, at) => Math.round(part * alpha + back[at] * (1 - alpha)));

// The colours of the roles, of which `nativane-web` has these.
async function roles(page, scheme) {
  const dark = scheme === 'dark';
  const text = await computed(page, 'CanvasText');
  const back = await computed(page, 'Canvas');
  return {
    accent: dark ? [0x99, 0xc8, 0xff] : [0x00, 0x67, 0xd8],
    text,
    muted: over(text, 0.55, back),
    background: back,
    separator: over(dark ? WHITE : [0, 0, 0], 0.2, back),
    own: dark ? [0x40, 0x50, 0x60] : [0x10, 0x20, 0x30],
  };
}

for (const scale of [1, 2]) {
  test.describe(`at ${scale} pixels for one`, () => {
    test.use({ deviceScaleFactor: scale });

    test('each shape is where it should be', async ({ page }) => {
      await start(page, 'shapes');
      expect(await widget(page).locator('canvas').evaluate((c) => [c.width, c.height])).toEqual([200 * scale, 200 * scale]);
      const shot = await picture(page);
      const is = (x, y, color, what) => expectColor(shot.at(x, y), color, `${what} at ${x}, ${y}`);
      for (const [x, y] of [[30, 25], [10.5, 10.5], [49.5, 39.5]]) is(x, y, RED, 'a rect');
      for (const [x, y] of [[8.5, 25], [51, 25]]) is(x, y, WHITE, 'beside the rect');
      // The line lies on the edge.
      for (const x of [68.5, 71.5]) is(x, 25, RED, 'an outline');
      for (const x of [66.5, 73, 90]) is(x, 25, WHITE, 'beside the outline');
      is(150, 25, RED, 'round corners');
      is(131, 25, RED, 'round corners');
      is(131, 11, WHITE, 'a corner that is cut off');
      is(30, 80, RED, 'a circle');
      is(48.5, 80, RED, 'a circle');
      is(46, 96, WHITE, 'beside the circle');
      is(110, 80, RED, 'the outline of a circle');
      is(90, 80, WHITE, 'inside of it');
      is(150, 60, RED, 'lines');
      is(170, 80, RED, 'lines');
      is(171, 61, RED, 'their joint');
      is(150, 80, WHITE, 'lines are not closed');
      is(20, 130, RED, 'a polygon');
      is(45, 155, WHITE, 'beside the polygon');
      is(90, 120, RED, 'the outline of a polygon');
      is(90, 140, RED, 'its closing line');
      is(80, 130, WHITE, 'inside of it');
      for (const [x, y, what] of [
        [187, 10, 'a width below nothing'],
        [187, 25, 'a height below nothing'],
        [180, 35, 'the line of a width below nothing'],
        [180, 55, 'a line of no width'],
        [187, 70, 'a radius below nothing'],
        [180, 83, 'the line of a radius below nothing'],
        [55, 55, 'a circle below nothing'],
        [47, 95, 'the line of a circle below nothing'],
      ]) is(x, y, WHITE, what);
      is(160, 140, [128, 0, 127], 'half through, over blue');
      is(180, 140, [255, 127, 127], 'half through, over the page');
      is(195, 100, GREEN, 'up to the edge');
      is(202, 100, WHITE, 'nothing beyond the edge');
    });
  });
}

for (const scheme of ['light', 'dark']) {
  test(`the roles have the colours of the ${scheme} look`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await start(page, 'shapes');
    const shot = await picture(page);
    Object.entries(await roles(page, scheme)).forEach(([role, color], at) => {
      expectColor(shot.at(20 + 30 * at, 180), color, role);
    });
  });
}

test('the colours follow the look without anything else', async ({ page }) => {
  await start(page, 'shapes');
  for (const [change, scheme] of [
    [() => page.emulateMedia({ colorScheme: 'dark' }), 'dark'],
    [() => page.emulateMedia({ colorScheme: 'light' }), 'light'],
    // The page says so itself, which no media query tells.
    [() => page.evaluate(() => (document.documentElement.style.colorScheme = 'dark')), 'dark'],
  ]) {
    await change();
    const color = (await roles(page, scheme)).accent;
    await expect.poll(async () => (await picture(page)).at(20, 180)).toEqual(color);
  }
});

test('with forced colours the roles are those of the system', async ({ page }) => {
  await page.emulateMedia({ forcedColors: 'active' });
  await start(page, 'shapes');
  const shot = await picture(page);
  const system = ['Highlight', 'CanvasText', 'GrayText', 'Canvas', 'CanvasText'];
  for (const [at, name] of system.entries()) {
    expectColor(shot.at(20 + 30 * at, 180), await computed(page, name), name);
  }
  // One of the application stays what it is.
  expectColor(shot.at(170, 180), [0x10, 0x20, 0x30], 'own');
  // Disabled, all is grey, as a control is.
  await page.getByRole('button', { name: 'enable' }).click();
  const grey = await computed(page, 'GrayText');
  await expect.poll(async () => Math.abs((await picture(page)).at(30, 25)[0] - grey[0])).toBeLessThanOrEqual(3);
  const disabled = await picture(page);
  expectColor(disabled.at(30, 25), grey, 'grey');
  // What is behind stays what it is, so that what is on it can be seen.
  expectColor(disabled.at(110, 180), await computed(page, 'Canvas'), 'background');
  for (const at of [0, 1, 2, 4, 5]) expectColor(disabled.at(20 + 30 * at, 180), grey, `role ${at}`);
});

test('with forced colours a text of a disabled canvas is seen on what is filled', async ({ page }) => {
  await page.emulateMedia({ forcedColors: 'active' });
  await start(page, 'patches');
  await page.getByRole('button', { name: 'enable' }).click();
  const grey = await computed(page, 'GrayText');
  const back = await computed(page, 'Canvas');
  const near = (one, other) => one.every((part, at) => Math.abs(part - other[at]) <= 40);
  await expect.poll(async () => near((await picture(page)).at(15, 15), grey)).toBe(true);
  const shot = await picture(page);
  for (const top of [15, 55, 95, 135]) {
    let found = [0, 0];
    for (let y = top; y < top + 20; y++) {
      for (let x = 20; x < 55; x++) {
        const pixel = shot.at(x + 0.5, y + 0.5);
        found = [found[0] + near(pixel, grey), found[1] + near(pixel, back)];
      }
    }
    expect(Math.min(...found), `the text at ${top}: ${found}`).toBeGreaterThan(30);
    // Beside the text the place is filled as before.
    expectColor(shot.at(100, top + 5), grey, `the place at ${top}`);
  }
});

test('a disabled canvas fades', async ({ page }) => {
  await start(page, 'shapes');
  expectColor((await picture(page)).at(30, 25), RED, 'enabled');
  await page.getByRole('button', { name: 'enable' }).click();
  await expect.poll(async () => (await picture(page)).at(30, 25)[1]).toBeGreaterThan(100);
  const shot = await picture(page);
  expectColor(shot.at(30, 25), [255, 127, 127], 'disabled');
  // As a whole: what lies under another shape does not show through.
  expectColor(shot.at(180, 140), over([255, 127, 127], 0.5, WHITE), 'half through and faded');
  await page.getByRole('button', { name: 'enable' }).click();
  await expect.poll(async () => (await picture(page)).at(30, 25)).toEqual(RED);
});

test('a text is in the font of a Label, and as wide as it is measured', async ({ page }) => {
  await start(page, 'texts');
  const label = await page.evaluate(() => {
    const span = document.body.appendChild(document.createElement('span'));
    span.style.cssText = 'font: 14px/20px system-ui, sans-serif; white-space: pre';
    span.textContent = 'Wgjf.';
    const { width } = span.getBoundingClientRect();
    span.remove();
    return width;
  });
  const shot = await picture(page);
  const red = (p) => p[0] > 200 && p[1] < 128 && p[2] < 128;
  const green = (p) => p[1] > 100 && p[0] < 200 && p[2] < 200;
  for (const [top, bottom, wide, high] of [[5, 40, label, 20], [45, 110, null, null]]) {
    const room = await widget(page).boundingBox();
    const part = await picture(page, 0);
    const box = (is) => {
      let found = [Infinity, Infinity, -Infinity, -Infinity];
      for (let y = top; y < bottom; y++) {
        for (let x = 0; x < room.width; x++) {
          if (is(part.at(x + 0.5, y + 0.5))) found = [Math.min(found[0], x), Math.min(found[1], y), Math.max(found[2], x + 1), Math.max(found[3], y + 1)];
        }
      }
      return found;
    };
    const measured = box(green);
    const ink = box(red);
    expect(ink[0]).toBeGreaterThanOrEqual(measured[0] - 1);
    expect(ink[2]).toBeLessThanOrEqual(measured[2] + 1);
    expect(ink[1]).toBeGreaterThanOrEqual(measured[1]);
    expect(ink[3]).toBeLessThanOrEqual(measured[3]);
    // The text fills its box.
    expect(ink[2] - ink[0]).toBeGreaterThan(measured[2] - measured[0] - 9);
    if (wide) {
      expect(Math.abs(measured[2] - measured[0] - 1 - wide)).toBeLessThanOrEqual(1.5);
      expect(Math.abs(measured[3] - measured[1] - 1 - high)).toBeLessThanOrEqual(1.5);
    }
  }
  // An outline is hollow and of its colour, and a text may have two lines.
  const outline = shot.where((p) => red(p));
  expect(outline[3]).toBeGreaterThan(150);
});

test('what a letter has beyond its room is seen at the edge', async ({ page }) => {
  // A font that leans, whose j begins before its place.
  await start(page, 'letter', { style: 'nativane-app > div[slot] { font-style: italic !important }' });
  const shot = await picture(page, 30);
  const ink = shot.where((p) => p[0] > 200 && p[1] < 128);
  expect(ink[0]).toBeLessThan(0);
  // A text whose room goes beyond the edge is cut off there.
  expect(ink[2]).toBeLessThanOrEqual(200);
});

// The parts.

const radio = (page, name) => page.getByRole('radio', { name: `Part ${name}` });
const words = (page) => page.getByText(/^chosen/);

async function mouse(page, x, y, to) {
  const room = await widget(page).boundingBox();
  await page.mouse.move(room.x + x, room.y + y);
  await page.mouse.down();
  if (to) await page.mouse.move(room.x + to[0], room.y + to[1]);
  await page.mouse.up();
}

test('a screen reader has the name, the place, the state and the frame of each part', async ({ page }) => {
  await start(page, 'parts');
  await expect(page.getByRole('radiogroup', { name: 'Letters' })).toBeVisible();
  await expect(page.getByRole('radio')).toHaveCount(3);
  const session = await page.context().newCDPSession(page);
  const { nodes } = await session.send('Accessibility.getFullAXTree');
  const radios = nodes.filter((node) => node.role?.value === 'radio' && !node.ignored);
  const told = radios.map((node) => {
    const property = (name) => node.properties?.find((one) => one.name === name)?.value.value;
    return [node.name.value, property('checked')];
  });
  expect(told).toEqual([['Part a', 'false'], ['Part b', 'false'], ['Part c', 'false']]);
  const places = await page.getByRole('radio').evaluateAll((all) =>
    all.map((part) => [part.ariaPosInSet, part.ariaSetSize]));
  expect(places).toEqual([['1', '3'], ['2', '3'], ['3', '3']]);
  const room = await widget(page).boundingBox();
  const frame = await radio(page, 'b').boundingBox();
  expect([frame.x - room.x, frame.y - room.y, frame.width, frame.height]).toEqual([50, 10, 60, 40]);
  // What a screen reader does to choose one.
  await radio(page, 'c').evaluate((part) => part.click());
  await expect(words(page)).toHaveText('chosen c');
  await expect(radio(page, 'c')).toBeFocused();
});

test('without parts it is a picture with its label, and takes no focus', async ({ page }) => {
  await start(page, 'shapes');
  await expect(page.getByRole('img', { name: 'Shapes' })).toBeVisible();
  await expect(page.getByRole('radiogroup')).toHaveCount(0);
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'enable' })).toBeFocused();
});

test('a click chooses the upper part, and nothing beyond the canvas', async ({ page }) => {
  await start(page, 'parts');
  await mouse(page, 55, 30);
  await expect(words(page)).toHaveText('chosen b');
  // The part shows itself as the chosen one.
  await expect.poll(async () => (await picture(page)).at(80, 30)).toEqual(RED);
  await expect(radio(page, 'b')).toBeChecked();
  await expect(radio(page, 'b')).toBeFocused();
  await mouse(page, 20, 30);
  await expect(words(page)).toHaveText('chosen a');
  // The third sticks out to the right of the canvas, which is 200 wide.
  await mouse(page, 210, 30);
  await mouse(page, 185, 30, [210, 30]);
  await frames(page);
  await expect(words(page)).toHaveText('chosen a');
  await mouse(page, 185, 30);
  await expect(words(page)).toHaveText('chosen c');
});

// A transform shows the canvas larger than its layout has it, and the pointer is where the
// screen has it.
for (const [where, selector] of [['around', 'body'], ['on', 'nativane-app > div[slot]']]) {
  test(`with a scale ${where} the canvas the parts are where they are seen`, async ({ page }) => {
    const style = `${selector} { transform: scale(2); transform-origin: 0 0 }`;
    await start(page, 'parts', { style });
    const room = await widget(page).boundingBox();
    expect([room.width, room.height]).toEqual([400, 120]);
    // The places in the drawing, which are shown twice as large.
    const click = (x, y, to) => mouse(page, 2 * x, 2 * y, to && [2 * to[0], 2 * to[1]]);
    await click(20, 30);
    await expect(words(page)).toHaveText('chosen a');
    await click(55, 30);
    await expect(words(page)).toHaveText('chosen b');
    await click(185, 30);
    await expect(words(page)).toHaveText('chosen c');
    // The third part sticks out to the right of the canvas, which is 200 wide.
    await click(20, 30);
    await click(210, 30);
    await click(185, 30, [210, 30]);
    await frames(page);
    await expect(words(page)).toHaveText('chosen a');
    // The box of a part ends at the edge, also as large as it is shown.
    const box = await radio(page, 'c').boundingBox();
    expect([box.x - room.x, box.y - room.y, box.width, box.height]).toEqual([340, 20, 60, 80]);
    const beside = async () => {
      const shot = await picture(page, 40);
      // Stretched pixels of the part bleed into the one before its edge.
      return [[330, 338], [402, 412]].map(([from, to]) =>
        Array.from({ length: to - from }, (_, at) => shot.at(from + at + 0.5, 60))
          .some((p) => p.some((part) => part < 240)));
    };
    await click(185, 30);
    await expect(words(page)).toHaveText('chosen c');
    expect(await beside()).toEqual([false, false]);
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowLeft');
    await expect(radio(page, 'c')).toBeFocused();
    await expect.poll(beside).toEqual([true, true]);
  });
}

test('a click counts for the name that was pressed', async ({ page }) => {
  await start(page, 'parts');
  await mouse(page, 20, 30, [185, 30]);
  await frames(page);
  await expect(words(page)).toHaveText('chosen ');
  // The part moves by 30 while the button is held, and is let go on it there.
  const room = await widget(page).boundingBox();
  await page.mouse.move(room.x + 12, room.y + 30);
  await page.mouse.down();
  const move = page.getByRole('button', { name: 'move' });
  for (let at = 0; at < 3; at++) await move.evaluate((button) => button.click());
  await expect.poll(async () => (await radio(page, 'a').boundingBox()).x - room.x).toBe(40);
  await page.mouse.move(room.x + 45, room.y + 30);
  await page.mouse.up();
  await expect(words(page)).toHaveText('chosen a');
});

test('Tab, the arrows and Space as in a RadioGroup of a browser', async ({ page }) => {
  await start(page, 'parts', { style: 'body { direction: rtl }' });
  // With none chosen it goes to the first, also from behind.
  await page.getByRole('button', { name: 'after' }).focus();
  await page.keyboard.press('Shift+Tab');
  await expect(radio(page, 'a')).toBeFocused();
  await page.getByRole('button', { name: 'before' }).focus();
  await page.keyboard.press('Tab');
  await expect(radio(page, 'a')).toBeFocused();
  await expect(words(page)).toHaveText('chosen ');
  await page.keyboard.press('Space');
  await expect(words(page)).toHaveText('chosen a');
  for (const [key, name] of [['ArrowRight', 'b'], ['ArrowDown', 'c'], ['ArrowRight', 'a'], ['ArrowLeft', 'c'], ['ArrowUp', 'b']]) {
    await page.keyboard.press(key);
    await expect(radio(page, name), key).toBeFocused();
    await expect(words(page), key).toHaveText(`chosen ${name}`);
  }
  await page.keyboard.press('Alt+ArrowUp');
  // Nor is it a key of the primary button.
  await page.keyboard.press('Enter');
  await frames(page);
  await expect(words(page)).toHaveText('chosen b');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'after' })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(radio(page, 'b')).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(page.getByRole('button', { name: 'before' })).toBeFocused();
});

test('the focus follows what the application chooses', async ({ page }) => {
  await start(page, 'parts');
  await radio(page, 'a').focus();
  await page.getByRole('button', { name: 'choose' }).evaluate((button) => button.click());
  await expect(radio(page, 'c')).toBeFocused();
  await expect(radio(page, 'c')).toBeChecked();
});

test('the ring of the focus is around its part, also beyond the edge', async ({ page }) => {
  await start(page, 'parts');
  const beside = async () => {
    const shot = await picture(page, 40);
    // Left of the third part, and right of the canvas, which its box ends at.
    return [[165, 170], [201, 206]].map(([from, to]) =>
      Array.from({ length: to - from }, (_, at) => shot.at(from + at + 0.5, 30))
        .some((p) => p.some((part) => part < 240)));
  };
  // The mouse chooses without a ring.
  await mouse(page, 185, 30);
  await expect(words(page)).toHaveText('chosen c');
  expect(await beside()).toEqual([false, false]);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowLeft');
  await expect(radio(page, 'c')).toBeFocused();
  await expect.poll(beside).toEqual([true, true]);
});

test('a part that goes beyond the edge takes no room there', async ({ page }) => {
  await start(page, 'beyond');
  await expect(page.getByRole('radio')).toHaveCount(4);
  await frames(page);
  // Nothing can be scrolled: neither the page nor a view that the canvas is in.
  const rooms = () => widget(page).evaluate((root) => {
    const found = [];
    for (let at = root; at; at = at.assignedSlot ?? at.parentElement ?? at.getRootNode().host) {
      if (at !== document.documentElement && getComputedStyle(at).overflow === 'visible') continue;
      found.push([at.scrollWidth - at.clientWidth, at.scrollHeight - at.clientHeight]);
    }
    return found;
  });
  const found = await rooms();
  expect(found.length).toBeGreaterThan(1);
  expect(found).toEqual(found.map(() => [0, 0]));
  const room = await widget(page).boundingBox();
  const over = await page.getByRole('radio', { name: 'over' }).boundingBox();
  expect([over.x - room.x, over.y - room.y, over.width, over.height]).toEqual([170, 40, 30, 20]);
  // Those outside are parts all the same, for the keys and for a screen reader.
  await page.getByRole('radio', { name: 'over' }).focus();
  for (const name of ['right', 'below', 'before']) {
    await page.keyboard.press('ArrowRight');
    await expect(page.getByRole('radio', { name })).toBeFocused();
    await expect(words(page)).toHaveText(`chosen ${name}`);
  }
  expect(await rooms()).toEqual(found);
  const session = await page.context().newCDPSession(page);
  const { nodes } = await session.send('Accessibility.getFullAXTree');
  expect(nodes.filter((node) => node.role?.value === 'radio' && !node.ignored).map((node) => node.name.value))
    .toEqual(['over', 'right', 'below', 'before']);
});

// 3 and 4.

test('a button that goes up after the canvas was disabled chooses nothing', async ({ page }) => {
  await start(page, 'parts');
  const room = await widget(page).boundingBox();
  const enable = () => press(page, 'enable');
  for (const is_enabled_again of [false, true]) {
    await page.mouse.move(room.x + 20, room.y + 30);
    await page.mouse.down();
    await enable();
    await frames(page);
    if (is_enabled_again) {
      await enable();
      await frames(page);
    }
    await page.mouse.up();
    await frames(page);
    await expect(words(page)).toHaveText('chosen ');
    if (!is_enabled_again) await enable();
  }
  await mouse(page, 20, 30);
  await expect(words(page)).toHaveText('chosen a');
});

// As with the radio buttons of the browser, which our RadioGroup has.
test('an arrow with Ctrl or Meta does nothing, and with Shift what it does alone', async ({ page }) => {
  await start(page, 'parts');
  await radio(page, 'b').focus();
  await page.evaluate(() => {
    window.taken = [];
    addEventListener('keydown', (event) => event.key.startsWith('Arrow') && taken.push(event.defaultPrevented));
  });
  for (const key of ['Control+ArrowRight', 'Meta+ArrowRight', 'Control+ArrowUp', 'Meta+ArrowLeft']) {
    await page.keyboard.press(key);
    await frames(page);
    await expect(radio(page, 'b'), key).toBeFocused();
    await expect(words(page), key).toHaveText('chosen ');
  }
  // The page keeps them.
  expect(await page.evaluate(() => window.taken)).toEqual([false, false, false, false]);
  await page.keyboard.press('Shift+ArrowRight');
  await expect(words(page)).toHaveText('chosen c');
  await page.keyboard.press('Shift+ArrowUp');
  await expect(words(page)).toHaveText('chosen b');
});

// 5.

test('the style sheets of the page do not reach the parts', async ({ page }) => {
  await start(page, 'parts', {
    style: 'button { box-shadow: 0 0 0 6px lime; background: lime !important } button:focus, button:focus-visible { outline: none !important }',
  });
  await frames(page);
  const green = (p) => p[1] > 200 && p[0] < 60 && p[2] < 60;
  expect((await picture(page, 8)).where(green)[0]).toBe(Infinity);
  await radio(page, 'a').focus();
  await page.keyboard.press('ArrowRight');
  await expect(radio(page, 'b')).toBeFocused();
  expect(await radio(page, 'b').evaluate((part) => getComputedStyle(part).outlineStyle)).not.toBe('none');
});

// Touch and two canvases.

test.describe('with a finger', () => {
  test.use({ hasTouch: true });

  test('a tap chooses a part', async ({ page }) => {
    await start(page, 'parts');
    const room = await widget(page).boundingBox();
    await page.touchscreen.tap(room.x + 20, room.y + 30);
    await expect(words(page)).toHaveText('chosen a');
    await page.touchscreen.tap(room.x + 80, room.y + 30);
    await expect(words(page)).toHaveText('chosen b');
  });
});

test('two canvases keep their parts apart', async ({ page }) => {
  await start(page, 'twice');
  const checked = () => page.getByRole('radio').evaluateAll((all) => all.map((part) => part.ariaChecked === 'true'));
  const of = (canvas, name) => page.getByRole('radiogroup', { name: canvas }).getByRole('radio', { name });
  await of('one', 'b').evaluate((part) => part.click());
  await expect.poll(checked).toEqual([false, true, false, false]);
  await page.keyboard.press('Tab');
  await expect(of('other', 'a')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect.poll(checked).toEqual([false, true, false, true]);
  await page.keyboard.press('Shift+Tab');
  await expect(of('one', 'b')).toBeFocused();
});

// A font and the end.

test('a font that the page loads late is drawn with', async ({ page }) => {
  let arrive;
  const wanted = new Promise((resolve) => (arrive = resolve));
  await page.route('**/late.ttf', async (route) => {
    await wanted;
    await route.fulfill({ path: LATE_FONT, contentType: 'font/ttf' });
  });
  await start(page, 'texts', {
    style: '@font-face { font-family: Late; src: url(/late.ttf) } nativane-app > div[slot] { font-family: Late, serif !important }',
  });
  // Read from the canvas itself, as a screenshot waits for the fonts.
  const width = () => widget(page).locator('canvas').evaluate((canvas) => {
    const { data } = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height);
    let right = 0;
    for (let at = 0; at < data.length; at += 4) {
      const [red, green, blue, alpha] = data.slice(at, at + 4);
      if (green > 100 && red < 200 && blue < 200 && alpha > 127) right = Math.max(right, (at / 4) % canvas.width);
    }
    return right;
  });
  await frames(page);
  const before = await width();
  expect(before).toBeGreaterThan(20);
  arrive();
  await expect.poll(width).toBeGreaterThan(before);
});

test('when a canvas ends, so does all that it listens to', async ({ page }) => {
  await start(page, 'dialog', {
    before: () => {
      // What listens to the page, to a query or to the fonts, and each observer.
      window.live = new Map();
      const kind = (target) => [Document, MediaQueryList, FontFaceSet].find((one) => target instanceof one)?.name;
      const add = EventTarget.prototype.addEventListener;
      const remove = EventTarget.prototype.removeEventListener;
      EventTarget.prototype.addEventListener = function (type, call, options) {
        if (kind(this)) live.set(call, `${kind(this)} ${type}`);
        return add.call(this, type, call, options);
      };
      EventTarget.prototype.removeEventListener = function (type, call, options) {
        live.delete(call);
        return remove.call(this, type, call, options);
      };
      for (const Observer of [ResizeObserver, MutationObserver]) {
        const observe = Observer.prototype.observe;
        const disconnect = Observer.prototype.disconnect;
        Observer.prototype.observe = function (target, options) {
          live.set(this, Observer.name);
          return observe.call(this, target, options);
        };
        Observer.prototype.disconnect = function () {
          live.delete(this);
          return disconnect.call(this);
        };
      }
    },
  });
  await frames(page);
  const all = () => page.evaluate(() => [...live.values()].sort());
  const before = await all();
  await page.getByRole('button', { name: 'open' }).click();
  await expect(page.getByRole('radio', { name: 'a' })).toBeFocused();
  expect((await all()).length).toBeGreaterThan(before.length + 4);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect.poll(all).toEqual(before);
});

test('a disabled canvas takes no click and no focus', async ({ page }) => {
  await start(page, 'parts');
  await page.getByRole('button', { name: 'enable' }).click();
  await frames(page);
  await mouse(page, 20, 30);
  await page.getByRole('button', { name: 'before' }).focus();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'after' })).toBeFocused();
  await expect(words(page)).toHaveText('chosen ');
  // The NativeHost is inert, so a screen reader has nothing of it.
  const session = await page.context().newCDPSession(page);
  const { nodes } = await session.send('Accessibility.getFullAXTree');
  expect(nodes.filter((node) => node.role?.value === 'radio' && !node.ignored)).toEqual([]);
});

// The first focus.

for (const [scenario, focused] of [['dialog', 'radio a'], ['dialog-empty', 'button Keep']]) {
  test(`the first focus of a Dialog with the canvas of ${scenario}`, async ({ page }) => {
    await start(page, scenario);
    await page.getByRole('button', { name: 'open' }).click();
    const [role, name] = focused.split(' ');
    await expect(page.getByRole(role, { name, exact: true })).toBeFocused();
    // The canvas ends with its Dialog, and the next one is as the first.
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    page.on('console', (message) => message.type() === 'error' && errors.push(message.text()));
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toBeHidden();
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.getByRole('button', { name: 'open' }).click();
    await expect(page.getByRole(role, { name, exact: true })).toBeFocused();
    expect(errors).toEqual([]);
  });
}

test('it takes the focus that it is given while the interface is built', async ({ page }) => {
  await start(page, 'focus');
  await expect(page.getByRole('radio', { name: 'a' })).toBeFocused();
});

test('a canvas without parts is given no focus', async ({ page }) => {
  await start(page, 'focus-empty');
  await frames(page);
  await expect(page.getByRole('img')).toHaveCount(1);
  expect(await page.evaluate(() => document.activeElement === document.body)).toBe(true);
});

// The size.

test('no picture is without the drawing, nor has that of another size', async ({ page }) => {
  await start(page, 'resize');
  await frames(page);
  // Looks right before the paint, after the canvas itself has: what it has then is what
  // the screen shows.
  await widget(page).evaluate((root) => {
    window.seen = [];
    new ResizeObserver(() => {
      const canvas = root.shadowRoot.querySelector('canvas');
      const context = canvas.getContext('2d');
      const at = (x) => Array.from(context.getImageData(x, canvas.height / 2, 1, 1).data);
      seen.push([root.offsetWidth, canvas.width, at(canvas.width - 1), at(canvas.width - 2)]);
    }).observe(root);
  });
  const edge = [0, 255, 0, 255];
  const inside = [0, 0, 255, 255];
  let count = 0;
  for (const [button, width] of [['wider', 137], ['wider', 174], ['narrower', 154]]) {
    await frames(page);
    await page.getByRole('button', { name: button }).click();
    await expect.poll(() => page.evaluate(() => seen.at(-1)?.[0])).toBe(width);
    expect(await page.evaluate(() => seen.at(-1))).toEqual([width, width, edge, inside]);
    count += 1;
  }
  const all = await page.evaluate(() => seen);
  expect(all.length).toBeGreaterThan(count);
  for (const [width, pixels, last, before] of all) expect([pixels, last, before], `${width}`).toEqual([width, edge, inside]);
});

test('it has as many pixels as the screen when the user zooms', async ({ page }) => {
  await start(page, 'resize');
  const size = () => widget(page).locator('canvas').evaluate((canvas) => [canvas.width, canvas.height]);
  await expect.poll(size).toEqual([100, 40]);
  const session = await page.context().newCDPSession(page);
  for (const scale of [3, 1.5]) {
    await session.send('Emulation.setDeviceMetricsOverride', {
      // As a zoom does, which leaves fewer CSS pixels in the same window.
      width: Math.round(1200 / scale), height: Math.round(900 / scale), deviceScaleFactor: scale, mobile: false,
    });
    await expect.poll(size).toEqual([100 * scale, 40 * scale]);
  }
});

// Time.

// Counts the pictures that are asked for, apart from those of the test itself.
const count = () => {
  window.plainFrame = window.requestAnimationFrame.bind(window);
  window.asked = 0;
  window.requestAnimationFrame = (call) => {
    window.asked += 1;
    return plainFrame(call);
  };
};

// How wide the bar is now, as the canvas has it.
const barWidth = (page) =>
  widget(page).locator('canvas').evaluate((canvas) => {
    const row = canvas.getContext('2d').getImageData(0, 10, canvas.width, 1).data;
    let width = 0;
    while (width < canvas.width && row[4 * width + 3] > 127) width += 1;
    return width;
  });

const press = (page, name) => page.getByRole('button', { name, exact: true }).evaluate((button) => button.click());

async function glide(page, options) {
  await start(page, 'glide', options);
  await frames(page);
  await expect.poll(() => barWidth(page)).toBe(40);
}

test('a value glides, ends exactly, and then no picture is asked for', async ({ page }) => {
  await glide(page, { before: count });
  const asked = () => page.evaluate(() => window.asked);
  const before = await asked();
  await frames(page, 5);
  expect(await asked()).toBe(before);
  // Each width that a picture has on the way.
  await widget(page).locator('canvas').evaluate((canvas) => {
    window.widths = [];
    const look = () => {
      const row = canvas.getContext('2d').getImageData(0, 10, canvas.width, 1).data;
      widths.push(row.filter((part, at) => at % 4 === 3 && part > 127).length);
      if (widths.at(-1) !== 160) plainFrame(look);
    };
    plainFrame(look);
  });
  await press(page, 'grow');
  await expect.poll(() => page.evaluate(() => window.widths.at(-1))).toBe(160);
  const widths = await page.evaluate(() => window.widths);
  expect(widths.filter((width) => width > 40 && width < 160).length).toBeGreaterThan(5);
  expect(widths).toEqual([...widths].sort((a, b) => a - b));
  await frames(page);
  const after = await asked();
  await frames(page, 5);
  expect(await asked()).toBe(after);
});

// Grows and shows that the bar was there at once, with this many pictures asked for.
async function atOnce(page) {
  const before = await page.evaluate(() => window.asked);
  await press(page, 'grow');
  await frames(page);
  expect(await page.evaluate(() => window.asked) - before).toBeLessThanOrEqual(1);
}

test('with reduced motion a value is at its end at once', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await glide(page, { before: count });
  await atOnce(page);
  expect(await barWidth(page)).toBe(160);
});

test('a value is at its end at once while the canvas is out of view', async ({ page }) => {
  await glide(page, { before: count });
  const scroll = (top) => widget(page).evaluate((root, top) => {
    let around = root;
    while (around && !(around.scrollHeight > around.clientHeight && getComputedStyle(around).overflowY !== 'visible')) {
      around = around.assignedSlot ?? around.parentElement ?? around.getRootNode().host;
    }
    around.scrollTop = top;
  }, top);
  await scroll(200);
  await frames(page);
  await atOnce(page);
  await scroll(0);
  expect(await barWidth(page)).toBe(160);
});

test('a glide ends at once when the canvas is hidden', async ({ page }) => {
  await glide(page, { before: count });
  await press(page, 'grow');
  await expect.poll(() => barWidth(page)).toBeGreaterThan(40);
  await press(page, 'hide');
  await frames(page);
  const before = await page.evaluate(() => window.asked);
  await frames(page, 5);
  expect(await page.evaluate(() => window.asked)).toBe(before);
  // Nor does one begin while nobody sees it.
  await press(page, 'shrink');
  await press(page, 'hide');
  await expect.poll(() => barWidth(page)).toBe(40);
  expect(await page.evaluate(() => window.asked) - before).toBeLessThanOrEqual(2);
});

test('a glide ends at once when the page is hidden', async ({ page }) => {
  await glide(page);
  await press(page, 'grow');
  await expect.poll(() => barWidth(page)).toBeGreaterThan(40);
  // As a browser does with a tab in the background, which makes no pictures.
  const width = await page.evaluate(async () => {
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => true });
    window.requestAnimationFrame = () => 0;
    document.dispatchEvent(new Event('visibilitychange'));
    const canvas = document.querySelector('nativane-app > div[slot]').shadowRoot.querySelector('canvas');
    const now = () => canvas.getContext('2d').getImageData(0, 10, canvas.width, 1).data
      .filter((part, at) => at % 4 === 3 && part > 127).length;
    const until = performance.now() + 400;
    while (now() !== 160 && performance.now() < until) await new Promise((resolve) => setTimeout(resolve));
    return now();
  });
  expect(width).toBe(160);
});

test('a value glides after a first drawing with an error', async ({ page }) => {
  await start(page, 'wrong-first');
  await frames(page);
  await press(page, 'mend');
  await expect.poll(() => barWidth(page)).toBe(40);
  await frames(page);
  await press(page, 'grow');
  await frames(page);
  const on_the_way = await barWidth(page);
  expect(on_the_way).toBeLessThan(160);
  await expect.poll(() => barWidth(page)).toBe(160);
});

test('a drawing with an error leaves the one before', async ({ page }) => {
  const errors = [];
  page.on('console', (message) => message.type() === 'error' && errors.push(message.text()));
  await start(page, 'wrong');
  await expect.poll(() => barWidth(page)).toBe(50);
  await press(page, 'break');
  await expect.poll(() => errors.join()).toContain('NaN is no number to draw with');
  expect(await barWidth(page)).toBe(50);
});
