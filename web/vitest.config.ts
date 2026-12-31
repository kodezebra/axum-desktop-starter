import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath, URL } from 'node:url';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [svelte()],
  // Svelte's package exports pick the server build under Vitest's
  // default conditions; components must resolve the browser build.
  resolve: {
    conditions: ['browser'],
    // Mirror vite.config.ts so shadcn family components ($lib/utils.js) resolve under Vitest.
    alias: { $lib: fileURLToPath(new URL('./src/lib', import.meta.url)) },
  },
  test: {
    // Pure-logic suites: no DOM needed. Files that ever need one can
    // opt back in with a `// @vitest-environment jsdom` docblock.
    environment: 'node',
    include: ['src/**/*.test.ts'],
  },
});
