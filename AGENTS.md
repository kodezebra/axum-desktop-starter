# Agent rules

## Architecture (from the project brief)

- Local-first, offline-capable desktop/web app. One Rust executable serves the
  built frontend (Axum) and owns business logic, database, and networking.
- Rust backend: Axum for HTTP, SQLite via `rusqlite` (bundled). No SQLx initially.
- Frontend: Svelte 5 + Vite + TypeScript + Tailwind CSS, served as static assets
  by Axum from the same process. No SvelteKit (no SSR/SEO needed).
- JavaScript tooling is **Bun** (`bun install`, `bun run dev`, `bun run build`).
  Do not use npm/yarn/pnpm; do not commit their lockfiles.
- `crates/app-core` holds the clinic domain, services, config, and DB
  (`domain/`, `db/` repos+migrations, `services/` — dropped in from the
  Desktop DrOryx egui product, foundations only; HTTP handlers live in
  `crates/app`). It is synchronous and must not depend on Axum or Tokio.
  `crates/app` is the server binary
  (HTTP, static assets, process lifecycle). The `src-tauri` desktop shell is
  a stored-URL client: its bundled connect page (plain static HTML in
  `src-tauri/discovery/`, no web build) asks for the host address once, saves
  it via `get_saved_url`/`set_saved_url` commands, auto-connects when the
  saved host is reachable (`check_url`), and navigates the webview to the
  host's Axum UI. Remote (LAN host) content gets no Tauri permissions. The
  shell must not depend on app-core, the web build, or call business logic.
  Desktop fallback: when the saved host is unreachable the connect page can
  start the bundled `app-server` sidecar (`--offline-local`, separate local
  data dir, loopback only). That local DB is staging, never a second master:
  changes rejoin the host only via reviewed import (`/api/import/preview` →
  confirm → `/api/import/apply`, backup first, tombstones carry deletes,
  newer host copies win and are reported as conflicts). The
  platform seam is `src-tauri/src/local_server.rs` (mobile stub for now).
- Database: one `rusqlite::Connection` behind `Arc<Mutex<Connection>>` owned
  by `Services` (the dropped-in clinic services lock it per call). Never hold
  it across an `.await`: server handlers call services via `spawn_blocking`
  or synchronously without awaiting while locked. Migrations are idempotent
  embedded SQL files (`IF NOT EXISTS`) applied by `init_schema`, stamped in
  `PRAGMA user_version`, forward-only, with a backup before upgrading.
- Defaults: app-server is a LAN product and binds all interfaces by
  default (`"lan": true` is the built-in default; `--no-lan` or
  `"lan": false` in config.json opts back to loopback, `--lan` re-enables
  and saves that choice). Discovery is not authentication. There is deliberately **no device-pairing layer**: app-user
  auth (fixed roles, PIN/password, DB lockout, loopback-only bootstrap) is
  the gate, trust boundary is the private LAN. Revisit only for untrusted
  LANs. Never disable the Windows firewall, app data lives in the OS
  app-data directory (never beside the exe).
- Realtime: Server-Sent Events (`GET /api/events`), no WebSockets. The Axum
  layer owns a broadcast hub with a sequence counter; handlers publish after
  successful mutations. Clients refetch state on events and on window focus,
  never treat an event payload as state, and never overwrite a dirty draft
  when the open item changes elsewhere (show a notice instead).
- Integrity outranks convenience: the host DB is the only source of truth.
  Verify with `PRAGMA integrity_check` (diagnostics, backup-out, restore-in),
  back up before every destructive/schema operation, keep auto-backups
  (startup + daily, newest 7). No new crates for any of this.
- Offline (within an open session): clients show last-known cached data with
  a stale banner and autosave drafts to localStorage (e.g. SOAP notes).
  Mutations stay online-only; server creates accept idempotency keys
  (patients, dispensing, payments) so retries are safe. No full edit-sync or
  local servers without a fresh decision — that complexity is deferred. The
  desktop `--offline-local` sidecar remains staging-only via reviewed import.
- Keep it simple: minimal, well-maintained crates only; no new dependency
  without a concrete need; no repository/controller/manager abstraction layers;
  no Docker/Redis/PostgreSQL/microservices/message brokers; client server
  state is TanStack Query (`@tanstack/svelte-query`, `web/src/lib/queryClient.ts`)
  — queries own fetching/caching, SSE events invalidate by entity
  (`invalidateForEntities`), screens keep only local drafts/UI state. No
  other client state libraries.
- Target: Windows 10/11 x64 (MSVC) built on GitHub Actions, developed on
  Linux/Fedora. Modest/older hardware matters; failures must be understandable.
- Picker standard (`web/src/lib/components/CommandPicker.svelte`):
  searchable/dynamic lists (patients, encounters, medicines, lab tests,
  staff, accounts) use `CommandPicker` — single-select is an inline
  combobox (the field itself is the search input; type to filter,
  arrows+Enter, Esc/blur discards the fragment, nothing auto-commits);
  multi-select is a popover `Command` list that stays open across picks
  and renders removable chips. Both prefer opening below the field
  (`pickerUtils.preferredSide`, flip only when <160px remains below).
  Fixed short option sets (≤10) keep `ui/Select`;
  2–4-way exclusive choices use `SegmentedControl`; status filters use
  chips. Never hand-roll a listbox or put a growing catalogue in `Select`.
  People/records lead with human names (`NameId` popover); long business
  numbers stay secondary/muted except on printed documents and
  identity-confirm dialogs.

## Template / cloning

- Internal names stay generic (`app-core`, `app`, `app-ui`) in every clone.
- Product identity lives in `crates/app-core/src/identity.rs` constants
  (name, slug, default port). Renaming a clone = edit those constants (and
  the `DEFAULT_PORT` in `src-tauri/discovery/discovery.html`).
- The clinic feature (replacing the former notes demo) spans
  `crates/app-core/src/domain/`, `db/`, `services/`, migrations in
  `crates/app-core/src/db/migrations/`, REST handlers in
  `crates/app/src/api/` (`/api/v1/*`), and Svelte screens in
  `web/src/screens/` with the client in `web/src/lib/api.ts` and reusable
  primitives in `web/src/lib/components/` (bits-ui wrappers).

## Git workflow

- Never work or commit directly on `main`. Work on a `feat/<slug>` branch and
  merge back with `git merge --no-ff`.
- **No AI contributors:** commits are authored solely by the configured git
  user. No `Co-authored-by:` trailers, no AI attribution, no "generated by"
  footers, no generated-with badges in commits, PRs, or files.
- Conventional, plain commit messages (e.g. `feat: add notes CRUD`).

## Verify before merging

- `cargo test` and `cargo clippy --workspace -- -D warnings`
- `bun install && bun run build` in `web/` (the server embeds `web/dist`,
  so build the frontend before building the server)
- Smoke test: launch the server headless (`--no-browser --data-dir <tmp>`),
  check `/api/health`, then stop it.
