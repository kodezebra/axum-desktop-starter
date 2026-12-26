use crate::db::support::parse_time;
use crate::domain::billing::{Invoice, InvoiceItem, InvoiceView, Payment, PaymentView};
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const INVOICE_COLUMNS: &str = "id, patient_id, encounter_id, invoice_number, status, \
    subtotal, discount, total, created_by, created_at, \
    discount_reason, billing_account_id, due_date";
const ITEM_COLUMNS: &str =
    "id, invoice_id, description, item_type, reference_id, quantity, unit_price, total";
const PAYMENT_COLUMNS: &str = "id, invoice_id, receipt_number, amount, payment_method, \
    reference_number, received_by, created_at, account_payment_id, voided_at, void_reason, voided_by";

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn parse_opt_uuid(text: Option<String>) -> Option<Uuid> {
    text.and_then(|s| Uuid::parse_str(&s).ok())
}

fn row_to_invoice(row: &rusqlite::Row<'_>) -> rusqlite::Result<Invoice> {
    Ok(Invoice {
        id: parse_uuid(row.get(0)?),
        patient_id: parse_uuid(row.get(1)?),
        encounter_id: row
            .get::<_, Option<String>>(2)?
            .and_then(|s| Uuid::parse_str(&s).ok()),
        invoice_number: row.get(3)?,
        status: row.get(4)?,
        subtotal: row.get(5)?,
        discount: row.get(6)?,
        total: row.get(7)?,
        created_by: row.get(8)?,
        created_at: parse_time(row.get(9)?),
        discount_reason: row.get(10)?,
        billing_account_id: parse_opt_uuid(row.get(11)?),
        due_date: row.get(12)?,
    })
}

fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<InvoiceItem> {
    Ok(InvoiceItem {
        id: parse_uuid(row.get(0)?),
        invoice_id: parse_uuid(row.get(1)?),
        description: row.get(2)?,
        item_type: row.get(3)?,
        reference_id: row.get(4)?,
        quantity: row.get(5)?,
        unit_price: row.get(6)?,
        total: row.get(7)?,
    })
}

fn row_to_payment(row: &rusqlite::Row<'_>) -> rusqlite::Result<Payment> {
    Ok(Payment {
        id: parse_uuid(row.get(0)?),
        invoice_id: parse_uuid(row.get(1)?),
        receipt_number: row.get(2)?,
        amount: row.get(3)?,
        payment_method: row.get(4)?,
        reference_number: row.get(5)?,
        received_by: row.get(6)?,
        created_at: parse_time(row.get(7)?),
        account_payment_id: parse_opt_uuid(row.get(8)?),
        voided_at: row.get::<_, Option<String>>(9)?.map(parse_time),
        void_reason: row.get(10)?,
        voided_by: row.get(11)?,
    })
}

pub fn insert_invoice(conn: &Connection, invoice: &Invoice) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO invoices ({INVOICE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"),
        params![
            invoice.id.to_string(),
            invoice.patient_id.to_string(),
            invoice.encounter_id.map(|u| u.to_string()),
            invoice.invoice_number,
            invoice.status,
            invoice.subtotal,
            invoice.discount,
            invoice.total,
            invoice.created_by,
            invoice.created_at.to_rfc3339(),
            invoice.discount_reason,
            invoice.billing_account_id.map(|u| u.to_string()),
            invoice.due_date,
        ],
    )?;
    Ok(())
}

pub fn get_invoice(conn: &Connection, id: Uuid) -> Result<Option<Invoice>> {
    Ok(conn
        .query_row(
            &format!("SELECT {INVOICE_COLUMNS} FROM invoices WHERE id = ?1"),
            params![id.to_string()],
            row_to_invoice,
        )
        .optional()?)
}

pub fn require_invoice(conn: &Connection, id: Uuid) -> Result<Invoice> {
    get_invoice(conn, id)?.ok_or_else(|| AppError::not_found("invoice not found"))
}

