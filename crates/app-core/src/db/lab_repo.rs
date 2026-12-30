use crate::db::support::{like_pattern, parse_time};
use crate::domain::laboratory::*;
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const TEST_COLUMNS: &str = "id, local_code, display_name, synonyms, category, specimen_type, \
    tube_type, loinc_code, value_type, unit, ref_low, ref_high, ref_text, critical_low, \
    critical_high, allowed_values, normal_values, plain_explanation, price_ugx, is_panel, \
    is_active, is_seeded, created_at, quick_comments";
const ORDER_COLUMNS: &str = "id, order_number, patient_id, encounter_id, ordered_by, reason, \
    priority, status, comment, critical_notified_to, critical_notified_at, verified_by, \
    verified_at, charged_at, created_at";
const ITEM_COLUMNS: &str = "id, order_id, test_id, display_name_snapshot, local_code_snapshot, \
    category_snapshot, specimen_type_snapshot, tube_type_snapshot, price_snapshot, sort_order";
const SAMPLE_COLUMNS: &str = "id, accession_number, order_id, specimen_type, tube_type, \
    collected_at, received_at, condition, status, received_by, created_at";
fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn parse_opt_uuid(text: Option<String>) -> Option<Uuid> {
    text.and_then(|s| Uuid::parse_str(&s).ok())
}

fn parse_time_opt(text: Option<String>) -> Option<chrono::DateTime<chrono::Utc>> {
    text.map(parse_time)
}

fn parse_values(text: Option<String>) -> Vec<String> {
    text.and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
        .unwrap_or_default()
}

fn row_to_test(row: &rusqlite::Row<'_>) -> rusqlite::Result<LabTest> {
    Ok(LabTest {
        id: parse_uuid(row.get(0)?),
        local_code: row.get(1)?,
        display_name: row.get(2)?,
        synonyms: row.get(3)?,
        category: row.get(4)?,
        specimen_type: row.get(5)?,
        tube_type: row.get(6)?,
        loinc_code: row.get(7)?,
        value_type: row.get(8)?,
        unit: row.get(9)?,
        ref_low: row.get(10)?,
        ref_high: row.get(11)?,
        ref_text: row.get(12)?,
        critical_low: row.get(13)?,
        critical_high: row.get(14)?,
        allowed_values: parse_values(row.get(15)?),
        normal_values: parse_values(row.get(16)?),
        plain_explanation: row.get(17)?,
        price_ugx: row.get(18)?,
        is_panel: row.get::<_, i64>(19)? != 0,
        is_component_only: false,
        is_active: row.get::<_, i64>(20)? != 0,
        is_seeded: row.get::<_, i64>(21)? != 0,
        created_at: parse_time(row.get(22)?),
        quick_comments: parse_values(row.get(23)?),
    })
}

pub fn insert_test(conn: &Connection, test: &LabTest) -> Result<()> {
    let allowed = serde_json::to_string(&test.allowed_values).unwrap_or_else(|_| "[]".into());
    let normal = serde_json::to_string(&test.normal_values).unwrap_or_else(|_| "[]".into());
    let quick = serde_json::to_string(&test.quick_comments).unwrap_or_else(|_| "[]".into());
    match conn.execute(
        &format!("INSERT INTO lab_tests ({TEST_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)"),
        params![
            test.id.to_string(), test.local_code, test.display_name, test.synonyms,
            test.category, test.specimen_type, test.tube_type, test.loinc_code,
            test.value_type, test.unit, test.ref_low, test.ref_high, test.ref_text,
            test.critical_low, test.critical_high, allowed, normal,
            test.plain_explanation, test.price_ugx,
            if test.is_panel { 1 } else { 0 },
            if test.is_active { 1 } else { 0 },
            if test.is_seeded { 1 } else { 0 },
            test.created_at.to_rfc3339(), quick
        ],
    ) {
        Ok(_) => Ok(()),
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE =>
        {
            Err(AppError::validation("a test with this code already exists"))
        }
        Err(e) => Err(e.into()),
    }
}

