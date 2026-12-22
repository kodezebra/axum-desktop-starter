use crate::db::support::{like_pattern, parse_time};
use crate::domain::pharmacy::{Medicine, MedicineStock, StockBatch, StockMovement, StockReceipt};
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const MEDICINE_COLUMNS: &str =
    "id, code, name, generic_name, strength, dosage_form, unit, is_active, created_at, selling_price, drug_product_id, strength_mg, aliases, track_expiry";
const BATCH_COLUMNS: &str = "id, medicine_id, batch_number, expiry_date, purchase_price, \
    selling_price, quantity_received, quantity_remaining, created_at, receipt_id";
const RECEIPT_COLUMNS: &str = "id, number, reference, supplier, created_at";

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn row_to_medicine(row: &rusqlite::Row<'_>) -> rusqlite::Result<Medicine> {
    Ok(Medicine {
        id: parse_uuid(row.get(0)?),
        code: row.get(1)?,
        name: row.get(2)?,
        generic_name: row.get(3)?,
        strength: row.get(4)?,
        dosage_form: row.get(5)?,
        unit: row.get(6)?,
        is_active: row.get::<_, i64>(7)? != 0,
        created_at: parse_time(row.get(8)?),
        selling_price: row.get(9).unwrap_or(0),
        drug_product_id: row
            .get::<_, Option<String>>(10)
            .ok()
            .flatten()
            .and_then(|s| Uuid::parse_str(&s).ok()),
        strength_mg: row.get(11).ok().flatten(),
        aliases: row.get(12).ok().flatten(),
        // Optional column in the SELECT list on legacy call sites:
        // absent means the default (track expiry).
        track_expiry: row.get::<_, i64>(13).unwrap_or(1) != 0,
    })
}

pub fn row_to_medicine_public(row: &rusqlite::Row<'_>) -> rusqlite::Result<Medicine> {
    row_to_medicine(row)
}

fn row_to_batch(row: &rusqlite::Row<'_>) -> rusqlite::Result<StockBatch> {
    Ok(StockBatch {
        id: parse_uuid(row.get(0)?),
        medicine_id: parse_uuid(row.get(1)?),
        batch_number: row.get(2)?,
        expiry_date: row.get(3)?,
        purchase_price: row.get(4)?,
        selling_price: row.get(5)?,
        quantity_received: row.get(6)?,
        quantity_remaining: row.get(7)?,
        created_at: parse_time(row.get(8)?),
        receipt_id: row
            .get::<_, Option<String>>(9)
            .ok()
            .flatten()
            .and_then(|s| Uuid::parse_str(&s).ok()),
    })
}

pub fn insert_medicine(conn: &Connection, medicine: &Medicine) -> Result<()> {
    match conn.execute(
        &format!("INSERT INTO medicines ({MEDICINE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"),
        params![
            medicine.id.to_string(),
            medicine.code,
            medicine.name,
            medicine.generic_name,
            medicine.strength,
            medicine.dosage_form,
            medicine.unit,
            if medicine.is_active { 1 } else { 0 },
            medicine.created_at.to_rfc3339(),
            medicine.selling_price,
            medicine.drug_product_id.map(|u| u.to_string()),
            medicine.strength_mg,
            medicine.aliases,
            if medicine.track_expiry { 1 } else { 0 }
        ],
    ) {
        Ok(_) => Ok(()),
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE =>
        {
            Err(AppError::validation("medicine code already exists"))
        }
        Err(e) => Err(e.into()),
    }
}

pub fn get_medicine(conn: &Connection, id: Uuid) -> Result<Option<Medicine>> {
    Ok(conn
        .query_row(
            &format!("SELECT {MEDICINE_COLUMNS} FROM medicines WHERE id = ?1"),
            params![id.to_string()],
            row_to_medicine,
        )
        .optional()?)
}

pub fn require_medicine(conn: &Connection, id: Uuid) -> Result<Medicine> {
    get_medicine(conn, id)?.ok_or_else(|| AppError::not_found("medicine not found"))
}