pub fn get_by_encounter(conn: &Connection, encounter_id: Uuid) -> Result<Option<Invoice>> {
    Ok(conn
        .query_row(
            &format!("SELECT {INVOICE_COLUMNS} FROM invoices WHERE encounter_id = ?1"),
            params![encounter_id.to_string()],
            row_to_invoice,
        )
        .optional()?)
}

/// Invoice list with patient identity, so the billing screen can lead
/// with the patient name and keep the invoice number secondary.
pub fn list_invoice_views(conn: &Connection, status: Option<&str>) -> Result<Vec<InvoiceView>> {
    // Invoice columns must be qualified: the patients join also has
    // id/created_at, so unqualified names are ambiguous.
    const VIEW_COLUMNS: &str = "i.id, i.patient_id, i.encounter_id, i.invoice_number, \
        i.status, i.subtotal, i.discount, i.total, i.created_by, i.created_at, \
        i.discount_reason, i.billing_account_id, i.due_date";
    // Trailing column: non-voided paid sum, so the list can show
    // the balance without a per-row follow-up query.
    let paid_col = "coalesce((SELECT SUM(p.amount) FROM payments p \
         WHERE p.invoice_id = i.id AND p.voided_at IS NULL), 0)";
    // `OPEN` is the cashier queue pseudo-status: everything not yet
    // settled (UNPAID + PARTIALLY_PAID), so PAID rows never crowd it out.
    let (where_clause, values): (&str, Vec<String>) = match status {
        Some("OPEN") => ("WHERE i.status != 'PAID'", Vec::new()),
        Some(s) => ("WHERE i.status = ?1", vec![s.to_string()]),
        None => ("", Vec::new()),
    };
    let sql = format!(
        "SELECT {VIEW_COLUMNS}, p.patient_number, \
                (p.first_name || ' ' || coalesce(p.middle_name || ' ', '') || p.last_name), \
                {paid_col} \
         FROM invoices i JOIN patients p ON p.id = i.patient_id \
         {where_clause} ORDER BY i.created_at DESC LIMIT 200"
    );
    fn row_to_view(row: &rusqlite::Row<'_>) -> rusqlite::Result<InvoiceView> {
        let invoice = row_to_invoice(row)?;
        let paid_total: i64 = row.get(15)?;
        Ok(InvoiceView {
            balance: invoice.total - paid_total,
            invoice,
            patient_number: row.get(13)?,
            patient_name: row.get(14)?,
            paid_total,
            next_due_type: None,
            next_due_label: None,
            next_due_amount: 0,
        })
    }
    let mut stmt = conn.prepare_cached(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    let rows = stmt.query_map(rusqlite::params_from_iter(refs), row_to_view)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    // Name the first not-fully-paid step (payments cover steps oldest
    // first) so the cashier list can say what a balance is for —
    // consultation, lab test, medicine, or the line description.
    for view in &mut out {
        if view.balance <= 0 {
            continue;
        }
        let items = list_items(conn, view.invoice.id)?;
        let mut left = view.paid_total + view.invoice.discount;
        let mut i = 0;
        while i < items.len() {
            let key_of = |it: &InvoiceItem| it.reference_id.clone().unwrap_or_else(|| it.id.to_string());
            let key = key_of(&items[i]);
            let mut total: i64 = 0;
            let mut j = i;
            while j < items.len() && key_of(&items[j]) == key {
                total += items[j].total;
                j += 1;
            }
            if left < total {
                let first = &items[i];
                view.next_due_type = Some(first.item_type.clone());
                view.next_due_label = Some(match first.item_type.as_str() {
                    "CONSULTATION" => "Consultation".to_string(),
                    "LABORATORY" => "Lab test".to_string(),
                    "MEDICINE" => "Medicine".to_string(),
                    _ => first.description.clone(),
                });
                view.next_due_amount = total.saturating_sub(left).min(view.balance);
                break;
            }
            left -= total;
            i = j;
        }
    }
    Ok(out)
}

pub fn list_invoices(conn: &Connection, status: Option<&str>) -> Result<Vec<Invoice>> {
    let (where_clause, values): (&str, Vec<String>) = match status {
        Some("OPEN") => ("WHERE status != 'PAID'", Vec::new()),
        Some(s) => ("WHERE status = ?1", vec![s.to_string()]),
        None => ("", Vec::new()),
    };
    let sql = format!(
        "SELECT {INVOICE_COLUMNS} FROM invoices {where_clause} ORDER BY created_at DESC LIMIT 200"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    let rows = stmt.query_map(rusqlite::params_from_iter(refs), row_to_invoice)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Cross-invoice payment history for the day-end transactions view.
/// Date bounds are clinic-local calendar dates (YYYY-MM-DD); voided
/// rows are included (flagged) so totals can exclude them explicitly.
pub fn list_all_payments(
    conn: &Connection,
    from: Option<&str>,
    to: Option<&str>,
    method: Option<&str>,
    query: Option<&str>,
) -> Result<Vec<PaymentView>> {
    let mut conditions: Vec<String> = Vec::new();
    let mut values: Vec<String> = Vec::new();
    let push_cond = |cond: String, value: &str, conditions: &mut Vec<String>, values: &mut Vec<String>| {
        values.push(value.to_string());
        conditions.push(cond.replace("?", &format!("?{}", values.len())));
    };
    if let Some(v) = from.filter(|v| !v.trim().is_empty()) {
        push_cond("date(p.created_at, 'localtime') >= ?".into(), v, &mut conditions, &mut values);
    }
    if let Some(v) = to.filter(|v| !v.trim().is_empty()) {
        push_cond("date(p.created_at, 'localtime') <= ?".into(), v, &mut conditions, &mut values);
    }
    if let Some(v) = method.filter(|v| !v.trim().is_empty()) {
        push_cond("p.payment_method = ?".into(), v, &mut conditions, &mut values);
    }
    if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
        let pat = crate::db::support::like_pattern(q);
        let mut ors = Vec::new();
        for col in ["p.receipt_number", "i.invoice_number", "pt.patient_number", "pt.first_name", "pt.last_name"] {
            values.push(pat.clone());
            ors.push(format!("{col} LIKE ?{} ESCAPE '\\'", values.len()));
        }
        conditions.push(format!("({})", ors.join(" OR ")));
    }
    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };
    let sql = format!(
        "SELECT p.id, p.invoice_id, p.receipt_number, p.amount, p.payment_method, \
                p.reference_number, p.received_by, p.created_at, p.account_payment_id, \
                p.voided_at, p.void_reason, p.voided_by, \
                i.invoice_number, i.status, pt.patient_number, \
                (pt.first_name || ' ' || coalesce(pt.middle_name || ' ', '') || pt.last_name), \
                u.username \
         FROM payments p \
         JOIN invoices i ON i.id = p.invoice_id \
         JOIN patients pt ON pt.id = i.patient_id \
         LEFT JOIN app_users u ON u.id = p.received_by \
         {where_clause} \
         ORDER BY p.created_at DESC, p.rowid DESC LIMIT 500"
    );
    fn row_to_view(row: &rusqlite::Row<'_>) -> rusqlite::Result<PaymentView> {
        Ok(PaymentView {
            payment: row_to_payment(row)?,
            invoice_number: row.get(12)?,
            invoice_status: row.get(13)?,
            patient_number: row.get(14)?,
            patient_name: row.get(15)?,
            received_by_name: row.get(16).ok().flatten(),
        })
    }
    let mut stmt = conn.prepare_cached(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    let rows = stmt.query_map(rusqlite::params_from_iter(refs), row_to_view)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn insert_item(conn: &Connection, item: &InvoiceItem) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO invoice_items ({ITEM_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
        params![
            item.id.to_string(),
            item.invoice_id.to_string(),
            item.description,
            item.item_type,
            item.reference_id,
            item.quantity,
            item.unit_price,
            item.total
        ],
    )?;
    Ok(())
}

pub fn list_items(conn: &Connection, invoice_id: Uuid) -> Result<Vec<InvoiceItem>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {ITEM_COLUMNS} FROM invoice_items WHERE invoice_id = ?1 ORDER BY rowid"
    ))?;
    let rows = stmt.query_map(params![invoice_id.to_string()], row_to_item)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn set_totals(
    conn: &Connection,
    invoice_id: Uuid,
    subtotal: i64,
    total: i64,
    status: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE invoices SET subtotal = ?2, total = ?3, status = ?4 WHERE id = ?1",
        params![invoice_id.to_string(), subtotal, total, status],
    )?;
    Ok(())
}

