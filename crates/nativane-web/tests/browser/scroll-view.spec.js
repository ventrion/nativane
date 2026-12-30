// ScrollViews in the browser: the bars, the focus, the wheel, and what the browser
// would forget. How they are laid out is compared in compare.spec.js.
const { test, expect, load, mount, call, set, observe, expectFrame } = require('./helpers');

// With bars that take room, as on Windows. Playwright hides them.
test.use({ launchOptions: { ignoreDefaultArgs: ['--hide-scrollbars'] } });

const button = (index) => ['Button', { name: `b${index}`, text: `Button ${index}`, height: 50 }];

// A view of 300 x 200 with twenty buttons, 1000 high.
const list = (properties = {}) => [
  'Window', {},
  ['Column', { name: 'outer' },
    ['ScrollView', { name: 'view', width: 300, height: 200, ...properties },
      ['Column', { name: 'content' }, ...Array.from({ length: 20 }, (_, index) => button(index))]]],
];

/** The element that scrolls in the first ScrollView. */
const scroller = (page) => page.locator('.nv-scroller').first();
const position = (page) => scroller(page).evaluate((node) => node.scrollTop);
const scroll = (page, top) => scroller(page).evaluate((node, top) => { node.scrollTop = top; }, top);

test('the bar has its room also while there is nothing to scroll', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { name: 'outer' },
    ['ScrollView', { name: 'view', width: 300, height: 200 }, ['Column', { name: 'content' }]]]]);
  const { frame: [x, y, width, height] } = await observe(page, 'content');
  expect([x, y, height]).toEqual([0, 0, 200]);
  expect(width).toBeLessThan(300);
  await set(page, 'content', 'height', 900);
  expectFrame(await observe(page, 'content'), [0, 0, width, 900]);

  await set(page, 'content', 'height', 'auto');
  await set(page, 'view', 'axis', 'horizontal');
  const sideways = await observe(page, 'content');
  expectFrame(sideways, [0, 0, 300, 200 - (300 - width)]);
  await set(page, 'content', 'width', 900);
  expectFrame(await observe(page, 'content'), [0, 0, 900, sideways.frame[3]]);
});

test('the frames do not change by scrolling, the places in the window do', async ({ page }) => {
  await load(page);
  await mount(page, list());
  await scroll(page, 420);
  const shown = await observe(page, 'b9');
  expect(shown.frame[1]).toBe(450);
  expect(shown.at[1]).toBe(30);
  expect(await call(page, 'is_out_of_view', '@b9')).toBe(false);
  expect(await call(page, 'is_out_of_view', '@b8')).toBe(false);
  expect(await call(page, 'is_out_of_view', '@b7')).toBe(true);
  expect(await call(page, 'is_out_of_view', '@view')).toBe(false);

  await call(page, 'scroll_into_view', '@b19');
  expect(await position(page)).toBe(800);
  await call(page, 'scroll_into_view', '@b2');
  expect(await position(page)).toBe(100);
  expect(await call(page, 'perform', '@b10', 'scroll_to', undefined)).toBe('ok');
  expect(await position(page)).toBe(350);
  expect(await call(page, 'perform', '@view', 'scroll_to', undefined)).toContain('does not support');
});

test('the position stays when the content changes or the view is hidden or moved', async ({ page }) => {
  await load(page);
  await mount(page, list());
  await scroll(page, 400);
  // What is above the view changes its height; the browser would follow the content.
  await set(page, 'b0', 'height', 150);
  expect(await position(page)).toBe(400);
  await set(page, 'view', 'visible', false);
  await set(page, 'b1', 'height', 60);
  await set(page, 'view', 'visible', true);
  expect(await position(page)).toBe(400);
  await page.evaluate(async () => {
    const row = app.create('Row');
    app.append(ids.outer, row);
    app.append(row, ids.view);
    await turns();
  });
  expect(await position(page)).toBe(400);
  await call(page, 'detach', '@view');
  await call(page, 'append', '@outer', '@view');
  expect(await position(page)).toBe(400);
  // As far as it still exists.
  await page.evaluate(async () => {
    for (let index = 5; index < 20; index++) app.destroy(ids[`b${index}`]);
    await turns();
  });
  expect(await position(page)).toBe(5 * 50 + 110 - 200);
});

