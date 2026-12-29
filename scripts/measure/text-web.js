// How long a key takes in a TextArea in headless Chromium, with 1,000 lines and with 1 MB
// in it, and next to it in a plain `textarea` without Nativane. `scripts/measure/run.sh
// text-web` runs it on scripts/measure/text.rs. The time is from the key until the picture
// after it has been made.
const os = require('node:os');
const { chromium } = require('@playwright/test');
const serve = require('../web/serve.js');

const RUNS = 15;
const LINE = 'A line of notes as somebody writes them, no longer than that\n';

async function measure(browser, name) {
  const tab = await browser.newPage({ viewport: { width: 800, height: 600 } });
  await tab.goto(process.env.NATIVANE_WEB_URL);
  if (name === 'TextArea') {
    await tab.addScriptTag({ type: 'module', content: "import init from '/pkg/measure-text.js'; await init();" });
  } else {
    await tab.evaluate(() => { document.body.innerHTML = '<textarea style="width:784px;height:560px"></textarea>'; });
  }
  const area = tab.locator('textarea');
  for (const [what, size] of [['1,000 lines', 1000 * LINE.length], ['100 KB', 1e5], ['1 MB', 1e6], ['5 MB', 5e6]]) {
    const times = await area.evaluate(async (area, [text, runs]) => {
      const picture = () => new Promise((done) => {
        requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = done; c.port2.postMessage(0); });
      });
      area.value = text;
      area.dispatchEvent(new InputEvent('input', { bubbles: true, composed: true }));
      area.focus();
      area.setSelectionRange(text.length / 2, text.length / 2);
      for (let n = 0; n < 5; n += 1) await picture();
      const times = [];
      for (let n = 0; n < runs; n += 1) {
        await picture();
        const start = performance.now();
        // As a key does it, with the events of one.
        document.execCommand('insertText', false, 'x');
        await new Promise((done) => { setTimeout(done); });
        area.getBoundingClientRect();
        times.push(performance.now() - start);
      }
      return times.sort((a, b) => a - b);
    }, [LINE.repeat(size / LINE.length), RUNS]);
    const ms = (time) => `${time.toFixed(1).padStart(8)} ms`;
    console.log(`${name.padEnd(12)} ${what.padEnd(12)} ${ms(times[RUNS >> 1])} ${ms(times[RUNS - 1])}`);
  }
  await tab.close();
}

(async () => {
  process.env.NATIVANE_WEB_PKG = process.argv[2];
  process.env.NATIVANE_WEB_TESTS = os.tmpdir();
  const stop = await serve();
  const browser = await chromium.launch();
  console.log(`${'a key in'.padEnd(25)} ${'median'.padStart(11)} ${'longest'.padStart(11)}`);
  await measure(browser, 'TextArea');
  await measure(browser, 'textarea');
  await browser.close();
  await stop();
})();
