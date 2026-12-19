//! Company/client house accounts: CRUD, summaries, live statements,
//! and lump-sum payments allocated FIFO (oldest open invoice first).
//! Allocations are ordinary `payments` rows linked back to the
//! lump sum via `account_payment_id`; unallocated leftovers are the
//! account's credit and are applied automatically whenever a new
//! invoice lands on the account (creation, assignment, dispensing).

use crate::db::{accounts_repo, billing_repo, support};
use crate::domain::accounts::*;
use crate::domain::billing::{status_for, InvoiceDetail, Payment};
use crate::domain::numbering;
use crate::error::{AppError, Result};
use chrono::Utc;
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct AccountsService {
    db: Arc<Mutex<Connection>>,
}

/// Allocate every unallocated lump-sum shilling on this account to
/// its oldest open invoices. Runs on the caller's connection (inside
/// their transaction, under the same lock). Returns the allocations
/// created by this call.
pub(crate) fn apply_unallocated_credit(
    conn: &Connection,
    account_id: Uuid,
    actor: &str,
) -> Result<Vec<AccountAllocation>> {
    let mut allocations = Vec::new();
    for lump in accounts_repo::list_account_payments_oldest(conn, account_id)? {
        let mut remaining = lump.amount - accounts_repo::allocated_sum(conn, lump.id)?;
        if remaining <= 0 {
            continue;
        }
        for invoice in billing_repo::list_open_account_invoices(conn, account_id)? {
            if remaining <= 0 {
                break;
            }
            let paid = billing_repo::paid_sum(conn, invoice.id)?;
            let balance = invoice.total - paid;
            if balance <= 0 {
                continue;
            }
            let amount = balance.min(remaining);
            let year = numbering::today_year();
            let seq = support::next_number(conn, &format!("receipt:{year}"))?;
            let payment = Payment {
                id: Uuid::new_v4(),
                invoice_id: invoice.id,
                receipt_number: numbering::format_receipt(&year, seq as u64),
                amount,
                payment_method: lump.payment_method.clone(),
                reference_number: lump.reference_number.clone(),
                received_by: Some(actor.to_string()),
                created_at: Utc::now(),
                account_payment_id: Some(lump.id),
            voided_at: None,
            void_reason: None,
            voided_by: None,
            };
            billing_repo::insert_payment(conn, &payment)?;
            billing_repo::set_totals(
                conn,
                invoice.id,
                invoice.subtotal,
                invoice.total,
                &status_for(invoice.total, paid + amount),
            )?;
            support::audit(
                conn,
                actor,
                "ACCOUNT_PAYMENT_ALLOCATED",
                "payment",
                &payment.id.to_string(),
                Some(format!(
                    "{} {} {} to {} (lump sum {})",
                    payment.receipt_number,
                    payment.payment_method,
                    amount,
                    invoice.invoice_number,
                    lump.receipt_number
                )),
            )?;
            allocations.push(AccountAllocation {
                payment_id: payment.id,
                invoice_id: invoice.id,
                invoice_number: invoice.invoice_number.clone(),
                amount,
            });
            remaining -= amount;
        }
    }
    Ok(allocations)
}

fn summary_with(
    conn: &Connection,
    account: crate::domain::accounts::BillingAccount,
) -> Result<AccountSummary> {
    let today = support::today_local();
    let (billed, paid, balance, overdue, open) =
        accounts_repo::invoice_totals(conn, account.id, &today)?;
    Ok(AccountSummary {
        unallocated_credit: accounts_repo::unallocated_credit(conn, account.id)?,
        account,
        total_billed: billed,
        total_paid: paid,
        balance_owed: balance,
        overdue_count: overdue,
        open_invoice_count: open,
    })
}

