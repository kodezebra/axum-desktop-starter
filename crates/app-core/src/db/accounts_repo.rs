use crate::db::support::parse_time;
use crate::domain::accounts::{AccountPayment, BillingAccount};
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const ACCOUNT_COLUMNS: &str = "id, account_number, name, account_type, contact_person, \
    phone, payment_terms, terms_days, notes, active, created_at, updated_at";
const ACCOUNT_PAYMENT_COLUMNS: &str = "id, billing_account_id, receipt_number, amount, \
    payment_method, reference_number, received_by, created_at, voided_at, void_reason, voided_by";

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn row_to_account(row: &rusqlite::Row<'_>) -> rusqlite::Result<BillingAccount> {
    Ok(BillingAccount {
        id: parse_uuid(row.get(0)?),
        account_number: row.get(1)?,
        name: row.get(2)?,
        account_type: row.get(3)?,
        contact_person: row.get(4)?,
        phone: row.get(5)?,
        payment_terms: row.get(6)?,
        terms_days: row.get(7)?,
        notes: row.get(8)?,
        active: row.get::<_, i64>(9)? != 0,
        created_at: parse_time(row.get(10)?),
        updated_at: parse_time(row.get(11)?),
    })
}

fn row_to_account_payment(row: &rusqlite::Row<'_>) -> rusqlite::Result<AccountPayment> {
    Ok(AccountPayment {
        id: parse_uuid(row.get(0)?),
        billing_account_id: parse_uuid(row.get(1)?),
        receipt_number: row.get(2)?,
        amount: row.get(3)?,
        payment_method: row.get(4)?,
        reference_number: row.get(5)?,
        received_by: row.get(6)?,
        created_at: parse_time(row.get(7)?),
        voided_at: row.get::<_, Option<String>>(8)?.map(parse_time),
        void_reason: row.get(9)?,
        voided_by: row.get(10)?,
    })
}

pub fn insert_account(conn: &Connection, account: &BillingAccount) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO billing_accounts ({ACCOUNT_COLUMNS}) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"
        ),
        params![
            account.id.to_string(),
            account.account_number,
            account.name,
            account.account_type,
            account.contact_person,
            account.phone,
            account.payment_terms,
            account.terms_days,
            account.notes,
            i64::from(account.active),
            account.created_at.to_rfc3339(),
            account.updated_at.to_rfc3339(),
        ],
    )?;
    Ok(())
}

pub fn get_account(conn: &Connection, id: Uuid) -> Result<Option<BillingAccount>> {
    Ok(conn
        .query_row(
            &format!("SELECT {ACCOUNT_COLUMNS} FROM billing_accounts WHERE id = ?1"),
            params![id.to_string()],
            row_to_account,
        )
        .optional()?)
}

pub fn require_account(conn: &Connection, id: Uuid) -> Result<BillingAccount> {
    get_account(conn, id)?.ok_or_else(|| AppError::not_found("billing account not found"))
}

pub fn list_accounts(conn: &Connection) -> Result<Vec<BillingAccount>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {ACCOUNT_COLUMNS} FROM billing_accounts ORDER BY name, account_number"
    ))?;
    let rows = stmt.query_map([], row_to_account)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn update_account(conn: &Connection, account: &BillingAccount) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE billing_accounts SET name = ?2, account_type = ?3, contact_person = ?4, \
         phone = ?5, payment_terms = ?6, terms_days = ?7, notes = ?8, active = ?9, \
         updated_at = ?10 WHERE id = ?1",
        params![
            account.id.to_string(),
            account.name,
            account.account_type,
            account.contact_person,
            account.phone,
            account.payment_terms,
            account.terms_days,
            account.notes,
            i64::from(account.active),
            account.updated_at.to_rfc3339(),
        ],
    )?;
    Ok(changed > 0)
}

pub fn insert_account_payment(conn: &Connection, payment: &AccountPayment) -> Result<()> {
    conn.execute(
        "INSERT INTO account_payments (id, billing_account_id, receipt_number, amount, payment_method, reference_number, received_by, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            payment.id.to_string(),
            payment.billing_account_id.to_string(),
            payment.receipt_number,
            payment.amount,
            payment.payment_method,
            payment.reference_number,
            payment.received_by,
            payment.created_at.to_rfc3339(),
        ],
    )?;
    Ok(())
}

