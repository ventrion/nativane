// Section 6 of the architecture document with an `<iframe>` in a NativeHost:
// the one element whose focus and events are in another document. With
// `sandbox` that document is also of another origin.
const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const tree = ['Window', {}, ['Column', { name: 'column' },
  ['TextInput', { name: 'above' }],
  ['NativeHost', { name: 'host', grow: 1 }],
  ['Button', { name: 'below', text: 'Below' }],
  ['Row', { name: 'row' }],
]];

const content = `<!doctype html><body style="margin: 8px">
  <h1>Local page</h1>
  <input aria-label="Field">
  <button onclick="document.querySelector('h1').textContent = 'Changed'">Change</button>
  <div style="height: 2000px">A long body.</div>`;

// Both kinds: the page around a sandboxed one cannot look into it.
const kinds = [['an iframe', null], ['a sandboxed iframe', 'allow-scripts']];

// Mounts the tree and puts an iframe into the host, or an element with the
// iframe in it. It stays in `window.content`, and `window.loads` counts the documents
// it has loaded.
async function start(page, { sandbox = null, html = content, wrapped = false } = {}) {
  await load(page);
  await mount(page, tree);
  await page.evaluate(async ([html, sandbox, wrapped]) => {
    const iframe = document.createElement('iframe');
    if (sandbox !== null) iframe.setAttribute('sandbox', sandbox);
    iframe.title = 'iframe';
    iframe.srcdoc = html;
    window.loads = 0;
    // Not addEventListener, which the helpers count and so would hold the iframe.
    iframe.onload = () => { loads += 1; };
    window.content = iframe;
    if (wrapped) {
      window.content = document.createElement('div');
      content.append(iframe);
    }
    app.attach(ids.host, content);
    await turns();
  }, [html, sandbox, wrapped]);
  await expect.poll(() => page.evaluate(() => loads)).toBe(1);
}

// Into the document of the iframe, also of another origin.
function inside(page) {
  const iframe = page.frameLocator('iframe');
  const body = iframe.locator('body');
  return {
    field: iframe.locator('input'),
    button: iframe.locator('button'),
    heading: iframe.locator('h1'),
    scroll: () => body.evaluate(() => scrollY),
    active: () => body.evaluate(() => document.activeElement.ariaLabel ?? document.activeElement.textContent.trim().split('\n')[0]),
  };
}

// What has the focus, in the page and, if it is the iframe, inside it.
async function focused(page) {
  const outside = await page.evaluate(() => {
    let active = document.activeElement;
    while (active?.shadowRoot?.activeElement) active = active.shadowRoot.activeElement;
    return active.title || active.textContent || active.localName;
  });
  return outside === 'iframe' ? `iframe: ${await inside(page).active()}` : outside;
}

// Until the browser has drawn, when it takes back what it takes by itself.
const drawn = (page) => page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));

const rect = (page) => page.evaluate(() => {
  const { x, y, width, height } = content.getBoundingClientRect();
  return [x, y, width, height].map(Math.round);
});

const frameOfHost = async (page) => {
  const { at, frame } = await observe(page, 'host');
  return [...at, ...frame.slice(2)].map(Math.round);
};

test('an iframe gets the frame of its host and follows it', async ({ page }) => {
  await start(page);
  const first = await rect(page);
  expect(first).toEqual(await frameOfHost(page));
  const { width, height } = page.viewportSize();
  expect(first[2]).toBeGreaterThan(300);
  expect(first[3]).toBeGreaterThan(height - 100);

  await page.setViewportSize({ width: width - 100, height: height - 100 });
  expect((await rect(page))[3]).toBe(first[3] - 100);
  expect(await rect(page)).toEqual(await frameOfHost(page));
  await set(page, 'below', 'height', 100);
  expect((await rect(page))[3]).toBeLessThan(first[3] - 150);
  expect(await rect(page)).toEqual(await frameOfHost(page));
});