test('Tab scrolls to what gets the focus, and a node that moves with it does not', async ({ page }) => {
  await load(page);
  await mount(page, list());
  await page.getByRole('button', { name: 'Button 3', exact: true }).focus();
  await page.keyboard.press('Tab');
  await expect.poll(() => call(page, 'is_out_of_view', '@b4')).toBe(false);
  expect((await observe(page, 'b4')).focused).toBe(true);
  const { at: [, y] } = await observe(page, 'b4');
  expect(y).toBeLessThanOrEqual(150);

  await call(page, 'focus', '@b19');
  expect(await position(page)).toBe(800);
  await scroll(page, 0);
  await call(page, 'insert', '@content', '@b19', 18);
  expect((await observe(page, 'b19')).focused).toBe(true);
  expect(await position(page)).toBe(0);
});

test('nothing scrolls across the axis', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['ScrollView', { name: 'view', width: 300, height: 200 },
      ['Row', { width: 900 }, ['Column', { width: 800, height: 20 }],
        ['Button', { name: 'far', text: 'Far', width: 90 }]]]]]);
  await call(page, 'focus', '@far');
  expect(await scroller(page).evaluate((node) => node.scrollLeft)).toBe(0);
  await scroller(page).evaluate((node) => { node.scrollLeft = 100; });
  expect(await scroller(page).evaluate((node) => node.scrollLeft)).toBe(0);
  expect((await observe(page, 'far')).at[0]).toBe(800);
});

test('the wheel over a hosted element goes to it first', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['ScrollView', { name: 'view', width: 300, height: 200 },
      ['Column', { align: 'stretch' }, ['NativeHost', { name: 'host', height: 150 }],
        ['Column', { name: 'rest', height: 1000 }]]]]]);
  await page.evaluate(async () => {
    const inner = document.createElement('div');
    inner.id = 'inner';
    inner.style.cssText = 'overflow:auto;';
    inner.innerHTML = '<div style="height:2000px">inside</div>';
    app.attach(ids.host, inner);
    await turns();
  });
  await page.mouse.move(100, 50);
  await page.mouse.wheel(0, 100);
  const inner = page.locator('#inner');
  await expect.poll(() => inner.evaluate((node) => node.scrollTop)).toBe(100);
  expect(await position(page)).toBe(0);
  await page.mouse.move(100, 180);
  await page.mouse.wheel(0, 100);
  await expect.poll(() => position(page)).toBe(100);
  // It moves with the content and is cut off at the edge.
  expect((await observe(page, 'host')).at[1]).toBe(-100);
  const above = await page.evaluate(() => document.elementFromPoint(100, 210)?.localName);
  expect(above).toBe('nativane-app');
});

test('a view fills a Window around several containers and leaves room for the rest', async ({ page }) => {
  await load(page);
  await page.setViewportSize({ width: 400, height: 300 });
  await mount(page, ['Window', {}, ['Column', { align: 'stretch' },
    ['Label', { text: 'Top', height: 20 }],
    ['Row', { name: 'row', grow: 1, align: 'stretch' },
      ['Column', { grow: 1, align: 'stretch' },
        ['ScrollView', { name: 'view', grow: 1 }, ['Column', { name: 'content', height: 5000 }]],
        ['Column', { name: 'end', height: 30, shrink: 0 }]]]]]);
  expectFrame(await observe(page, 'row'), [0, 20, 400, 280]);
  expectFrame(await observe(page, 'view'), [0, 0, 400, 250]);
  expectFrame(await observe(page, 'end'), [0, 250, 400, 30]);
  // Without the view, the row is as high as what it has.
  await set(page, 'view', 'visible', false);
  await set(page, 'end', 'height', 500);
  expect((await observe(page, 'row')).frame[3]).toBe(500);
});

// As the test of the same name without a screen, against the style sheet of the backend.
test('a view in one that grows changes nothing around that', async ({ page }) => {
  await load(page);
  await page.setViewportSize({ width: 200, height: 1000 });
  await mount(page, ['Window', {}, ['Column', { name: 'column' }, ['Column', { name: 'panel' },
    ['Column', { height: 16, shrink: 0 }],
    ['ScrollView', { name: 'view', grow: 1 },
      ['Column', {}, ['ScrollView', {}, ['Column', { height: 5000 }]]]]]]]);
  const height = async () => (await observe(page, 'panel')).frame[3];
  await set(page, 'column', 'height', 50);
  expect(await height()).toBe(116);
  // It can be as low as nothing only while it does not grow.
  await set(page, 'view', 'grow', 0);
  expect(await height()).toBe(50);
});

