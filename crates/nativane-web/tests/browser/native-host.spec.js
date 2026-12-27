// Section 6 of the architecture document: elements of the page in a NativeHost.
const { test, expect, load, mount, call, set, log, observe } = require('./helpers');

const tree = ['Window', {}, ['Column', { name: 'column' },
  ['Button', { name: 'before', text: 'Before' }],
  ['NativeHost', { name: 'host' }],
  ['TextInput', { name: 'after' }],
  ['Row', { name: 'row' }],
]];

// Mounts the tree and defines `<my-element>`, which writes down when it comes
// and goes.
async function start(page, options = {}) {
  await load(page, options);
  await page.evaluate(() => {
    window.calls = [];
    customElements.define('my-element', class extends HTMLElement {
      connectedCallback() { calls.push(`connected ${this.title}`); }
      disconnectedCallback() { calls.push(`disconnected ${this.title}`); this.gone?.(); }
    });
    // An element from HTML, without a parent.
    window.make = (html) => {
      const box = document.createElement('div');
      box.innerHTML = html;
      const element = box.firstElementChild;
      element.remove();
      return element;
    };
  });
  await mount(page, tree, options);
}

// Attaches an element made from HTML, which stays in `window.content`.
const attach = (page, html, host = 'host') => page.evaluate(async ([html, host]) => {
  window.content = make(html);
  app.attach(ids[host], content);
  await turns();
}, [html, host]);

const size = async (page, host = 'host') => {
  const observed = await observe(page, host);
  return observed && observed.frame.slice(2).map(Math.round);
};

// The box of the element, relative to the frame of its host.
async function box(page) {
  const { at } = await observe(page, 'host');
  const rect = await page.evaluate(() => content.getBoundingClientRect().toJSON());
  return [rect.x - at[0], rect.y - at[1], rect.width, rect.height].map(Math.round);
}

test('an element has its natural size unless the properties say otherwise', async ({ page }) => {
  await start(page);
  expect(await size(page)).toEqual([0, 0]);
  expect(await call(page, 'content_type', '@host')).toBeUndefined();

  // An element of the page is `display: inline` if nobody says otherwise.
  await attach(page, '<my-element><div style="width: 120px; height: 30px"></div></my-element>');
  expect(await call(page, 'content_type', '@host')).toBe('my-element');
  expect(await size(page)).toEqual([120, 30]);
  expect(await box(page)).toEqual([0, 0, 120, 30]);

  // It gets the frame, whatever decides it.
  await set(page, 'host', 'width', 200);
  await set(page, 'host', 'height', 80);
  expect(await box(page)).toEqual([0, 0, 200, 80]);
  await set(page, 'host', 'width', 50);
  await set(page, 'host', 'height', 'auto');
  expect(await box(page)).toEqual([0, 0, 50, 30]);
  await set(page, 'host', 'width', 'auto');
  await set(page, 'host', 'min_height', 90);
  expect(await box(page)).toEqual([0, 0, 120, 90]);
  await set(page, 'host', 'align_self', 'stretch');
  await set(page, 'host', 'grow', 1);
  const { width, height } = page.viewportSize();
  const [, , wide, high] = await box(page);
  expect(wide).toBe(width);
  expect(high).toBeGreaterThan(height - 100);

  // It follows the window.
  await page.setViewportSize({ width: width - 100, height: height - 60 });
  expect(await box(page)).toEqual([0, 0, width - 100, high - 60]);
  expect(await size(page)).toEqual([width - 100, high - 60]);
});

