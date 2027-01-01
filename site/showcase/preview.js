// The card that a chat or a network shows for a link to the site: the mark, the
// name and Tremor on the light of its earthquakes. It is made of the files that
// publish.py has written, into target/site-showcase/web/preview.jpg.
//
//   node site/showcase/preview.js
import { chromium } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const root = join(import.meta.dirname, '../..');
const web = join(root, 'target/site-showcase/web');
const data = (file, type) => `data:${type};base64,${readFileSync(file).toString('base64')}`;
const mark = /<svg[\s\S]*<\/svg>/.exec(readFileSync(join(root, 'site/src/components/Mark.astro'), 'utf8'))[0];

const page = `<!doctype html><style>
  @font-face { font-family: Grotesk; src: url(${data(join(root, 'site/public/fonts/schibsted-grotesk.woff2'), 'font/woff2')}); font-weight: 400 900; }
  body { margin: 0; width: 1200px; height: 630px; overflow: hidden; position: relative; background: #090e15; color: #fff; font-family: Grotesk; }
  .light { position: absolute; inset: 0; background: url(${data(join(web, 'quakes.webp'), 'image/webp')}) 30% 0 / cover; opacity: 0.55; }
  .words { position: absolute; left: 64px; top: 60px; width: 560px; }
  .name { display: flex; align-items: center; gap: 16px; font-size: 46px; font-weight: 700; letter-spacing: -0.02em; }
  svg { width: 46px; height: 46px; fill: #ffb347; }
  h1 { font-size: 66px; line-height: 1.04; letter-spacing: -0.035em; font-weight: 700; margin: 74px 0 26px; }
  p { font-size: 28px; line-height: 1.35; color: #cbd6df; margin: 0; }
  .window { position: absolute; left: 652px; top: 96px; height: 470px; border-radius: 12px; box-shadow: 0 30px 80px #000c; }
</style>
<div class="light"></div>
<img class="window" src="${data(join(web, 'appkit/dark/tremor-japan.webp'), 'image/webp')}">
<div class="words"><div class="name">${mark}Nativane</div>
<h1>Native apps for Linux, Windows and macOS</h1>
<p>In Rust, C++, Python and Go.<br>Made for coding agents, too.</p></div>`;

const browser = await chromium.launch();
const view = await browser.newPage({ viewport: { width: 1200, height: 630 } });
await view.setContent(page);
await view.evaluate(() => document.fonts.ready);
await view.screenshot({ path: join(web, 'preview.jpg'), type: 'jpeg', quality: 86 });
await browser.close();
