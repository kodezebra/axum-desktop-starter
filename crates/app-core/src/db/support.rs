//! Shared clinic DB helpers: time parsing, business-number counters,
//! app settings, idempotency ledger, audit records.

use crate::error::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

pub fn parse_time(text: String) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(&text)
        .map(|t| t.with_timezone(&Utc))
        .unwrap_or_default()
}

pub fn now_rfc() -> String {
    Utc::now().to_rfc3339()
}

/// Clinic-local today as `YYYY-MM-DD` (queue/appointment dates).
pub fn today_local() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Allocate the next value for a counter key (e.g. `patient`,
/// `visit:20261215`, `invoice:2026`). Callers run this inside their
/// transaction, so a rollback consumes no number.
pub fn next_number(conn: &Connection, key: &str) -> Result<i64> {
    let value: i64 = conn.query_row(
        "INSERT INTO number_counters (key, value) VALUES (?1, 1)
         ON CONFLICT(key) DO UPDATE SET value = value + 1
         RETURNING value",
        params![key],
        |row| row.get(0),
    )?;
    Ok(value)
}

/// The value the next `next_number` call for `key` will allocate,
/// without allocating it (suggestion previews only — posting still
/// allocates authoritatively inside its transaction).
pub fn peek_next_number(conn: &Connection, key: &str) -> Result<i64> {
    let current: Option<i64> = conn
        .query_row(
            "SELECT value FROM number_counters WHERE key = ?1",
            [key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(current.unwrap_or(0) + 1)
}

pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<String>> {
    let value = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(value)
}

pub fn get_setting_i64(conn: &Connection, key: &str, default: i64) -> Result<i64> {
    Ok(get_setting(conn, key)?
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default))
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value,
                                       updated_at = excluded.updated_at",
        params![key, value, now_rfc()],
    )?;
    Ok(())
}

pub fn find_idempotency(conn: &Connection, key: &str) -> Result<Option<String>> {
    let entity = conn
        .query_row(
            "SELECT entity_id FROM clinic_idempotency WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(entity)
}

pub fn store_idempotency(conn: &Connection, key: &str, entity_id: &str) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO clinic_idempotency (key, entity_id, created_at)
         VALUES (?1, ?2, ?3)",
        params![key, entity_id, now_rfc()],
    )?;
    Ok(())
}

/// Append an audit row. Called within the same lock/transaction as the
/// action it describes, so the trail cannot drift from the data.
pub fn audit(
    conn: &Connection,
    actor_device_id: &str,
    action: &str,
    entity_type: &str,
    entity_id: &str,
    details: Option<String>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO audit_logs (id, actor_device_id, action, entity_type, entity_id, details, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            Uuid::new_v4().to_string(),
            actor_device_id,
            action,
            entity_type,
            entity_id,
            details,
            now_rfc()
        ],
    )?;
    Ok(())
}

/// Escape a user search term for `LIKE ... ESCAPE '\'`.
pub fn like_pattern(query: &str) -> String {
    let escaped = query
        .trim()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}