test('an element gets the frame whatever its kind and its own style', async ({ page }) => {
  await start(page, { style: '.map { height: 60px; min-width: 70px } .tall { min-height: 40px }' });
  const cases = [
    ['<canvas></canvas>', [300, 150]],
    ['<iframe style="border: 0"></iframe>', [300, 150]],
    ['<svg width="40" height="20"></svg>', [40, 20]],
    ['<div class="map"></div>', [70, 60]],
    ['<my-element class="tall">x</my-element>', [null, 40]],
    ['<textarea style="width: auto"></textarea>', [null, null]],
  ];
  for (const [html, [width, height]] of cases) {
    await attach(page, html);
    const [w, h] = await size(page);
    expect([width ?? w, height ?? h], html).toEqual([w, h]);
    expect(await box(page), html).toEqual([0, 0, w, h]);
    await set(page, 'host', 'width', 400);
    await set(page, 'host', 'height', 200);
    // A width that an attribute or a style sheet gives stays, as documented.
    expect(await box(page), html).toEqual([0, 0, html.startsWith('<svg') ? 40 : 400, 200]);
    await set(page, 'host', 'height', 50);
    expect((await box(page))[3], html).toBe(50);
    await set(page, 'host', 'width', 'auto');
    await set(page, 'host', 'height', 'auto');
  }
});

test('an element gets the frame when its content is larger', async ({ page }) => {
  await start(page, { style: '.tall { min-height: 90px }' });
  const inside = '<div style="width: 120px; height: 200px"></div>';
  await set(page, 'host', 'width', 50);
  await set(page, 'host', 'height', 80);
  await attach(page, `<my-element>${inside}</my-element>`);
  expect(await box(page)).toEqual([0, 0, 50, 80]);
  await attach(page, `<button>${inside}</button>`);
  expect(await box(page)).toEqual([0, 0, 50, 80]);
  // Only what the page itself says keeps it larger.
  await attach(page, `<my-element class="tall">${inside}</my-element>`);
  expect(await box(page)).toEqual([0, 0, 50, 90]);
});

test('a rule of the page does not take the frame from an element', async ({ page }) => {
  await start(page, { style: 'my-element { flex: none; align-self: start }' });
  await attach(page, '<my-element>x</my-element>');
  await set(page, 'host', 'width', 200);
  await set(page, 'host', 'height', 80);
  expect(await box(page)).toEqual([0, 0, 200, 80]);
});

test('an element that is positioned stays in its host', async ({ page }) => {
  await start(page);
  await set(page, 'host', 'width', 200);
  await set(page, 'host', 'height', 80);
  await attach(page, '<div style="position: absolute; inset: 0"></div>');
  expect(await box(page)).toEqual([0, 0, 200, 80]);
});

test('an element can need more height when it is narrow, and changes its size itself', async ({ page }) => {
  await start(page);
  await attach(page, '<p style="margin: 0">one two three</p>');
  const [wide, line] = await size(page);
  await set(page, 'host', 'width', 40);
  expect(await size(page)).toEqual([40, 3 * line]);
  await set(page, 'host', 'width', 'auto');
  // What is behind the application's back is followed without a turn.
  await page.evaluate(() => { content.textContent = 'one two three four'; });
  expect((await size(page))[0]).toBeGreaterThan(wide);
  const below = (await observe(page, 'after')).frame[1];
  await page.evaluate(() => { content.style.height = '100px'; });
  expect(await size(page)).toEqual([expect.any(Number), 100]);
  expect((await observe(page, 'after')).frame[1]).toBe(below + 100 - line);
  await page.evaluate(() => { content.style.display = 'none'; });
  expect(await size(page)).toEqual([0, 0]);
});

test('an element keeps the styles of the page and its direction', async ({ page }) => {
  await start(page, {
    body: '<main dir="rtl"></main>',
    style: 'p { color: rgb(1, 2, 3); padding: 7px } main { font-size: 40px }',
    into: 'main',
  });
  await attach(page, '<p id="mine">text</p>');
  const style = await page.evaluate(() => {
    const { color, paddingTop, fontSize, direction } = getComputedStyle(document.querySelector('#mine'));
    return [color, paddingTop, fontSize, direction];
  });
  expect(style).toEqual(['rgb(1, 2, 3)', '7px', '14px', 'rtl']);
  await expect(page.locator('#mine')).toBeVisible();
});

test.describe('with two device pixels for each of CSS', () => {
  test.use({ deviceScaleFactor: 2 });
  test('sizes are in the units of the element', async ({ page }) => {
    await start(page);
    await attach(page, '<div></div>');
    await set(page, 'host', 'width', 50.5);
    await set(page, 'host', 'height', 20);
    expect(await page.evaluate(() => content.getBoundingClientRect().width)).toBe(50.5);
  });
});