for (const [kind, sandbox] of kinds) {
  test(`pointer and keyboard in ${kind} stay in it`, async ({ page }) => {
    await start(page, { sandbox });
    expect(await page.evaluate(() => content.contentDocument === null)).toBe(sandbox !== null);
    await call(page, 'on', '@above', 'change');
    await call(page, 'on', '@above', 'submit');
    await call(page, 'on', '@below', 'click');
    await page.evaluate(() => {
      window.seen = [];
      for (const type of ['pointerdown', 'click', 'keydown', 'input', 'wheel']) {
        window.addEventListener(type, () => seen.push(type), true);
      }
    });
    const { field, button, heading, scroll } = inside(page);
    await field.click();
    await page.keyboard.type('typed');
    await page.keyboard.press('Enter');
    await expect(field).toHaveValue('typed');
    await button.click();
    await expect(heading).toHaveText('Changed');
    await page.mouse.wheel(0, 300);
    await expect.poll(scroll).toBe(300);
    expect(await page.evaluate(() => seen)).toEqual([]);
    expect(await log(page)).toEqual([]);
    expect((await observe(page, 'host')).focused).toBe(true);
    expect(await call(page, 'content_type', '@host')).toBe('iframe');
  });

  test(`Tab goes through ${kind} in both directions`, async ({ page }) => {
    await start(page, { sandbox });
    const tour = async (key) => {
      const stops = [];
      for (let i = 0; i < 3; i += 1) {
        await page.keyboard.press(key);
        stops.push([await focused(page), (await observe(page, 'host')).focused]);
      }
      return stops;
    };
    await call(page, 'perform', '@above', 'focus');
    expect(await tour('Tab')).toEqual([['iframe: Field', true], ['iframe: Change', true], ['Below', false]]);
    expect(await tour('Shift+Tab')).toEqual([['iframe: Change', true], ['iframe: Field', true], ['input', false]]);
  });

  // The browser takes the focus from other elements that are hidden or inert,
  // but not from an iframe: what the user typed would still go into it.
  const off = (node, property) => [
    (page) => set(page, node, property, false),
    (page) => set(page, node, property, true),
  ];
  for (const [how, [take, giveBack]] of [
    ['disabled', off('host', 'enabled')],
    ['in something disabled', off('column', 'enabled')],
    ['hidden', off('host', 'visible')],
    ['in something hidden', off('column', 'visible')],
    ['out of the tree', [
      (page) => call(page, 'detach', '@host'),
      (page) => call(page, 'insert', '@column', '@host', 1),
    ]],
  ]) {
    test(`${kind} that is ${how} loses the focus`, async ({ page }) => {
      await start(page, { sandbox });
      const { field, active } = inside(page);
      await field.click();
      await page.keyboard.type('a');
      await take(page);
      await page.keyboard.type('b');
      await drawn(page);
      await page.keyboard.type('c');
      await expect(field).toHaveValue('a');
      expect(await focused(page)).toBe('body');
      // Nobody gets it back by itself.
      await giveBack(page);
      await drawn(page);
      await page.keyboard.type('d');
      await expect(field).toHaveValue('a');
      expect((await observe(page, 'host')).focused).toBe(false);
      expect(await active()).not.toBe('Field');
    });
  }

  test(`${kind} that is disabled is out of reach`, async ({ page }) => {
    await start(page, { sandbox });
    const { field, button, heading, scroll } = inside(page);
    const at = await button.boundingBox();
    // The pointer is over it, and the browser has drawn it long enough to scroll it.
    await page.mouse.move(at.x + 5, at.y + 5);
    await page.mouse.wheel(0, 100);
    await expect.poll(scroll).toBe(100);
    await page.mouse.wheel(0, -100);
    await expect.poll(scroll).toBe(0);
    await page.evaluate(() => {
      window.moved = 0;
      addEventListener('pointermove', () => moved++, true);
    });
    await set(page, 'host', 'enabled', false);
    // The browser gives the pointer and the wheel to the iframe by what it has drawn last.
    // One in a process of its own has them even a little longer: the page sees the pointer
    // once it is out.
    await drawn(page);
    let x = 5;
    await expect.poll(async () => {
      await page.mouse.move(at.x + (x = 11 - x), at.y + 5);
      return page.evaluate(() => moved);
    }).toBeGreaterThan(0);
    await page.mouse.click(at.x + 5, at.y + 5);
    await page.mouse.wheel(0, 300);
    await drawn(page);
    await expect(heading).toHaveText('Local page');
    await call(page, 'perform', '@above', 'focus');
    await page.keyboard.press('Tab');
    expect(await focused(page)).toBe('Below');
    await set(page, 'host', 'enabled', true);
    await drawn(page);
    // The wheel scrolls it again. What it was turned by while the iframe was disabled
    // would have arrived before this.
    await expect.poll(async () => {
      await page.mouse.wheel(0, 1);
      return scroll();
    }).toBeGreaterThan(0);
    expect(await scroll()).toBeLessThan(100);
    await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('Shift+Tab');
    await expect(field).toBeFocused();
  });

  test(`${kind} keeps its document when its host is hidden or moved`, async ({ page }) => {
    await start(page, { sandbox });
    const { field, scroll } = inside(page);
    await field.click();
    await page.keyboard.type('kept');
    await page.mouse.wheel(0, 100);
    await expect.poll(scroll).toBe(100);
    // Moved, the iframe keeps the focus too.
    await call(page, 'append', '@row', '@host');
    await drawn(page);
    await page.keyboard.type('!');
    await expect(field).toHaveValue('kept!');
    await call(page, 'insert', '@column', '@host', 1);
    await set(page, 'host', 'visible', false);
    await drawn(page);
    await set(page, 'host', 'visible', true);
    await expect(field).toHaveValue('kept!');
    expect(await page.evaluate(() => loads)).toBe(1);
  });
}

