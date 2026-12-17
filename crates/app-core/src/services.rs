use rusqlite::{params, OptionalExtension};

use crate::config::AppPaths;
use crate::db::{now_ms, DbHandle};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use sha2::{Digest, Sha256};

use crate::domain::{
    ImportPayload, ImportPreview, NewNote, NewUser, Note, Role, Tombstone, UpdateNote, UserPublic,
};
use crate::error::{CoreError, Result};

pub struct Services {
    db: DbHandle,
    paths: AppPaths,
}

impl Services {
    pub fn new(paths: &AppPaths) -> Result<Self> {
        let services = Self {
            db: DbHandle::open(&paths.db_path())?,
            paths: paths.clone(),
        };
        services.db.run(|conn| seed_roles(conn))?;
        Ok(services)
    }

    pub fn note_count(&self) -> Result<i64> {
        self.db.run(|conn| {
            let count: i64 = conn.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))?;
            Ok(count)
        })
    }

    /// `PRAGMA integrity_check` on the live database ("ok" when healthy).
    pub fn integrity_check(&self) -> Result<String> {
        self.db.run(|conn| integrity_of_conn(conn))
    }

    /// Verify a database file without disturbing the live connection.
    pub fn verify_db_file(path: &std::path::Path) -> Result<String> {
        let conn = rusqlite::Connection::open(path)?;
        integrity_of_conn(&conn)
    }

    /// Consistent copy of the database file (checkpointed inside the DB
    /// worker job, so no write can interleave with the copy), verified with
    /// an integrity check before it is handed out.
    pub fn backup_to(&self, dest: std::path::PathBuf) -> Result<()> {
        let source = self.paths.db_path();
        let verify_path = dest.clone();
        self.db.run(move |conn| {
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&source, &dest)?;
            let result = Self::verify_db_file(&verify_path)?;
            if result != "ok" {
                return Err(CoreError::Database(format!(
                    "backup failed integrity check: {result}"
                )));
            }
            Ok(())
        })
    }

    pub fn create_note(&self, input: NewNote) -> Result<Note> {
        let title = validate_title(&input.title)?;
        let id = match &input.id {
            Some(id) if !id.trim().is_empty() => uuid::Uuid::parse_str(id.trim())
                .map(|u| u.to_string())
                .map_err(|_| CoreError::InvalidInput("id must be a UUID".into()))?,
            _ => uuid::Uuid::new_v4().to_string(),
        };
        let now = now_ms();
        let note = Note {
            id,
            title,
            body: input.body,
            created_at: now,
            updated_at: now,
        };
        self.db.run(move |conn| {
            // OR IGNORE makes offline-outbox retries idempotent: a replayed
            // create returns the already-stored row instead of duplicating.
            conn.execute(
                "INSERT OR IGNORE INTO notes (id, title, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![note.id, note.title, note.body, note.created_at, note.updated_at],
            )?;
            let stored = conn.query_row(
                "SELECT id, title, body, created_at, updated_at FROM notes WHERE id = ?1",
                params![note.id],
                row_to_note,
            )?;
            Ok(stored)
        })
    }

    pub fn list_notes(&self, search: Option<String>) -> Result<Vec<Note>> {
        self.db.run(move |conn| {
            let pattern = search
                .as_deref()
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .map(|q| format!("%{q}%"));
            let mut notes = Vec::new();
            if let Some(pattern) = pattern {
                let mut stmt = conn.prepare(
                    "SELECT id, title, body, created_at, updated_at FROM notes \
                     WHERE title LIKE ?1 OR body LIKE ?1 \
                     ORDER BY updated_at DESC, created_at DESC",
                )?;
                let rows = stmt.query_map(params![pattern], row_to_note)?;
                for r in rows {
                    notes.push(r?);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, title, body, created_at, updated_at FROM notes \
                     ORDER BY updated_at DESC, created_at DESC",
                )?;
                let rows = stmt.query_map([], row_to_note)?;
                for r in rows {
                    notes.push(r?);
                }
            }
            Ok(notes)
        })
    }

    pub fn get_note(&self, id: String) -> Result<Note> {
        self.db.run(move |conn| {
            conn.query_row(
                "SELECT id, title, body, created_at, updated_at FROM notes WHERE id = ?1",
                params![id],
                row_to_note,
            )
            .map_err(|_| CoreError::NotFound("note".into()))
        })
    }

    pub fn update_note(&self, id: String, input: UpdateNote) -> Result<Note> {
        let title = validate_title(&input.title)?;
        let body = input.body;
        let expected = input.expected_updated_at;
        self.db.run(move |conn| {
            let now = now_ms();
            let changed = conn.execute(
                "UPDATE notes SET title = ?2, body = ?3, updated_at = ?4 \
                 WHERE id = ?1 AND updated_at = ?5",
                params![id, title, body, now, expected],
            )?;
            if changed == 0 {
                let exists: Option<i64> = conn
                    .query_row("SELECT 1 FROM notes WHERE id = ?1", params![id], |r| r.get(0))
                    .optional()?;
                return Err(if exists.is_some() {
                    CoreError::Conflict("note was changed elsewhere".into())
                } else {
                    CoreError::NotFound("note".into())
                });
            }
            conn.query_row(
                "SELECT id, title, body, created_at, updated_at FROM notes WHERE id = ?1",
                params![id],
                row_to_note,
            )
            .map_err(|_| CoreError::NotFound("note".into()))
        })
    }

    pub fn delete_note(&self, id: String) -> Result<()> {
        self.db.run(move |conn| {
            let tx = conn.transaction()?;
            let changed = tx.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
            if changed == 0 {
                return Err(CoreError::NotFound("note".into()));
            }
            tx.execute(
                "INSERT OR IGNORE INTO tombstones (id, deleted_at) VALUES (?1, ?2)",
                params![id, now_ms()],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_tombstones(&self) -> Result<Vec<Tombstone>> {
        self.db.run(|conn| {
            let mut stmt = conn.prepare("SELECT id, deleted_at FROM tombstones ORDER BY deleted_at")?;
            let rows = stmt.query_map([], |r| {
                Ok(Tombstone {
                    id: r.get(0)?,
                    deleted_at: r.get(1)?,
                })
            })?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        })
    }

    /// Classify an import payload against current state without applying.
    pub fn preview_import(&self, payload: ImportPayload) -> Result<ImportPreview> {
        self.db.run(move |conn| classify_import(conn, &payload))
    }

    /// Apply a previously previewed import. Incoming notes win only when
    /// strictly newer; tombstones delete only when not older than the host
    /// copy. Everything else is reported as a skipped conflict — nothing is
    /// silently overwritten. Caller backs up before calling this.
    pub fn apply_import(&self, payload: ImportPayload) -> Result<ImportPreview> {
        for note in &payload.notes {
            validate_title(&note.title)?;
        }
        self.db.run(move |conn| {
            let preview = classify_import(conn, &payload)?;
            let tx = conn.transaction()?;
            for note in &payload.notes {
                tx.execute(
                    "INSERT INTO notes (id, title, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5) \
                     ON CONFLICT(id) DO UPDATE SET title = excluded.title, body = excluded.body, \
                     created_at = excluded.created_at, updated_at = excluded.updated_at \
                     WHERE excluded.updated_at > notes.updated_at",
                    params![note.id, note.title, note.body, note.created_at, note.updated_at],
                )?;
            }
            for tomb in &payload.deleted {
                tx.execute(
                    "DELETE FROM notes WHERE id = ?1 AND updated_at <= ?2",
                    params![tomb.id, tomb.deleted_at],
                )?;
                tx.execute(
                    "INSERT OR IGNORE INTO tombstones (id, deleted_at) VALUES (?1, ?2)",
                    params![tomb.id, tomb.deleted_at],
                )?;
            }
            tx.commit()?;
            Ok(preview)
        })
    }
}

/// The fixed permission catalog. Roles map to subsets of this list;
/// admins can edit role mappings in the UI, but new permissions require code.
pub const PERMISSION_CATALOG: &[&str] = &[
    "notes.read",
    "notes.create",
    "notes.edit",
    "notes.delete",
    "import.apply",
    "diagnostics.view",
    "backup.create",
    "backup.restore",
    "users.manage",
    "roles.manage",
];

const SESSION_TTL_MS: i64 = 12 * 60 * 60 * 1000;

fn seed_roles(conn: &rusqlite::Connection) -> Result<()> {
    let seeds: &[(&str, &[&str])] = &[
        ("admin", PERMISSION_CATALOG),
        (
            "reception",
            &[
                "notes.read",
                "notes.create",
                "notes.edit",
                "notes.delete",
                "import.apply",
                "diagnostics.view",
            ],
        ),
        (
            "clinician",
            &["notes.read", "notes.create", "notes.edit", "diagnostics.view"],
        ),
        (
            "lab",
            &["notes.read", "notes.create", "notes.edit", "diagnostics.view"],
        ),
        ("viewer", &["notes.read"]),
    ];
    for (name, perms) in seeds {
        let id: String = match conn
            .query_row("SELECT id FROM roles WHERE name = ?1", params![name], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
        {
            Some(id) => id,
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                conn.execute(
                    "INSERT INTO roles (id, name, builtin, created_at) VALUES (?1, ?2, 1, ?3)",
                    params![id, name, now_ms()],
                )?;
                id
            }
        };
        for p in *perms {
            conn.execute(
                "INSERT OR IGNORE INTO role_permissions (role_id, permission) VALUES (?1, ?2)",
                params![id, p],
            )?;
        }
    }
    Ok(())
}

fn hash_password(password: &str) -> Result<String> {
    // 16 random bytes from a UUID make a fine salt (122 bits of entropy).
    let salt = SaltString::encode_b64(&uuid::Uuid::new_v4().into_bytes())
        .map_err(|e| CoreError::Database(e.to_string()))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| CoreError::Database(e.to_string()))
}

fn verify_password(password: &str, stored_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

fn sha256_hex(input: &str) -> String {
    Sha256::digest(input.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn normalize_username(username: &str) -> Result<String> {
    let username = username.trim().to_lowercase();
    let valid = (3..=32).contains(&username.len())
        && username
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    if !valid {
        return Err(CoreError::InvalidInput(
            "username must be 3-32 chars of a-z, 0-9, . _ -".into(),
        ));
    }
    Ok(username)
}

fn validate_password(password: &str) -> Result<()> {
    if password.chars().count() < 8 {
        return Err(CoreError::InvalidInput(
            "password must be at least 8 characters".into(),
        ));
    }
    Ok(())
}

fn permissions_of(conn: &rusqlite::Connection, role_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT permission FROM role_permissions WHERE role_id = ?1 ORDER BY permission",
    )?;
    let rows = stmt.query_map(params![role_id], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

const USER_SELECT: &str = "SELECT u.id, u.username, u.display_name, u.role_id, r.name, u.active, u.created_at \
     FROM users u JOIN roles r ON r.id = u.role_id";

fn row_to_user(row: &rusqlite::Row) -> rusqlite::Result<UserPublic> {
    Ok(UserPublic {
        id: row.get(0)?,
        username: row.get(1)?,
        display_name: row.get(2)?,
        role_id: row.get(3)?,
        role_name: row.get(4)?,
        active: row.get::<_, i64>(5)? != 0,
        created_at: row.get(6)?,
        permissions: Vec::new(),
    })
}

fn with_permissions(conn: &rusqlite::Connection, mut user: UserPublic) -> Result<UserPublic> {
    user.permissions = permissions_of(conn, &user.role_id)?;
    Ok(user)
}

fn active_admin_count(conn: &rusqlite::Connection) -> Result<i64> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM users u JOIN roles r ON r.id = u.role_id \
         WHERE r.name = 'admin' AND u.active = 1",
        [],
        |r| r.get(0),
    )?;
    Ok(count)
}

fn guard_not_last_admin(conn: &rusqlite::Connection, user_id: &str) -> Result<()> {
    let role_name: Option<String> = conn
        .query_row(
            "SELECT r.name FROM users u JOIN roles r ON r.id = u.role_id WHERE u.id = ?1",
            params![user_id],
            |r| r.get(0),
        )
        .optional()?;
    if role_name.as_deref() == Some("admin") && active_admin_count(conn)? <= 1 {
        return Err(CoreError::Conflict(
            "cannot demote or deactivate the last admin".into(),
        ));
    }
    Ok(())
}

impl Services {
    pub fn count_users(&self) -> Result<i64> {
        self.db.run(|conn| {
            let n: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?;
            Ok(n)
        })
    }

    pub fn create_user(&self, input: NewUser) -> Result<UserPublic> {
        let username = normalize_username(&input.username)?;
        let display_name = input.display_name.trim().to_string();
        if display_name.is_empty() {
            return Err(CoreError::InvalidInput("display name must not be empty".into()));
        }
        validate_password(&input.password)?;
        let hash = hash_password(&input.password)?;
        let id = uuid::Uuid::new_v4().to_string();
        let created_at = now_ms();
        self.db.run(move |conn| {
            let role_exists: bool = conn
                .query_row("SELECT 1 FROM roles WHERE id = ?1", params![input.role_id], |r| {
                    r.get::<_, i64>(0)
                })
                .optional()?
                .is_some();
            if !role_exists {
                return Err(CoreError::InvalidInput("unknown role".into()));
            }
            conn.execute(
                "INSERT INTO users (id, username, display_name, password_hash, role_id, active, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)",
                params![id, username, display_name, hash, input.role_id, created_at],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    CoreError::Conflict("username already exists".into())
                } else {
                    CoreError::from(e)
                }
            })?;
            let user = conn.query_row(
                &format!("{USER_SELECT} WHERE u.id = ?1"),
                params![id],
                row_to_user,
            )?;
            with_permissions(conn, user)
        })
    }

    pub fn authenticate(&self, username: &str, password: &str) -> Result<UserPublic> {
        let username = username.trim().to_lowercase();
        let password = password.to_string();
        self.db.run(move |conn| {
            let found: Option<(UserPublic, String)> = conn
                .query_row(
                    "SELECT u.id, u.username, u.display_name, u.role_id, r.name, u.active, u.created_at, u.password_hash \
                     FROM users u JOIN roles r ON r.id = u.role_id WHERE u.username = ?1",
                    params![username],
                    |r| Ok((row_to_user(r)?, r.get::<_, String>(7)?)),
                )
                .optional()?;
            let Some((user, hash)) = found else {
                return Err(CoreError::Unauthorized("invalid credentials".into()));
            };
            if !user.active || !verify_password(&password, &hash) {
                return Err(CoreError::Unauthorized("invalid credentials".into()));
            }
            with_permissions(conn, user)
        })
    }

    pub fn user_for_token(&self, token: &str) -> Result<Option<UserPublic>> {
        let hash = sha256_hex(token);
        self.db.run(move |conn| {
            let now = now_ms();
            let user: Option<UserPublic> = conn
                .query_row(
                    &format!(
                        "{USER_SELECT} JOIN sessions s ON s.user_id = u.id \
                         WHERE s.token_hash = ?1 AND s.expires_at > ?2"
                    ),
                    params![hash, now],
                    row_to_user,
                )
                .optional()?;
            match user {
                Some(u) => Ok(Some(with_permissions(conn, u)?)),
                None => Ok(None),
            }
        })
    }

    pub fn create_session(&self, user_id: &str) -> Result<String> {
        let token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let hash = sha256_hex(&token);
        let user_id = user_id.to_string();
        self.db.run(move |conn| {
            conn.execute(
                "INSERT INTO sessions (token_hash, user_id, expires_at, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![hash, user_id, now_ms() + SESSION_TTL_MS, now_ms()],
            )?;
            Ok(token)
        })
    }

    pub fn delete_session(&self, token: &str) {
        let hash = sha256_hex(token);
        let _ = self.db.run(move |conn| {
            conn.execute("DELETE FROM sessions WHERE token_hash = ?1", params![hash])?;
            Ok(())
        });
    }

    pub fn list_users(&self) -> Result<Vec<UserPublic>> {
        self.db.run(|conn| {
            let mut stmt = conn.prepare(&format!("{USER_SELECT} ORDER BY u.username"))?;
            let mut users = Vec::new();
            let rows = stmt.query_map([], row_to_user)?;
            for r in rows {
                users.push(with_permissions(conn, r?)?);
            }
            Ok(users)
        })
    }

    pub fn set_user_active(&self, user_id: &str, active: bool) -> Result<UserPublic> {
        let user_id = user_id.to_string();
        self.db.run(move |conn| {
            if !active {
                guard_not_last_admin(conn, &user_id)?;
            }
            let changed = conn.execute(
                "UPDATE users SET active = ?2 WHERE id = ?1",
                params![user_id, active as i64],
            )?;
            if changed == 0 {
                return Err(CoreError::NotFound("user".into()));
            }
            if !active {
                conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])?;
            }
            let user = conn.query_row(
                &format!("{USER_SELECT} WHERE u.id = ?1"),
                params![user_id],
                row_to_user,
            )?;
            with_permissions(conn, user)
        })
    }

    pub fn set_user_role(&self, user_id: &str, role_id: &str) -> Result<UserPublic> {
        let user_id = user_id.to_string();
        let role_id = role_id.to_string();
        self.db.run(move |conn| {
            guard_not_last_admin(conn, &user_id)?;
            let changed = conn.execute(
                "UPDATE users SET role_id = ?2 WHERE id = ?1",
                params![user_id, role_id],
            )?;
            if changed == 0 {
                return Err(CoreError::NotFound("user".into()));
            }
            let user = conn.query_row(
                &format!("{USER_SELECT} WHERE u.id = ?1"),
                params![user_id],
                row_to_user,
            )?;
            with_permissions(conn, user)
        })
    }

    pub fn reset_password(&self, user_id: &str, new_password: &str) -> Result<()> {
        validate_password(new_password)?;
        let hash = hash_password(new_password)?;
        let user_id = user_id.to_string();
        self.db.run(move |conn| {
            let changed = conn.execute(
                "UPDATE users SET password_hash = ?2 WHERE id = ?1",
                params![user_id, hash],
            )?;
            if changed == 0 {
                return Err(CoreError::NotFound("user".into()));
            }
            conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])?;
            Ok(())
        })
    }

    pub fn list_roles(&self) -> Result<Vec<Role>> {
        self.db.run(|conn| {
            let mut stmt =
                conn.prepare("SELECT id, name, builtin FROM roles ORDER BY builtin DESC, name")?;
            let mut roles = Vec::new();
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? != 0,
                ))
            })?;
            for r in rows {
                let (id, name, builtin) = r?;
                roles.push(Role {
                    permissions: permissions_of(conn, &id)?,
                    id,
                    name,
                    builtin,
                });
            }
            Ok(roles)
        })
    }

    pub fn create_role(&self, name: &str) -> Result<Role> {
        let name = validate_role_name(name)?;
        let id = uuid::Uuid::new_v4().to_string();
        self.db.run(move |conn| {
            conn.execute(
                "INSERT INTO roles (id, name, builtin, created_at) VALUES (?1, ?2, 0, ?3)",
                params![id, name, now_ms()],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    CoreError::Conflict("role name already exists".into())
                } else {
                    CoreError::from(e)
                }
            })?;
            Ok(Role {
                id,
                name,
                builtin: false,
                permissions: Vec::new(),
            })
        })
    }

    pub fn set_role_permissions(&self, role_id: &str, permissions: Vec<String>) -> Result<Role> {
        for p in &permissions {
            if !PERMISSION_CATALOG.contains(&p.as_str()) {
                return Err(CoreError::InvalidInput(format!("unknown permission: {p}")));
            }
        }
        let role_id = role_id.to_string();
        self.db.run(move |conn| {
            let role_name: Option<String> = conn
                .query_row("SELECT name FROM roles WHERE id = ?1", params![role_id], |r| {
                    r.get(0)
                })
                .optional()?;
            let Some(role_name) = role_name else {
                return Err(CoreError::NotFound("role".into()));
            };
            if role_name == "admin" && !permissions.iter().any(|p| p == "users.manage") {
                return Err(CoreError::Conflict(
                    "the admin role must keep users.manage".into(),
                ));
            }
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM role_permissions WHERE role_id = ?1", params![role_id])?;
            for p in &permissions {
                tx.execute(
                    "INSERT INTO role_permissions (role_id, permission) VALUES (?1, ?2)",
                    params![role_id, p],
                )?;
            }
            tx.commit()?;
            let builtin: i64 = conn.query_row(
                "SELECT builtin FROM roles WHERE id = ?1",
                params![role_id],
                |r| r.get(0),
            )?;
            Ok(Role {
                id: role_id.clone(),
                name: role_name,
                builtin: builtin != 0,
                permissions: permissions_of(conn, &role_id)?,
            })
        })
    }

    pub fn record_audit(
        &self,
        actor_user_id: Option<&str>,
        actor_name: &str,
        action: &str,
        entity: &str,
        entity_id: &str,
        detail: &str,
    ) -> Result<()> {
        let id = uuid::Uuid::new_v4().to_string();
        let actor_user_id = actor_user_id.map(str::to_string);
        let actor_name = actor_name.to_string();
        let action = action.to_string();
        let entity = entity.to_string();
        let entity_id = entity_id.to_string();
        let detail = detail.to_string();
        self.db.run(move |conn| {
            conn.execute(
                "INSERT INTO audit_log (id, actor_user_id, actor_name, action, entity, entity_id, detail, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![id, actor_user_id, actor_name, action, entity, entity_id, detail, now_ms()],
            )?;
            Ok(())
        })
    }
}