// A `WeakRef` that is empty after a garbage collection proves that nobody holds
// the element any more, neither the page nor the memory of the application. The
// browser may take more than one collection for it, so the test repeats them.
test('an element that is replaced, detached or destroyed is released', async ({ page }) => {
  await start(page);
  const session = await page.context().newCDPSession(page);
  const isAlive = async (name = 'last') => {
    await session.send('HeapProfiler.collectGarbage');
    return page.evaluate((name) => window[name].deref() !== undefined, name);
  };
  const attachWeakly = (title, host) => page.evaluate(async ([title, host]) => {
    const element = make(`<my-element title="${title}">x</my-element>`);
    window.last = new WeakRef(element);
    app.attach(ids[host], element);
    await turns();
  }, [title, host ?? 'host']);

  await attachWeakly('first');
  expect(await isAlive()).toBe(true);
  // Replace. The callbacks tell that the first one has gone by the time the
  // second one comes.
  await page.evaluate(() => { window.first = last; });
  await attachWeakly('second');
  await expect.poll(() => isAlive('first')).toBe(false);
  expect(await isAlive()).toBe(true);
  // Detach.
  await page.evaluate(async () => { app.detach_content(ids.host); await turns(); });
  await expect.poll(() => isAlive()).toBe(false);
  // Destroy, with an ancestor.
  await attachWeakly('third');
  await call(page, 'destroy', '@column');
  await expect.poll(() => isAlive()).toBe(false);
  // Destroy before a turn has seen the host.
  await page.evaluate(async () => {
    const element = make('<my-element title="fourth"></my-element>');
    window.last = new WeakRef(element);
    const host = app.create('NativeHost');
    app.attach(host, element);
    app.destroy(host);
    await turns();
  });
  await expect.poll(() => isAlive()).toBe(false);
  // The end of the application.
  await page.evaluate(async () => { ids.host = app.create('NativeHost'); });
  await attachWeakly('fifth');
  await call(page, 'unmount');
  await expect.poll(() => isAlive()).toBe(false);
  const names = ['first', 'second', 'third', 'fourth', 'fifth'];
  expect(await page.evaluate(() => calls)).toEqual(
    names.flatMap((name) => [`connected ${name}`, `disconnected ${name}`]),
  );
});

test('an element that goes has no parent and no trace of the host', async ({ page }) => {
  await start(page);
  const result = await page.evaluate(async () => {
    const [first, second, third] = [1, 2, 3].map(() => make('<p>text</p>'));
    app.attach(ids.host, first);
    app.attach(ids.host, first);
    app.attach(ids.host, second);
    const replaced = [first.outerHTML, first.parentNode];
    const detached = app.detach_content(ids.host) === second;
    const nothing = app.detach_content(ids.host);
    app.attach(ids.host, third);
    app.unmount();
    let error;
    try { app.attach(ids.host, first); } catch (e) { error = e.message; }
    return [...replaced, detached, second.outerHTML, nothing, third.parentNode, third.outerHTML, error];
  });
  const text = '<p>text</p>';
  expect(result).toEqual([text, null, true, text, undefined, null, text, 'unmounted']);
});

test('what cannot be hosted is refused and changes nothing', async ({ page }) => {
  await start(page, { body: '<main><p>text</p></main><iframe></iframe>', into: 'main' });
  await attach(page, '<my-element title="kept">x</my-element>');
  const errors = await page.evaluate(() => {
    const refused = (element, node = ids.host) => {
      const parent = element.parentNode;
      try {
        app.attach(node, element);
        return 'accepted';
      } catch (error) {
        const same = element.parentNode === parent && content.assignedSlot !== null;
        return same ? error.message : 'something has changed';
      }
    };
    const fragment = document.createDocumentFragment();
    fragment.append(document.createElement('p'));
    const shadow = document.createElement('div').attachShadow({ mode: 'open' });
    shadow.append(document.createElement('p'));
    return {
      parent: refused(document.querySelector('main > p')),
      fragment: refused(fragment.firstChild),
      shadow: refused(shadow.firstChild),
      document: refused(document.querySelector('iframe').contentDocument.createElement('p')),
      button: refused(document.createElement('p'), ids.before),
    };
  });
  const cannot = (reason) => `the widget cannot be hosted: ${reason}`;
  expect(errors).toEqual({
    parent: cannot('it has a parent already'),
    fragment: cannot('it has a parent already'),
    shadow: cannot('it has a parent already'),
    document: cannot('it belongs to another document'),
    button: 'a Button cannot host a platform widget',
  });
});

