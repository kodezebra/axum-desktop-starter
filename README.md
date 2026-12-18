# Dr Oryx

Dr Oryx clinic app: one Rust executable (Axum + SQLite) serving a Svelte 5
SPA, with a sync `app-core` crate for clinic domain/DB/services (dropped in
from the Desktop egui product; REST handlers in `crates/app`). Works fully
offline on loopback. Add `--lan` to also bind all interfaces for trusted-LAN
access — app-user auth (fixed roles, PIN/password) is the gate; there is
deliberately no device-pairing layer. The Tauri desktop shell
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
with a banner and keep drafts locally (e.g. SOAP notes); mutations are
online-only, with idempotency keys on creates (patients, dispensing,
payments) so retries are safe. See `AGENTS.md`.

Useful flags: `--no-browser`, `--port N`, `--data-dir PATH`, `--lan`.

Desktop shell (development): `bun install` at the repo root (installs the
Tauri CLI), then `bun run desktop`. Run a host with `--lan` and enter its
address on the shell's first-run page — `127.0.0.1` when the shell runs on
the same machine as the server, the server's LAN IP from other machines.

### Windows host (install and go)

Run `DrOryx-Setup-*.exe` on the host PC and accept the defaults: it installs
the server machine-wide, allows it through the firewall on private networks,
enables LAN mode (the first `--lan` launch saves it into the server's
config; `--no-lan` overrides for a single run), and starts it at sign-in.
The app opens in the host's
browser. On any other PC on the same private network, just open a browser,
type the address shown on the host's Network screen (e.g.
`http://192.168.1.20:8899`), and sign in — nothing needs installing there.
If that address ever changes (DHCP), reopen the Network screen on the host
to see the current one; reserving the host's IP in the router avoids that.
The portable/dev exe is unchanged: start it with `--lan` and allow it
through the firewall yourself.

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

## Releases (GitHub Actions)

Push a tag matching the workspace version in `Cargo.toml`
(e.g. `git tag v0.0.0 && git push origin v0.0.0`) and the release workflow
builds everything on a Windows runner — frontend, server exe (UI embedded),
desktop shell, both Inno installers, checksums — and opens a **draft**
GitHub Release with versioned assets (`Notes-Setup-v<version>.exe`,
`NotesDesktop-Setup-v<version>.exe`, a portable
server zip, and `SHA256SUMS.txt`. Test the draft assets, then publish.
Ordinary pushes/PRs run CI (tests, clippy, frontend check/build, Windows
build) but never release. Version sources that must agree: `[workspace.package]`
in `Cargo.toml`, `web/package.json`, root `package.json`,
`src-tauri/tauri.conf.json`.

## Create a new app from this template

```bash
python3 scripts/clone_app.py --name Clinic --slug clinic \
  --id com.example.clinic --port 8899 --target ../clinic [--dry-run] [--init-git]
```

The script (stdlib only, no downloads) copies the tree without build
artifacts and renames the identity surface: `identity.rs` constants, the
desktop connect page default port, Tauri product/identifier/title, web
package name, and this heading. Internal crate/folder names stay generic
(`app-core`, `app`, `app-ui`) in every clone by design.

Then, in the clone (manual steps the script prints for you):

1. Replace the clinic slice with your domain —
   `crates/app-core/src/domain/`, `services/`, `db/migrations/`, the REST
   routes in `crates/app/src/api/`, `web/src/screens/`, `web/src/lib/api.ts`.
2. `cd web && bun install && bun run build`, then `cargo test --workspace`.
3. Run the server, create the first admin account (loopback setup), and
   adjust users/roles (Users workspace) for your deployment.
4. Before shipping: replace icons, and give the installers fresh GUIDs
   (packaging `.iss` files arrive with the release workflow).
