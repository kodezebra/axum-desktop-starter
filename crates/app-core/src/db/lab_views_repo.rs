use crate::db::lab_repo::{
    get_test, list_order_items, list_panel_components, list_samples_for_order,
};
use crate::db::support::parse_time;
use crate::domain::laboratory::{LabOrder, LabOrderSummary, LabOrderView, LabTest};
use crate::error::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn parse_opt_uuid(text: Option<String>) -> Option<Uuid> {
    text.and_then(|s| Uuid::parse_str(&s).ok())
}

fn parse_time_opt(text: Option<String>) -> Option<DateTime<Utc>> {
    text.map(parse_time)
}

/// One completed line of an encounter, priced from its order
/// snapshot — the source for invoice laboratory charges. "Not yet
/// charged" means no invoice line references the order (not the
/// charged_at stamp), so orders stamped by an earlier verify that
/// never posted still backfill instead of vanishing.
pub struct LabCharge {
    pub description: String,
    pub unit_price: i64,
    pub reference_id: String,
}

pub fn charges_for_encounter(conn: &Connection, encounter_id: Uuid) -> Result<Vec<LabCharge>> {
    let mut stmt = conn.prepare_cached(
        "SELECT i.display_name_snapshot, i.local_code_snapshot, i.price_snapshot, \
                o.order_number, o.id \
         FROM lab_order_items i \
         JOIN lab_orders o ON o.id = i.order_id \
         WHERE o.encounter_id = ?1 AND o.status = 'COMPLETED' \
           AND NOT EXISTS (SELECT 1 FROM invoice_items ii WHERE ii.reference_id = o.id) \
         ORDER BY i.rowid",
    )?;
    let rows = stmt.query_map(params![encounter_id.to_string()], |row| {
        let name: String = row.get(0)?;
        let code: String = row.get(1)?;
        let order_number: String = row.get(3)?;
        Ok(LabCharge {
            description: format!("{name} ({code}) — {order_number}"),
            unit_price: row.get(2)?,
            reference_id: row.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Charges for one completed order (verify path decides the
/// charged_at stamp itself, so this intentionally ignores it).
pub fn charges_for_order(conn: &Connection, order_id: Uuid) -> Result<Vec<LabCharge>> {
    let mut stmt = conn.prepare_cached(
        "SELECT i.display_name_snapshot, i.local_code_snapshot, i.price_snapshot, \
                o.order_number, o.id \
         FROM lab_order_items i \
         JOIN lab_orders o ON o.id = i.order_id \
         WHERE o.id = ?1 AND o.status = 'COMPLETED' ORDER BY i.rowid",
    )?;
    let rows = stmt.query_map(params![order_id.to_string()], |row| {
        let name: String = row.get(0)?;
        let code: String = row.get(1)?;
        let order_number: String = row.get(3)?;
        Ok(LabCharge {
            description: format!("{name} ({code}) — {order_number}"),
            unit_price: row.get(2)?,
            reference_id: row.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// One lab-bench/chart view: order + patient/encounter labels +
/// items, samples, expanded components, and live results.
pub fn get_view(conn: &Connection, order_id: Uuid) -> Result<Option<LabOrderView>> {
    let row = conn
        .query_row(
            "SELECT o.id, o.order_number, o.patient_id, o.encounter_id, o.ordered_by, \
                    o.reason, o.priority, o.status, o.comment, o.critical_notified_to, \
                    o.critical_notified_at, o.verified_by, o.verified_at, o.charged_at, \
                    o.created_at, \
                    p.patient_number, \
                    (p.first_name || ' ' || coalesce(p.middle_name || ' ', '') || p.last_name), \
                    e.encounter_number, \
                    coalesce(s.full_name, u.username) \
             FROM lab_orders o \
             JOIN patients p ON p.id = o.patient_id \
             LEFT JOIN encounters e ON e.id = o.encounter_id \
             LEFT JOIN app_users u ON u.id = o.verified_by \
             LEFT JOIN staff s ON s.id = u.staff_id \
             WHERE o.id = ?1",
            params![order_id.to_string()],
            |row| {
                Ok((
                    LabOrder {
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
                    },
                    row.get::<_, String>(15)?,
                    row.get::<_, String>(16)?,
                    row.get::<_, Option<String>>(17)?,
                    row.get::<_, Option<String>>(18)?,
                ))
            },
        )
        .optional()?;
    match row {
        Some((order, patient_number, patient_name, encounter_number, verified_by_name)) => {
            let items = list_order_items(conn, order.id)?;
            let samples = list_samples_for_order(conn, order.id)?;
            let results = crate::db::lab_results_repo::list_results_for_order(conn, order.id)?;
            let mut tests: Vec<LabTest> = Vec::new();
            for item in &items {
                if let Some(test) = get_test(conn, item.test_id)? {
                    if test.is_panel {
                        for comp in list_panel_components(conn, test.id)? {
                            if !tests.iter().any(|t| t.id == comp.id) {
                                tests.push(comp);
                            }
                        }
                    } else if !tests.iter().any(|t| t.id == test.id) {
                        tests.push(test);
                    }
                }
            }
            Ok(Some(LabOrderView {
                order,
                verified_by_name,
                patient_number,
                patient_name,
                encounter_number,
                items,
                samples,
                tests,
                results,
            }))
        }
        None => Ok(None),
    }
}

/// Order views filtered by status and/or patient (newest first).
/// Status "PENDING" means the open worklist (ORDERED + IN_PROGRESS).
pub fn list_order_views(
    conn: &Connection,
    status: Option<&str>,
    patient_id: Option<Uuid>,
) -> Result<Vec<LabOrderView>> {
    let status = status.map(str::trim).filter(|s| !s.is_empty());
    let mut sql = String::from("SELECT id FROM lab_orders WHERE 1 = 1");
    let mut params_vec: Vec<String> = Vec::new();
    match status {
        Some("PENDING") => sql.push_str(" AND status IN ('ORDERED', 'IN_PROGRESS')"),
        Some(s) => {
            params_vec.push(s.to_string());
            sql.push_str(&format!(" AND status = ?{}", params_vec.len()));
        }
        None => {}
    }
    if let Some(pid) = patient_id {
        params_vec.push(pid.to_string());
        sql.push_str(&format!(" AND patient_id = ?{}", params_vec.len()));
    }
    sql.push_str(" ORDER BY created_at DESC LIMIT 200");
    let mut stmt = conn.prepare_cached(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = params_vec
        .iter()
        .map(|p| p as &dyn rusqlite::ToSql)
        .collect();
    let rows = stmt.query_map(rusqlite::params_from_iter(refs), |row| {
        Ok(parse_uuid(row.get::<_, String>(0)?))
    })?;
    let mut ids = Vec::new();
    for row in rows {
        ids.push(row?);
    }
    let mut out = Vec::new();
    for id in ids {
        if let Some(view) = get_view(conn, id)? {
            out.push(view);
        }
    }
    Ok(out)
}

/// Lite worklist rows in ONE join query (counts via subqueries) —
/// the list endpoint must not expand every order's items/samples/
/// results like `list_order_views` does via per-id `get_view`.
pub fn list_order_summaries(
    conn: &Connection,
    status: Option<&str>,
    patient_id: Option<Uuid>,
) -> Result<Vec<LabOrderSummary>> {
    let status = status.map(str::trim).filter(|s| !s.is_empty());
    let mut sql = String::from(
        "SELECT o.id, o.order_number, o.patient_id, o.encounter_id, o.ordered_by, \
                o.reason, o.priority, o.status, o.comment, o.critical_notified_to, \
                o.critical_notified_at, o.verified_by, o.verified_at, o.charged_at, \
                o.created_at, p.patient_number, \
                (p.first_name || ' ' || coalesce(p.middle_name || ' ', '') || p.last_name), \
                e.encounter_number, \
                (SELECT COUNT(*) FROM lab_order_items i WHERE i.order_id = o.id), \
                (SELECT COUNT(*) FROM lab_samples s WHERE s.order_id = o.id), \
                (SELECT COUNT(*) FROM lab_results r WHERE r.order_id = o.id), \
                inv.status, \
                CASE WHEN inv.id IS NOT NULL THEN inv.total - coalesce((SELECT SUM(pay.amount) FROM payments pay WHERE pay.invoice_id = inv.id AND pay.voided_at IS NULL), 0) ELSE NULL END, \
                inv.billing_account_id IS NOT NULL \
         FROM lab_orders o \
         JOIN patients p ON p.id = o.patient_id \
         LEFT JOIN encounters e ON e.id = o.encounter_id \
         LEFT JOIN invoices inv ON inv.encounter_id = o.encounter_id \
         WHERE 1 = 1",
    );
    let mut params_vec: Vec<String> = Vec::new();
    match status {
        Some("PENDING") => sql.push_str(" AND o.status IN ('ORDERED', 'IN_PROGRESS')"),
        Some(s) => {
            params_vec.push(s.to_string());
            sql.push_str(&format!(" AND o.status = ?{}", params_vec.len()));
        }
        None => {}
    }
    if let Some(pid) = patient_id {
        params_vec.push(pid.to_string());
        sql.push_str(&format!(" AND o.patient_id = ?{}", params_vec.len()));
    }
    sql.push_str(" ORDER BY o.created_at DESC LIMIT 200");
    let mut stmt = conn.prepare_cached(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = params_vec
        .iter()
        .map(|p| p as &dyn rusqlite::ToSql)
        .collect();
    let rows = stmt.query_map(rusqlite::params_from_iter(refs), |row| {
        Ok(LabOrderSummary {
            order: LabOrder {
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
            },
            patient_number: row.get(15)?,
            patient_name: row.get(16)?,
            encounter_number: row.get(17)?,
            item_count: row.get(18)?,
            sample_count: row.get(19)?,
            result_count: row.get(20)?,
            invoice_status: row.get(21)?,
            invoice_balance: row.get(22)?,
            has_billing_account: row.get::<_, Option<i64>>(23)?.unwrap_or(0) != 0,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Pending worklist: ordered/in-progress orders, oldest first.
pub fn list_pending_views(conn: &Connection) -> Result<Vec<LabOrderView>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM lab_orders WHERE status IN ('ORDERED', 'IN_PROGRESS') \
         ORDER BY created_at",
    )?;
    let rows = stmt.query_map([], |row| Ok(parse_uuid(row.get::<_, String>(0)?)))?;
    let mut ids = Vec::new();
    for row in rows {
        ids.push(row?);
    }
    let mut out = Vec::new();
    for id in ids {
        if let Some(view) = get_view(conn, id)? {
            out.push(view);
        }
    }
    Ok(out)
}
