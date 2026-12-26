// Playwright global setup: serves the browser tests of nativane-web on a free port.
//
//   /pkg/...  the wasm-bindgen output
//   /...      files next to the tests; "/" is index.html or an empty page
const http = require('node:http');
const sirv = require('sirv');

const emptyPage = '<!doctype html><meta charset="utf-8"><title>nativane</title><body></body>';

module.exports = async () => {
  // dev: read the files on every request instead of indexing them once.
  const pkg = sirv(process.env.NATIVANE_WEB_PKG, { dev: true });
  const tests = sirv(process.env.NATIVANE_WEB_TESTS, { dev: true });

  const server = http.createServer((request, response) => {
    if (request.url.startsWith('/pkg/')) {
      request.url = request.url.slice('/pkg'.length);
      pkg(request, response);
      return;
    }
    tests(request, response, () => {
      if (/^\/($|\?)/.test(request.url)) response.writeHead(200, { 'content-type': 'text/html' }).end(emptyPage);
      else response.writeHead(404).end();
    });
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  process.env.NATIVANE_WEB_URL = `http://127.0.0.1:${server.address().port}`;

  return () =>
    new Promise((resolve) => {
      server.close(resolve);
      server.closeAllConnections();
    });
};
