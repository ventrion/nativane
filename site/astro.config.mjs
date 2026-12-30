import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { defineConfig, passthroughImageService } from 'astro/config';

const site = 'https://nativane.dev';

// Every page that was built, but not the pages that only hold a program.
const sitemap = {
  name: 'sitemap',
  hooks: {
    'astro:build:done': ({ dir, pages }) => {
      const urls = pages
        .map((page) => `/${page.pathname}`.replace(/\/?$/, '/'))
        .filter((path) => !path.startsWith('/programs/') && path !== '/404/')
        .sort()
        .map((path) => `<url><loc>${site}${path}</loc></url>`);
      writeFileSync(
        fileURLToPath(new URL('sitemap.xml', dir)),
        `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join('\n')}\n</urlset>\n`,
      );
    },
  },
};

export default defineConfig({
  site,
  outDir: process.env.NATIVANE_SITE_OUT ?? '../target/site',
  trailingSlash: 'always',
  image: { service: passthroughImageService() },
  devToolbar: { enabled: false },
  build: { inlineStylesheets: 'never' },
  vite: { build: { assetsInlineLimit: 0 } },
  integrations: [sitemap],
});
