# Starting Droryx (dev)

Two processes: the Rust backend on `:8899` and the Vite dev server on
`:5173` (hot reload, proxies `/api` to the backend). For testing, always
use **http://127.0.0.1:5173** in the browser.

## First time only

The server embeds `web/dist` at compile time, so that folder must exist
before the first backend build:

```sh
cd web && bun install && bun run build && cd ..
```

## Terminal 1 — backend

No `--data-dir` needed: by default the server uses the OS app-data
directory (`~/.local/share/droryx` on Linux; see `AppPaths::resolve` in
`crates/app-core/src/config.rs`). First launch there shows the
create-administrator (bootstrap) screen.

```sh
cargo run -p app -- --no-browser --port 8899
```

`--data-dir PATH` is an optional override — handy for throwaway test
databases and for running a second instance side by side. The earlier
smoke-test dir `/tmp/opencode/droryx-smoke` (account `admin` /
`adminpass1`, a few test patients) still works if you pass it explicitly.

| Flag | Effect |
|---|---|
| `--data-dir PATH` | Data folder (database, config, logs, backups) |
| `--port N` | Listen port (default 8899) |
| `--lan` | Also bind `0.0.0.0` for trusted-LAN access from other machines |
| `--offline-local` | Loopback-only staging mode (desktop sidecar fallback) |
| `--no-browser` | Don't auto-open a browser window |

## Terminal 2 — frontend (hot reload)

```sh
cd web
bun install   # first time only
bun run dev
```

Then open **http://127.0.0.1:5173** and sign in.

## What reloads when

| You edit | What to do |
|---|---|
| `web/src/**` | Nothing — Vite HMR updates the browser instantly |
| `crates/**` (Rust) | Restart terminal 1 (`Ctrl+C`, re-run the cargo command) |
| `web/vite.config.ts` | Vite restarts itself automatically |

## Production-style mode (no Vite)

Serves the built SPA from `:8899` directly, no hot reload:

```sh
cd web && bun run build && cd ..
touch crates/app/src/web.rs   # force rust-embed to pick up the new dist
cargo run -p app -- --no-browser --port 8899
```

Browser: http://127.0.0.1:8899

## Troubleshooting

```sh
ss -ltnp | grep -E '8899|5173'   # who is listening
fuser -k 8899/tcp 5173/tcp       # kill leftovers, then restart both
```

- **401 everywhere** — session cookie missing/expired; sign in again.
- **415 Unsupported Media Type** — request lost its JSON content type
  (fixed in `web/src/lib/api.ts` `request()` header merge; hard-refresh).
- **unexpected origin** — you're on the Vite port but the proxy rewrote
  the Host header (fixed via `changeOrigin: false` in `web/vite.config.ts`).
- **Backend changes not showing on :8899** — the embedded frontend is a
  compile-time snapshot; rebuild as in production-style mode above, or
  just use :5173 for testing.
