use crate::db::support::{parse_time, today_local};
use crate::domain::clinical::{Appointment, AppointmentView, QueueEntry, QueueEntryView};
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const APPT_COLUMNS: &str =
    "id, patient_id, appointment_date, appointment_time, reason, status, created_by, created_at";
const QUEUE_COLUMNS: &str = "id, patient_id, encounter_id, queue_date, department, priority, \
    status, created_at, called_at, completed_at";

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn row_to_appointment(row: &rusqlite::Row<'_>) -> rusqlite::Result<Appointment> {
    Ok(Appointment {
        id: parse_uuid(row.get(0)?),
        patient_id: parse_uuid(row.get(1)?),
        appointment_date: row.get(2)?,
        appointment_time: row.get(3)?,
        reason: row.get(4)?,
        status: row.get(5)?,
        created_by: row.get(6)?,
        created_at: parse_time(row.get(7)?),
    })
}

fn row_to_queue(row: &rusqlite::Row<'_>) -> rusqlite::Result<QueueEntry> {
    Ok(QueueEntry {
        id: parse_uuid(row.get(0)?),
        patient_id: parse_uuid(row.get(1)?),
        encounter_id: row
            .get::<_, Option<String>>(2)?
            .and_then(|s| Uuid::parse_str(&s).ok()),
        queue_date: row.get(3)?,
        department: row.get(4)?,
        priority: row.get(5)?,
        status: row.get(6)?,
        created_at: parse_time(row.get(7)?),
        called_at: row.get::<_, Option<String>>(8)?.map(parse_time),
        completed_at: row.get::<_, Option<String>>(9)?.map(parse_time),
    })
}

