// Usable and alive: axe for WCAG 2.2 AA, no page wider than the screen, no
// error of a script and no request to another host, at two widths, light and
// dark; the choice of the language, the search and a program in the page.
//
//   node checks/browser.ts [pages|interaction]     both without an argument
import { chromium, type Browser, type BrowserContext, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { gzipSync } from 'node:zlib';
import { DATA, slug } from '../src/lib/repo.ts';
import { pages, report } from './pages.ts';
import { serve } from './serve.ts';

const axe = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8');
const api = JSON.parse(readFileSync(DATA, 'utf8'));
const part = process.argv[2];
if (part && part !== 'pages' && part !== 'interaction') throw new Error(`no part ${part}`);
const findings: string[] = [];
const { url: base, server } = await serve();
const browser = await chromium.launch();

async function open(browser: Browser, options = {}, language?: string): Promise<BrowserContext> {
  const context = await browser.newContext(options);
  await context.route('**/*', (route) => {
    const address = new URL(route.request().url());
    if (address.origin === base) return route.continue();
    findings.push(`a request to another host: ${address.href}`);
    return route.abort();
  });
  if (language) await context.addInitScript((l) => {
    // Not every frame has a storage.
    if (location.protocol.startsWith('http')) localStorage.setItem('language', l);
  }, language);
  context.on('page', (page) => {
    page.on('pageerror', (error) => findings.push(`${page.url()}: ${error.message}`));
    page.on('console', (message) => {
      if (message.type() === 'error') findings.push(`${page.url()}: ${message.text()}`);
    });
  });
  return context;
}

// ---- one page of each kind, and all controls ----
const all = pages().filter((url) => !url.startsWith('/programs/'));
const chosen = new Map<string, string>();
for (const url of all) {
  // The part of the address that stands for one of many is left out.
  const [, first = '', second] = url.replace(/^\/docs\/(?=.)/, '/').split('/');
  const kind = first === 'controls' && second ? url : second ? `${first}/*` : first;
  if (!chosen.has(kind)) chosen.set(kind, url);
}
const queue = part === 'interaction' ? [] : [...chosen.values()];
const count = queue.length;
async function examine() {
  const context = await open(browser, {}, 'all');
  const page = await context.newPage();
  for (let url = queue.shift(); url; url = queue.shift()) {
    for (const width of [390, 1440]) {
      await page.setViewportSize({ width, height: 900 });
      await page.emulateMedia({ colorScheme: 'light' });
      await page.goto(base + url);
      await page.addScriptTag({ content: axe });
      for (const scheme of ['light', 'dark'] as const) {
        await page.emulateMedia({ colorScheme: scheme });
        const found = await page.evaluate(async () => {
          const result = await (window as any).axe.run(document, {
            runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'],
            resultTypes: ['violations'],
          });
          return {
            violations: result.violations.map(
              (v: any) => `${v.id} (${v.nodes.length}): ${v.help}: ${v.nodes[0].target.join(' ')}`,
            ),
            width: document.documentElement.scrollWidth,
          };
        });
        const where = `${url} at ${width} ${scheme}`;
        findings.push(...found.violations.map((v: string) => `${where}: ${v}`));
        if (found.width > width) findings.push(`${where}: the page is ${found.width} wide`);
      }
    }
  }
  await context.close();
}
await Promise.all([examine(), examine(), examine()]);

if (part !== 'pages') await interact();
await browser.close();
server.close();
if (count) console.log(`usable: ${count} pages at 2 widths, light and dark`);
report('usable', [...new Set(findings)]);

async function interact() {
  /** The languages whose code a page shows. */
  const shown = (page: Page) =>
    page.evaluate(() => [
      ...new Set(
        [...document.querySelectorAll<HTMLElement>('main .in-language')]
          .filter((element) => element.checkVisibility())
          .flatMap((element) => element.dataset.lang!.split(' ')),
      ),
    ]);
  const languages = Object.keys(api.kinds[0].languages).sort();
  const sample = `/docs/controls/${slug(api.kinds[0].name)}/`;

  // ---- the choice of the language ----
  {
    const context = await open(browser);
    const page = await context.newPage();
    await page.goto(base + sample);
    await page.locator('[data-choose="python"]').click();
    for (const url of [sample, '/', '/docs/guides/form/']) {
      await page.goto(base + url);
      const now = await shown(page);
      if (now.join() !== 'python') findings.push(`${url}: Python is chosen, shown is ${now.join()}`);
    }

    // The platform is chosen at one block of a guide, and holds for all of them.
    const guide = '/docs/guides/own-control/';
    const expectPlatform = async (id: string) => {
      const now = await page.evaluate(() =>
        [...document.querySelectorAll<HTMLElement>('main .on-platform')]
          .filter((element) => element.checkVisibility())
          .map((element) => element.dataset.on),
      );
      if (!now.length || now.some((other) => other !== id)) {
        findings.push(`${guide}: ${id} is chosen, shown is ${[...new Set(now)].join()}`);
      }
      const languages = await shown(page);
      if (!languages.includes('python')) findings.push(`${guide}: nothing for Python on ${id}`);
    };
    await page.goto(base + guide);
    for (const id of ['appkit', 'web', 'win32']) {
      await page.locator(`[data-choose-system="${id}"]`).nth(1).click();
      await expectPlatform(id);
    }
    await page.reload();
    await expectPlatform('win32');
    await context.close();
    const plain = await open(browser, { javaScriptEnabled: false });
    const without = await plain.newPage();
    await without.goto(base + sample);
    const now = (await shown(without)).sort();
    if (now.join() !== languages.join()) findings.push(`${sample}: without scripts shown is ${now.join()}`);
    await plain.close();
  }

  // ---- the search ----
  {
    const context = await open(browser);
    const page = await context.newPage();
    const loaded = new Map<string, Promise<number>>();
    page.on('response', (response) => {
      const path = new URL(response.url()).pathname;
      if (path.startsWith('/pagefind/') || path === '/search-names.json') {
        loaded.set(path, response.body().then((body) => gzipSync(body).length));
      }
    });
    await page.goto(base + '/docs/');
    if (loaded.size) findings.push('the search is loaded before the field is used');
    const input = page.getByRole('searchbox');
    await input.fill('sort');
    await page.locator('.results a').first().waitFor();
    let bytes = 0;
    for (const size of loaded.values()) bytes += await size;
    console.log(`small: the search loads ${(bytes / 1000).toFixed(1)} KB`);
    if (bytes > 150_000) findings.push(`the search loads ${(bytes / 1000).toFixed(0)} KB, about 100 are meant`);
    await input.press('Enter');
    await page.waitForURL(/table-column\/#property-sort$/, { timeout: 5000 }).catch(() => findings.push(`sort leads to ${page.url()}`));

    // Each name of a kind, a property and a method finds it first.
    const taken = new Set<string>();
    const plain = (name: string) => name.toLowerCase().replaceAll('_', '');
    const expected: [string, (url: string) => boolean][] = [];
    const expect = (name: string, is: (url: string) => boolean) => {
      if (!taken.has(plain(name))) expected.push([name, is]);
      taken.add(plain(name));
    };
    for (const kind of api.kinds) expect(kind.name, (url) => url === `/docs/controls/${slug(kind.name)}/`);
    for (const p of api.properties) expect(p.name, (url) => url.endsWith(`#property-${p.key}`));
    for (const m of api.methods) expect(m.name, (url) => url.endsWith(`#method-${m.name}`));
    const first = await page.evaluate(async (names) => {
      const urls: string[] = [];
      for (const name of names) urls.push((await (window as any).nativaneSearch(name))[0]?.url ?? 'nothing');
      return urls;
    }, expected.map(([name]) => name)).catch(async () => {
      await page.goto(base + '/docs/');
      return page.evaluate(async (names) => {
        const urls: string[] = [];
        for (const name of names) urls.push((await (window as any).nativaneSearch(name))[0]?.url ?? 'nothing');
        return urls;
      }, expected.map(([name]) => name));
    });
    expected.forEach(([name, is], at) => {
      if (!is(first[at]!)) findings.push(`search: the first result for ${name} is ${first[at]}`);
    });
    await context.close();
  }

  // ---- alive ----
  {
    const context = await open(browser);
    const page = await context.newPage();
    await page.goto(base + '/docs/inspect/');
    await page.locator('[data-run]').click();
    const tree = page.locator('[data-ask="tree"]:enabled');
    await tree.waitFor({ timeout: 20_000 });
    const program = page.frameLocator('iframe');
    // A person is chosen in the table, so that their page can be edited.
    await program.getByText('Ada Lovelace').first().click();
    const field = program.getByRole('textbox', { name: 'Name' });
    const value = 'Quokka 17';
    await field.fill(value, { timeout: 10_000 });
    await field.press('Tab');
    await tree.click();
    await page
      .locator('.live .answer', { hasText: value })
      .waitFor({ timeout: 10_000 })
      .catch(() => findings.push('/docs/inspect/: the tree of the program does not have the new value'));
    await context.close();
  }
}