// The ancestor has no parent of its own, and a shadow root on the way.
test('an element cannot be hosted in itself', async ({ page }) => {
  await start(page);
  const error = await page.evaluate(() => {
    const outside = document.createElement('section');
    const between = document.createElement('div');
    outside.append(between);
    between.attachShadow({ mode: 'open' }).append(document.querySelector('nativane-app'));
    try { app.attach(ids.host, outside); } catch (error) { return error.message; }
  });
  expect(error).toBe('the widget cannot be hosted: the NativeHost is inside it');
});

test('the application may take the element away itself', async ({ page }) => {
  await start(page, { body: '<main></main><aside></aside>', into: 'main' });
  await attach(page, '<my-element><div style="width: 50px; height: 20px"></div></my-element>');
  expect(await size(page)).toEqual([50, 20]);
  await page.evaluate(() => content.remove());
  expect(await size(page)).toEqual([0, 0]);
  expect(await call(page, 'content_type', '@host')).toBeUndefined();
  // Or puts it elsewhere, where it stays.
  await page.evaluate(() => {
    app.attach(ids.host, content);
    document.querySelector('aside').append(content);
  });
  await attach(page, '<p style="width: 30px; height: 10px; margin: 0"></p>');
  expect(await size(page)).toEqual([30, 10]);
  expect(await page.evaluate(() => document.querySelector('aside').children.length)).toBe(1);
  expect(await call(page, 'log')).toEqual([]);
});

// What has the focus, across all shadow roots.
const focused = (page) => page.evaluate(() => {
  let active = document.activeElement;
  while (active?.shadowRoot?.activeElement) active = active.shadowRoot.activeElement;
  return active?.title || active?.textContent || active?.localName;
});

test('Tab enters and leaves the element in both directions', async ({ page }) => {
  await start(page);
  const tour = async (key, count) => {
    const names = [];
    for (let i = 0; i < count; i += 1) {
      await page.keyboard.press(key);
      names.push(await focused(page));
    }
    return names;
  };
  await call(page, 'perform', '@before', 'focus');
  // Several children.
  await attach(page, '<div><button>One</button><p>text</p><button>Two</button></div>');
  expect(await tour('Tab', 3)).toEqual(['One', 'Two', 'input']);
  expect(await tour('Shift+Tab', 3)).toEqual(['Two', 'One', 'Before']);
  // The element itself.
  await attach(page, '<my-element tabindex="0" title="Own">x</my-element>');
  expect(await tour('Tab', 2)).toEqual(['Own', 'input']);
  expect(await tour('Shift+Tab', 1)).toEqual(['Own']);
  expect((await observe(page, 'host')).focused).toBe(true);
  expect((await observe(page, 'after')).focused).toBe(false);
  expect(await tour('Shift+Tab', 1)).toEqual(['Before']);
  expect((await observe(page, 'host')).focused).toBe(false);
  // Nothing to focus, a hidden element, and one that is disabled.
  await attach(page, '<p>text</p>');
  expect(await tour('Tab', 1)).toEqual(['input']);
  expect(await tour('Shift+Tab', 1)).toEqual(['Before']);
  await attach(page, '<div style="display: none"><button>One</button></div>');
  expect(await tour('Tab', 1)).toEqual(['input']);
  expect(await tour('Shift+Tab', 1)).toEqual(['Before']);
  await attach(page, '<button>One</button>');
  await set(page, 'host', 'enabled', false);
  expect(await tour('Tab', 1)).toEqual(['input']);
  await set(page, 'host', 'enabled', true);
  expect(await tour('Shift+Tab', 2)).toEqual(['One', 'Before']);
});

