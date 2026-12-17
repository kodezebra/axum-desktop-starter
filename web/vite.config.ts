import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';

export default defineConfig(({ mode }) => {
  const tauri = mode === 'tauri';
  const entry = tauri ? './discovery.html' : './index.html';
  return {
    // Tauri serves the discovery entry from a custom protocol (relative
    // assets); Axum serves the main SPA from the origin root.
    base: tauri ? './' : '/',
    plugins: [svelte(), tailwindcss()],
    build: {
      outDir: tauri ? 'dist-tauri' : 'dist',
      rollupOptions: {
        input: fileURLToPath(new URL(entry, import.meta.url)),
      },
    },
    server: {
      host: '127.0.0.1',
      port: 5173,
      proxy: {
        '/api': 'http://127.0.0.1:8899',
      },
    },
  };
});