pub fn list_medicines(
    conn: &Connection,
    active_only: bool,
    query: Option<&str>,
    limit: Option<usize>,
    priced_only: bool,
) -> Result<Vec<MedicineStock>> {
    let mut sql = format!(
        "SELECT {MEDICINE_COLUMNS},
                (SELECT coalesce(SUM(quantity_remaining), 0) FROM stock_batches b
                 WHERE b.medicine_id = m.id
                   AND (b.expiry_date IS NULL OR b.expiry_date >= date('now', 'localtime'))),
                (SELECT MIN(b2.expiry_date) FROM stock_batches b2
                 WHERE b2.medicine_id = m.id AND b2.quantity_remaining > 0
                   AND b2.expiry_date >= date('now', 'localtime')),
                (SELECT b3.purchase_price FROM stock_batches b3
                 WHERE b3.medicine_id = m.id
                 ORDER BY b3.created_at DESC, b3.rowid DESC LIMIT 1),
                (SELECT coalesce(SUM(b4.quantity_remaining), 0) FROM stock_batches b4
                 WHERE b4.medicine_id = m.id AND b4.expiry_date IS NULL
                   AND b4.quantity_remaining > 0)
         FROM medicines m
         WHERE (CAST(?1 AS INTEGER) = 0 OR m.is_active = 1) AND (CAST(?2 AS INTEGER) = 0 OR m.selling_price > 0)"
    );
    let mut params_vec: Vec<String> = vec![
        if active_only { "1" } else { "0" }.to_string(),
        if priced_only { "1" } else { "0" }.to_string(),
    ];
    if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        let pat = like_pattern(q);
        sql.push_str(&format!(
            " AND (m.name LIKE ?{0} ESCAPE '\\' OR m.code LIKE ?{0} ESCAPE '\\' \
             OR m.generic_name LIKE ?{0} ESCAPE '\\' \
             OR m.aliases LIKE ?{0} ESCAPE '\\' \
             OR EXISTS (SELECT 1 FROM drug_products dp
                        WHERE dp.id = m.drug_product_id
                          AND (dp.brand LIKE ?{0} ESCAPE '\\' OR dp.aliases LIKE ?{0} ESCAPE '\\')))",
            params_vec.len() + 1
        ));
        params_vec.push(pat);
    }
    sql.push_str(" ORDER BY m.name");
    // Always bounded: callers wanting the full catalogue pass 500.
    sql.push_str(&format!(" LIMIT {}", limit.unwrap_or(200).clamp(1, 500)));
    let refs: Vec<&dyn rusqlite::ToSql> = params_vec
        .iter()
        .map(|p| p as &dyn rusqlite::ToSql)
        .collect();
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(refs), |row| {
        Ok(MedicineStock {
            medicine: row_to_medicine(row)?,
            quantity_remaining: row.get(14)?,
            nearest_expiry: row.get(15)?,
            last_purchase_price: row.get(16).ok().flatten(),
            undated_quantity: row.get(17).unwrap_or(0),
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Change only the master selling price (the receive-stock default);
/// batches already received keep the price they were received at.
pub fn set_medicine_price(conn: &Connection, id: Uuid, selling_price: i64) -> Result<()> {
    conn.execute(
        "UPDATE medicines SET selling_price = ?2 WHERE id = ?1",
        params![id.to_string(), selling_price],
    )?;
    Ok(())
}

/// Catalogue-detail update (name/code/strength/form/unit/price/expiry
/// tracking). Identity fields (id, is_active, created_at,
/// drug_product_id) are never touched here.
pub fn update_medicine(conn: &Connection, medicine: &Medicine) -> Result<()> {
    match conn.execute(
        "UPDATE medicines SET code = ?2, name = ?3, generic_name = ?4, strength = ?5, \
         dosage_form = ?6, unit = ?7, selling_price = ?8, strength_mg = ?9, \
         aliases = ?10, track_expiry = ?11 WHERE id = ?1",
        params![
            medicine.id.to_string(),
            medicine.code,
            medicine.name,
            medicine.generic_name,
            medicine.strength,
            medicine.dosage_form,
            medicine.unit,
            medicine.selling_price,
            medicine.strength_mg,
            medicine.aliases,
            if medicine.track_expiry { 1 } else { 0 }
        ],
    ) {
        Ok(_) => Ok(()),
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE =>
        {
            Err(AppError::validation("medicine code already exists"))
        }
        Err(e) => Err(e.into()),
    }
}

/// Soft-remove/restore a medicine (hide, never delete): the row,
/// its stock batches, and every prescription/dispensing record stay
/// intact for audit; inactive medicines vanish from lists/pickers
/// and cannot be prescribed until restored.
pub fn set_medicine_active(conn: &Connection, id: Uuid, active: bool) -> Result<()> {
    conn.execute(
        "UPDATE medicines SET is_active = ?2 WHERE id = ?1",
        params![id.to_string(), if active { 1 } else { 0 }],
    )?;
    Ok(())
}

/// Total units still on the shelf, across all batches.
pub fn medicine_stock_remaining(conn: &Connection, id: Uuid) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(quantity_remaining), 0) FROM stock_batches WHERE medicine_id = ?1",
        params![id.to_string()],
        |row| row.get(0),
    )?)
}