pub fn insert_appointment(conn: &Connection, appt: &Appointment) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO appointments ({APPT_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
        ),
        params![
            appt.id.to_string(),
            appt.patient_id.to_string(),
            appt.appointment_date,
            appt.appointment_time,
            appt.reason,
            appt.status,
            appt.created_by,
            appt.created_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn get_appointment(conn: &Connection, id: Uuid) -> Result<Option<Appointment>> {
    Ok(conn
        .query_row(
            &format!("SELECT {APPT_COLUMNS} FROM appointments WHERE id = ?1"),
            params![id.to_string()],
            row_to_appointment,
        )
        .optional()?)
}

pub fn require_appointment(conn: &Connection, id: Uuid) -> Result<Appointment> {
    get_appointment(conn, id)?.ok_or_else(|| AppError::not_found("appointment not found"))
}

pub fn list_appointments(
    conn: &Connection,
    date: Option<&str>,
    patient_id: Option<Uuid>,
) -> Result<Vec<AppointmentView>> {
    let mut sql = String::from(
        "SELECT a.id, a.patient_id, a.appointment_date, a.appointment_time, a.reason, \
         a.status, a.created_by, a.created_at, p.patient_number, \
         (p.first_name || ' ' || coalesce(p.middle_name || ' ', '') || p.last_name) \
         FROM appointments a JOIN patients p ON p.id = a.patient_id WHERE 1 = 1",
    );
    let mut clauses: Vec<String> = Vec::new();
    if date.is_some() {
        sql.push_str(" AND a.appointment_date = ?");
        clauses.push("date".into());
    }
    if patient_id.is_some() {
        sql.push_str(" AND a.patient_id = ?");
        clauses.push("patient".into());
    }
    // Default listing (no explicit date/patient): today onwards only,
    // so past-due booked appointments do not linger forever.
    if date.is_none() && patient_id.is_none() {
        sql.push_str(" AND a.appointment_date >= ?");
        clauses.push("from".into());
    }
    sql.push_str(" ORDER BY a.appointment_date, a.appointment_time, a.created_at");
    let mut stmt = conn.prepare_cached(&sql)?;
    let mut params_vec: Vec<rusqlite::types::Value> = Vec::new();
    for clause in &clauses {
        if clause == "date" {
            params_vec.push(date.unwrap_or("").to_string().into());
        } else if clause == "from" {
            params_vec.push(today_local().into());
        } else {
            params_vec.push(patient_id.unwrap_or_default().to_string().into());
        }
    }
    let rows = stmt.query_map(rusqlite::params_from_iter(params_vec), |row| {
        Ok(AppointmentView {
            appointment: row_to_appointment(row)?,
            patient_number: row.get(8)?,
            patient_name: row.get(9)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn set_appointment_status(conn: &Connection, id: Uuid, status: &str) -> Result<()> {
    conn.execute(
        "UPDATE appointments SET status = ?2 WHERE id = ?1",
        params![id.to_string(), status],
    )?;
    Ok(())
}

pub fn insert_queue(
    conn: &Connection,
    entry: &QueueEntry,
    appointment_id: Option<Uuid>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO queue_entries (id, patient_id, appointment_id, encounter_id, queue_date, \
             department, priority, status, created_at, called_at, completed_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            entry.id.to_string(),
            entry.patient_id.to_string(),
            appointment_id.map(|u| u.to_string()),
            entry.encounter_id.map(|u| u.to_string()),
            entry.queue_date,
            entry.department,
            entry.priority,
            entry.status,
            entry.created_at.to_rfc3339(),
            entry.called_at.map(|t| t.to_rfc3339()),
            entry.completed_at.map(|t| t.to_rfc3339()),
        ],
    )?;
    Ok(())
}

pub fn get_queue(conn: &Connection, id: Uuid) -> Result<Option<QueueEntry>> {
    Ok(conn
        .query_row(
            &format!("SELECT {QUEUE_COLUMNS} FROM queue_entries WHERE id = ?1"),
            params![id.to_string()],
            row_to_queue,
        )
        .optional()?)
}

/// The patient's active queue entry for a date (WAITING/TRIAGED/
/// CALLED/IN_PROGRESS), if any — the duplicate guard for add-to-queue.
pub fn find_active_for_patient_date(
    conn: &Connection,
    patient_id: Uuid,
    date: &str,
) -> Result<Option<QueueEntry>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {QUEUE_COLUMNS} FROM queue_entries
                 WHERE patient_id = ?1 AND queue_date = ?2
                   AND status IN ('WAITING', 'TRIAGED', 'CALLED', 'IN_PROGRESS')
                 ORDER BY created_at LIMIT 1"
            ),
            params![patient_id.to_string(), date],
            row_to_queue,
        )
        .optional()?)
}

pub fn require_queue(conn: &Connection, id: Uuid) -> Result<QueueEntry> {
    get_queue(conn, id)?.ok_or_else(|| AppError::not_found("queue entry not found"))
}

/// Queue for one day with patient identity and the latest triage
/// reading per visit. Ordered by stage, then acuity
/// (EMERGENCY first), then arrival — the waiting-room rule triage
/// stations work to.
pub fn list_queue_day(conn: &Connection, date: &str) -> Result<Vec<QueueEntryView>> {
    let mut stmt = conn.prepare_cached(
        "SELECT q.id, q.patient_id, q.encounter_id, q.queue_date, q.department, q.priority,
                q.status, q.created_at, q.called_at, q.completed_at,
                p.patient_number,
                (p.first_name || ' ' || coalesce(p.middle_name || ' ', '') || p.last_name),
                tv.temperature, tv.blood_pressure_systolic, tv.blood_pressure_diastolic,
                tv.pulse, tv.spo2, tv.recorded_at,
                (SELECT tv2.chief_complaint FROM triage_vitals tv2
                 WHERE tv2.queue_id = q.id AND tv2.chief_complaint IS NOT NULL
                   AND trim(tv2.chief_complaint) <> ''
                 ORDER BY tv2.recorded_at DESC LIMIT 1),
                 p.allergies,
                 (SELECT COUNT(*) FROM lab_orders lo WHERE lo.encounter_id = q.encounter_id AND lo.status IN ('ORDERED', 'IN_PROGRESS')),
                 (SELECT COUNT(*) FROM lab_orders lo WHERE lo.encounter_id = q.encounter_id AND lo.status = 'COMPLETED'),
                 inv.id,
                 inv.status,
                 CASE WHEN inv.id IS NOT NULL THEN inv.total - coalesce((SELECT SUM(pay.amount) FROM payments pay WHERE pay.invoice_id = inv.id AND pay.voided_at IS NULL), 0) ELSE NULL END,
                 inv.billing_account_id IS NOT NULL
         FROM queue_entries q JOIN patients p ON p.id = q.patient_id
         LEFT JOIN triage_vitals tv ON tv.id = (
             SELECT tv3.id FROM triage_vitals tv3 WHERE tv3.queue_id = q.id
             ORDER BY tv3.recorded_at DESC LIMIT 1)
         LEFT JOIN invoices inv ON inv.encounter_id = q.encounter_id
         WHERE q.queue_date = ?1
           AND q.status IN ('WAITING', 'TRIAGED', 'CALLED', 'IN_PROGRESS')
         ORDER BY CASE q.status WHEN 'WAITING' THEN 0 WHEN 'TRIAGED' THEN 1
                                 WHEN 'CALLED' THEN 2 WHEN 'IN_PROGRESS' THEN 3 ELSE 4 END,
                  CASE q.priority WHEN 'EMERGENCY' THEN 0 WHEN 'URGENT' THEN 1
                                  WHEN 'HIGH' THEN 2 ELSE 3 END,
                  q.created_at",
    )?;
    let rows = stmt.query_map(params![date], |row| {
        let mut parts: Vec<String> = Vec::new();
        if let Some(t) = row.get::<_, Option<f64>>(12)? {
            parts.push(format!("Temp {t}°"));
        }
        if let Some(s) = row.get::<_, Option<i64>>(13)? {
            let d = row
                .get::<_, Option<i64>>(14)?
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".to_string());
            parts.push(format!("BP {s}/{d}"));
        }
        if let Some(p) = row.get::<_, Option<i64>>(15)? {
            parts.push(format!("Pulse {p}"));
        }
        if let Some(s) = row.get::<_, Option<i64>>(16)? {
            parts.push(format!("SpO2 {s}%"));
        }
        Ok(QueueEntryView {
            entry: row_to_queue(row)?,
            patient_number: row.get(10)?,
            patient_name: row.get(11)?,
            allergies: row.get(19)?,
            vitals_summary: if parts.is_empty() {
                None
            } else {
                Some(parts.join(" · "))
            },
            vitals_recorded_at: row.get::<_, Option<String>>(17)?.map(parse_time),
            chief_complaint: row.get(18)?,
            pending_lab_count: row.get::<_, Option<i64>>(20)?.unwrap_or(0),
            completed_lab_count: row.get::<_, Option<i64>>(21)?.unwrap_or(0),
            invoice_id: row.get::<_, Option<String>>(22)?.map(parse_uuid),
            invoice_status: row.get(23)?,
            invoice_balance: row.get(24)?,
            has_billing_account: row.get::<_, Option<i64>>(25)?.unwrap_or(0) != 0,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// End-of-day sweep: entries never started on their day become
/// NO_SHOW instead of sitting WAITING forever (invisible to the
/// next day's list, but still "active" in the data). Returns rows
/// swept. Same-day waiting patients are untouched — delayed is
/// still present, just flagged over target in the UI.
pub fn sweep_stale_queue(conn: &Connection, today: &str) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE queue_entries SET status = 'NO_SHOW' \
         WHERE queue_date < ?1 AND status IN ('WAITING', 'TRIAGED', 'CALLED')",
        params![today],
    )?)
}

/// Same sweep for appointments: past-due BOOKED appointments are
/// marked NO_SHOW so histories read correctly and stale bookings
/// never need manual cleanup.
pub fn sweep_stale_appointments(conn: &Connection, today: &str) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE appointments SET status = 'NO_SHOW' \
         WHERE appointment_date < ?1 AND status = 'BOOKED'",
        params![today],
    )?)
}

pub fn find_queue_by_encounter(
    conn: &Connection,
    encounter_id: Uuid,
) -> Result<Option<QueueEntry>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {QUEUE_COLUMNS} FROM queue_entries WHERE encounter_id = ?1 \
                 ORDER BY created_at DESC LIMIT 1"
            ),
            params![encounter_id.to_string()],
            row_to_queue,
        )
        .optional()?)
}

pub fn update_queue_entry(
    conn: &Connection,
    id: Uuid,
    priority: &str,
    department: Option<&str>,
) -> Result<()> {
    conn.execute(
        "UPDATE queue_entries SET priority = ?2, department = ?3 WHERE id = ?1",
        params![id.to_string(), priority, department],
    )?;
    Ok(())
}

pub fn set_queue_status(
    conn: &Connection,
    id: Uuid,
    status: &str,
    called_at: Option<String>,
    completed_at: Option<String>,
    encounter_id: Option<Uuid>,
) -> Result<()> {
    conn.execute(
        "UPDATE queue_entries SET status = ?2,
            called_at = coalesce(?3, called_at),
            completed_at = ?4,
            encounter_id = coalesce(?5, encounter_id)
         WHERE id = ?1",
        params![
            id.to_string(),
            status,
            called_at,
            completed_at,
            encounter_id.map(|u| u.to_string())
        ],
    )?;
    Ok(())
}