pub fn insert_payment(conn: &Connection, payment: &Payment) -> Result<()> {
    conn.execute(
        "INSERT INTO payments (id, invoice_id, receipt_number, amount, payment_method, reference_number, received_by, created_at, account_payment_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            payment.id.to_string(),
            payment.invoice_id.to_string(),
            payment.receipt_number,
            payment.amount,
            payment.payment_method,
            payment.reference_number,
            payment.received_by,
            payment.created_at.to_rfc3339(),
            payment.account_payment_id.map(|u| u.to_string()),
        ],
    )?;
    Ok(())
}

pub fn get_payment(conn: &Connection, id: Uuid) -> Result<Option<Payment>> {
    Ok(conn
        .query_row(
            &format!("SELECT {PAYMENT_COLUMNS} FROM payments WHERE id = ?1"),
            params![id.to_string()],
            row_to_payment,
        )
        .optional()?)
}

pub fn list_payments(conn: &Connection, invoice_id: Uuid) -> Result<Vec<Payment>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {PAYMENT_COLUMNS} FROM payments WHERE invoice_id = ?1 ORDER BY created_at"
    ))?;
    let rows = stmt.query_map(params![invoice_id.to_string()], row_to_payment)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn paid_sum(conn: &Connection, invoice_id: Uuid) -> Result<i64> {
    let total: i64 = conn.query_row(
        "SELECT coalesce(SUM(amount), 0) FROM payments WHERE invoice_id = ?1 AND voided_at IS NULL",
        params![invoice_id.to_string()],
        |row| row.get(0),
    )?;
    Ok(total)
}

