// Shows an example as a page in headless Chromium and gives it a socket like a
// program's, so that the command `nativane` reaches it unchanged: every line
// is a message for `window.__nativane__`. Started by scripts/run-example.sh,
// which sets the NATIVANE_WEB_* variables of serve.js.
//
//   node bridge.js <example> <directory of the sockets> <file for the pid>
//
// It ends, and removes the socket, on SIGTERM or SIGINT and when the
// application ends.
const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');
const readline = require('node:readline');
const { chromium } = require('@playwright/test');
const serve = require('./serve.js');

const [example, sockets, pidFile] = process.argv.slice(2);
const socket = path.join(sockets, `${process.pid}.sock`);

// What an application asks of the directory, section 7 of the architecture.
function checkDirectory() {
  const stat = fs.lstatSync(sockets);
  if (!stat.isDirectory() || stat.uid !== process.getuid() || (stat.mode & 0o077) !== 0) {
    throw new Error(`${sockets} is not a directory of this user that is closed to others`);
  }
}

async function main() {
  fs.writeFileSync(pidFile, `${process.pid}\n`);
  checkDirectory();
  const stopServing = await serve();
  const browser = await chromium.launch({ handleSIGINT: false, handleSIGTERM: false, handleSIGHUP: false });
  const server = net.createServer();
  let ending = false;
  const end = async (status) => {
    if (ending) return;
    ending = true;
    server.close();
    fs.rmSync(socket, { force: true });
    await browser.close();
    await stopServing();
    process.exit(status);
  };
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => end(0));

  const page = await browser.newPage();
  page.on('console', (message) => console.log(message.text()));
  // Such as a panic. The application is of no use after that.
  page.on('pageerror', (error) => {
    console.log(`${error}`);
    end(1);
  });
  page.on('crash', () => end(1));
  await page.goto(process.env.NATIVANE_WEB_URL);
  const isThere = await page.evaluate(async (example) => {
    window.NATIVANE_INSPECT = '1';
    await (await import(`/pkg/${example}.js`)).default();
    return typeof window.__nativane__ === 'function';
  }, example);
  if (!isThere) {
    console.log('the page has no window.__nativane__');
    return end(1);
  }

  server.on('connection', async (client) => {
    // It may be gone at any moment.
    client.on('error', () => {});
    try {
      for await (const message of readline.createInterface({ input: client })) {
        const [answer, isLast] = await page.evaluate(async (message) => {
          const answer = await window.__nativane__(message);
          return [answer, !('__nativane__' in window)];
        }, message);
        if (isLast) {
          fs.rmSync(socket, { force: true });
          client.end(`${answer}\n`, () => end(0));
          return;
        }
        client.write(`${answer}\n`);
      }
      client.end();
    } catch (error) {
      if (!ending) console.log(error.message);
      client.destroy();
    }
  });
  // Only the user may reach an application.
  process.umask(0o177);
  server.listen(socket);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