// Two panels in one Column, of which one has much more to show. The numbers are
// those of the test of the core, without its texts.
test('views that grow share the room whatever is in them', async ({ page }) => {
  await load(page);
  await page.setViewportSize({ width: 640, height: 480 });
  const line = (name, height) => ['Column', { name, height, shrink: 0 }];
  const panel = (name, content, ...more) => ['Column', { name, grow: 1, align: 'stretch' },
    line(`${name}-title`, 16),
    ['ScrollView', { name: `${name}-view`, grow: 1 }, ['Column', { name: `${name}-content`, height: content }]],
    ...more];
  await mount(page, ['Window', {}, ['Column', { name: 'all', align: 'stretch' },
    line('toolbar', 24), panel('top', 3200), panel('log', 80, line('clear', 24)), line('status', 16)]]);
  const check = async () => {
    expectFrame(await observe(page, 'top'), [0, 24, 640, 208]);
    expectFrame(await observe(page, 'log'), [0, 232, 640, 232]);
    expectFrame(await observe(page, 'top-view'), [0, 16, 640, 192]);
    expectFrame(await observe(page, 'log-view'), [0, 16, 640, 192]);
    expectFrame(await observe(page, 'clear'), [0, 208, 640, 24]);
    expectFrame(await observe(page, 'status'), [0, 464, 640, 16]);
  };
  await check();
  await set(page, 'top-content', 'height', 4_000_000);
  await check();
  await page.setViewportSize({ width: 640, height: 296 });
  expectFrame(await observe(page, 'top-view'), [0, 16, 640, 100]);
  expectFrame(await observe(page, 'log-view'), [0, 16, 640, 100]);
  expectFrame(await observe(page, 'status'), [0, 280, 640, 16]);
});

test('a view in a Row is as high as the Row, and turned as wide as is left', async ({ page }) => {
  await load(page);
  await page.setViewportSize({ width: 400, height: 300 });
  await mount(page, ['Window', {}, ['Column', { align: 'stretch' },
    ['Row', { name: 'row', grow: 1, align: 'stretch' },
      ['Column', { name: 'side', width: 50, shrink: 0 }],
      ['ScrollView', { name: 'view', grow: 1 }, ['Column', { name: 'content', width: 70, height: 5000 }]]],
    ['Column', { name: 'status', height: 16, shrink: 0 }]]]);
  expectFrame(await observe(page, 'row'), [0, 0, 400, 284]);
  expectFrame(await observe(page, 'view'), [50, 0, 350, 284]);
  await set(page, 'view', 'align_self', 'start');
  expect((await observe(page, 'view')).frame[3]).toBe(5000);
  await set(page, 'view', 'align_self', 'auto');
  await set(page, 'row', 'align', 'start');
  expect((await observe(page, 'view')).frame[3]).toBe(5000);
  await set(page, 'row', 'align', 'stretch');
  expectFrame(await observe(page, 'row'), [0, 0, 400, 284]);
  expectFrame(await observe(page, 'view'), [50, 0, 350, 284]);
  // `grow` has nothing to say about its height.
  await set(page, 'view', 'grow', 0);
  expect((await observe(page, 'view')).frame[3]).toBe(284);
  await set(page, 'view', 'grow', 1);
  // Its width does not come from what is in it, but `grow` still fills the Row.
  await set(page, 'view', 'axis', 'horizontal');
  await set(page, 'content', 'width', 5000);
  await set(page, 'content', 'height', 30);
  expect((await observe(page, 'view')).frame[2]).toBe(350);
  await set(page, 'side', 'width', 330);
  expectFrame(await observe(page, 'side'), [0, 0, 330, 284]);
  expect((await observe(page, 'view')).frame[2]).toBe(70);
});