test('a host gives the focus to its element, or to the first thing in it that takes one', async ({ page }) => {
  await start(page);
  await page.evaluate(() => {
    customElements.define('delegating-element', class extends HTMLElement {
      constructor() {
        super();
        const root = this.attachShadow({ mode: 'open', delegatesFocus: true });
        root.innerHTML = '<p>text</p><button>Delegated</button>';
      }
    });
    customElements.define('shadow-element', class extends HTMLElement {
      constructor() {
        super();
        const root = this.attachShadow({ mode: 'open' });
        root.innerHTML = '<p>text</p><slot></slot><button>Shadowed</button>';
      }
    });
  });
  const give = async () => {
    await call(page, 'perform', '@before', 'focus');
    const result = await call(page, 'perform', '@host', 'focus');
    return [result, await focused(page), (await observe(page, 'host')).focused];
  };
  const cases = [
    ['<div tabindex="0" title="Own"><button>One</button></div>', 'Own'],
    // Not what is hidden, disabled or inert.
    ['<div><p>text</p><button hidden>a</button><button disabled>b</button>'
      + '<div inert><button>c</button></div><button>One</button><button>Two</button></div>', 'One'],
    // Script can focus what Tab does not reach.
    ['<div><span tabindex="-1">Listed</span></div>', 'Listed'],
    ['<delegating-element></delegating-element>', 'Delegated'],
    ['<div><delegating-element></delegating-element></div>', 'Delegated'],
    ['<canvas tabindex="0" title="Drawn"></canvas>', 'Drawn'],
    ['<div><svg width="9" height="9"><a href="#x" title="Drawn"></a></svg></div>', 'a'],
    ['<iframe title="Framed" srcdoc="<p>text</p>"></iframe>', 'Framed'],
    ['<div><iframe title="Framed"></iframe></div>', 'Framed'],
    // In the order of what is shown.
    ['<shadow-element></shadow-element>', 'Shadowed'],
    ['<div><shadow-element><button>Slotted</button></shadow-element></div>', 'Slotted'],
  ];
  for (const [html, name] of cases) {
    await attach(page, html);
    expect(await give(), html).toEqual(['ok', name, true]);
  }

  // It stays where it is.
  await attach(page, '<div><button>One</button><button>Two</button></div>');
  await page.getByRole('button', { name: 'Two' }).focus();
  expect(await call(page, 'perform', '@host', 'focus')).toBe('ok');
  expect(await focused(page)).toBe('Two');
});

test('a host with nothing to focus refuses it', async ({ page }) => {
  await start(page);
  await call(page, 'perform', '@before', 'focus');
  const refused = async (reason) => {
    expect(await call(page, 'perform', '@host', 'focus')).toContain(reason);
    // For the application it is no error.
    await call(page, 'focus', '@host');
    expect(await log(page)).toEqual([]);
    expect(await focused(page)).toBe('Before');
  };
  await refused('the NativeHost is empty');
  for (const html of ['<p>text</p>', '<div><button disabled>a</button></div>',
    '<div style="display: none"><button>One</button></div>']) {
    await attach(page, html);
    await refused('nothing in the NativeHost takes the focus');
  }
  await attach(page, '<button>One</button>');
  await set(page, 'host', 'enabled', false);
  await refused('disabled');
  await set(page, 'host', 'enabled', true);
  await set(page, 'host', 'visible', false);
  await refused('not shown');
});

test('the application gives the focus to an element it attaches in the same turn', async ({ page }) => {
  await start(page);
  await page.evaluate(async () => {
    app.attach(ids.host, make('<div><button>One</button></div>'));
    app.focus(ids.host);
    await turns();
  });
  expect(await focused(page)).toBe('One');
});

