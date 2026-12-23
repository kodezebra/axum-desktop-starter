//! Invoices are generated from the encounter's actual services
//! (consultation fee when configured + dispensed medicine snapshots).
//! Payments are idempotent and partial-allowed. Cash tendered above
//! the outstanding balance is not an error: only the balance is
//! recorded as paid and the excess is change handed back, never a
//! stored overpayment. Electronic methods must match the balance.

use crate::db::{
    accounts_repo, billing_repo, lab_repo, lab_views_repo, patients_repo, prescriptions_repo,
    support, visits_repo,
};
use crate::domain::accounts::compute_due_date;
use crate::domain::billing::*;
use crate::domain::laboratory::ORDER_ORDERED;
use crate::domain::numbering;
use crate::error::{AppError, Result};
use chrono::Utc;
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct BillingService {
    db: Arc<Mutex<Connection>>,
}

impl BillingService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    pub(crate) fn detail_with(conn: &Connection, invoice_id: Uuid) -> Result<InvoiceDetail> {
        let invoice = billing_repo::require_invoice(conn, invoice_id)?;
        let paid = billing_repo::paid_sum(conn, invoice_id)?;
        Ok(InvoiceDetail {
            items: billing_repo::list_items(conn, invoice_id)?,
            payments: billing_repo::list_payments(conn, invoice_id)?,
            paid_total: paid,
            balance: invoice.total - paid,
            invoice,
        })
    }

    /// Open (or return) the invoice for an encounter, priced from the
    /// services actually delivered so far.
    pub fn ensure_invoice(&self, encounter_id: Uuid, actor: &str) -> Result<InvoiceDetail> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let detail = Self::ensure_invoice_with(&tx, encounter_id, actor)?;
        tx.commit()?;
        Ok(detail)
    }

    /// `ensure_invoice` on a caller-owned connection (inside their
    /// transaction, under the same lock): creates the encounter bill
    /// when missing, otherwise reconciles it — backfilling any
    /// dispensed medicines / completed lab orders not yet charged,
    /// whatever the current status (a PAID bill reopens by the new
    /// charges). This is the one place charges land on a bill, used
    /// by check-in, lab verification and dispensing alike.
    pub(crate) fn ensure_invoice_with(
        conn: &Connection,
        encounter_id: Uuid,
        actor: &str,
    ) -> Result<InvoiceDetail> {
        if let Some(existing) = billing_repo::get_by_encounter(conn, encounter_id)? {
            let mut added: i64 = 0;
            for charge in prescriptions_repo::dispensations_for_encounter(conn, encounter_id)? {
                let total = charge.quantity * charge.unit_price;
                billing_repo::insert_item(
                    conn,
                    &InvoiceItem {
                        id: Uuid::new_v4(),
                        invoice_id: existing.id,
                        description: charge.description,
                        item_type: "MEDICINE".to_string(),
                        reference_id: Some(charge.reference_id),
                        quantity: charge.quantity,
                        unit_price: charge.unit_price,
                        total,
                    },
                )?;
                added += total;
            }
            let mut stamped_orders: Vec<String> = Vec::new();
            for charge in lab_views_repo::charges_for_encounter(conn, encounter_id)? {
                if !stamped_orders.contains(&charge.reference_id) {
                    stamped_orders.push(charge.reference_id.clone());
                }
                billing_repo::insert_item(
                    conn,
                    &InvoiceItem {
                        id: Uuid::new_v4(),
                        invoice_id: existing.id,
                        description: charge.description,
                        item_type: "LABORATORY".to_string(),
                        reference_id: Some(charge.reference_id),
                        quantity: 1,
                        unit_price: charge.unit_price,
                        total: charge.unit_price,
                    },
                )?;
                added += charge.unit_price;
            }
            for order_id in stamped_orders {
                if let Ok(oid) = order_id.parse() {
                    billing_repo::mark_lab_order_charged(conn, oid, &Utc::now().to_rfc3339())?;
                }
            }
            if added > 0 {
                let items = billing_repo::list_items(conn, existing.id)?;
                let subtotal: i64 = items.iter().map(|i| i.total).sum();
                let total = subtotal - existing.discount;
                let paid = billing_repo::paid_sum(conn, existing.id)?;
                billing_repo::set_totals(
                    conn,
                    existing.id,
                    subtotal,
                    total,
                    &status_for(total, paid),
                )?;
                if let Some(account_id) = existing.billing_account_id {
                    super::accounts_service::apply_unallocated_credit(conn, account_id, actor)?;
                }
                support::audit(
                    conn,
                    actor,
                    "INVOICE_CHARGES_POSTED",
                    "invoice",
                    &existing.id.to_string(),
                    Some(format!("{} +{}", existing.invoice_number, added)),
                )?;
            }
            return Self::detail_with(conn, existing.id);
        }
        let encounter = visits_repo::require_encounter(conn, encounter_id)?;
        // Patient linked to a company account? Bill the visit there
        // (active accounts only) with the terms due date attached.
        let patient = patients_repo::require(conn, encounter.patient_id)?;
        let (billing_account_id, due_date) = match patient.billing_account_id {
            Some(account_id) => match accounts_repo::get_account(conn, account_id)? {
                Some(account) if account.active => {
                    let due = compute_due_date(
                        &account.payment_terms,
                        account.terms_days,
                        chrono::Local::now().date_naive(),
                    )?;
                    (Some(account_id), Some(due))
                }
                _ => (None, None),
            },
            None => (None, None),
        };
        let year = numbering::today_year();
        let seq = support::next_number(conn, &format!("invoice:{year}"))?;
        let invoice = Invoice {
            id: Uuid::new_v4(),
            patient_id: encounter.patient_id,
            encounter_id: Some(encounter_id),
            invoice_number: numbering::format_invoice(&year, seq as u64),
            status: INV_UNPAID.to_string(),
            subtotal: 0,
            discount: 0,
            discount_reason: None,
            total: 0,
            billing_account_id,
            due_date,
            created_by: Some(actor.to_string()),
            created_at: Utc::now(),
        };
        billing_repo::insert_invoice(conn, &invoice)?;
        let fee = support::get_setting_i64(conn, "consultation_fee_ugx", 0)?;
        if fee > 0 {
            billing_repo::insert_item(
                conn,
                &InvoiceItem {
                    id: Uuid::new_v4(),
                    invoice_id: invoice.id,
                    description: "Consultation".to_string(),
                    item_type: "CONSULTATION".to_string(),
                    reference_id: Some(encounter_id.to_string()),
                    quantity: 1,
                    unit_price: fee,
                    total: fee,
                },
            )?;
        }
        for charge in prescriptions_repo::dispensations_for_encounter(conn, encounter_id)? {
            billing_repo::insert_item(
                conn,
                &InvoiceItem {
                    id: Uuid::new_v4(),
                    invoice_id: invoice.id,
                    description: charge.description,
                    item_type: "MEDICINE".to_string(),
                    reference_id: Some(charge.reference_id),
                    quantity: charge.quantity,
                    unit_price: charge.unit_price,
                    total: charge.quantity * charge.unit_price,
                },
            )?;
        }
        // Completed laboratory orders on this encounter, priced
        // from their order snapshots (see lab charges on verify
        // for the already-open-invoice path).
        let mut backfilled_orders: Vec<String> = Vec::new();
        for charge in lab_views_repo::charges_for_encounter(conn, encounter_id)? {
            if !backfilled_orders.contains(&charge.reference_id) {
                backfilled_orders.push(charge.reference_id.clone());
            }
            billing_repo::insert_item(
                conn,
                &InvoiceItem {
                    id: Uuid::new_v4(),
                    invoice_id: invoice.id,
                    description: charge.description,
                    item_type: "LABORATORY".to_string(),
                    reference_id: Some(charge.reference_id),
                    quantity: 1,
                    unit_price: charge.unit_price,
                    total: charge.unit_price,
                },
            )?;
        }
        for order_id in backfilled_orders {
            if let Ok(oid) = order_id.parse() {
                billing_repo::mark_lab_order_charged(conn, oid, &Utc::now().to_rfc3339())?;
            }
        }
        let items = billing_repo::list_items(conn, invoice.id)?;
        let subtotal: i64 = items.iter().map(|i| i.total).sum();
        billing_repo::set_totals(conn, invoice.id, subtotal, subtotal, INV_UNPAID)?;
        if let Some(account_id) = billing_account_id {
            // Earlier company credit settles this bill right away.
            super::accounts_service::apply_unallocated_credit(conn, account_id, actor)?;
        }
        support::audit(
            conn,
            actor,
            "INVOICE_CREATED",
            "invoice",
            &invoice.id.to_string(),
            Some(invoice.invoice_number.clone()),
        )?;
        Self::detail_with(conn, invoice.id)
    }

    /// The encounter's bill without creating one (read-only pill on
    /// clinical screens; `None` until the first charge lands).
    pub fn bill_for_encounter(&self, encounter_id: Uuid) -> Result<Option<InvoiceDetail>> {
        let db = self.db.lock().expect("db lock poisoned");
        match billing_repo::get_by_encounter(&db, encounter_id)? {
            Some(invoice) => Ok(Some(Self::detail_with(&db, invoice.id)?)),
            None => Ok(None),
        }
    }

    /// Clinic billing mode from settings; absent/invalid reads as
    /// the per-service default, so existing databases just work.
    pub fn billing_mode(&self) -> Result<String> {
        let db = self.db.lock().expect("db lock poisoned");
        Self::billing_mode_with(&db)
    }

    pub(crate) fn billing_mode_with(conn: &Connection) -> Result<String> {
        Ok(normalize_billing_mode(
            support::get_setting(conn, "billing_mode")?.as_deref(),
        ))
    }

    pub fn set_billing_mode(&self, mode: &str, actor: &str) -> Result<String> {
        let mode = validate_billing_mode(mode)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        support::set_setting(&tx, "billing_mode", &mode)?;
        support::audit(
            &tx,
            actor,
            "BILLING_MODE_SET",
            "app_settings",
            "billing_mode",
            Some(mode.clone()),
        )?;
        tx.commit()?;
        Ok(mode)
    }

    /// Cancel a lab charge taken at order time (per-service mode),
    /// before any sample was received. If the fee was already
    /// collected, the payment must be voided first (the refund),
    /// then the charge can be cancelled here.
    pub fn cancel_pending_lab_charge(
        &self,
        order_id: Uuid,
        actor: &str,
    ) -> Result<InvoiceDetail> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let order = lab_repo::require_order(&tx, order_id)?;
        if order.status != ORDER_ORDERED {
            return Err(AppError::validation(
                "lab charge can only be cancelled before the sample is received",
            ));
        }
        let encounter_id = order
            .encounter_id
            .ok_or_else(|| AppError::validation("order has no encounter bill"))?;
        let invoice = billing_repo::get_by_encounter(&tx, encounter_id)?
            .ok_or_else(|| AppError::validation("no pending lab charge on an invoice"))?;
        let items = billing_repo::list_items(&tx, invoice.id)?;
        let pending_total: i64 = items
            .iter()
            .filter(|i| i.reference_id.as_deref() == Some(order_id.to_string().as_str()))
            .map(|i| i.total)
            .sum();
        if pending_total == 0
            && !items
                .iter()
                .any(|i| i.reference_id.as_deref() == Some(order_id.to_string().as_str()))
        {
            return Err(AppError::validation("no pending lab charge on the invoice"));
        }
        let paid = billing_repo::paid_sum(&tx, invoice.id)?;
        if paid > invoice.total - pending_total {
            return Err(AppError::validation(
                "lab fee already collected — void the payment first (refund), then cancel the charge",
            ));
        }
        billing_repo::delete_items_referencing(&tx, &order_id.to_string())?;
        lab_repo::clear_order_charged(&tx, order_id)?;
        let remaining = billing_repo::list_items(&tx, invoice.id)?;
        let subtotal: i64 = remaining.iter().map(|i| i.total).sum();
        let total = subtotal - invoice.discount;
        billing_repo::set_totals(
            &tx,
            invoice.id,
            subtotal,
            total,
            &status_for(total, paid),
        )?;
        support::audit(
            &tx,
            actor,
            "LAB_CHARGE_CANCELLED",
            "lab_order",
            &order_id.to_string(),
            Some(format!(
                "{} {} -> {}",
                order.order_number, pending_total, invoice.invoice_number
            )),
        )?;
        let detail = Self::detail_with(&tx, invoice.id)?;
        tx.commit()?;
        Ok(detail)
    }

    pub fn get_invoice(&self, invoice_id: Uuid) -> Result<InvoiceDetail> {
        let db = self.db.lock().expect("db lock poisoned");
        Self::detail_with(&db, invoice_id)
    }

    /// Current consultation fee (UGX) charged on newly generated
    /// invoices. Existing invoices keep their snapshot.
    pub fn consultation_fee(&self) -> Result<i64> {
        let db = self.db.lock().expect("db lock poisoned");
        support::get_setting_i64(&db, "consultation_fee_ugx", 0)
    }

    pub fn set_consultation_fee(&self, fee: i64, actor: &str) -> Result<i64> {
        if fee < 0 {
            return Err(AppError::validation(
                "consultation fee cannot be negative",
            ));
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        support::set_setting(&tx, "consultation_fee_ugx", &fee.to_string())?;
        support::audit(
            &tx,
            actor,
            "CONSULTATION_FEE_SET",
            "app_settings",
            "consultation_fee_ugx",
            Some(fee.to_string()),
        )?;
        tx.commit()?;
        Ok(fee)
    }

    /// Facility identity for printed documents (letterhead/footer).
    pub fn facility_profile(&self) -> Result<FacilityProfile> {
        let db = self.db.lock().expect("db lock poisoned");
        let get = |key: &str| support::get_setting(&db, key).unwrap_or_default().unwrap_or_default();
        let logo = get("facility_logo");
        Ok(FacilityProfile {
            name: {
                let name = get("facility_name");
                if name.is_empty() { "DrOryx".to_string() } else { name }
            },
            phone: get("facility_phone"),
            address: get("facility_address"),
            city: get("facility_city"),
            email: get("facility_email"),
            website: get("facility_website"),
            tax_id: get("facility_tax_id"),
            receipt_footer: get("receipt_footer"),
            invoice_paper: {
                let v = get("facility_invoice_paper");
                if v.is_empty() { "a4".to_string() } else { v }
            },
            lab_paper: {
                let v = get("facility_lab_paper");
                if v.is_empty() { "a4".to_string() } else { v }
            },
            show_icd_refs: get("facility_show_icd_refs") != "false",
            logo_data_url: if logo.is_empty() { None } else { Some(logo) },
        })
    }

    pub fn set_facility_profile(
        &self,
        profile: &FacilityProfile,
        actor: &str,
    ) -> Result<FacilityProfile> {
        let clean = |label: &str, value: &str, max: usize| -> Result<String> {
            let value = value.trim();
            if value.chars().count() > max {
                return Err(AppError::validation(format!("{label} is too long")));
            }
            Ok(value.to_string())
        };
        let clean_paper = |label: &str, value: &str| -> Result<String> {
            let value = value.trim();
            if value.is_empty() {
                return Ok("a4".to_string());
            }
            if !["a4", "a5", "thermal80", "thermal58"].contains(&value) {
                return Err(AppError::validation(format!("{label} must be a4, a5, thermal80 or thermal58")));
            }
            Ok(value.to_string())
        };
        let cleaned = FacilityProfile {
            name: clean("facility name", &profile.name, 120)?,
            phone: clean("phone", &profile.phone, 40)?,
            address: clean("address", &profile.address, 500)?,
            city: clean("city", &profile.city, 80)?,
            email: clean("email", &profile.email, 254)?,
            website: clean("website", &profile.website, 200)?,
            tax_id: clean("tax ID", &profile.tax_id, 60)?,
            receipt_footer: clean("receipt footer", &profile.receipt_footer, 500)?,
            invoice_paper: clean_paper("invoice paper", &profile.invoice_paper)?,
            lab_paper: clean_paper("lab paper", &profile.lab_paper)?,
            show_icd_refs: profile.show_icd_refs,
            logo_data_url: match &profile.logo_data_url {
                Some(logo) if !logo.trim().is_empty() => {
                    let logo = logo.trim();
                    if logo.len() > 600_000 || !logo.starts_with("data:image/") {
                        return Err(AppError::validation("logo must be an image under ~450 KB"));
                    }
                    Some(logo.to_string())
                }
                _ => None,
            },
        };
        let logo = cleaned.logo_data_url.clone().unwrap_or_default();
        let show_icd = if cleaned.show_icd_refs { "true".to_string() } else { "false".to_string() };
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        for (key, value) in [
            ("facility_show_icd_refs", &show_icd),
            ("facility_name", &cleaned.name),
            ("facility_phone", &cleaned.phone),
            ("facility_address", &cleaned.address),
            ("facility_city", &cleaned.city),
            ("facility_email", &cleaned.email),
            ("facility_website", &cleaned.website),
            ("facility_tax_id", &cleaned.tax_id),
            ("receipt_footer", &cleaned.receipt_footer),
            ("facility_invoice_paper", &cleaned.invoice_paper),
            ("facility_lab_paper", &cleaned.lab_paper),
            ("facility_logo", &logo),
        ] {
            support::set_setting(&tx, key, value)?;
        }
        support::audit(
            &tx,
            actor,
            "FACILITY_PROFILE_SET",
            "app_settings",
            "facility_profile",
            Some(cleaned.name.clone()),
        )?;
        tx.commit()?;
        Ok(cleaned)
    }

    pub fn list_invoices(&self, status: Option<&str>) -> Result<Vec<Invoice>> {
        let db = self.db.lock().expect("db lock poisoned");
        billing_repo::list_invoices(&db, status)
    }

    pub fn list_invoice_views(&self, status: Option<&str>) -> Result<Vec<InvoiceView>> {
        let db = self.db.lock().expect("db lock poisoned");
        billing_repo::list_invoice_views(&db, status)
    }

    pub fn list_payments(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        method: Option<&str>,
        query: Option<&str>,
    ) -> Result<Vec<crate::domain::billing::PaymentView>> {
        let db = self.db.lock().expect("db lock poisoned");
        billing_repo::list_all_payments(&db, from, to, method, query)
    }

    pub fn record_payment(
        &self,
        invoice_id: Uuid,
        input: PaymentInput,
        actor: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Payment> {
        let method = validate_payment(&input)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            if let Some(entity_id) = support::find_idempotency(&db, key)? {
                if let Ok(payment_id) = Uuid::parse_str(&entity_id) {
                    if let Some(payment) = billing_repo::get_payment(&db, payment_id)? {
                        return Ok(payment);
                    }
                }
            }
        }
        let tx = db.transaction()?;
        let invoice = billing_repo::require_invoice(&tx, invoice_id)?;
        if invoice.status == INV_PAID {
            return Err(AppError::validation("invoice is already paid"));
        }
        let paid = billing_repo::paid_sum(&tx, invoice_id)?;
        let balance = invoice.total - paid;
        // Excess cash is change, not an error: record only the balance
        // as paid. Electronic tenders cannot be "given change", so an
        // amount above the balance there is a likely typo.
        let applied = if input.amount > balance {
            if method != "CASH" {
                return Err(AppError::validation(format!(
                    "payment of {amount} exceeds outstanding balance of {balance} — \
                     {method} payments must not exceed the balance; \
                     use CASH if the patient handed over more",
                    amount = input.amount,
                )));
            }
            balance
        } else {
            input.amount
        };
        let year = numbering::today_year();
        let seq = support::next_number(&tx, &format!("receipt:{year}"))?;
        let payment = Payment {
            id: Uuid::new_v4(),
            invoice_id,
            receipt_number: numbering::format_receipt(&year, seq as u64),
            amount: applied,
            payment_method: method,
            reference_number: input
                .reference_number
                .as_ref()
                .map(|r| r.trim().to_string())
                .filter(|r| !r.is_empty()),
            received_by: Some(actor.to_string()),
            created_at: Utc::now(),
            account_payment_id: None,
            voided_at: None,
            void_reason: None,
            voided_by: None,
        };
        billing_repo::insert_payment(&tx, &payment)?;
        let new_paid = paid + payment.amount;
        billing_repo::set_totals(
            &tx,
            invoice_id,
            invoice.subtotal,
            invoice.total,
            &status_for(invoice.total, new_paid),
        )?;
        support::audit(
            &tx,
            actor,
            "PAYMENT_RECORDED",
            "payment",
            &payment.id.to_string(),
            Some(format!(
                "{} {} {}",
                payment.receipt_number, payment.payment_method, payment.amount
            )),
        )?;
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            support::store_idempotency(&tx, key, &payment.id.to_string())?;
        }
        tx.commit()?;
        Ok(payment)
    }

    fn clean_void_reason(reason: &str) -> Result<String> {
        let reason = reason.trim();
        if reason.is_empty() || reason.chars().count() > 200 {
            return Err(AppError::validation(
                "a void reason is required (max 200 characters)",
            ));
        }
        Ok(reason.to_string())
    }

    /// Void a desk payment as a reversal: the original row stays as
    /// history with void metadata, sums exclude it, and the invoice
    /// status is recomputed. Company-allocated payments are voided
    /// at the lump-sum level instead.
    pub fn void_payment(
        &self,
        invoice_id: Uuid,
        payment_id: Uuid,
        reason: &str,
        actor: &str,
    ) -> Result<Payment> {
        let reason = Self::clean_void_reason(reason)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let invoice = billing_repo::require_invoice(&tx, invoice_id)?;
        let payment = billing_repo::get_payment(&tx, payment_id)?
            .ok_or_else(|| AppError::not_found("payment not found"))?;
        if payment.invoice_id != invoice_id {
            return Err(AppError::validation("payment does not belong to this invoice"));
        }
        if payment.voided_at.is_some() {
            return Err(AppError::validation("payment is already voided"));
        }
        if payment.account_payment_id.is_some() {
            return Err(AppError::validation(
                "company-allocated payment — void the account payment instead",
            ));
        }
        billing_repo::set_payment_voided(&tx, payment_id, &Utc::now().to_rfc3339(), &reason, actor)?;
        let paid = billing_repo::paid_sum(&tx, invoice_id)?;
        billing_repo::set_totals(
            &tx,
            invoice_id,
            invoice.subtotal,
            invoice.total,
            &status_for(invoice.total, paid),
        )?;
        support::audit(
            &tx,
            actor,
            "PAYMENT_VOIDED",
            "payment",
            &payment.id.to_string(),
            Some(format!(
                "{} {} {} — {}",
                payment.receipt_number, payment.payment_method, payment.amount, reason
            )),
        )?;
        let updated = billing_repo::get_payment(&tx, payment_id)?
            .ok_or_else(|| AppError::not_found("payment not found"))?;
        tx.commit()?;
        Ok(updated)
    }

    pub fn list_uncharged(&self) -> Result<Vec<UnchargedCharge>> {
        let db = self.db.lock().expect("db lock poisoned");
        let mut out = billing_repo::uncharged_lab_orders(&db)?;
        out.extend(billing_repo::uncharged_dispensing(&db)?);
        out.sort_by_key(|c| c.created_at);
        Ok(out)
    }

    /// Post a previously uncharged lab/dispensing charge onto its
    /// encounter invoice (reopening the balance if already PAID).
    pub fn post_uncharged(
        &self,
        kind: &str,
        ref_id: Uuid,
        actor: &str,
    ) -> Result<InvoiceDetail> {
        let encounter_id = {
            let db = self.db.lock().expect("db lock poisoned");
            match kind {
                "lab_order" => lab_repo::require_order(&db, ref_id)?
                    .encounter_id
                    .ok_or_else(|| AppError::validation("order has no encounter to bill")),
                "dispensing" => {
                    let record = prescriptions_repo::get_dispensing_record(&db, ref_id)?
                        .ok_or_else(|| AppError::not_found("dispensing record not found"))?;
                    let rx = prescriptions_repo::require_prescription(&db, record.prescription_id)?;
                    Ok(rx.encounter_id)
                }
                _ => Err(AppError::validation("kind must be lab_order or dispensing")),
            }
        }?;
        let invoice_existed = {
            let db = self.db.lock().expect("db lock poisoned");
            billing_repo::get_by_encounter(&db, encounter_id)?.is_some()
        };
        // Backfills everything outstanding (and stamps lab orders);
        // anything still uncharged belongs to a pre-existing invoice.
        let ensured = self.ensure_invoice(encounter_id, actor)?;
        // When ensure_invoice just created the invoice it already
        // backfilled this charge — report that invoice, not an error.
        if !invoice_existed {
            let db = self.db.lock().expect("db lock poisoned");
            if billing_repo::any_item_referencing(&db, &ref_id.to_string())? {
                return Ok(ensured);
            }
        }
        let invoice_id = ensured.invoice.id;
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let invoice = billing_repo::require_invoice(&tx, invoice_id)?;
        match kind {
            "lab_order" => {
                lab_repo::require_order(&tx, ref_id)?;
                if billing_repo::any_item_referencing(&tx, &ref_id.to_string())? {
                    return Err(AppError::validation("this lab charge is already posted"));
                }
                let charges: Vec<_> = lab_views_repo::charges_for_encounter(&tx, encounter_id)?
                    .into_iter()
                    .filter(|c| c.reference_id == ref_id.to_string())
                    .collect();
                if charges.is_empty() {
                    return Err(AppError::validation(
                        "nothing to post — order may not be completed",
                    ));
                }
                for charge in charges {
                    billing_repo::insert_item(
                        &tx,
                        &InvoiceItem {
                            id: Uuid::new_v4(),
                            invoice_id,
                            description: charge.description,
                            item_type: "LABORATORY".to_string(),
                            reference_id: Some(charge.reference_id),
                            quantity: 1,
                            unit_price: charge.unit_price,
                            total: charge.unit_price,
                        },
                    )?;
                }
                billing_repo::mark_lab_order_charged(&tx, ref_id, &Utc::now().to_rfc3339())?;
            }
            _ => {
                if billing_repo::any_item_referencing(&tx, &ref_id.to_string())? {
                    return Err(AppError::validation("this dispensing charge is already posted"));
                }
                let rows = billing_repo::dispensing_charge_rows(&tx, ref_id)?;
                if rows.is_empty() {
                    return Err(AppError::validation("nothing to post for this dispensing"));
                }
                for (description, qty, price) in rows {
                    billing_repo::insert_item(
                        &tx,
                        &InvoiceItem {
                            id: Uuid::new_v4(),
                            invoice_id,
                            description,
                            item_type: "MEDICINE".to_string(),
                            reference_id: Some(ref_id.to_string()),
                            quantity: qty,
                            unit_price: price,
                            total: qty * price,
                        },
                    )?;
                }
            }
        }
        let items_now = billing_repo::list_items(&tx, invoice_id)?;
        let subtotal: i64 = items_now.iter().map(|i| i.total).sum();
        let total = subtotal - invoice.discount;
        let paid = billing_repo::paid_sum(&tx, invoice_id)?;
        billing_repo::set_totals(
            &tx,
            invoice_id,
            subtotal,
            total,
            &status_for(total, paid),
        )?;
        if let Some(account_id) = invoice.billing_account_id {
            super::accounts_service::apply_unallocated_credit(&tx, account_id, actor)?;
        }
        support::audit(
            &tx,
            actor,
            "UNCHARGED_POSTED",
            "invoice",
            &invoice_id.to_string(),
            Some(format!("{kind} {ref_id} -> {}", invoice.invoice_number)),
        )?;
        let detail = Self::detail_with(&tx, invoice_id)?;
        tx.commit()?;
        Ok(detail)
    }

    /// Apply (or replace) a flat UGX discount with a required
    /// reason. Blocked on PAID invoices; a discount may complete a
    /// partial payment but never undercut what was already paid.
    pub fn apply_discount(
        &self,
        invoice_id: Uuid,
        input: DiscountInput,
        actor: &str,
    ) -> Result<InvoiceDetail> {
        let reason = match input.reason.as_deref().map(str::trim) {
            None | Some("") => {
                return Err(AppError::validation("a discount reason is required"));
            }
            Some(text) => {
                if text.chars().count() > 200 {
                    return Err(AppError::validation(
                        "discount reason must be at most 200 characters",
                    ));
                }
                Some(text.to_string())
            }
        };
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let invoice = billing_repo::require_invoice(&tx, invoice_id)?;
        if invoice.status == INV_PAID {
            return Err(AppError::validation("invoice is already paid"));
        }
        let paid = billing_repo::paid_sum(&tx, invoice_id)?;
        validate_discount(
            invoice.subtotal,
            paid,
            &DiscountInput {
                amount: input.amount,
                reason: reason.clone(),
            },
        )?;
        let total = invoice.subtotal - input.amount;
        billing_repo::set_discount(
            &tx,
            invoice_id,
            input.amount,
            &reason,
            total,
            &status_for(total, paid),
        )?;
        support::audit(
            &tx,
            actor,
            "DISCOUNT_APPLIED",
            "invoice",
            &invoice.id.to_string(),
            Some(format!(
                "{} discount {} {}",
                invoice.invoice_number,
                input.amount,
                reason.as_deref().unwrap_or("-")
            )),
        )?;
        let detail = Self::detail_with(&tx, invoice_id)?;
        tx.commit()?;
        Ok(detail)
    }

    /// Bill this invoice to a company account (due date computed
    /// from the account's terms on the invoice date) or back to the
    /// patient (`None`, due date kept). Blocked on PAID invoices and
    /// on invoices already settled from a company lump sum.
    pub fn assign_invoice_account(
        &self,
        invoice_id: Uuid,
        account_id: Option<Uuid>,
        actor: &str,
    ) -> Result<InvoiceDetail> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let invoice = billing_repo::require_invoice(&tx, invoice_id)?;
        if invoice.status == INV_PAID {
            return Err(AppError::validation("invoice is already paid"));
        }
        if billing_repo::has_account_linked_payment(&tx, invoice_id)? {
            return Err(AppError::validation(
                "invoice already has company-allocated payments and cannot move accounts",
            ));
        }
        let (due_date, audit_detail) = match account_id {
            Some(id) => {
                let account = accounts_repo::require_account(&tx, id)?;
                if !account.active {
                    return Err(AppError::validation("billing account is inactive"));
                }
                let from = invoice
                    .created_at
                    .with_timezone(&chrono::Local)
                    .date_naive();
                let due = compute_due_date(&account.payment_terms, account.terms_days, from)?;
                (
                    Some(due),
                    format!(
                        "{} -> {} ({})",
                        invoice.invoice_number, account.account_number, account.name
                    ),
                )
            }
            None => (
                invoice.due_date.clone(),
                format!("{} -> patient", invoice.invoice_number),
            ),
        };
        billing_repo::set_billing_account(&tx, invoice_id, account_id, &due_date)?;
        support::audit(
            &tx,
            actor,
            "INVOICE_ACCOUNT_ASSIGNED",
            "invoice",
            &invoice.id.to_string(),
            Some(audit_detail),
        )?;
        if let Some(id) = account_id {
            super::accounts_service::apply_unallocated_credit(&tx, id, actor)?;
        }
        let detail = Self::detail_with(&tx, invoice_id)?;
        tx.commit()?;
        Ok(detail)
    }

    /// Set/clear the promised-payment date (installments). Human
    /// date shapes are normalized; blocked on PAID invoices.
    pub fn set_due_date(
        &self,
        invoice_id: Uuid,
        due_date: Option<String>,
        actor: &str,
    ) -> Result<InvoiceDetail> {
        let cleaned = match due_date.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(text) => Some(crate::domain::dates::normalize_date(text)?),
        };
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let invoice = billing_repo::require_invoice(&tx, invoice_id)?;
        if invoice.status == INV_PAID {
            return Err(AppError::validation("invoice is already paid"));
        }
        billing_repo::set_due_date(&tx, invoice_id, &cleaned)?;
        support::audit(
            &tx,
            actor,
            "DUE_DATE_SET",
            "invoice",
            &invoice.id.to_string(),
            Some(format!(
                "{} due {}",
                invoice.invoice_number,
                cleaned.as_deref().unwrap_or("-")
            )),
        )?;
        let detail = Self::detail_with(&tx, invoice_id)?;
        tx.commit()?;
        Ok(detail)
    }
}
