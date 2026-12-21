use crate::db::support::parse_time;
use crate::domain::users::AppUser;
use crate::error::{AppError, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const COLUMNS: &str = "id, staff_id, username, role, credential_kind, active, \
    must_change, created_at, updated_at";

fn row_to_user(row: &rusqlite::Row<'_>) -> rusqlite::Result<AppUser> {
    Ok(AppUser {
        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap_or_default(),
        staff_id: row
            .get::<_, Option<String>>(1)?
            .and_then(|s| Uuid::parse_str(&s).ok()),
        username: row.get(2)?,
        role: row.get(3)?,
        credential_kind: row.get(4)?,
        active: row.get::<_, i64>(5)? != 0,
        must_change: row.get::<_, i64>(6)? != 0,
        created_at: parse_time(row.get(7)?),
        updated_at: parse_time(row.get(8)?),
    })
}

/// Full row including secret/lockout columns (service layer only).
pub struct UserRecord {
    pub user: AppUser,
    pub credential_hash: String,
    pub failed_attempts: i64,
    pub locked_until: Option<DateTime<Utc>>,
}

const FULL_COLUMNS: &str = "id, staff_id, username, role, credential_kind, active, \
    must_change, created_at, updated_at, credential_hash, failed_attempts, locked_until";

fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<UserRecord> {
    Ok(UserRecord {
        user: row_to_user(row)?,
        credential_hash: row.get(9)?,
        failed_attempts: row.get(10)?,
        locked_until: row.get::<_, Option<String>>(11)?.map(parse_time),
    })
}

pub fn insert(conn: &Connection, user: &AppUser, credential_hash: &str) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO app_users ({FULL_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, NULL)"
        ),
        params![
            user.id.to_string(),
            user.staff_id.map(|u| u.to_string()),
            user.username,
            user.role,
            user.credential_kind,
            i64::from(user.active),
            i64::from(user.must_change),
            user.created_at.to_rfc3339(),
            user.updated_at.to_rfc3339(),
            credential_hash,
        ],
    )?;
    Ok(())
}

pub fn get_record(conn: &Connection, id: Uuid) -> Result<Option<UserRecord>> {
    let record = conn
        .query_row(
            &format!("SELECT {FULL_COLUMNS} FROM app_users WHERE id = ?1"),
            params![id.to_string()],
            row_to_record,
        )
        .optional()?;
    Ok(record)
}

pub fn require_record(conn: &Connection, id: Uuid) -> Result<UserRecord> {
    get_record(conn, id)?.ok_or_else(|| AppError::not_found("user not found"))
}

pub fn get_by_username(conn: &Connection, username: &str) -> Result<Option<UserRecord>> {
    let record = conn
        .query_row(
            &format!("SELECT {FULL_COLUMNS} FROM app_users WHERE username = ?1 COLLATE NOCASE"),
            params![username],
            row_to_record,
        )
        .optional()?;
    Ok(record)
}

pub fn get_by_staff(conn: &Connection, staff_id: Uuid) -> Result<Option<AppUser>> {
    let user = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM app_users WHERE staff_id = ?1"),
            params![staff_id.to_string()],
            row_to_user,
        )
        .optional()?;
    Ok(user)
}

pub fn require(conn: &Connection, id: Uuid) -> Result<AppUser> {
    get_record(conn, id)
        .map(|o| o.map(|r| r.user))?
        .ok_or_else(|| AppError::not_found("user not found"))
}

pub fn list(conn: &Connection) -> Result<Vec<AppUser>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM app_users ORDER BY username LIMIT 500"
    ))?;
    let rows = stmt.query_map([], row_to_user)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn count(conn: &Connection) -> Result<i64> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM app_users", [], |r| r.get(0))?;
    Ok(n)
}

pub fn count_active_admins(conn: &Connection) -> Result<i64> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM app_users WHERE role = 'ADMIN' AND active != 0",
        [],
        |r| r.get(0),
    )?;
    Ok(n)
}

/// Update credential + must_change, clearing lockout state.
pub fn set_credential(
    conn: &Connection,
    id: Uuid,
    credential_hash: &str,
    must_change: bool,
    updated_at: DateTime<Utc>,
) -> Result<()> {
    conn.execute(
        "UPDATE app_users SET credential_hash = ?2, must_change = ?3, failed_attempts = 0, \
         locked_until = NULL, updated_at = ?4 WHERE id = ?1",
        params![
            id.to_string(),
            credential_hash,
            i64::from(must_change),
            updated_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn set_active(
    conn: &Connection,
    id: Uuid,
    active: bool,
    updated_at: DateTime<Utc>,
) -> Result<()> {
    conn.execute(
        "UPDATE app_users SET active = ?2, updated_at = ?3 WHERE id = ?1",
        params![id.to_string(), i64::from(active), updated_at.to_rfc3339()],
    )?;
    Ok(())
}

pub fn register_failed_attempt(
    conn: &Connection,
    id: Uuid,
    attempts: i64,
    locked_until: Option<DateTime<Utc>>,
) -> Result<()> {
    conn.execute(
        "UPDATE app_users SET failed_attempts = ?2, locked_until = ?3 WHERE id = ?1",
        params![
            id.to_string(),
            attempts,
            locked_until.map(|t| t.to_rfc3339())
        ],
    )?;
    Ok(())
}

pub fn clear_lockout(conn: &Connection, id: Uuid) -> Result<()> {
    conn.execute(
        "UPDATE app_users SET failed_attempts = 0, locked_until = NULL WHERE id = ?1",
        params![id.to_string()],
    )?;
    Ok(())
}

pub fn insert_session(
    conn: &Connection,
    token_hash: &str,
    user_id: Uuid,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO app_sessions (token_hash, user_id, created_at, expires_at) \
         VALUES (?1, ?2, ?3, ?4)",
        params![
            token_hash,
            user_id.to_string(),
            created_at.to_rfc3339(),
            expires_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn session_user(conn: &Connection, token_hash: &str) -> Result<Option<(Uuid, DateTime<Utc>)>> {
    let row = conn
        .query_row(
            "SELECT user_id, expires_at FROM app_sessions WHERE token_hash = ?1",
            params![token_hash],
            |row| {
                Ok((
                    Uuid::parse_str(&row.get::<_, String>(0)?).unwrap_or_default(),
                    parse_time(row.get::<_, String>(1)?),
                ))
            },
        )
        .optional()?;
    Ok(row)
}

pub fn delete_session(conn: &Connection, token_hash: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM app_sessions WHERE token_hash = ?1",
        params![token_hash],
    )?;
    Ok(())
}

pub fn delete_user_sessions(conn: &Connection, user_id: Uuid) -> Result<()> {
    conn.execute(
        "DELETE FROM app_sessions WHERE user_id = ?1",
        params![user_id.to_string()],
    )?;
    Ok(())
}

pub fn delete_other_sessions(conn: &Connection, user_id: Uuid, keep_hash: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM app_sessions WHERE user_id = ?1 AND token_hash != ?2",
        params![user_id.to_string(), keep_hash],
    )?;
    Ok(())
}