impl AccountsService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    pub fn create_account(
        &self,
        input: BillingAccountInput,
        actor: &str,
        idempotency_key: Option<&str>,
    ) -> Result<BillingAccount> {
        let cleaned = validate_account_input(&input)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            if let Some(entity_id) = support::find_idempotency(&db, key)? {
                if let Ok(id) = Uuid::parse_str(&entity_id) {
                    return accounts_repo::require_account(&db, id);
                }
            }
        }
        let tx = db.transaction()?;
        let seq = support::next_number(&tx, "account")?;
        let now = Utc::now();
        let account = BillingAccount {
            id: Uuid::new_v4(),
            account_number: numbering::format_account(seq as u64),
            name: cleaned.name,
            account_type: cleaned.account_type,
            contact_person: cleaned.contact_person,
            phone: cleaned.phone,
            payment_terms: cleaned.payment_terms,
            terms_days: cleaned.terms_days,
            notes: cleaned.notes,
            active: cleaned.active,
            created_at: now,
            updated_at: now,
        };
        accounts_repo::insert_account(&tx, &account)?;
        support::audit(
            &tx,
            actor,
            "ACCOUNT_CREATED",
            "billing_account",
            &account.id.to_string(),
            Some(format!("{} {}", account.account_number, account.name)),
        )?;
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            support::store_idempotency(&tx, key, &account.id.to_string())?;
        }
        tx.commit()?;
        Ok(account)
    }

    pub fn update_account(
        &self,
        id: Uuid,
        input: BillingAccountInput,
        actor: &str,
    ) -> Result<BillingAccount> {
        let cleaned = validate_account_input(&input)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let mut account = accounts_repo::require_account(&tx, id)?;
        account.name = cleaned.name;
        account.account_type = cleaned.account_type;
        account.contact_person = cleaned.contact_person;
        account.phone = cleaned.phone;
        account.payment_terms = cleaned.payment_terms;
        account.terms_days = cleaned.terms_days;
        account.notes = cleaned.notes;
        account.active = cleaned.active;
        account.updated_at = Utc::now();
        accounts_repo::update_account(&tx, &account)?;
        support::audit(
            &tx,
            actor,
            "ACCOUNT_UPDATED",
            "billing_account",
            &account.id.to_string(),
            Some(account.account_number.clone()),
        )?;
        tx.commit()?;
        Ok(account)
    }

    pub fn list_accounts(&self) -> Result<Vec<AccountSummary>> {
        let db = self.db.lock().expect("db lock poisoned");
        let accounts = accounts_repo::list_accounts(&db)?;
        let mut out = Vec::new();
        for account in accounts {
            out.push(summary_with(&db, account)?);
        }
        Ok(out)
    }

    pub fn get_account(&self, id: Uuid) -> Result<BillingAccount> {
        let db = self.db.lock().expect("db lock poisoned");
        accounts_repo::require_account(&db, id)
    }

    pub fn get_summary(&self, id: Uuid) -> Result<AccountSummary> {
        let db = self.db.lock().expect("db lock poisoned");
        let account = accounts_repo::require_account(&db, id)?;
        summary_with(&db, account)
    }

    /// Live statement: the account's invoices in [from, to]
    /// (inclusive `YYYY-MM-DD`; either side optional), oldest first.
    pub fn list_account_invoices(
        &self,
        account_id: Uuid,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<Vec<InvoiceDetail>> {
        let from = from.map(crate::domain::dates::normalize_date).transpose()?;
        let to = to.map(crate::domain::dates::normalize_date).transpose()?;
        if let (Some(f), Some(t)) = (&from, &to) {
            if f > t {
                return Err(AppError::validation("statement from date is after to date"));
            }
        }
        let db = self.db.lock().expect("db lock poisoned");
        accounts_repo::require_account(&db, account_id)?;
        let invoices =
            billing_repo::list_account_invoices(&db, account_id, from.as_deref(), to.as_deref())?;
        let mut out = Vec::new();
        for invoice in invoices {
            out.push(super::billing_service::BillingService::detail_with(
                &db, invoice.id,
            )?);
        }
        Ok(out)
    }

    fn result_for(
        conn: &Connection,
        payment: AccountPayment,
        allocations: Vec<AccountAllocation>,
    ) -> Result<AccountPaymentResult> {
        Ok(AccountPaymentResult {
            credit_remaining: accounts_repo::unallocated_credit(conn, payment.billing_account_id)?,
            payment,
            allocations,
        })
    }

    /// Record one lump sum from the company, then allocate it (plus
    /// any earlier unallocated credit) to the oldest open invoices.
    /// Void a company lump sum and every allocation it made; each
    /// affected invoice reopens by the voided amounts.
    pub fn void_account_payment(
        &self,
        account_id: Uuid,
        payment_id: Uuid,
        reason: &str,
        actor: &str,
    ) -> Result<()> {
        let reason = reason.trim();
        if reason.is_empty() || reason.chars().count() > 200 {
            return Err(AppError::validation(
                "a void reason is required (max 200 characters)",
            ));
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let lump = accounts_repo::get_account_payment(&tx, payment_id)?
            .ok_or_else(|| AppError::not_found("account payment not found"))?;
        if lump.billing_account_id != account_id {
            return Err(AppError::validation("payment does not belong to this account"));
        }
        if lump.voided_at.is_some() {
            return Err(AppError::validation("payment is already voided"));
        }
        let now = Utc::now().to_rfc3339();
        let linked = billing_repo::list_by_account_payment(&tx, payment_id)?;
        let mut affected: Vec<Uuid> = Vec::new();
        for p in &linked {
            billing_repo::set_payment_voided(&tx, p.id, &now, reason, actor)?;
            if !affected.contains(&p.invoice_id) {
                affected.push(p.invoice_id);
            }
        }
        accounts_repo::set_account_payment_voided(&tx, payment_id, &now, reason, actor)?;
        for inv_id in affected {
            let invoice = billing_repo::require_invoice(&tx, inv_id)?;
            let paid = billing_repo::paid_sum(&tx, inv_id)?;
            billing_repo::set_totals(
                &tx,
                inv_id,
                invoice.subtotal,
                invoice.total,
                &crate::domain::billing::status_for(invoice.total, paid),
            )?;
        }
        support::audit(
            &tx,
            actor,
            "ACCOUNT_PAYMENT_VOIDED",
            "account_payment",
            &payment_id.to_string(),
            Some(format!(
                "{} {} {} -> {} — {}",
                lump.receipt_number, lump.payment_method, lump.amount, account_id, reason
            )),
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn record_account_payment(
        &self,
        account_id: Uuid,
        input: AccountPaymentInput,
        actor: &str,
        idempotency_key: Option<&str>,
    ) -> Result<AccountPaymentResult> {
        let method = validate_account_payment(&input)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            if let Some(entity_id) = support::find_idempotency(&db, key)? {
                if let Ok(id) = Uuid::parse_str(&entity_id) {
                    if let Some(payment) = accounts_repo::get_account_payment(&db, id)? {
                        let linked = billing_repo::list_by_account_payment(&db, payment.id)?;
                        let mut allocations = Vec::new();
                        for p in linked {
                            allocations.push(AccountAllocation {
                                payment_id: p.id,
                                invoice_id: p.invoice_id,
                                invoice_number: billing_repo::require_invoice(&db, p.invoice_id)?
                                    .invoice_number,
                                amount: p.amount,
                            });
                        }
                        return Self::result_for(&db, payment, allocations);
                    }
                }
            }
        }
        let tx = db.transaction()?;
        let account = accounts_repo::require_account(&tx, account_id)?;
        if !account.active {
            return Err(AppError::validation("billing account is inactive"));
        }
        let year = numbering::today_year();
        let seq = support::next_number(&tx, &format!("receipt:{year}"))?;
        let payment = AccountPayment {
            id: Uuid::new_v4(),
            billing_account_id: account_id,
            receipt_number: numbering::format_receipt(&year, seq as u64),
            amount: input.amount,
            payment_method: method,
            reference_number: input
                .reference_number
                .as_ref()
                .map(|r| r.trim().to_string())
                .filter(|r| !r.is_empty()),
            received_by: Some(actor.to_string()),
            created_at: Utc::now(),
            voided_at: None,
            void_reason: None,
            voided_by: None,
        };
        accounts_repo::insert_account_payment(&tx, &payment)?;
        let allocations = apply_unallocated_credit(&tx, account_id, actor)?;
        support::audit(
            &tx,
            actor,
            "ACCOUNT_PAYMENT_RECORDED",
            "account_payment",
            &payment.id.to_string(),
            Some(format!(
                "{} {} {} -> {}",
                payment.receipt_number,
                payment.payment_method,
                payment.amount,
                account.account_number
            )),
        )?;
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            support::store_idempotency(&tx, key, &payment.id.to_string())?;
        }
        let result = Self::result_for(&tx, payment, allocations)?;
        tx.commit()?;
        Ok(result)
    }
}