/// Update mutable catalogue fields; identity columns (local code,
/// seeded flag, created_at) are preserved by the caller/service.
pub fn update_test(conn: &Connection, test: &LabTest) -> Result<()> {
    let allowed = serde_json::to_string(&test.allowed_values).unwrap_or_else(|_| "[]".into());
    let normal = serde_json::to_string(&test.normal_values).unwrap_or_else(|_| "[]".into());
    let quick = serde_json::to_string(&test.quick_comments).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "UPDATE lab_tests SET display_name = ?2, synonyms = ?3, category = ?4, \
         specimen_type = ?5, tube_type = ?6, loinc_code = ?7, value_type = ?8, unit = ?9, \
         ref_low = ?10, ref_high = ?11, ref_text = ?12, critical_low = ?13, \
         critical_high = ?14, allowed_values = ?15, normal_values = ?16, \
         plain_explanation = ?17, price_ugx = ?18, is_panel = ?19, is_active = ?20, \
         quick_comments = ?21 \
         WHERE id = ?1",
        params![
            test.id.to_string(),
            test.display_name,
            test.synonyms,
            test.category,
            test.specimen_type,
            test.tube_type,
            test.loinc_code,
            test.value_type,
            test.unit,
            test.ref_low,
            test.ref_high,
            test.ref_text,
            test.critical_low,
            test.critical_high,
            allowed,
            normal,
            test.plain_explanation,
            test.price_ugx,
            if test.is_panel { 1 } else { 0 },
            if test.is_active { 1 } else { 0 },
            quick
        ],
    )?;
    Ok(())
}

/// Change only the catalogue price; existing order snapshots are
/// untouched (new orders pick the new price up, panels priced 0
/// keep summing their components at order time).
pub fn set_test_price(conn: &Connection, id: Uuid, price_ugx: i64) -> Result<()> {
    conn.execute(
        "UPDATE lab_tests SET price_ugx = ?2 WHERE id = ?1",
        params![id.to_string(), price_ugx],
    )?;
    Ok(())
}

/// Soft-remove/restore a catalogue test (hide, never delete): the
/// row, its panel items, and every order/result snapshot stay intact
/// for audit; inactive tests vanish from lists/pickers and cannot be
/// ordered until restored.
pub fn set_test_active(conn: &Connection, id: Uuid, active: bool) -> Result<()> {
    conn.execute(
        "UPDATE lab_tests SET is_active = ?2 WHERE id = ?1",
        params![id.to_string(), if active { 1 } else { 0 }],
    )?;
    Ok(())
}

pub fn delete_panel_items(conn: &Connection, panel_test_id: Uuid) -> Result<()> {
    conn.execute(
        "DELETE FROM lab_panel_items WHERE panel_test_id = ?1",
        params![panel_test_id.to_string()],
    )?;
    Ok(())
}

/// Local working-copy row linked to a standard reference id.
pub fn get_by_standard_ref(
    conn: &Connection,
    standard_ref_id: &str,
) -> Result<Option<LabTest>> {
    Ok(conn
        .query_row(
            &format!("SELECT {TEST_COLUMNS} FROM lab_tests WHERE standard_ref_id = ?1"),
            params![standard_ref_id],
            row_to_test,
        )
        .optional()?)
}

pub fn get_test(conn: &Connection, id: Uuid) -> Result<Option<LabTest>> {
    Ok(conn
        .query_row(
            &format!("SELECT {TEST_COLUMNS} FROM lab_tests WHERE id = ?1"),
            params![id.to_string()],
            row_to_test,
        )
        .optional()?)
}

pub fn require_test(conn: &Connection, id: Uuid) -> Result<LabTest> {
    get_test(conn, id)?.ok_or_else(|| AppError::not_found("lab test not found"))
}

pub fn get_test_by_code(conn: &Connection, code: &str) -> Result<Option<LabTest>> {
    Ok(conn
        .query_row(
            &format!("SELECT {TEST_COLUMNS} FROM lab_tests WHERE local_code = ?1"),
            params![code],
            row_to_test,
        )
        .optional()?)
}

pub fn list_tests(
    conn: &Connection,
    active_only: bool,
    category: Option<&str>,
    query: Option<&str>,
    limit: Option<usize>,
    priced_only: bool,
) -> Result<Vec<LabTest>> {
    let mut sql = format!("SELECT {TEST_COLUMNS} FROM lab_tests WHERE (CAST(?1 AS INTEGER) = 0 OR is_active = 1) AND (CAST(?2 AS INTEGER) = 0 OR price_ugx > 0)");
    let mut params_vec: Vec<String> = vec![
        if active_only { "1" } else { "0" }.to_string(),
        if priced_only { "1" } else { "0" }.to_string(),
    ];
    if let Some(cat) = category.map(str::trim).filter(|s| !s.is_empty()) {
        params_vec.push(cat.to_string());
        sql.push_str(&format!(" AND category = ?{}", params_vec.len()));
    }
    if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        let pat = like_pattern(q);
        sql.push_str(&format!(
            " AND (display_name LIKE ?{0} ESCAPE '\\' OR synonyms LIKE ?{0} ESCAPE '\\' \
             OR local_code LIKE ?{0} ESCAPE '\\' OR category LIKE ?{0} ESCAPE '\\')",
            params_vec.len() + 1
        ));
        params_vec.push(pat);
    }
    sql.push_str(&format!(
        " ORDER BY category, display_name LIMIT {}",
        limit.unwrap_or(500).clamp(1, 500)
    ));
    let mut stmt = conn.prepare_cached(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = params_vec
        .iter()
        .map(|p| p as &dyn rusqlite::ToSql)
        .collect();
    let rows = stmt.query_map(rusqlite::params_from_iter(refs), row_to_test)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    if !out.is_empty() {
        let mut comp_stmt =
            conn.prepare_cached("SELECT DISTINCT component_test_id FROM lab_panel_items")?;
        let comp_ids: std::collections::HashSet<Uuid> = comp_stmt
            .query_map([], |r| Ok(parse_uuid(r.get(0)?)))?
            .collect::<std::result::Result<_, _>>()?;
        for t in &mut out {
            t.is_component_only = !t.is_panel && t.price_ugx == 0 && comp_ids.contains(&t.id);
        }
    }
    Ok(out)
}