test('events inside the element belong to the application', async ({ page }) => {
  await start(page);
  await call(page, 'on', '@before', 'click');
  await call(page, 'on', '@after', 'submit');
  await call(page, 'on', '@after', 'change');
  await attach(page, '<form><input title="Own"><button type="button">Inside</button></form>');
  await page.evaluate(() => {
    window.seen = [];
    const own = (event) => seen.push(`${event.type} ${event.key ?? event.target.textContent}`);
    content.addEventListener('submit', (event) => event.preventDefault());
    content.addEventListener('keydown', (event) => event.defaultPrevented || own(event));
    content.addEventListener('click', (event) => event.isTrusted && own(event));
  });
  await page.locator('input[title=Own]').focus();
  await page.keyboard.type('a');
  await page.keyboard.press('Enter');
  await page.getByRole('button', { name: 'Inside' }).click();
  expect(await page.evaluate(() => seen)).toEqual(['keydown a', 'keydown Enter', 'click Inside']);
  expect(await log(page)).toEqual([]);
});

test('a host that is hidden, disabled or moved keeps its element', async ({ page }) => {
  await start(page);
  await attach(page, '<my-element title="kept"><button>Inside</button></my-element>');
  const inside = page.getByRole('button', { name: 'Inside' });
  await page.evaluate(() => {
    window.clicks = 0;
    content.firstChild.onclick = () => { clicks += 1; };
  });
  await inside.focus();
  // To another place and another parent, with the focus.
  await call(page, 'insert', '@column', '@host', 0);
  expect((await observe(page, 'host')).frame[1]).toBe(0);
  await call(page, 'append', '@row', '@host');
  await page.evaluate(() => new Promise(requestAnimationFrame));
  expect(await focused(page)).toBe('Inside');

  await set(page, 'host', 'visible', false);
  await expect(inside).toBeHidden();
  expect(await observe(page, 'host')).toBeNull();
  expect(await call(page, 'content_type', '@host')).toBe('my-element');
  await set(page, 'host', 'visible', true);
  await expect(inside).toBeVisible();

  // Also by an ancestor, and with a host that is moved out of it again.
  const click = async () => {
    const { x, y } = await inside.boundingBox();
    await page.mouse.click(x + 5, y + 5);
    return page.evaluate(() => clicks);
  };
  expect(await click()).toBe(1);
  await set(page, 'row', 'enabled', false);
  expect(await click()).toBe(1);
  await call(page, 'append', '@column', '@host');
  expect(await click()).toBe(2);
  await set(page, 'host', 'enabled', false);
  expect(await click()).toBe(2);

  await call(page, 'detach', '@host');
  expect(await page.evaluate(() => content.isConnected)).toBe(true);
  await set(page, 'host', 'enabled', true);
  await call(page, 'append', '@column', '@host');
  await expect(inside).toBeVisible();
  expect(await page.evaluate(() => calls)).toEqual(['connected kept']);
});

test('an element can go at any moment', async ({ page }) => {
  await start(page);
  for (const how of ['detach', 'replace', 'destroy', 'unmount']) {
    for (const where of ['in its own event', 'in a turn']) {
      const result = await page.evaluate(async ([how, where, tree]) => {
        if (app.finished()) {
          window.ids = {};
          window.app = new Fixture();
          ids.window = build(app, tree);
          await turns();
        }
        const element = make('<div><button>Go</button></div>');
        app.attach(ids.host, element);
        await turns();
        element.firstChild.focus();
        const go = {
          detach: () => app.detach_content(ids.host),
          replace: () => app.attach(ids.host, make('<p>new</p>')),
          destroy: () => app.destroy(ids.host),
          unmount: () => app.unmount(),
        }[how];
        let isDone = false;
        const run = () => { go(); isDone = true; };
        if (where === 'in a turn') {
          app.on_call(ids.before, 'click', run);
          app.perform(ids.before, 'click');
        } else {
          element.firstChild.onclick = run;
          element.firstChild.click();
        }
        await turns();
        const type = how === 'detach' || how === 'replace' ? app.content_type(ids.host) : 'gone';
        if (how === 'destroy') {
          ids.host = app.create('NativeHost');
          app.append(ids.column, ids.host);
        }
        return [isDone, element.parentNode, type, document.activeElement === document.body];
      }, [how, where, tree]);
      const type = { detach: undefined, replace: 'p' };
      expect(result, `${how} ${where}`).toEqual([true, null, how in type ? type[how] : 'gone', true]);
    }
  }
  expect(await page.evaluate(() => document.querySelectorAll('nativane-app').length)).toBe(0);
});

