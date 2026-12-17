import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [svelte(), tailwindcss()],
  server: {
    host: '127.0.0.1',
    port: 5173,
    proxy: {
      // Preserve the dev-server Host (5173) so it matches the browser
      // Origin; the backend's Host/Origin guard rejects mismatches.
      '/api': { target: 'http://127.0.0.1:8899', changeOrigin: false },
    },
  },
});
