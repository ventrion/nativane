const { test, expect, load, mount, log } = require('./helpers');

const link = 'https://example.org/?a=1';

// A window with a button that copies a text and one that pastes, each by the fixture's
// methods, so in the turn after the click.
async function buttons(page, text = link) {
  await load(page);
  await mount(page, ['Window', {}, ['Column', {},
    ['Button', { name: 'copy', text: 'Copy link' }],
    ['Button', { name: 'paste', text: 'Paste' }],
    ['Button', { name: 'both', text: 'Both' }],
  ]]);
  await page.evaluate(async (text) => {
    app.on_call(ids.copy, 'click', () => app.copy_text(text));
    app.on_call(ids.paste, 'click', () => app.paste_text());
    app.on_call(ids.both, 'click', () => {
      app.copy_text('first');
      app.copy_text('second');
      app.paste_text();
      app.paste_text();
    });
    await turns();
  }, text);
}

const click = (page, name) => page.getByRole('button', { name, exact: true }).click();

// The answer of the browser may take a moment. `log` takes the lines away, so those that
// came at first are kept here.
const logged = async (page, lines) => {
  const all = [];
  await expect.poll(async () => all.push(...await log(page)) && all).toEqual(lines);
};

test.describe('with the permission', () => {
  test.use({ permissions: ['clipboard-read', 'clipboard-write'] });

  test('a click copies a text, and another pastes it', async ({ page }) => {
    await buttons(page);
    await click(page, 'Copy link');
    await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe(link);
    await click(page, 'Paste');
    await logged(page, [`pasted "${link}"`]);
  });

  test('each paste gets what was copied right before it', async ({ page }) => {
    await buttons(page);
    await click(page, 'Both');
    await logged(page, ['pasted "second"', 'pasted "second"']);
  });

  test('no paste asks the browser before it has written the copy', async ({ page }) => {
    await buttons(page);
    // A browser that writes only when the test lets it.
    await page.evaluate(async () => {
      await navigator.clipboard.writeText('old');
      const write = navigator.clipboard.writeText.bind(navigator.clipboard);
      const read = navigator.clipboard.readText.bind(navigator.clipboard);
      window.reads = 0;
      window.held = [];
      navigator.clipboard.writeText = (text) => new Promise((resolve) => {
        window.held.push(() => write(text).then(resolve));
      });
      navigator.clipboard.readText = () => {
        window.reads += 1;
        return read();
      };
    });
    await click(page, 'Both');
    await page.waitForFunction(() => window.held.length === 2);
    // What would not wait has asked by then.
    await page.evaluate(() => turns());
    expect(await page.evaluate(() => window.reads)).toBe(0);
    await page.evaluate(async () => {
      for (const go of window.held) await go();
    });
    await logged(page, ['pasted "second"', 'pasted "second"']);
  });

  test('line breaks and characters of all kinds arrive', async ({ page }) => {
    await buttons(page, 'a\r\nb\u{1F600}\0\n');
    await click(page, 'Copy link');
    await click(page, 'Paste');
    await logged(page, ['pasted "a\\nb\u{1F600}\\n"']);
    // Half of a pair, which is no character.
    await page.evaluate(() => navigator.clipboard.writeText('a\rb\ud83d'));
    await click(page, 'Paste');
    await logged(page, ['pasted "a\\nb\ufffd"']);
  });

  test('a picture is no text', async ({ page }) => {
    await buttons(page);
    await page.evaluate(async () => {
      const canvas = new OffscreenCanvas(1, 1);
      canvas.getContext('2d');
      const picture = await canvas.convertToBlob({ type: 'image/png' });
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': picture })]);
    });
    await click(page, 'Paste');
    await logged(page, ['pasted ""']);
  });

  test('an application that is unmounted gets no answer', async ({ page }) => {
    await buttons(page);
    await page.evaluate(async () => {
      app.paste_text();
      await Promise.resolve();
      app.unmount();
      await navigator.clipboard.readText();
      await turns();
    });
    expect(await page.evaluate(() => app.log())).toEqual([]);
  });
});

test('a refusal is an empty text and an error with the reason', async ({ page, context }) => {
  // None is granted, and nobody is there whom the browser could ask.
  await context.grantPermissions([]);
  await buttons(page);
  await click(page, 'Paste');
  await logged(page, [
    'pasted ""',
    expect.stringMatching(/^error no text was read from the clipboard: NotAllowedError: /),
  ]);
});

test('a page without a clipboard says what is missing', async ({ page }) => {
  // As in a page from http.
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'clipboard', { get: () => undefined });
  });
  await buttons(page);
  await click(page, 'Copy link');
  await click(page, 'Paste');
  const reason = 'the browser has no clipboard for this page: it needs https or localhost';
  await logged(page, [
    `error the text was not copied to the clipboard: ${reason}`,
    'pasted ""',
    `error no text was read from the clipboard: ${reason}`,
  ]);
});
