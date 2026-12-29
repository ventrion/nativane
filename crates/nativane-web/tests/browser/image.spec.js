// An Image: an `<img>` over two elements that give it the size of its picture.
const fs = require('fs');
const path = require('path');
const { test, expect, load, mount, set, observe } = require('./helpers');

const pictures = path.join(__dirname, '../../../nativane-conformance/pictures');
const file = (name) => [...fs.readFileSync(path.join(pictures, name))];
const PNG = file('quarters.png');
const JPEG = file('quarters.jpg');

const [RED, GREEN, BLUE, WHITE] = [[255, 0, 0], [0, 128, 0], [0, 0, 255], [255, 255, 255]];
const QUARTERS = [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]];

/** The JPEG as a camera stores it that was turned. */
function turned(orientation) {
  const exif = [0xff, 0xe1, 0, 0x22, ...Buffer.from('Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0', 'latin1'),
    orientation, 0, 0, 0, 0, 0, 0];
  return [...JPEG.slice(0, 2), ...exif, ...JPEG.slice(2)];
}

async function start(page, properties) {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { name: 'column', width: 400 },
    ['Image', { name: 'picture', ...properties }]]]);
  await shown(page);
}

/** Waits until the browser has decoded what is there. */
const shown = (page) => expect.poll(() => page.evaluate(() => {
  const all = [];
  const visit = (root) => root.querySelectorAll('*').forEach((element) => {
    if (element.localName === 'img') all.push(element);
    if (element.shadowRoot) visit(element.shadowRoot);
  });
  visit(document);
  return all.every((img) => img.complete);
})).toBe(true);

const size = async (page) => {
  const { frame } = await observe(page, 'picture');
  return [frame.width, frame.height];
};

/** The colours at places in the Image, given in parts of its width and height. */
async function colors(page, places) {
  const bytes = await page.locator('.nv-image').screenshot();
  return page.evaluate(async ([data, places]) => {
    const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
    const canvas = new OffscreenCanvas(image.width, image.height);
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0);
    return places.map(([x, y]) => [...context.getImageData(x * image.width, y * image.height, 1, 1).data].slice(0, 3));
  }, [bytes.toString('base64'), places]);
}

async function expectColors(page, places, expected) {
  const actual = await colors(page, places);
  const isNear = actual.every((color, i) => color.every((part, j) => Math.abs(part - expected[i][j]) < 8));
  expect(isNear, `${JSON.stringify(actual)} instead of ${JSON.stringify(expected)}`).toBe(true);
}

test('the picture lies in its frame as fit says', async ({ page }) => {
  await start(page, { data: PNG });
  expect(await size(page)).toEqual([40, 20]);
  await expectColors(page, QUARTERS, [RED, GREEN, BLUE, WHITE]);
  await set(page, 'picture', 'width', 100);
  expect(await size(page)).toEqual([100, 50]);
  await set(page, 'picture', 'height', 100);
  await expectColors(page, [[0.2, 0.22], [0.2, 0.28], [0.8, 0.45], [0.2, 0.72], [0.2, 0.78]],
    [WHITE, RED, GREEN, BLUE, WHITE]);
  await set(page, 'picture', 'fit', 'cover');
  await expectColors(page, [[0.02, 0.02], [0.45, 0.45], [0.55, 0.45], [0.98, 0.02], [0.02, 0.98]],
    [RED, RED, GREEN, GREEN, BLUE]);
  await set(page, 'picture', 'fit', 'fill');
  await expectColors(page, [[0.02, 0.02], [0.98, 0.45], [0.45, 0.98], [0.55, 0.55], [0.98, 0.98]],
    [RED, GREEN, BLUE, WHITE, WHITE]);
});

test('a turned JPEG is shown upright', async ({ page }) => {
  await start(page, { data: JPEG });
  const [r, g, b, w] = [RED, GREEN, BLUE, WHITE];
  const all = [[r, g, b, w], [g, r, w, b], [w, b, g, r], [b, w, r, g],
    [r, b, g, w], [b, r, w, g], [w, g, b, r], [g, w, r, b]];
  for (const [i, expected] of all.entries()) {
    await set(page, 'picture', 'data', turned(i + 1));
    await shown(page);
    expect(await size(page)).toEqual(i < 4 ? [32, 16] : [16, 32]);
    await expectColors(page, QUARTERS, expected);
  }
});

test('the size is there before the picture, and goes with one that is broken', async ({ page }) => {
  await start(page, {});
  expect(await size(page)).toEqual([0, 0]);
  await set(page, 'picture', 'data', PNG);
  expect(await size(page)).toEqual([40, 20]);
  // The header is fine, but nothing follows it.
  await set(page, 'picture', 'data', PNG.slice(0, 33));
  await expect.poll(() => size(page)).toEqual([0, 0]);
  await set(page, 'picture', 'data', PNG);
  await shown(page);
  expect(await size(page)).toEqual([40, 20]);
  await expectColors(page, QUARTERS, [RED, GREEN, BLUE, WHITE]);
});

test('screen readers hear of an Image only with a name', async ({ page }) => {
  await start(page, { data: PNG });
  await expect(page.getByRole('img')).toHaveCount(0);
  await set(page, 'picture', 'accessible_label', 'Quarters');
  await expect(page.getByRole('img', { name: 'Quarters' })).toHaveCount(1);
});
