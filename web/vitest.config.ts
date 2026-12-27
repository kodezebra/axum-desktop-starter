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
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
  },
});