fn validate_role_name(name: &str) -> Result<String> {
    let name = name.trim().to_lowercase();
    let valid = (2..=32).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'));
    if !valid {
        return Err(CoreError::InvalidInput(
            "role name must be 2-32 chars of a-z, 0-9, _ -".into(),
        ));
    }
    Ok(name)
}

fn classify_import(conn: &rusqlite::Connection, payload: &ImportPayload) -> Result<ImportPreview> {
    let mut preview = ImportPreview::default();
    for note in &payload.notes {
        let existing: Option<(String, String, i64)> = conn
            .query_row(
                "SELECT title, body, updated_at FROM notes WHERE id = ?1",
                params![note.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match existing {
            None => preview.creates += 1,
            Some((title, body, updated_at)) => {
                if note.updated_at > updated_at {
                    preview.updates += 1;
                } else if note.title == title && note.body == body {
                    preview.skips += 1;
                } else {
                    preview.skips += 1;
                    preview.conflicts.push(note.id.clone());
                }
            }
        }
    }
    for tomb in &payload.deleted {
        let existing: Option<i64> = conn
            .query_row("SELECT updated_at FROM notes WHERE id = ?1", params![tomb.id], |r| {
                r.get(0)
            })
            .optional()?;
        match existing {
            None => preview.skips += 1,
            Some(updated_at) if tomb.deleted_at >= updated_at => preview.deletes += 1,
            Some(_) => {
                preview.skips += 1;
                preview.conflicts.push(tomb.id.clone());
            }
        }
    }
    Ok(preview)
}

fn integrity_of_conn(conn: &rusqlite::Connection) -> Result<String> {
    let mut stmt = conn.prepare("PRAGMA integrity_check")?;
    let rows: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(rows.join("; "))
}

fn validate_title(title: &str) -> Result<String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err(CoreError::InvalidInput("title must not be empty".into()));
    }
    Ok(title)
}

