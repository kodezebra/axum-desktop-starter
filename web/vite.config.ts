import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';
import { visualizer } from 'rollup-plugin-visualizer';
import { fileURLToPath, URL } from 'node:url';

export default defineConfig({
  resolve: {
    alias: {
      // shadcn-svelte components use $lib/... imports.
      $lib: fileURLToPath(new URL('./src/lib', import.meta.url)),
    },
  },
  plugins: [
    svelte(),
    tailwindcss(),
    // ANALYZE=1 bun run build → dist/stats.html bundle breakdown (devDep only).
    ...(process.env.ANALYZE
      ? [visualizer({ filename: 'dist/stats.html', gzipSize: true })]
      : []),
  ],
  server: {
    host: '127.0.0.1',
    port: 5173,
    proxy: {
      // Preserve the dev-server Host (5173) so it matches the browser
      // Origin; the backend's Host/Origin guard rejects mismatches.
      // E2E runs use DRORYX_BACKEND_PORT to point at their own backend.
      '/api': { target: `http://127.0.0.1:${process.env.DRORYX_BACKEND_PORT ?? '8899'}`, changeOrigin: false },
    },
  },
});