pub fn insert_batch(conn: &Connection, batch: &StockBatch) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO stock_batches ({BATCH_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"),
        params![
            batch.id.to_string(),
            batch.medicine_id.to_string(),
            batch.batch_number,
            batch.expiry_date,
            batch.purchase_price,
            batch.selling_price,
            batch.quantity_received,
            batch.quantity_remaining,
            batch.created_at.to_rfc3339(),
            batch.receipt_id.map(|u| u.to_string())
        ],
    )?;
    Ok(())
}

pub fn get_batch(conn: &Connection, id: Uuid) -> Result<Option<StockBatch>> {
    Ok(conn
        .query_row(
            &format!("SELECT {BATCH_COLUMNS} FROM stock_batches WHERE id = ?1"),
            params![id.to_string()],
            row_to_batch,
        )
        .optional()?)
}

/// Batches with dispensable stock, first-expiry-first-out order.
/// Expired batches are excluded: they must never reach a patient
/// (write-off of expired stock is a separate stock movement).
/// Undated batches (no expiry on the pack) dispense after all dated
/// stock, oldest first — they cannot jump the FEFO queue, and FIFO
/// keeps them moving instead of sitting invisible on the shelf.
pub fn fefo_batches(conn: &Connection, medicine_id: Uuid) -> Result<Vec<StockBatch>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {BATCH_COLUMNS} FROM stock_batches
             WHERE medicine_id = ?1 AND quantity_remaining > 0
               AND (expiry_date IS NULL OR expiry_date >= date('now', 'localtime'))
             ORDER BY (expiry_date IS NULL), expiry_date, created_at, rowid"
    ))?;
    let rows = stmt.query_map(params![medicine_id.to_string()], row_to_batch)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Decrement one batch; the guard makes concurrent oversell impossible
/// inside the caller's transaction. Returns false when insufficient.
pub fn decrement_batch(conn: &Connection, batch_id: Uuid, quantity: i64) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE stock_batches SET quantity_remaining = quantity_remaining - ?2 \
         WHERE id = ?1 AND quantity_remaining >= ?2",
        params![batch_id.to_string(), quantity],
    )?;
    Ok(changed > 0)
}

pub fn insert_movement(conn: &Connection, movement: &StockMovement) -> Result<()> {
    conn.execute(
        "INSERT INTO stock_movements (id, medicine_id, batch_id, movement_type, quantity, \
         reference_type, reference_id, reason, performed_by, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            movement.id.to_string(),
            movement.medicine_id.to_string(),
            movement.batch_id.map(|u| u.to_string()),
            movement.movement_type,
            movement.quantity,
            movement.reference_type,
            movement.reference_id,
            movement.reason,
            movement.performed_by,
            movement.created_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

fn row_to_receipt(row: &rusqlite::Row<'_>) -> rusqlite::Result<StockReceipt> {
    Ok(StockReceipt {
        id: parse_uuid(row.get(0)?),
        number: row.get(1)?,
        reference: row.get(2)?,
        supplier: row.get(3)?,
        created_at: parse_time(row.get(4)?),
    })
}

pub fn insert_receipt(conn: &Connection, receipt: &StockReceipt) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO stock_receipts ({RECEIPT_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5)"),
        params![
            receipt.id.to_string(),
            receipt.number,
            receipt.reference,
            receipt.supplier,
            receipt.created_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn get_receipt(conn: &Connection, id: Uuid) -> Result<Option<StockReceipt>> {
    Ok(conn
        .query_row(
            &format!("SELECT {RECEIPT_COLUMNS} FROM stock_receipts WHERE id = ?1"),
            params![id.to_string()],
            row_to_receipt,
        )
        .optional()?)
}

pub fn receipt_batches(conn: &Connection, receipt_id: Uuid) -> Result<Vec<StockBatch>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {BATCH_COLUMNS} FROM stock_batches WHERE receipt_id = ?1 ORDER BY rowid"
    ))?;
    let rows = stmt.query_map(params![receipt_id.to_string()], row_to_batch)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