pub fn get_account_payment(conn: &Connection, id: Uuid) -> Result<Option<AccountPayment>> {
    Ok(conn
        .query_row(
            &format!("SELECT {ACCOUNT_PAYMENT_COLUMNS} FROM account_payments WHERE id = ?1"),
            params![id.to_string()],
            row_to_account_payment,
        )
        .optional()?)
}

/// Lump sums for an account, oldest first (credit consumption order).
pub fn list_account_payments_oldest(
    conn: &Connection,
    account_id: Uuid,
) -> Result<Vec<AccountPayment>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {ACCOUNT_PAYMENT_COLUMNS} FROM account_payments \
             WHERE billing_account_id = ?1 ORDER BY created_at ASC, receipt_number ASC"
    ))?;
    let rows = stmt.query_map(params![account_id.to_string()], row_to_account_payment)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// How much of one lump sum has already been allocated to invoices.
pub fn set_account_payment_voided(
    conn: &Connection,
    payment_id: Uuid,
    at_rfc: &str,
    reason: &str,
    by: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE account_payments SET voided_at = ?1, void_reason = ?2, voided_by = ?3 \
         WHERE id = ?4 AND voided_at IS NULL",
        params![at_rfc, reason, by, payment_id.to_string()],
    )?;
    Ok(())
}

pub fn allocated_sum(conn: &Connection, account_payment_id: Uuid) -> Result<i64> {
    let total: i64 = conn.query_row(
        "SELECT coalesce(SUM(amount), 0) FROM payments WHERE account_payment_id = ?1 AND voided_at IS NULL",
        params![account_payment_id.to_string()],
        |row| row.get(0),
    )?;
    Ok(total)
}

/// Money received from the account but not yet allocated to any
/// invoice: sum(lump sums) − sum(allocations linked to them).
pub fn unallocated_credit(conn: &Connection, account_id: Uuid) -> Result<i64> {
    let received: i64 = conn.query_row(
        "SELECT coalesce(SUM(amount), 0) FROM account_payments \
         WHERE billing_account_id = ?1 AND voided_at IS NULL",
        params![account_id.to_string()],
        |row| row.get(0),
    )?;
    let allocated: i64 = conn.query_row(
        "SELECT coalesce(SUM(p.amount), 0) FROM payments p \
         JOIN account_payments a ON a.id = p.account_payment_id \
         WHERE a.billing_account_id = ?1 AND p.voided_at IS NULL",
        params![account_id.to_string()],
        |row| row.get(0),
    )?;
    Ok((received - allocated).max(0))
}

/// (total_billed, total_paid_on_those_invoices, balance_owed,
/// overdue_count, open_count) for the account's current invoices.
pub fn invoice_totals(
    conn: &Connection,
    account_id: Uuid,
    today: &str,
) -> Result<(i64, i64, i64, i64, i64)> {
    let billed: i64 = conn.query_row(
        "SELECT coalesce(SUM(total), 0) FROM invoices WHERE billing_account_id = ?1",
        params![account_id.to_string()],
        |row| row.get(0),
    )?;
    let paid: i64 = conn.query_row(
        "SELECT coalesce(SUM(p.amount), 0) FROM payments p \
         JOIN invoices i ON i.id = p.invoice_id \
         WHERE i.billing_account_id = ?1 AND p.voided_at IS NULL",
        params![account_id.to_string()],
        |row| row.get(0),
    )?;
    let balance: i64 = conn.query_row(
        "SELECT coalesce(SUM(i.total - (SELECT coalesce(SUM(p.amount), 0) \
           FROM payments p WHERE p.invoice_id = i.id AND p.voided_at IS NULL)), 0) \
         FROM invoices i WHERE i.billing_account_id = ?1 AND i.status != 'PAID'",
        params![account_id.to_string()],
        |row| row.get(0),
    )?;
    let overdue: i64 = conn.query_row(
        "SELECT COUNT(*) FROM invoices WHERE billing_account_id = ?1 \
         AND status != 'PAID' AND due_date IS NOT NULL AND due_date < ?2",
        params![account_id.to_string(), today],
        |row| row.get(0),
    )?;
    let open: i64 = conn.query_row(
        "SELECT COUNT(*) FROM invoices \
         WHERE billing_account_id = ?1 AND status != 'PAID'",
        params![account_id.to_string()],
        |row| row.get(0),
    )?;
    Ok((billed, paid, balance.max(0), overdue, open))
}
