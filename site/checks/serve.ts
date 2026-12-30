// Serves the built site on this machine alone: `node checks/serve.ts [port]`.
import { createServer, type Server } from 'node:http';
import sirv from 'sirv';
import { DIST } from './pages.ts';

export function serve(port = 0): Promise<{ url: string; server: Server }> {
  const files = sirv(DIST, { dev: true });
  const server = createServer((request, response) => files(request, response));
  return new Promise((done) =>
    server.listen(port, '127.0.0.1', () => {
      const address = server.address() as { port: number };
      done({ url: `http://127.0.0.1:${address.port}`, server });
    }),
  );
}

if (process.argv[1]?.endsWith('serve.ts')) {
  console.log((await serve(Number(process.argv[2] ?? 4321))).url);
}
