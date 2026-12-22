use crate::db::support::parse_time;
use crate::domain::pharmacy::{DispensingRecord, Prescription, PrescriptionItem, PrescriptionView};
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const RX_COLUMNS: &str =
    "id, prescription_number, encounter_id, patient_id, prescribed_by, status, created_at";
const ITEM_COLUMNS: &str = "id, prescription_id, medicine_id, dose, route, frequency, \
    duration, quantity, instructions";

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn row_to_rx(row: &rusqlite::Row<'_>) -> rusqlite::Result<Prescription> {
    Ok(Prescription {
        id: parse_uuid(row.get(0)?),
        prescription_number: row.get(1)?,
        encounter_id: parse_uuid(row.get(2)?),
        patient_id: parse_uuid(row.get(3)?),
        prescribed_by: row.get(4)?,
        status: row.get(5)?,
        created_at: parse_time(row.get(6)?),
    })
}

fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<PrescriptionItem> {
    Ok(PrescriptionItem {
        id: parse_uuid(row.get(0)?),
        prescription_id: parse_uuid(row.get(1)?),
        medicine_id: parse_uuid(row.get(2)?),
        dose: row.get(3)?,
        route: row.get(4)?,
        frequency: row.get(5)?,
        duration: row.get(6)?,
        quantity: row.get(7)?,
        instructions: row.get(8)?,
        quantity_dispensed: 0,
    })
}