pub fn insert_panel_items(
    conn: &Connection,
    panel_test_id: Uuid,
    components: &[LabTest],
) -> Result<()> {
    for (i, comp) in components.iter().enumerate() {
        conn.execute(
            "INSERT OR IGNORE INTO lab_panel_items (panel_test_id, component_test_id, sort_order) \
             VALUES (?1, ?2, ?3)",
            params![panel_test_id.to_string(), comp.id.to_string(), i as i64],
        )?;
    }
    Ok(())
}

pub fn list_panel_components(conn: &Connection, panel_test_id: Uuid) -> Result<Vec<LabTest>> {
    // Qualify the column list so the join cannot make names ambiguous.
    let cols: Vec<String> = TEST_COLUMNS.split(", ").map(|c| format!("t.{c}")).collect();
    let sql = format!(
        "SELECT {} FROM lab_tests t \
         JOIN lab_panel_items pi ON pi.component_test_id = t.id \
         WHERE pi.panel_test_id = ?1 ORDER BY pi.sort_order",
        cols.join(", ")
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params![panel_test_id.to_string()], row_to_test)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn get_test_detail(conn: &Connection, id: Uuid) -> Result<Option<LabTestDetail>> {
    let Some(test) = get_test(conn, id)? else {
        return Ok(None);
    };
    let components = if test.is_panel {
        list_panel_components(conn, id)?
    } else {
        Vec::new()
    };
    Ok(Some(LabTestDetail { test, components }))
}

fn row_to_order(row: &rusqlite::Row<'_>) -> rusqlite::Result<LabOrder> {
    Ok(LabOrder {
        id: parse_uuid(row.get(0)?),
        order_number: row.get(1)?,
        patient_id: parse_uuid(row.get(2)?),
        encounter_id: parse_opt_uuid(row.get(3)?),
        ordered_by: row.get(4)?,
        reason: row.get(5)?,
        priority: row.get(6)?,
        status: row.get(7)?,
        comment: row.get(8)?,
        critical_notified_to: row.get(9)?,
        critical_notified_at: parse_time_opt(row.get(10)?),
        verified_by: row.get(11)?,
        verified_at: parse_time_opt(row.get(12)?),
        charged_at: parse_time_opt(row.get(13)?),
        created_at: parse_time(row.get(14)?),
    })
}

pub fn insert_order(conn: &Connection, order: &LabOrder) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO lab_orders ({ORDER_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"),
        params![
            order.id.to_string(), order.order_number, order.patient_id.to_string(),
            order.encounter_id.map(|u| u.to_string()), order.ordered_by, order.reason,
            order.priority, order.status, order.comment, order.critical_notified_to,
            order.critical_notified_at.map(|t| t.to_rfc3339()), order.verified_by,
            order.verified_at.map(|t| t.to_rfc3339()),
            order.charged_at.map(|t| t.to_rfc3339()), order.created_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn get_order(conn: &Connection, id: Uuid) -> Result<Option<LabOrder>> {
    Ok(conn
        .query_row(
            &format!("SELECT {ORDER_COLUMNS} FROM lab_orders WHERE id = ?1"),
            params![id.to_string()],
            row_to_order,
        )
        .optional()?)
}

pub fn require_order(conn: &Connection, id: Uuid) -> Result<LabOrder> {
    get_order(conn, id)?.ok_or_else(|| AppError::not_found("lab order not found"))
}

pub fn list_orders_for_patient(conn: &Connection, patient_id: Uuid) -> Result<Vec<LabOrder>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {ORDER_COLUMNS} FROM lab_orders WHERE patient_id = ?1 ORDER BY created_at"
    ))?;
    let rows = stmt.query_map(params![patient_id.to_string()], row_to_order)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn list_orders_for_encounter(conn: &Connection, encounter_id: Uuid) -> Result<Vec<LabOrder>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {ORDER_COLUMNS} FROM lab_orders WHERE encounter_id = ?1 ORDER BY created_at"
    ))?;
    let rows = stmt.query_map(params![encounter_id.to_string()], row_to_order)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Clear the charged stamp when a pending order-time lab charge is
