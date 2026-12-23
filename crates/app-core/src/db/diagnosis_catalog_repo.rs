//! Diagnosis catalogue rows. Encounter diagnoses snapshot code +
//! description and only optionally link here (`catalogue_id`), so
//! editing/deactivating an entry never rewrites visit history.

use crate::domain::diagnosis_catalog::DiagnosisCatalogueEntry;
use crate::error::Result;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const COLUMNS: &str = "id, icd10_code, description, category, subcategory, \
    keywords, tier, is_seeded, is_active, created_by, created_at";

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn row_to_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<DiagnosisCatalogueEntry> {
    Ok(DiagnosisCatalogueEntry {
        id: parse_uuid(row.get(0)?),
        icd10_code: row
            .get::<_, Option<String>>(1)?
            .filter(|s| !s.trim().is_empty()),
        description: row.get(2)?,
        category: row.get(3)?,
        subcategory: row.get(4)?,
        keywords: row.get(5)?,
        tier: row.get(6)?,
        is_seeded: row.get::<_, i64>(7)? != 0,
        is_active: row.get::<_, i64>(8)? != 0,
        created_by: row.get(9)?,
        created_at: crate::db::support::parse_time(row.get(10)?),
    })
}

pub fn insert_entry(conn: &Connection, entry: &DiagnosisCatalogueEntry) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO diagnosis_catalogue ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"),
        params![
            entry.id.to_string(),
            entry.icd10_code,
            entry.description,
            entry.category,
            entry.subcategory,
            entry.keywords,
            entry.tier,
            i64::from(entry.is_seeded),
            i64::from(entry.is_active),
            entry.created_by,
            entry.created_at.to_rfc3339(),
        ],
    )?;
    Ok(())
}

/// Refresh a seeded row's descriptive fields from the seed source
/// (fixes titles/keywords in a release). Identity, code, seeded
/// flag, active flag, authorship and creation time are preserved.
pub fn update_seeded_entry(conn: &Connection, entry: &DiagnosisCatalogueEntry) -> Result<()> {
    conn.execute(
        "UPDATE diagnosis_catalogue SET description = ?2, category = ?3, \
         subcategory = ?4, keywords = ?5, tier = ?6 \
         WHERE id = ?1 AND is_seeded = 1",
        params![
            entry.id.to_string(),
            entry.description,
            entry.category,
            entry.subcategory,
            entry.keywords,
            entry.tier,
        ],
    )?;
    Ok(())
}

pub fn get_by_id(conn: &Connection, id: Uuid) -> Result<Option<DiagnosisCatalogueEntry>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM diagnosis_catalogue WHERE id = ?1"),
            params![id.to_string()],
            row_to_entry,
        )
        .optional()?)
}

pub fn require_by_id(conn: &Connection, id: Uuid) -> Result<DiagnosisCatalogueEntry> {
    get_by_id(conn, id)?
        .ok_or_else(|| crate::error::AppError::not_found("diagnosis not found in catalogue"))
}

/// Case-insensitive code lookup (active or inactive), used by the
/// seed sync and by custom-entry dedupe.
pub fn get_by_code(conn: &Connection, code: &str) -> Result<Option<DiagnosisCatalogueEntry>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM diagnosis_catalogue \
                 WHERE upper(icd10_code) = ?1"
            ),
            params![code.trim().to_uppercase()],
            row_to_entry,
        )
        .optional()?)
}

/// Local working-copy row linked to a standard reference id.
pub fn get_by_standard_ref(
    conn: &Connection,
    standard_ref_id: &str,
) -> Result<Option<DiagnosisCatalogueEntry>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM diagnosis_catalogue WHERE standard_ref_id = ?1"
            ),
            params![standard_ref_id],
            row_to_entry,
        )
        .optional()?)
}

/// All active entries, optionally restricted to one category.
/// The catalogue is small (hundreds of rows); callers score and
/// sort in Rust via `diagnosis_catalog::search_score`.
pub fn list_active(
    conn: &Connection,
    category: Option<&str>,
) -> Result<Vec<DiagnosisCatalogueEntry>> {
    let mut out = Vec::new();
    if let Some(category) = category.filter(|c| !c.trim().is_empty()) {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM diagnosis_catalogue \
             WHERE is_active = 1 AND category = ?1 ORDER BY description"
        ))?;
        let rows = stmt.query_map(params![category], row_to_entry)?;
        for row in rows {
            out.push(row?);
        }
    } else {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM diagnosis_catalogue \
             WHERE is_active = 1 ORDER BY category, description"
        ))?;
        let rows = stmt.query_map([], row_to_entry)?;
        for row in rows {
            out.push(row?);
        }
    }
    Ok(out)
}
