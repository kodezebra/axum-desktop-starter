//! Facility reference overrides (operational database). Standard
//! entries themselves are never stored here: a row only records a
//! facility's decision about a standard id.

use crate::db::support::parse_time;
use crate::domain::audit::AuditLog;
use crate::domain::reference::FacilityReferenceEntry;
use crate::error::Result;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const COLUMNS: &str = "id, kind, standard_ref_id, enabled, display_name_override, \
    description_override, settings_json, updated_by, updated_at";

fn row_to_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<FacilityReferenceEntry> {
    let settings: String = row.get(6)?;
    Ok(FacilityReferenceEntry {
        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap_or_default(),
        kind: row.get(1)?,
        standard_ref_id: row.get(2)?,
        enabled: row.get::<_, i64>(3)? != 0,
        display_name_override: row.get(4)?,
        description_override: row.get(5)?,
        settings: serde_json::from_str(&settings).unwrap_or(serde_json::Value::Null),
        updated_by: row.get(7)?,
        updated_at: parse_time(row.get(8)?),
    })
}

pub fn list(conn: &Connection, kind: Option<&str>) -> Result<Vec<FacilityReferenceEntry>> {
    let mut out = Vec::new();
    match kind.map(str::trim).filter(|k| !k.is_empty()) {
        Some(kind) => {
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT {COLUMNS} FROM ref_facility_entry WHERE kind = ?1 ORDER BY standard_ref_id"
            ))?;
            let rows = stmt.query_map(params![kind], row_to_entry)?;
            for row in rows {
                out.push(row?);
            }
        }
        None => {
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT {COLUMNS} FROM ref_facility_entry ORDER BY kind, standard_ref_id"
            ))?;
            let rows = stmt.query_map([], row_to_entry)?;
            for row in rows {
                out.push(row?);
            }
        }
    }
    Ok(out)
}

pub fn get(
    conn: &Connection,
    kind: &str,
    standard_ref_id: &str,
) -> Result<Option<FacilityReferenceEntry>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM ref_facility_entry WHERE kind = ?1 AND standard_ref_id = ?2"
            ),
            params![kind, standard_ref_id],
            row_to_entry,
        )
        .optional()?)
}

pub fn upsert(conn: &Connection, entry: &FacilityReferenceEntry) -> Result<()> {
    conn.execute(
        "INSERT INTO ref_facility_entry
             (id, kind, standard_ref_id, enabled, display_name_override,
              description_override, settings_json, updated_by, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(kind, standard_ref_id) DO UPDATE SET
             enabled = excluded.enabled,
             display_name_override = excluded.display_name_override,
             description_override = excluded.description_override,
             settings_json = excluded.settings_json,
             updated_by = excluded.updated_by,
             updated_at = excluded.updated_at",
        params![
            entry.id.to_string(),
            entry.kind,
            entry.standard_ref_id,
            i64::from(entry.enabled),
            entry.display_name_override,
            entry.description_override,
            entry.settings.to_string(),
            entry.updated_by,
            entry.updated_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn delete(conn: &Connection, kind: &str, standard_ref_id: &str) -> Result<bool> {
    let changed = conn.execute(
        "DELETE FROM ref_facility_entry WHERE kind = ?1 AND standard_ref_id = ?2",
        params![kind, standard_ref_id],
    )?;
    Ok(changed > 0)
}

/// Change history for reference configuration, newest first. `kind`
/// narrows to one category, `standard_ref_id` to one entry.
pub fn history(
    conn: &Connection,
    kind: Option<&str>,
    standard_ref_id: Option<&str>,
) -> Result<Vec<AuditLog>> {
    let mut sql = String::from(
        "SELECT id, actor_device_id, action, entity_type, entity_id, details, created_at
         FROM audit_logs WHERE entity_type = 'reference'",
    );
    let mut args: Vec<String> = Vec::new();
    if let Some(kind) = kind.map(str::trim).filter(|k| !k.is_empty()) {
        match standard_ref_id.map(str::trim).filter(|i| !i.is_empty()) {
            Some(id) => {
                args.push(format!("{kind}:{id}"));
                sql.push_str(&format!(" AND entity_id = ?{}", args.len()));
            }
            None => {
                args.push(format!("{kind}:%"));
                sql.push_str(&format!(" AND entity_id LIKE ?{}", args.len()));
            }
        }
    }
    sql.push_str(" ORDER BY created_at DESC, rowid DESC LIMIT 200");
    let mut stmt = conn.prepare_cached(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = args.iter().map(|a| a as &dyn rusqlite::ToSql).collect();
    let rows = stmt.query_map(rusqlite::params_from_iter(refs), |row| {
        Ok(AuditLog {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap_or_default(),
            actor_device_id: row.get(1)?,
            action: row.get(2)?,
            entity_type: row.get(3)?,
            entity_id: row.get(4)?,
            details: row.get(5)?,
            created_at: parse_time(row.get(6)?),
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
