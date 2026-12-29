// Shows the scenarios of the conformance suite in one browser, for the test
// `conformance` of the crate nativane-conformance, which starts this program.
//
// Each line of the input names a scenario and a directory. The scenario gets a
// page of its own, and the page a socket in the directory, where it can be
// inspected like a program: every line is a message for `window.__nativane__`.
// The page closes with the connection. The directory also gets
//
//   output   what the page writes to the console
//   ended    once the application has ended: "ok", or what went wrong
//
// The browser closes at the end of the input.
const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');
const readline = require('node:readline');
const { chromium } = require('@playwright/test');
const serve = require('./serve.js');

async function show(context, scenario, directory) {
  // The directory goes with the scenario, maybe before its page does.
  const write = (file, how, text) => {
    if (fs.existsSync(directory)) how.call(fs, path.join(directory, file), text);
  };
  const print = (line) => write('output', fs.appendFileSync, `${line}\n`);
  let client;
  const end = (how) => {
    write('ended', fs.writeFileSync, how);
    client?.destroy();
  };
  try {
    const page = await context.newPage();
    page.on('console', (message) => print(message.text()));
    // Such as a panic. The application is of no use after that.
    page.on('pageerror', (error) => {
      print(error);
      end('the application has failed');
    });
    page.on('crash', () => end('the page has crashed'));

    await page.goto(`${process.env.NATIVANE_WEB_URL}/?scenario=${scenario}`);
    const isThere = await page.evaluate(async () => {
      window.NATIVANE_INSPECT = '1';
      await (await import('/pkg/nativane-conformance.js')).default();
      return typeof window.__nativane__ === 'function';
    });
    if (!isThere) return end('the page has no window.__nativane__');

    client = await connection(directory);
    for await (const message of readline.createInterface({ input: client })) {
      const [answer, isLast] = await page.evaluate(async (message) => {
        const answer = await window.__nativane__(message);
        return [answer, !('__nativane__' in window)];
      }, message);
      if (isLast) write('ended', fs.writeFileSync, 'ok');
      client.write(`${answer}\n`);
      if (isLast) break;
    }
    client.end();
    await page.close();
  } catch (error) {
    // Without the places in the program, which say nothing here.
    print(error.message.split('\n    at ')[0]);
    end('the page does not answer');
  }
}

// The first client of a socket in the directory.
async function connection(directory) {
  const sockets = path.join(directory, 'nativane');
  // Only the user may reach an application.
  fs.mkdirSync(sockets, { mode: 0o700 });
  return new Promise((resolve, reject) => {
    const server = net.createServer((client) => {
      server.close();
      // It may be gone at any moment.
      client.on('error', () => {});
      resolve(client);
    });
    server.on('error', reject);
    server.listen(path.join(sockets, `${process.pid}.sock`));
  });
}

async function main() {
  // At once, as lines that come before anybody reads them would be lost.
  const lines = readline.createInterface({ input: process.stdin })[Symbol.asyncIterator]();
  const stop = await serve();
  const browser = await chromium.launch();
  const context = await browser.newContext({
    // An action of the inspection is nothing that the user does in the page.
    permissions: ['clipboard-read', 'clipboard-write'],
  });
  for await (const line of lines) {
    const [scenario] = line.split(' ', 1);
    const directory = line.slice(scenario.length + 1);
    show(context, scenario, directory);
  }
  await browser.close();
  await stop();
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