test('a stretched view follows its container and not its content, also when that changes', async ({ page }) => {
  await load(page);
  await page.setViewportSize({ width: 400, height: 300 });
  await mount(page, ['Window', {}, ['Column', {}, ['Column', { name: 'around' },
    ['ScrollView', { name: 'view', axis: 'horizontal' }, ['Column', { name: 'content', width: 5000, height: 50 }]]]]]);
  const width = async () => (await observe(page, 'view')).frame[2];
  expect(await width()).toBe(400);
  await set(page, 'around', 'align', 'stretch');
  expect(await width()).toBe(100);
  await set(page, 'view', 'align_self', 'start');
  expect(await width()).toBe(400);
  await set(page, 'view', 'align_self', 'auto');
  expect(await width()).toBe(100);
  await set(page, 'around', 'align_self', 'stretch');
  expect(await width()).toBe(400);
  await set(page, 'view', 'width', 250);
  expect(await width()).toBe(250);
  // It still scrolls to the end of what is in it.
  expect(await scroller(page).evaluate((node) => node.scrollWidth - node.clientWidth)).toBe(4750);
});

// Here and not with the other tests of the Table, as the bars of the browser are hidden there.
test('the bar of a Table is beside its columns', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { name: 'column', align: 'start' },
    ['Table', { name: 'table', accessible_label: 'Files' }, ['TableColumn', { width: 100 }]]]]);
  const records = (count) => page.evaluate(async (count) => {
    app.records(ids.table, count, (n) => [`File ${n}`]);
    await turns();
  }, count);
  const width = async () => (await observe(page, 'table')).frame[2];
  await records(10);
  expect(await width()).toBe(100);
  await records(11);
  const grid = page.getByRole('grid');
  const sizes = () => grid.evaluate((grid) => [grid.offsetWidth - grid.clientWidth, grid.clientWidth, grid.scrollWidth]);
  const [bar, ...inside] = await sizes();
  expect(bar).toBeGreaterThan(0);
  expect(inside).toEqual([100, 100]);
  expect(await width()).toBe(100 + bar);
  await records(10);
  expect(await width()).toBe(100);
  // A Table that is lower has both bars, and shows its last row above the one at the bottom.
  await set(page, 'table', 'height', 100);
  await set(page, 'table', 'width', 90);
  await grid.evaluate((grid) => { grid.scrollTop = 1000; });
  const last = await page.getByRole('row').last().boundingBox();
  expect(last.y + last.height).toBeCloseTo(100 - bar, 0);
});

// Here for the same reason.
test('a List is as large as its rows, up to ten, and the bar takes its room from them', async ({ page }) => {
  await load(page);
  await mount(page, ['Window', {}, ['Column', { name: 'outer', align: 'start', width: 500, height: 600 },
    ['List', { name: 'list', row_height: 30 }],
    ['Label', { name: 'below', text: 'Below' }]]]);
  const rows = (count) => page.evaluate(async (count) => {
    app.list_records(ids.list, count, (n, list) => {
      // What a row says about its size has no effect.
      ids[`row${n}`] = build(app, ['Label', { text: `Row ${n}`, height: 200, width: 1000 }], list);
    });
    await turns();
  }, count);
  const size = async () => (await observe(page, 'list')).frame.slice(2);
  const bar = await page.evaluate(() => {
    const view = document.querySelector('nativane-app').shadowRoot.querySelector('[role=list]');
    return view.offsetWidth - view.clientWidth;
  });
  expect(bar).toBeGreaterThan(0);
  await rows(3);
  expect(await size()).toEqual([240, 90]);
  expect((await observe(page, 'row2')).frame).toEqual([0, 60, 240 - bar, 30]);
  expect((await observe(page, 'below')).frame[1]).toBe(90);
  await rows(1000);
  expect(await size()).toEqual([240, 300]);
  // It gives way in both directions, and does not widen what is around it.
  await set(page, 'outer', 'height', 200);
  expect((await size())[1]).toBe(200 - (await observe(page, 'below')).frame[3]);
  await set(page, 'outer', 'width', 100);
  expect((await size())[0]).toBe(100);
  // One that fills its container is 100 high by nature, whatever it has.
  await set(page, 'outer', 'height', 600);
  await page.evaluate(async () => {
    const inner = build(app, ['Column', {}], ids.outer);
    app.append(inner, ids.list);
    app.set(ids.list, 'grow', 1);
    await turns();
  });
  expect(await size()).toEqual([100, 100]);
  await rows(0);
  await set(page, 'list', 'grow', 0);
  expect((await size())[1]).toBe(0);
});