pub fn set_payment_voided(
    conn: &Connection,
    payment_id: Uuid,
    at_rfc: &str,
    reason: &str,
    by: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE payments SET voided_at = ?1, void_reason = ?2, voided_by = ?3 \
         WHERE id = ?4 AND voided_at IS NULL",
        params![at_rfc, reason, by, payment_id.to_string()],
    )?;
    Ok(())
}

/// Delete pending (not-yet-serviced) lines referencing a source
/// record. Used only to cancel a lab charge taken at order time
/// before any sample was received; completed-service lines are
/// never deleted anywhere.
pub fn delete_items_referencing(conn: &Connection, reference_id: &str) -> Result<usize> {
    let n = conn.execute(
        "DELETE FROM invoice_items WHERE reference_id = ?1",
        params![reference_id],
    )?;
    Ok(n)
}

pub fn any_item_referencing(conn: &Connection, reference_id: &str) -> Result<bool> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM invoice_items WHERE reference_id = ?1",
        params![reference_id],
        |row| row.get(0),
    )?;
    Ok(n > 0)
}

/// Completed, encounter-linked lab orders with no invoice line yet,
/// with their snapshot total. Keyed on invoice lines (not the
/// charged_at stamp) so orders stamped without posting still
/// surface; encounter-less orders have no invoice to post to.
pub fn uncharged_lab_orders(
    conn: &Connection,
) -> Result<Vec<crate::domain::billing::UnchargedCharge>> {
    use crate::domain::billing::UnchargedCharge;
    let mut stmt = conn.prepare_cached(
        "SELECT o.id, o.order_number, o.encounter_id, o.created_at, \
                (p.first_name || ' ' || coalesce(p.middle_name || ' ', '') || p.last_name), \
                (SELECT coalesce(SUM(price_snapshot), 0) FROM lab_order_items WHERE order_id = o.id) \
         FROM lab_orders o JOIN patients p ON p.id = o.patient_id \
         WHERE o.status = 'COMPLETED' AND o.encounter_id IS NOT NULL \
           AND NOT EXISTS (SELECT 1 FROM invoice_items ii WHERE ii.reference_id = o.id) \
         ORDER BY o.created_at",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(UnchargedCharge {
            kind: "lab_order".to_string(),
            ref_id: parse_uuid(row.get(0)?),
            ref_number: row.get(1)?,
            encounter_id: row.get::<_, Option<String>>(2)?.and_then(|s| s.parse().ok()),
            created_at: parse_time(row.get(3)?),
            patient_name: row.get(4)?,
            amount: row.get(5)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Dispensing records whose charges never reached an invoice item.
pub fn uncharged_dispensing(
    conn: &Connection,
) -> Result<Vec<crate::domain::billing::UnchargedCharge>> {
    use crate::domain::billing::UnchargedCharge;
    let mut stmt = conn.prepare_cached(
        "SELECT r.id, rx.prescription_number, rx.encounter_id, r.dispensed_at, \
                (p.first_name || ' ' || coalesce(p.middle_name || ' ', '') || p.last_name), \
                (SELECT coalesce(SUM(di.quantity_dispensed * b.selling_price), 0) \
                 FROM dispensing_items di JOIN stock_batches b ON b.id = di.batch_id \
                 WHERE di.dispensing_record_id = r.id) \
         FROM dispensing_records r \
         JOIN prescriptions rx ON rx.id = r.prescription_id \
         JOIN encounters e ON e.id = rx.encounter_id \
         JOIN patients p ON p.id = e.patient_id \
         WHERE r.status = 'COMPLETED' \
           AND NOT EXISTS (SELECT 1 FROM invoice_items ii WHERE ii.reference_id = r.id) \
         ORDER BY r.dispensed_at",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(UnchargedCharge {
            kind: "dispensing".to_string(),
            ref_id: parse_uuid(row.get(0)?),
            ref_number: row.get(1)?,
            encounter_id: row.get::<_, Option<String>>(2)?.and_then(|s| s.parse().ok()),
            created_at: parse_time(row.get(3)?),
            patient_name: row.get(4)?,
            amount: row.get(5)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// (description, quantity, unit_price) rows for one dispensing record.
pub fn dispensing_charge_rows(
    conn: &Connection,
    record_id: Uuid,
) -> Result<Vec<(String, i64, i64)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.name, m.code, di.quantity_dispensed, b.selling_price \
         FROM dispensing_items di \
         JOIN stock_batches b ON b.id = di.batch_id \
         JOIN medicines m ON m.id = b.medicine_id \
         WHERE di.dispensing_record_id = ?1 ORDER BY di.rowid",
    )?;
    let rows = stmt.query_map(params![record_id.to_string()], |row| {
        let name: String = row.get(0)?;
        let code: String = row.get(1)?;
        Ok((format!("{name} ({code})"), row.get(2)?, row.get(3)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn mark_lab_order_charged(conn: &Connection, order_id: Uuid, at_rfc: &str) -> Result<()> {
    conn.execute(
        "UPDATE lab_orders SET charged_at = ?1 WHERE id = ?2 AND charged_at IS NULL",
        params![at_rfc, order_id.to_string()],
    )?;
    Ok(())
}

/// Persist a flat discount (amount + reason) with its recomputed
/// total/status. `set_totals` deliberately does not touch discount.
pub fn set_discount(
    conn: &Connection,
    invoice_id: Uuid,
    discount: i64,
    reason: &Option<String>,
    total: i64,
    status: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE invoices SET discount = ?2, discount_reason = ?3, total = ?4, \
         status = ?5 WHERE id = ?1",
        params![invoice_id.to_string(), discount, reason, total, status],
    )?;
    Ok(())
}

pub fn set_billing_account(
    conn: &Connection,
    invoice_id: Uuid,
    account_id: Option<Uuid>,
    due_date: &Option<String>,
) -> Result<()> {
    conn.execute(
        "UPDATE invoices SET billing_account_id = ?2, due_date = ?3 WHERE id = ?1",
        params![
            invoice_id.to_string(),
            account_id.map(|u| u.to_string()),
            due_date
        ],
    )?;
    Ok(())
}

pub fn set_due_date(conn: &Connection, invoice_id: Uuid, due_date: &Option<String>) -> Result<()> {
    conn.execute(
        "UPDATE invoices SET due_date = ?2 WHERE id = ?1",
        params![invoice_id.to_string(), due_date],
    )?;
    Ok(())
}

/// Open invoices on an account, oldest first — the FIFO order a
/// lump-sum company payment is allocated in.
pub fn list_open_account_invoices(conn: &Connection, account_id: Uuid) -> Result<Vec<Invoice>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {INVOICE_COLUMNS} FROM invoices \
             WHERE billing_account_id = ?1 AND status != 'PAID' \
             ORDER BY created_at ASC, invoice_number ASC LIMIT 1000"
    ))?;
    let rows = stmt.query_map(params![account_id.to_string()], row_to_invoice)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Invoices on an account created within [from, to] (inclusive,
/// `YYYY-MM-DD` on the UTC date part), oldest first — the live
/// statement view.
pub fn list_account_invoices(
    conn: &Connection,
    account_id: Uuid,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<Vec<Invoice>> {
    let mut sql = format!("SELECT {INVOICE_COLUMNS} FROM invoices WHERE billing_account_id = ?1");
    // created_at is UTC; statement ranges are clinic-local dates.
    if from.is_some() {
        sql.push_str(" AND substr(datetime(created_at, 'localtime'), 1, 10) >= ?2");
    }
    if to.is_some() {
        sql.push_str(&format!(
            " AND substr(datetime(created_at, 'localtime'), 1, 10) <= ?{}",
            if from.is_some() { 3 } else { 2 }
        ));
    }
    sql.push_str(" ORDER BY created_at ASC, invoice_number ASC LIMIT 1000");
    let mut stmt = conn.prepare_cached(&sql)?;
    let mut params_vec: Vec<String> = vec![account_id.to_string()];
    if let Some(f) = from {
        params_vec.push(f.to_string());
    }
    if let Some(t) = to {
        params_vec.push(t.to_string());
    }
    let params_ref: Vec<&dyn rusqlite::ToSql> = params_vec
        .iter()
        .map(|p| p as &dyn rusqlite::ToSql)
        .collect();
    let rows = stmt.query_map(rusqlite::params_from_iter(params_ref), row_to_invoice)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// True when any payment on this invoice came from a company
/// lump-sum allocation (such invoices must not move accounts:
/// the credit arithmetic follows the allocation link).
pub fn has_account_linked_payment(conn: &Connection, invoice_id: Uuid) -> Result<bool> {
    let found: i64 = conn.query_row(
        "SELECT COUNT(*) FROM payments \
         WHERE invoice_id = ?1 AND account_payment_id IS NOT NULL",
        params![invoice_id.to_string()],
        |row| row.get(0),
    )?;
    Ok(found > 0)
}

pub fn list_by_account_payment(
    conn: &Connection,
    account_payment_id: Uuid,
) -> Result<Vec<Payment>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {PAYMENT_COLUMNS} FROM payments \
             WHERE account_payment_id = ?1 ORDER BY created_at, receipt_number"
    ))?;
    let rows = stmt.query_map(params![account_payment_id.to_string()], row_to_payment)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