/// cancelled at the cashier desk, so a later completion can still
/// post its charge (see `BillingService::cancel_pending_lab_charge`).
pub fn clear_order_charged(conn: &Connection, id: Uuid) -> Result<()> {
    conn.execute(
        "UPDATE lab_orders SET charged_at = NULL WHERE id = ?1",
        params![id.to_string()],
    )?;
    Ok(())
}

pub fn set_order_status(conn: &Connection, id: Uuid, status: &str) -> Result<()> {
    conn.execute(
        "UPDATE lab_orders SET status = ?2 WHERE id = ?1",
        params![id.to_string(), status],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn set_order_verified(
    conn: &Connection,
    id: Uuid,
    status: &str,
    by: &str,
    at: &str,
    comment: &Option<String>,
    critical_notified_to: &Option<String>,
    critical_notified_at: &Option<String>,
    charged_at: &Option<String>,
) -> Result<()> {
    conn.execute(
        "UPDATE lab_orders SET status = ?2, verified_by = ?3, verified_at = ?4, \
         comment = ?5, critical_notified_to = coalesce(?6, critical_notified_to), \
         critical_notified_at = coalesce(?7, critical_notified_at), \
         charged_at = coalesce(?8, charged_at) WHERE id = ?1",
        params![
            id.to_string(),
            status,
            by,
            at,
            comment,
            critical_notified_to,
            critical_notified_at,
            charged_at
        ],
    )?;
    Ok(())
}

fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<LabOrderItem> {
    Ok(LabOrderItem {
        id: parse_uuid(row.get(0)?),
        order_id: parse_uuid(row.get(1)?),
        test_id: parse_uuid(row.get(2)?),
        display_name_snapshot: row.get(3)?,
        local_code_snapshot: row.get(4)?,
        category_snapshot: row.get(5)?,
        specimen_type_snapshot: row.get(6)?,
        tube_type_snapshot: row.get(7)?,
        price_snapshot: row.get(8)?,
        sort_order: row.get(9)?,
    })
}

pub fn insert_order_item(conn: &Connection, item: &LabOrderItem) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO lab_order_items ({ITEM_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"),
        params![
            item.id.to_string(), item.order_id.to_string(), item.test_id.to_string(),
            item.display_name_snapshot, item.local_code_snapshot, item.category_snapshot,
            item.specimen_type_snapshot, item.tube_type_snapshot, item.price_snapshot,
            item.sort_order
        ],
    )?;
    Ok(())
}

pub fn list_order_items(conn: &Connection, order_id: Uuid) -> Result<Vec<LabOrderItem>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {ITEM_COLUMNS} FROM lab_order_items WHERE order_id = ?1 ORDER BY sort_order, rowid"
    ))?;
    let rows = stmt.query_map(params![order_id.to_string()], row_to_item)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn row_to_sample(row: &rusqlite::Row<'_>) -> rusqlite::Result<LabSample> {
    Ok(LabSample {
        id: parse_uuid(row.get(0)?),
        accession_number: row.get(1)?,
        order_id: parse_uuid(row.get(2)?),
        specimen_type: row.get(3)?,
        tube_type: row.get(4)?,
        collected_at: parse_time_opt(row.get(5)?),
        received_at: parse_time_opt(row.get(6)?),
        condition: row.get(7)?,
        status: row.get(8)?,
        received_by: row.get(9)?,
        created_at: parse_time(row.get(10)?),
    })
}

pub fn insert_sample(conn: &Connection, sample: &LabSample) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO lab_samples ({SAMPLE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"),
        params![
            sample.id.to_string(), sample.accession_number, sample.order_id.to_string(),
            sample.specimen_type, sample.tube_type,
            sample.collected_at.map(|t| t.to_rfc3339()),
            sample.received_at.map(|t| t.to_rfc3339()),
            sample.condition, sample.status, sample.received_by,
            sample.created_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn get_sample(conn: &Connection, id: Uuid) -> Result<Option<LabSample>> {
    Ok(conn
        .query_row(
            &format!("SELECT {SAMPLE_COLUMNS} FROM lab_samples WHERE id = ?1"),
            params![id.to_string()],
            row_to_sample,
        )
        .optional()?)
}

pub fn list_samples_for_order(conn: &Connection, order_id: Uuid) -> Result<Vec<LabSample>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {SAMPLE_COLUMNS} FROM lab_samples WHERE order_id = ?1 ORDER BY created_at"
    ))?;
    let rows = stmt.query_map(params![order_id.to_string()], row_to_sample)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