test('an element that goes may change its host', async ({ page }) => {
  await start(page);
  const result = await page.evaluate(async () => {
    const [first, last] = [make('<my-element></my-element>'), make('<my-element></my-element>')];
    first.gone = () => app.attach(ids.host, last);
    app.attach(ids.host, first);
    app.attach(ids.host, make('<p>loses</p>'));
    const type = app.content_type(ids.host);
    // Also while the node is destroyed, and while everything ends.
    let error;
    last.gone = () => {
      try { app.attach(ids.host, make('<p>late</p>')); } catch (e) { error = e.message; }
    };
    app.destroy(ids.host);
    await turns();
    const destroyed = error;
    ids.host = app.create('NativeHost');
    app.attach(ids.host, last);
    app.unmount();
    return [type, destroyed, error, last.parentNode];
  });
  expect(result).toEqual(['my-element', expect.stringContaining('node'), 'unmounted', null]);
});

test('an element is free as soon as its host is destroyed', async ({ page }) => {
  await start(page);
  const result = await page.evaluate(async () => {
    const element = make('<p>text</p>');
    const other = app.create('NativeHost');
    app.attach(other, element);
    app.destroy(other);
    // No turn has told of it yet.
    app.attach(ids.host, element);
    const type = app.content_type(ids.host);
    await turns();
    return [type, app.content_type(ids.host), element.isConnected];
  });
  expect(result).toEqual(['p', 'p', true]);
});

test('an element that goes may bring another free one to a host', async ({ page }) => {
  await start(page);
  const result = await page.evaluate(async () => {
    const [first, last] = [make('<my-element></my-element>'), make('<p>text</p>')];
    const [one, two] = [app.create('NativeHost'), app.create('NativeHost')];
    app.attach(one, first);
    app.attach(two, last);
    first.gone = () => app.attach(ids.host, last);
    app.destroy(one);
    app.destroy(two);
    await turns();
    return [app.content_type(ids.host), last.isConnected, first.parentNode];
  });
  expect(result).toEqual(['p', true, null]);
});