fn row_to_note(row: &rusqlite::Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        body: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewNote, UpdateNote};

    fn test_services() -> (Services, AppPaths) {
        let dir = std::env::temp_dir().join(format!("app-core-test-{}", uuid::Uuid::new_v4()));
        let paths = AppPaths::with_data_dir(dir).unwrap();
        let services = Services::new(&paths).unwrap();
        (services, paths)
    }

    #[test]
    fn crud_round_trip() {
        let (svc, paths) = test_services();
        let note = svc
            .create_note(NewNote {
                id: None,
                title: " Shopping ".into(),
                body: "milk".into(),
            })
            .unwrap();
        assert_eq!(note.title, "Shopping");

        let found = svc.get_note(note.id.clone()).unwrap();
        assert_eq!(found.body, "milk");

        let created_at = note.created_at;
        let updated = svc
            .update_note(
                note.id.clone(),
                UpdateNote {
                    title: "Groceries".into(),
                    body: "milk, eggs".into(),
                    expected_updated_at: created_at,
                },
            )
            .unwrap();
        assert_eq!(updated.title, "Groceries");
        assert!(updated.updated_at >= updated.created_at);

        // Stale writers lose instead of silently overwriting.
        let stale = svc.update_note(
            note.id.clone(),
            UpdateNote {
                title: "Stale".into(),
                body: String::new(),
                expected_updated_at: created_at - 1000,
            },
        );
        assert!(matches!(stale, Err(CoreError::Conflict(_))));

        assert_eq!(svc.list_notes(Some("eggs".into())).unwrap().len(), 1);
        assert_eq!(svc.list_notes(Some("nomatch".into())).unwrap().len(), 0);

        svc.delete_note(note.id.clone()).unwrap();
        assert!(matches!(
            svc.get_note(note.id.clone()),
            Err(CoreError::NotFound(_))
        ));
        assert!(svc.list_tombstones().unwrap().iter().any(|t| t.id == note.id));
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn create_with_client_id_is_idempotent() {
        let (svc, paths) = test_services();
        let id = uuid::Uuid::new_v4().to_string();
        let first = svc
            .create_note(NewNote {
                id: Some(id.clone()),
                title: "Once".into(),
                body: "a".into(),
            })
            .unwrap();
        let second = svc
            .create_note(NewNote {
                id: Some(id),
                title: "Twice".into(),
                body: "b".into(),
            })
            .unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(svc.list_notes(None).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn backup_is_verified() {
        let (svc, paths) = test_services();
        svc.create_note(NewNote {
            id: None,
            title: "Kept".into(),
            body: "in backup".into(),
        })
        .unwrap();
        assert_eq!(svc.integrity_check().unwrap(), "ok");
        let dest = paths.data_dir.join("backups/test.db");
        svc.backup_to(dest.clone()).unwrap();
        assert_eq!(Services::verify_db_file(&dest).unwrap(), "ok");
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn reviewed_import_preview_and_apply() {
        use crate::domain::{ImportPayload, Tombstone};
        let (svc, paths) = test_services();
        let base = svc
            .create_note(NewNote {
                id: None,
                title: "Host".into(),
                body: "v1".into(),
            })
            .unwrap();

        // Newer incoming version wins; stale incoming version conflicts.
        let newer = Note {
            title: "Local newer".into(),
            updated_at: base.updated_at + 1000,
            ..base.clone()
        };
        let preview = svc
            .preview_import(ImportPayload {
                notes: vec![newer.clone()],
                deleted: vec![],
            })
            .unwrap();
        assert_eq!(preview.updates, 1);
        let applied = svc
            .apply_import(ImportPayload {
                notes: vec![newer],
                deleted: vec![],
            })
            .unwrap();
        assert_eq!(applied.updates, 1);
        assert_eq!(svc.get_note(base.id.clone()).unwrap().title, "Local newer");

        let stale = Note {
            title: "Stale".into(),
            updated_at: base.updated_at,
            ..base.clone()
        };
        let preview = svc
            .preview_import(ImportPayload {
                notes: vec![stale],
                deleted: vec![],
            })
            .unwrap();
        assert_eq!(preview.conflicts, vec![base.id.clone()]);

        // Tombstone deletes only when not older than the host copy.
        let now = svc.get_note(base.id.clone()).unwrap().updated_at;
        let report = svc
            .apply_import(ImportPayload {
                notes: vec![],
                deleted: vec![Tombstone {
                    id: base.id.clone(),
                    deleted_at: now + 1000,
                }],
            })
            .unwrap();
        assert_eq!(report.deletes, 1);
        assert!(svc.get_note(base.id).is_err());
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn auth_flow_and_role_guards() {
        use crate::domain::NewUser;
        let (svc, paths) = test_services();
        let roles = svc.list_roles().unwrap();
        let admin_role = roles.iter().find(|r| r.name == "admin").unwrap();
        assert!(admin_role.permissions.iter().any(|p| p == "users.manage"));
        assert!(roles.iter().any(|r| r.name == "reception"));

        let user = svc
            .create_user(NewUser {
                username: "Ada".into(),
                display_name: "Ada Lovelace".into(),
                password: "correct horse battery".into(),
                role_id: admin_role.id.clone(),
            })
            .unwrap();
        assert_eq!(user.username, "ada");

        assert!(svc.authenticate("ada", "wrong password").is_err());
        let authed = svc.authenticate("ADA", "correct horse battery").unwrap();
        assert_eq!(authed.id, user.id);

        let token = svc.create_session(&user.id).unwrap();
        let by_token = svc.user_for_token(&token).unwrap().unwrap();
        assert_eq!(by_token.username, "ada");
        svc.delete_session(&token);
        assert!(svc.user_for_token(&token).unwrap().is_none());

        // Last admin cannot be demoted/deactivated.
        let viewer = roles.iter().find(|r| r.name == "viewer").unwrap();
        assert!(svc.set_user_role(&user.id, &viewer.id).is_err());
        assert!(svc.set_user_active(&user.id, false).is_err());

        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn empty_title_rejected() {
        let (svc, paths) = test_services();
        let err = svc.create_note(NewNote {
            id: None,
            title: "  ".into(),
            body: String::new(),
        });
        assert!(matches!(err, Err(CoreError::InvalidInput(_))));
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }
}
