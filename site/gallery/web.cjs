// The pictures of the web backend, with two pixels for a point, in headless
// Chromium. Started by scripts/site-pictures.sh, which builds the pages:
//
//   node web.cjs <catalogue.json> <directory of the pictures>
//
// It needs NATIVANE_WEB_PKG and NATIVANE_WEB_TESTS of scripts/web/serve.js.
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('@playwright/test');
const serve = require(path.join(__dirname, '../../scripts/web/serve.js'));

const [catalogueFile, out] = process.argv.slice(2);
const catalogue = JSON.parse(fs.readFileSync(catalogueFile, 'utf8'));
const revision = process.env.GALLERY_REVISION || 'unknown';

// The page decides the size of a window: that of the desktops, about.
const sizes = { contacts: [720, 420], tasks: [360, 300], counter: [280, 130], chart: [300, 232] };
// Chosen shots only, if any are named.
const only = (process.env.GALLERY_ONLY || '').split(' ').filter(Boolean);

async function ask(page, method, params) {
  const answer = await page.evaluate(
    (message) => window.__nativane__(message),
    JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
  );
  const { result, error } = JSON.parse(answer);
  if (error) throw new Error(`${method}: ${error.message}`);
  return result;
}

const action = (page, target, name, value) =>
  ask(page, 'action', value === undefined ? { target, action: name } : { target, action: name, value });

const frame = async (page, target) => {
  const node = await ask(page, 'node', { target });
  return (node.node || node).window_frame;
};

async function fill(page, example) {
  if (example === 'contacts') {
    const node = await ask(page, 'node', { target: 'people' });
    await action(page, 'people', 'set_value', (node.node || node).rows.shown[0].key);
  } else if (example === 'tasks') {
    for (const task of ['Water the plants', 'Book the train', 'Send the invoice']) {
      await action(page, 'new', 'set_value', task);
      await action(page, 'add', 'click');
    }
    await action(page, 'done-1', 'toggle');
  } else if (example === 'counter') {
    for (let i = 0; i < 3; i++) await action(page, 'increment', 'click');
  }
}

async function picture(browser, shot, scheme, file) {
  const [width, height] = sizes[shot.state] || (shot.take === 'screen' ? [480, 360] : [800, 600]);
  const page = await browser.newPage({ colorScheme: scheme, deviceScaleFactor: 2, viewport: { width, height } });
  const errors = [];
  page.on('pageerror', (error) => errors.push(`${error}`));
  page.on('console', (message) => message.type() === 'error' && errors.push(message.text()));
  try {
    await page.goto(process.env.NATIVANE_WEB_URL);
    const scene = shot.take === 'example' ? shot.state : 'nativane-gallery';
    await page.evaluate(
      async ([scene, id]) => {
        window.NATIVANE_INSPECT = '1';
        window.NATIVANE_GALLERY = id;
        await (await import(`/pkg/${scene}.js`)).default();
      },
      [scene, shot.id],
    );
    await page.waitForFunction(() => typeof window.__nativane__ === 'function');
    if (shot.take === 'example') await fill(page, shot.state);
    if (shot.open === 'focus') await action(page, 'target', 'focus');
    if (shot.open === 'scroll') await action(page, 'line-12', 'scroll_to');
    await page.evaluate(() => document.fonts.ready);
    let clip;
    if (shot.take === 'area') {
      const [x, y, width, height] = await frame(page, 'shot');
      const body = await page.evaluate(() => {
        const rect = document.body.getBoundingClientRect();
        return [rect.x, rect.y];
      });
      clip = { x: body[0] + x, y: body[1] + y, width, height };
    }
    const png = await page.screenshot({ clip, animations: 'disabled' });
    if (errors.length) throw new Error(errors.join('; '));
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, png);
    return { width: png.readUInt32BE(16), height: png.readUInt32BE(20) };
  } finally {
    await page.close();
  }
}

async function main() {
  // A page of its own for this: the body is the application, with the ground
  // and the text of the look that the browser is asked for.
  fs.writeFileSync(
    path.join(process.env.NATIVANE_WEB_TESTS, 'index.html'),
    '<!doctype html><html lang="en"><meta charset="utf-8"><meta name="color-scheme" content="light dark">' +
      '<title>Gallery</title><style>html,body{margin:0;background:Canvas;color:CanvasText;' +
      'font-family:system-ui,sans-serif}body{min-height:100vh}</style><body></body></html>',
  );
  const stopServing = await serve();
  const browser = await chromium.launch();
  const pictures = [];
  const missing = [];
  const failed = [];
  for (const scheme of ['light', 'dark']) {
    for (const shot of catalogue) {
      if (only.length && !only.includes(shot.id)) continue;
      if (shot.missing.web) {
        if (scheme === 'light') {
          missing.push({ kind: shot.kind, state: shot.state, platform: 'web', reason: shot.missing.web });
        }
        continue;
      }
      const file = `web/${scheme}/${shot.id}.png`;
      try {
        const size = await picture(browser, shot, scheme, path.join(out, file));
        console.log(`${file} ${size.width}x${size.height} @2`);
        pictures.push({
          kind: shot.kind, state: shot.state, platform: 'web', scheme, file,
          ...size, scale: 2, alt: shot.alt, revision,
        });
      } catch (error) {
        console.error(`FAILED ${file}: ${error.message}`);
        failed.push(`${file}: ${error.message}`);
      }
    }
  }
  await browser.close();
  await stopServing();
  fs.writeFileSync(path.join(out, 'gallery.web.json'), JSON.stringify({ pictures, missing, failed }, null, 2));
  process.exit(failed.length ? 1 : 0);
}

main();
