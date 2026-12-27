import { defineConfig } from '@playwright/test';

// E2E runs against its own backend (8902, throwaway data dir wiped per
// run) + dev server (5174), so it never touches the live :8899/:5173
// stack or real data. Both servers are started for you; the app-server
// binary just needs `cargo build -p app` first (see test:e2e script).
export default defineConfig({
  testDir: './e2e',
  // Single file, serial within it (tests share the bootstrapped DB).
  workers: 1,
  // Vite dev compiles shadcn route chunks on demand, so cold journeys are slow.
  timeout: 120_000,
  expect: { timeout: 15_000 },
  use: {
    baseURL: 'http://127.0.0.1:5174',
    trace: 'retain-on-failure',
    reducedMotion: 'reduce',
  },
  webServer: [
    {
      command:
        'rm -rf /tmp/opencode/droryx-e2e-data && ./target/debug/app-server --no-browser --port 8902 --data-dir /tmp/opencode/droryx-e2e-data',
      cwd: '..',
      url: 'http://127.0.0.1:8902/api/health',
      reuseExistingServer: false,
      timeout: 60_000,
    },
    {
      command: 'bunx vite --host 127.0.0.1 --port 5174',
      env: { DRORYX_BACKEND_PORT: '8902' },
      url: 'http://127.0.0.1:5174',
      reuseExistingServer: false,
      timeout: 60_000,
    },
  ],
});
