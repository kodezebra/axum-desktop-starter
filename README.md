# Notes (template)

Local-first template app: one Rust executable (Axum + SQLite) serving a
Svelte 5 SPA, with a sync `app-core` crate for domain/DB logic. Works fully
offline on loopback. Add `--lan` to also bind all interfaces for trusted-LAN
access (pairing/auth is a later phase). The Tauri desktop shell
(`src-tauri/`) is a separate client app: on first run it asks for the host's
address, remembers it, and loads the host's UI in its webview.

## Run (development)

```bash
cd web && bun install && bun run build     # server embeds web/dist
cd .. && cargo run --bin app-server        # opens http://127.0.0.1:8899
```

For frontend hot-reload instead: `cd web && bun run dev` (Vite proxies
`/api` to the server on port 8899).

Realtime: `GET /api/events` is a Server-Sent Events stream of change
events (`{seq, entity, id, action}`). Clients refetch state on events
(never treat an event as the state itself) and also refetch on window
focus. If the server drops mid-session, clients show last-known cached data
with a banner, keep drafts locally, and queue new notes for sync when the
server returns (creates only; edits require being online). See `AGENTS.md`.

Useful flags: `--no-browser`, `--port N`, `--data-dir PATH`, `--lan`.

Desktop shell (development): `bun install` at the repo root (installs the
Tauri CLI), then `bun run desktop`. Run a host with `--lan` and enter its
address on the shell's first-run page — `127.0.0.1` when the shell runs on
the same machine as the server, the server's LAN IP from other machines.

## Verify

```bash
cargo test && cargo clippy --workspace --all-targets -- -D warnings
cd web && bun run check && bun run build
```

## Host runbook (integrity first)

The host database is the only source of truth. Protect it above convenience:

- Diagnostics shows the live `integrity_check` result; backups are verified
  before being handed out, and restores are verified *before* staging.
- The server writes a verified auto-backup at startup when the newest is
  over a day old, then daily, keeping the newest 7 in `backups/`.
- Move the host: stop the server, copy the whole data directory (or restore
  a downloaded backup on the new machine via Diagnostics → Restore), start
  the server there with `--lan`, and repoint clients to the new address.
- After any restore, confirm Diagnostics shows `integrity: ok` and the
  expected note count before resuming operations.

## Clone for a new project

Copy the folder, delete `.git`/`target`/`node_modules`/build outputs, start a
new repo. Rename by editing the constants in
`crates/app-core/src/identity.rs` (`APP_NAME`, `APP_SLUG`, `DEFAULT_PORT`).
Replace the demo notes slice (`crates/app-core/src/domain.rs`,
`services.rs`, `api.rs` notes routes, `web/src/App.svelte`,
`web/src/lib/api.ts`, migration `0001_notes.sql`) with your own feature
before first release.
