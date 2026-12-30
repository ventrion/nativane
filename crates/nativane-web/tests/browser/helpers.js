// Shared by the specs. The fixture is the cdylib of examples/fixture.rs: a tree
// built from the page through the core's API.
const { test, expect } = require('@playwright/test');

// Counts the live event listeners on the elements of applications, to see that
// none is left behind, also on elements that are no longer in the page.
const countListeners = () => {
  const live = new Map();
  const { addEventListener, removeEventListener } = EventTarget.prototype;
  EventTarget.prototype.addEventListener = function (type, listener, options) {
    if (!live.has(this)) live.set(this, new Set());
    live.get(this).add(`${type}`);
    return addEventListener.call(this, type, listener, options);
  };
  EventTarget.prototype.removeEventListener = function (type, listener, options) {
    live.get(this)?.delete(`${type}`);
    return removeEventListener.call(this, type, listener, options);
  };
  window.listenersWhere = (is) =>
    [...live]
      .filter(([target]) => is(target))
      .reduce((sum, [, types]) => sum + types.size, 0);
  window.listenersOfNativane = () =>
    listenersWhere((target) => [HTMLButtonElement, HTMLInputElement, HTMLSelectElement]
      .some((control) => target instanceof control));
};

// Loads the fixture into an empty page, after `body` and `style` of a foreign
// page. `window.build` makes nodes from a short description.
async function load(page, { body = '', style = '' } = {}) {
  await page.addInitScript(countListeners);
  await page.goto('/');
  await page.evaluate(
    async ([body, style]) => {
      document.head.insertAdjacentHTML('beforeend', `<style>${style}</style>`);
      document.body.innerHTML = body;
      const module = await import('/pkg/fixture.js');
      await module.default();
      window.Fixture = module.Fixture;
      // [kind, {properties}, ...children]; `name` puts the node in window.ids.
      window.build = (app, [kind, properties = {}, ...children], parent) => {
        const node = app.create(kind);
        for (const [property, value] of Object.entries(properties)) {
          if (property === 'name') window.ids[value] = node;
          else app.set(node, property, value);
        }
        if (parent !== undefined) app.append(parent, node);
        for (const child of children) window.build(app, child, node);
        return node;
      };
      // Waits for the turns that were requested.
      window.turns = () => new Promise((resolve) => setTimeout(resolve));
    },
    [body, style],
  );
}

// Mounts a tree into the body, or the element the selector names.
async function mount(page, tree, { into } = {}) {
  await page.evaluate(
    async ([tree, into]) => {
      window.ids = {};
      window.app = new Fixture(into ? document.querySelector(into) : undefined);
      window.ids.window = build(app, tree);
      await turns();
    },
    [tree, into ?? null],
  );
}

// Calls methods of the fixture with `@name` in place of handles, and waits for
// the turn.
async function call(page, method, ...args) {
  return page.evaluate(
    async ([method, args]) => {
      const node = (arg) => (typeof arg === 'string' && arg.startsWith('@') ? ids[arg.slice(1)] : arg);
      const result = app[method](...args.map(node));
      await turns();
      return result;
    },
    [method, args],
  );
}

const set = (page, name, property, value) => call(page, 'set', `@${name}`, property, value);

// The lines the handlers and the error callback have written, with names for
// handles.
async function log(page) {
  return page.evaluate(async () => {
    await turns();
    const names = Object.fromEntries(Object.entries(ids).map(([name, id]) => [id, name]));
    return app.log().map((line) => line.replace(/^(\w+) (\d+)/, (_, event, id) => `${event} ${names[id]}`));
  });
}

async function observe(page, name) {
  const [x, y, width, height, wx, wy, , , cw, ch, focused] = await call(page, 'observe', `@${name}`);
  if (x === undefined) return null;
  return { frame: [x, y, width, height], at: [wx, wy], content: [cw, ch], focused: focused === 1 };
}

// Frames as section 5 gives them, one pixel of tolerance.
function expectFrame(observed, frame) {
  expect(observed).not.toBeNull();
  observed.frame.forEach((value, index) => {
    expect(Math.abs(value - frame[index]), `frame ${observed.frame} is ${frame}`).toBeLessThanOrEqual(1);
  });
}

module.exports = { test, expect, load, mount, call, set, log, observe, expectFrame };