pub fn insert_prescription(conn: &Connection, rx: &Prescription) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO prescriptions ({RX_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"),
        params![
            rx.id.to_string(),
            rx.prescription_number,
            rx.encounter_id.to_string(),
            rx.patient_id.to_string(),
            rx.prescribed_by,
            rx.status,
            rx.created_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn insert_item(conn: &Connection, item: &PrescriptionItem) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO prescription_items ({ITEM_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
        params![
            item.id.to_string(),
            item.prescription_id.to_string(),
            item.medicine_id.to_string(),
            item.dose,
            item.route,
            item.frequency,
            item.duration,
            item.quantity,
            item.instructions
        ],
    )?;
    Ok(())
}

pub fn get_prescription(conn: &Connection, id: Uuid) -> Result<Option<Prescription>> {
    Ok(conn
        .query_row(
            &format!("SELECT {RX_COLUMNS} FROM prescriptions WHERE id = ?1"),
            params![id.to_string()],
            row_to_rx,
        )
        .optional()?)
}

pub fn require_prescription(conn: &Connection, id: Uuid) -> Result<Prescription> {
    get_prescription(conn, id)?.ok_or_else(|| AppError::not_found("prescription not found"))
}

pub fn get_item(conn: &Connection, id: Uuid) -> Result<Option<PrescriptionItem>> {
    Ok(conn
        .query_row(
            &format!("SELECT {ITEM_COLUMNS} FROM prescription_items WHERE id = ?1"),
            params![id.to_string()],
            row_to_item,
        )
        .optional()?)
}

pub fn list_items(conn: &Connection, prescription_id: Uuid) -> Result<Vec<PrescriptionItem>> {
    let mut stmt = conn.prepare_cached(
        "SELECT i.id, i.prescription_id, i.medicine_id, i.dose, i.route, i.frequency, \
             i.duration, i.quantity, i.instructions
             FROM prescription_items i WHERE i.prescription_id = ?1 ORDER BY i.rowid",
    )?;
    let rows = stmt.query_map(params![prescription_id.to_string()], |row| {
        let item = row_to_item(row)?;
        Ok(item)
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    // Fill dispensed quantities.
    for item in &mut out {
        item.quantity_dispensed = dispensed_qty(conn, item.id)?;
    }
    Ok(out)
}

pub fn dispensed_qty(conn: &Connection, item_id: Uuid) -> Result<i64> {
    let total: i64 = conn.query_row(
        "SELECT coalesce(SUM(quantity_dispensed), 0) FROM dispensing_items \
         WHERE prescription_item_id = ?1",
        params![item_id.to_string()],
        |row| row.get(0),
    )?;
    Ok(total)
}

pub fn list_for_encounter(conn: &Connection, encounter_id: Uuid) -> Result<Vec<Prescription>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {RX_COLUMNS} FROM prescriptions WHERE encounter_id = ?1 ORDER BY created_at"
    ))?;
    let rows = stmt.query_map(params![encounter_id.to_string()], row_to_rx)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn set_status(conn: &Connection, id: Uuid, status: &str) -> Result<()> {
    conn.execute(
        "UPDATE prescriptions SET status = ?2 WHERE id = ?1",
        params![id.to_string(), status],
    )?;
    Ok(())
}

pub fn get_dispensing_record(conn: &Connection, id: Uuid) -> Result<Option<DispensingRecord>> {
    Ok(conn
        .query_row(
            "SELECT id, prescription_id, dispensed_by, status, dispensed_at \
             FROM dispensing_records WHERE id = ?1",
            params![id.to_string()],
            |row| {
                Ok(DispensingRecord {
                    id: parse_uuid(row.get(0)?),
                    prescription_id: parse_uuid(row.get(1)?),
                    dispensed_by: row.get(2)?,
                    status: row.get(3)?,
                    dispensed_at: parse_time(row.get(4)?),
                })
            },
        )
        .optional()?)
}

/// One dispensed line of an encounter, priced from its batch snapshot —
/// the source for invoice medicine charges.
pub struct EncounterCharge {
    pub description: String,
    pub quantity: i64,
    pub unit_price: i64,
    pub reference_id: String,
}

pub fn dispensations_for_encounter(
    conn: &Connection,
    encounter_id: Uuid,
) -> Result<Vec<EncounterCharge>> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.name, m.code, di.quantity_dispensed, b.selling_price, di.dispensing_record_id \
         FROM dispensing_items di \
         JOIN prescription_items pi ON pi.id = di.prescription_item_id \
         JOIN prescriptions rx ON rx.id = pi.prescription_id \
         JOIN medicines m ON m.id = pi.medicine_id \
         JOIN stock_batches b ON b.id = di.batch_id \
         WHERE rx.encounter_id = ?1 \
           AND NOT EXISTS (SELECT 1 FROM invoice_items ii \
             WHERE ii.reference_id = di.dispensing_record_id) \
         ORDER BY di.rowid",
    )?;
    let rows = stmt.query_map(params![encounter_id.to_string()], |row| {
        let name: String = row.get(0)?;
        let code: String = row.get(1)?;
        Ok(EncounterCharge {
            description: format!("{name} ({code})"),
            quantity: row.get(2)?,
            unit_price: row.get(3)?,
            reference_id: row.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn insert_dispensing(conn: &Connection, record: &DispensingRecord) -> Result<()> {
    conn.execute(
        "INSERT INTO dispensing_records (id, prescription_id, dispensed_by, status, dispensed_at) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            record.id.to_string(),
            record.prescription_id.to_string(),
            record.dispensed_by,
            record.status,
            record.dispensed_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn insert_dispensing_item(
    conn: &Connection,
    record_id: Uuid,
    item: &PrescriptionItem,
    batch_id: Uuid,
    qty: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO dispensing_items (id, dispensing_record_id, prescription_item_id, batch_id, quantity_dispensed) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            Uuid::new_v4().to_string(),
            record_id.to_string(),
            item.id.to_string(),
            batch_id.to_string(),
            qty
        ],
    )?;
    Ok(())
}

/// One pharmacy-queue view: prescription + patient/encounter labels + items.
pub fn get_view(conn: &Connection, prescription_id: Uuid) -> Result<Option<PrescriptionView>> {
    let row = conn
        .query_row(
            "SELECT r.id, r.prescription_number, r.encounter_id, r.patient_id, \
                    r.prescribed_by, r.status, r.created_at, \
                    p.patient_number, \
                    (p.first_name || ' ' || coalesce(p.middle_name || ' ', '') || p.last_name), \
                    e.encounter_number, p.allergies, \
                    coalesce(s.full_name, u.username) \
             FROM prescriptions r \
             JOIN patients p ON p.id = r.patient_id \
             JOIN encounters e ON e.id = r.encounter_id \
             LEFT JOIN app_users u ON u.id = r.prescribed_by \
             LEFT JOIN staff s ON s.id = u.staff_id \
             WHERE r.id = ?1",
            params![prescription_id.to_string()],
            |row| {
                Ok((
                    Prescription {
                        id: parse_uuid(row.get(0)?),
                        prescription_number: row.get(1)?,
                        encounter_id: parse_uuid(row.get(2)?),
                        patient_id: parse_uuid(row.get(3)?),
                        prescribed_by: row.get(4)?,
                        status: row.get(5)?,
                        created_at: parse_time(row.get(6)?),
                    },
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, Option<String>>(11)?,
                ))
            },
        )
        .optional()?;
    match row {
        Some((prescription, patient_number, patient_name, encounter_number, allergies, prescribed_by_name)) => {
            let items = list_items(conn, prescription.id)?;
            Ok(Some(PrescriptionView {
                prescription,
                prescribed_by_name,
                patient_number,
                patient_name,
                allergies,
                encounter_number,
                items,
            }))
        }
        None => Ok(None),
    }
}

/// Pending + partially dispensed prescriptions, oldest first.
pub fn list_pending_views(conn: &Connection) -> Result<Vec<PrescriptionView>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM prescriptions WHERE status IN ('PENDING', 'PARTIALLY_DISPENSED') \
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
