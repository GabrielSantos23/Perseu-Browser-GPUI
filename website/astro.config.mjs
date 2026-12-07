// @ts-check
import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://perseus-browser.vercel.app',
  // A page's styles go in its HTML: one request draws it.
  build: { inlineStylesheets: 'always' },
  // The other pages are fetched as soon as the pointer is on a link to them.
  prefetch: { prefetchAll: true, defaultStrategy: 'hover' },
});
