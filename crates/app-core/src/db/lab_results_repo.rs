use crate::db::support::parse_time;
use crate::domain::laboratory::LabResult;
use crate::error::{AppError, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const RESULT_COLUMNS: &str = "id, order_id, order_item_id, patient_id, component_test_id, \
    sample_id, display_name_snapshot, value_numeric, value_text, value_code, unit_snapshot, \
    ref_low_snapshot, ref_high_snapshot, ref_text_snapshot, flag, flag_label, status, \
    entered_by, verified_by, verified_at, supersedes_id, amendment_reason, created_at, updated_at";

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn parse_opt_uuid(text: Option<String>) -> Option<Uuid> {
    text.and_then(|s| Uuid::parse_str(&s).ok())
}

fn parse_time_opt(text: Option<String>) -> Option<DateTime<Utc>> {
    text.map(parse_time)
}

fn row_to_result(row: &rusqlite::Row<'_>) -> rusqlite::Result<LabResult> {
    Ok(LabResult {
        id: parse_uuid(row.get(0)?),
        order_id: parse_uuid(row.get(1)?),
        order_item_id: parse_uuid(row.get(2)?),
        patient_id: parse_uuid(row.get(3)?),
        component_test_id: parse_uuid(row.get(4)?),
        sample_id: parse_opt_uuid(row.get(5)?),
        display_name_snapshot: row.get(6)?,
        value_numeric: row.get(7)?,
        value_text: row.get(8)?,
        value_code: row.get(9)?,
        unit_snapshot: row.get(10)?,
        ref_low_snapshot: row.get(11)?,
        ref_high_snapshot: row.get(12)?,
        ref_text_snapshot: row.get(13)?,
        flag: row.get(14)?,
        flag_label: row.get(15)?,
        status: row.get(16)?,
        entered_by: row.get(17)?,
        verified_by: row.get(18)?,
        verified_at: parse_time_opt(row.get(19)?),
        supersedes_id: parse_opt_uuid(row.get(20)?),
        amendment_reason: row.get(21)?,
        created_at: parse_time(row.get(22)?),
        updated_at: parse_time(row.get(23)?),
    })
}

pub fn insert_result(conn: &Connection, r: &LabResult) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO lab_results ({RESULT_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)"),
        params![
            r.id.to_string(), r.order_id.to_string(), r.order_item_id.to_string(),
            r.patient_id.to_string(), r.component_test_id.to_string(),
            r.sample_id.map(|u| u.to_string()), r.display_name_snapshot,
            r.value_numeric, r.value_text, r.value_code, r.unit_snapshot,
            r.ref_low_snapshot, r.ref_high_snapshot, r.ref_text_snapshot, r.flag,
            r.flag_label, r.status, r.entered_by, r.verified_by,
            r.verified_at.map(|t| t.to_rfc3339()),
            r.supersedes_id.map(|u| u.to_string()), r.amendment_reason,
            r.created_at.to_rfc3339(), r.updated_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

/// Overwrite a still-preliminary result row (re-entry before verify).
pub fn update_result(conn: &Connection, r: &LabResult) -> Result<()> {
    conn.execute(
        "UPDATE lab_results SET sample_id = ?2, value_numeric = ?3, value_text = ?4, \
         value_code = ?5, unit_snapshot = ?6, ref_low_snapshot = ?7, \
         ref_high_snapshot = ?8, ref_text_snapshot = ?9, flag = ?10, flag_label = ?11, \
         entered_by = ?12, updated_at = ?13 WHERE id = ?1 AND status = 'PRELIMINARY'",
        params![
            r.id.to_string(),
            r.sample_id.map(|u| u.to_string()),
            r.value_numeric,
            r.value_text,
            r.value_code,
            r.unit_snapshot,
            r.ref_low_snapshot,
            r.ref_high_snapshot,
            r.ref_text_snapshot,
            r.flag,
            r.flag_label,
            r.entered_by,
            r.updated_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn get_result(conn: &Connection, id: Uuid) -> Result<Option<LabResult>> {
    Ok(conn
        .query_row(
            &format!("SELECT {RESULT_COLUMNS} FROM lab_results WHERE id = ?1"),
            params![id.to_string()],
            row_to_result,
        )
        .optional()?)
}

pub fn require_result(conn: &Connection, id: Uuid) -> Result<LabResult> {
    get_result(conn, id)?.ok_or_else(|| AppError::not_found("lab result not found"))
}

/// Live (non-superseded) result for one component of one order item.
pub fn live_result_for_component(
    conn: &Connection,
    order_item_id: Uuid,
    component_id: Uuid,
) -> Result<Option<LabResult>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {RESULT_COLUMNS} FROM lab_results \
                 WHERE order_item_id = ?1 AND component_test_id = ?2 AND status != 'AMENDED' \
                 ORDER BY created_at DESC LIMIT 1"
            ),
            params![order_item_id.to_string(), component_id.to_string()],
            row_to_result,
        )
        .optional()?)
}

pub fn list_results_for_order(conn: &Connection, order_id: Uuid) -> Result<Vec<LabResult>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {RESULT_COLUMNS} FROM lab_results \
         WHERE order_id = ?1 AND status != 'AMENDED' ORDER BY created_at, rowid"
    ))?;
    let rows = stmt.query_map(params![order_id.to_string()], row_to_result)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn list_patient_results(
    conn: &Connection,
    patient_id: Uuid,
    verified_only: bool,
) -> Result<Vec<LabResult>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {RESULT_COLUMNS} FROM lab_results \
         WHERE patient_id = ?1 AND status != 'AMENDED' AND (?2 = 0 OR status = 'VERIFIED') \
         ORDER BY created_at"
    ))?;
    let rows = stmt.query_map(
        params![patient_id.to_string(), if verified_only { 1 } else { 0 }],
        row_to_result,
    )?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn set_result_verified(conn: &Connection, id: Uuid, by: &str, at: &str) -> Result<()> {
    conn.execute(
        "UPDATE lab_results SET status = 'VERIFIED', verified_by = ?2, verified_at = ?3, \
         updated_at = ?3 WHERE id = ?1 AND status = 'PRELIMINARY'",
        params![id.to_string(), by, at],
    )?;
    Ok(())
}

pub fn set_result_status(conn: &Connection, id: Uuid, status: &str) -> Result<()> {
    conn.execute(
        "UPDATE lab_results SET status = ?2, updated_at = ?3 WHERE id = ?1",
        params![id.to_string(), status, crate::db::support::now_rfc()],
    )?;
    Ok(())
}
