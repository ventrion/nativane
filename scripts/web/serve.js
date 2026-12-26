// Playwright global setup: serves the browser tests of veyra-web on a free port.
//
//   /pkg/...  the wasm-bindgen output
//   /...      files next to the tests; "/" is index.html or an empty page
const fs = require('node:fs/promises');
const http = require('node:http');
const path = require('node:path');

const types = {
  '.css': 'text/css',
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.json': 'application/json',
  '.wasm': 'application/wasm',
};
const emptyPage = '<!doctype html><meta charset="utf-8"><title>veyra</title><body></body>';

module.exports = async () => {
  const { VEYRA_WEB_PKG: pkg, VEYRA_WEB_TESTS: tests } = process.env;

  const server = http.createServer(async (request, response) => {
    // URL parsing resolves "..", so a request cannot leave its directory.
    const { pathname } = new URL(request.url, 'http://localhost');
    const file = pathname.startsWith('/pkg/')
      ? path.join(pkg, pathname.slice('/pkg/'.length))
      : path.join(tests, pathname === '/' ? 'index.html' : pathname);
    const type = types[path.extname(file)] ?? 'application/octet-stream';
    try {
      const body = await fs.readFile(file);
      response.writeHead(200, { 'content-type': type }).end(body);
    } catch {
      if (pathname === '/') response.writeHead(200, { 'content-type': 'text/html' }).end(emptyPage);
      else response.writeHead(404).end();
    }
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  process.env.VEYRA_WEB_URL = `http://127.0.0.1:${server.address().port}`;

  return () =>
    new Promise((resolve) => {
      server.close(resolve);
      server.closeAllConnections();
    });
};
