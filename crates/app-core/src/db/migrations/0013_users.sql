-- App users + sessions. A user is a staff login with one preset
-- role; device pairing stays the transport layer (lan-net), the
-- session token here is the app-level identity for audit/gating.
-- Credentials are argon2 hashes only; session rows store token
-- hashes only. Deactivation, not deletion, ends an account.

CREATE TABLE IF NOT EXISTS app_users (
    id TEXT PRIMARY KEY,
    staff_id TEXT UNIQUE REFERENCES staff(id),
    username TEXT NOT NULL UNIQUE COLLATE NOCASE,
    credential_hash TEXT NOT NULL,
    credential_kind TEXT NOT NULL,
    role TEXT NOT NULL,
    active INTEGER NOT NULL DEFAULT 1,
    must_change INTEGER NOT NULL DEFAULT 0,
    failed_attempts INTEGER NOT NULL DEFAULT 0,
    locked_until TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS app_sessions (
    token_hash TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES app_users(id),
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_app_sessions_user ON app_sessions (user_id);