// Code of the application runs in the middle of a change of the host: that of a
// custom element, and that of an event which the browser sends at once. All of
// it may change the host again.
test('an element may change its host in any callback', async ({ page }) => {
  await start(page);
  const emitted = await page.evaluate(async (tree) => {
    customElements.define('reacting-element', class extends HTMLElement {
      static observedAttributes = ['slot'];
      connectedCallback() { this.react?.('connected'); }
      disconnectedCallback() { this.react?.('disconnected'); }
      attributeChangedCallback() { this.react?.('attribute'); }
    });
    const emitted = new Set();
    const change = async (cause, moment, reaction) => {
      if (app.finished()) {
        window.ids = {};
        window.app = new Fixture();
        ids.window = build(app, tree);
      }
      const host = app.create('NativeHost');
      app.append(ids.column, host);
      await turns();
      const root = document.querySelector('nativane-app');
      const element = make('<reacting-element><button>Inside</button></reacting-element>');
      const [next, other] = [make('<p>next</p>'), make('<p>other</p>')];
      const shadow = root.shadowRoot;
      if (cause !== 'attach') {
        app.attach(host, element);
        await turns();
        element.firstChild.focus();
      }

      let error;
      let isDone = false;
      element.react = (seen) => {
        if (seen !== moment || isDone) return;
        isDone = true;
        try {
          ({
            attach: () => app.attach(host, other),
            detach: () => app.detach_content(host),
            remove: () => element.remove(),
            destroy: () => app.destroy(host),
            unmount: () => app.unmount(),
          })[reaction]();
        } catch (e) { error = e.message; }
      };
      for (const type of ['blur', 'focusout']) {
        element.addEventListener(type, () => element.react(type), true);
      }
      const onSlot = () => element.react('slotchange');
      shadow.addEventListener('slotchange', onSlot);
      let refused;
      try {
        ({
          attach: () => app.attach(host, element),
          replace: () => app.attach(host, next),
          detach: () => app.detach_content(host),
          destroy: () => app.destroy(host),
          unmount: () => app.unmount(),
        })[cause]();
      } catch (e) { refused = e.message; }
      await turns();
      shadow.removeEventListener('slotchange', onSlot);
      const clean = async () => {
        try { app.destroy(host); } catch { /* It is gone. */ }
        await turns();
      };
      if (!isDone) {
        await clean();
        return undefined;
      }
      emitted.add(`${cause} ${moment}`);

      const ends = ['destroy', 'unmount'];
      const isGone = ends.includes(cause) || ends.includes(reaction);
      const isIn = (one) => one.parentNode === root && one.assignedSlot !== null;
      // The page that removes it itself leaves the attribute.
      const isOut = (one) => one.parentNode === null
        && (reaction === 'remove' || !one.hasAttribute('slot'));
      const all = { element, next, other };
      const content = Object.keys(all).filter((name) => isIn(all[name]));
      const isClean = Object.values(all).every((one) => isIn(one) || isOut(one));
      let expected = [];
      if (!isGone) {
        // The element is not there yet when it gets the attribute, and when
        // its slot changes everything has happened.
        const isEarly = cause === 'attach' && moment === 'attribute';
        const isLate = moment === 'slotchange' && reaction === 'detach';
        if (reaction === 'attach') expected = ['other'];
        else if (isEarly) expected = ['element'];
        else if (cause === 'replace' && !isLate) expected = ['next'];
      }
      const isFine = isClean && content.join() === expected.join()
        && (isGone || (error === undefined && refused === undefined));
      await clean();
      return isFine ? undefined : { isClean, content, expected, error, refused };
    };
    const wrong = {};
    for (const cause of ['attach', 'replace', 'detach', 'destroy', 'unmount']) {
      for (const moment of ['connected', 'disconnected', 'attribute', 'blur', 'focusout', 'slotchange']) {
        for (const reaction of ['attach', 'detach', 'remove', 'destroy', 'unmount']) {
          const result = await change(cause, moment, reaction);
          if (result) wrong[`${cause} ${moment} ${reaction}`] = result;
        }
      }
    }
    return { wrong, emitted: [...emitted] };
  }, tree);
  expect(emitted.wrong).toEqual({});
  expect(emitted.emitted).toEqual(expect.arrayContaining([
    'attach connected', 'attach attribute', 'attach slotchange',
    'replace disconnected', 'replace attribute', 'detach disconnected', 'detach attribute',
    'destroy disconnected', 'unmount disconnected',
  ]));
});

test('the host is focused while the focus is anywhere inside its element', async ({ page }) => {
  await start(page);
  await attach(page, '<div><p><button>Deep</button></p><my-element></my-element></div>');
  const isFocused = async () => (await observe(page, 'host')).focused;
  expect(await isFocused()).toBe(false);
  await page.getByRole('button', { name: 'Deep' }).focus();
  expect(await isFocused()).toBe(true);
  await call(page, 'perform', '@before', 'focus');
  expect(await isFocused()).toBe(false);
  // Also in a shadow root of its own.
  await page.evaluate(() => {
    const root = content.querySelector('my-element').attachShadow({ mode: 'open' });
    root.append(make('<button>Deeper</button>'));
    root.firstChild.focus();
  });
  expect(await focused(page)).toBe('Deeper');
  expect(await isFocused()).toBe(true);
});

test('the focus is noticed in an application in a shadow root', async ({ page }) => {
  await start(page, { body: '<main></main>', into: 'main' });
  await attach(page, '<button>Inside</button>');
  await page.evaluate(() => {
    const root = document.querySelector('main').attachShadow({ mode: 'open' });
    root.append(document.querySelector('nativane-app'));
    content.focus();
  });
  expect((await observe(page, 'host')).focused).toBe(true);
});
