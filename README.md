# Notes (template)

Local-first template app: one Rust executable (Axum + SQLite) serving a
Svelte 5 SPA, with a sync `app-core` crate for domain/DB logic. Works fully
offline on loopback. Add `--lan` to also bind all interfaces and announce
the host via mDNS (discovery only — pairing/auth is a later phase). The
Tauri desktop shell (`src-tauri/`) is a separate, discovery-only client app:
it finds LAN hosts via mDNS and loads the host's UI in its webview.

## Run (development)

```bash
cd web && bun install && bun run build     # server embeds web/dist
cd .. && cargo run --bin app-server        # opens http://127.0.0.1:8899
```

For frontend hot-reload instead: `cd web && bun run dev` (Vite proxies
`/api` to the server on port 8899).

Useful flags: `--no-browser`, `--port N`, `--data-dir PATH`, `--lan`.

Desktop shell (development): `./web/node_modules/.bin/tauri dev` from the
repo root (Tauri runs `beforeDevCommand` for the discovery page). Run a host
with `--lan` on the LAN for it to appear in the shell's discovery list.

## Verify

```bash
cargo test && cargo clippy --workspace --all-targets -- -D warnings
cd web && bun run check && bun run build
```

## Clone for a new project

Copy the folder, delete `.git`/`target`/`node_modules`/build outputs, start a
new repo. Rename by editing the constants in
`crates/app-core/src/identity.rs` (`APP_NAME`, `APP_SLUG`, `DEFAULT_PORT`).
Replace the demo notes slice (`crates/app-core/src/domain.rs`,
`services.rs`, `api.rs` notes routes, `web/src/App.svelte`,
`web/src/lib/api.ts`, migration `0001_notes.sql`) with your own feature
before first release.