test('an iframe inside the element in the host loses the focus too', async ({ page }) => {
  await start(page, { wrapped: true });
  const { field } = inside(page);
  await field.click();
  await set(page, 'host', 'enabled', false);
  await page.keyboard.type('a');
  await expect(field).toHaveValue('');
  expect(await focused(page)).toBe('body');
});

// The iframe itself takes the focus, so it is not passed over
// like an element with nothing to focus.
test('an iframe with nothing to focus is a stop of its own', async ({ page }) => {
  await start(page, { html: '<p>text</p>' });
  await call(page, 'perform', '@above', 'focus');
  await page.keyboard.press('Tab');
  expect((await observe(page, 'host')).focused).toBe(true);
  await page.keyboard.press('Tab');
  expect(await focused(page)).toBe('Below');
});

for (const [kind, sandbox] of kinds) {
  test(`${kind} can be given the focus`, async ({ page }) => {
    await start(page, { sandbox });
    await call(page, 'focus', '@host');
    expect((await observe(page, 'host')).focused).toBe(true);
    await page.keyboard.press('Tab');
    expect(await focused(page)).toBe('iframe: Field');
  });
}

// A browser loads the document of an iframe again whenever the iframe comes
// into the page. Taking it out of the host and putting it in again does that.
test('a detached iframe is loaded again, and one that goes is released', async ({ page }) => {
  await start(page);
  const { field } = inside(page);
  await field.fill('lost');
  await page.evaluate(async () => {
    app.detach_content(ids.host);
    app.attach(ids.host, content);
    await turns();
  });
  await expect.poll(() => page.evaluate(() => loads)).toBe(2);
  await expect(field).toHaveValue('');

  const session = await page.context().newCDPSession(page);
  await page.evaluate(() => {
    window.inner = content.contentWindow;
    window.weak = new WeakRef(content);
    delete window.content;
  });
  await call(page, 'destroy', '@host');
  expect(await page.evaluate(() => inner.closed)).toBe(true);
  await expect.poll(async () => {
    await session.send('HeapProfiler.collectGarbage');
    return page.evaluate(() => weak.deref() === undefined);
  }).toBe(true);
});

test('closing the window takes the iframe with it', async ({ page }) => {
  await start(page);
  await call(page, 'perform', '@window', 'close');
  await expect(page.locator('iframe')).toHaveCount(0);
  expect(await page.evaluate(() => [content.parentNode, content.getAttribute('slot')])).toEqual([null, null]);
});

// What `tree` and `issues` say about the host, asked through the protocol. The
// application of the conformance suite cannot be told to attach an iframe, so the
// test puts one in place of the element of a host.
test('the inspection sees the iframe as the content of the host', async ({ page }) => {
  await page.goto('/?scenario=hosted_widget');
  await page.evaluate(() => (window.NATIVANE_INSPECT = '1'));
  await page.evaluate(async () => (await import('/pkg/nativane-conformance.js')).default());
  await page.evaluate((html) => {
    const old = document.querySelector('nativane-app > [slot^="nv-host-"]');
    const iframe = document.createElement('iframe');
    iframe.slot = old.slot;
    iframe.srcdoc = html;
    old.replaceWith(iframe);
  }, content);
  await inside(page).field.click();
  const ask = async (method) => {
    const request = JSON.stringify({ jsonrpc: '2.0', id: 1, method });
    return JSON.parse(await page.evaluate((request) => window.__nativane__(request), request)).result;
  };
  const column = (await ask('tree')).roots[0].children[0];
  const host = column.children.find((node) => node.id === 'natural');
  // The host has the natural size of the iframe, with its border.
  expect(host).toMatchObject({ content: 'iframe', focused: true, frame: [0, 20, 304, 154], issues: [] });
  expect((await ask('issues')).issues).toEqual([]);
});
