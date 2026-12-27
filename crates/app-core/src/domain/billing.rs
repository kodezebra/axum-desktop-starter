//! Billing: invoices generated from actual encounter services,
//! payments (partial allowed), computed balances.

use crate::error::{AppError, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const INV_UNPAID: &str = "UNPAID";
pub const INV_PARTIAL: &str = "PARTIALLY_PAID";
pub const INV_PAID: &str = "PAID";

pub const PAYMENT_METHODS: [&str; 5] = ["CASH", "MTN_MOMO", "AIRTEL_MONEY", "BANK", "CARD"];

/// How patients pay, chosen per clinic in Settings. The charge
/// engine is identical in both modes; the mode only decides when
/// screens prompt for collection. `per_service` (the default when
/// the setting is absent): the cashier collects step by step —
/// consultation fee prepaid at check-in, lab fee at order, medicine
/// at preparation. `checkout`: one payment at the end of the visit.
pub const BILLING_MODE_PER_SERVICE: &str = "per_service";
pub const BILLING_MODE_CHECKOUT: &str = "checkout";
pub const BILLING_MODES: [&str; 2] = [BILLING_MODE_PER_SERVICE, BILLING_MODE_CHECKOUT];

/// Normalize a stored/user mode value; unknown or missing reads as
/// the per-service default so older databases need no backfill.
pub fn normalize_billing_mode(raw: Option<&str>) -> String {
    match raw.map(|m| m.trim().to_ascii_lowercase()) {
        Some(m) if BILLING_MODES.contains(&m.as_str()) => m,
        _ => BILLING_MODE_PER_SERVICE.to_string(),
    }
}

pub fn validate_billing_mode(raw: &str) -> Result<String> {
    let mode = raw.trim().to_ascii_lowercase();
    if BILLING_MODES.contains(&mode.as_str()) {
        Ok(mode)
    } else {
        Err(AppError::validation(format!(
            "billing mode must be one of {}",
            BILLING_MODES.join(", ")
        )))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Invoice {
    pub id: Uuid,
    pub patient_id: Uuid,
    pub encounter_id: Option<Uuid>,
    pub invoice_number: String,
    pub status: String,
    pub subtotal: i64,
    pub discount: i64,
    #[serde(default)]
    pub discount_reason: Option<String>,
    pub total: i64,
    /// Company/client tab this invoice is billed to, if any. Being
    /// "on account" is not a payment; `due_date` carries the terms.
    #[serde(default)]
    pub billing_account_id: Option<Uuid>,
    /// Canonical `YYYY-MM-DD` promise/terms date; overdue when past
    /// and the invoice is not PAID.
    #[serde(default)]
    pub due_date: Option<String>,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Invoice row with the patient identity the billing list shows first.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InvoiceView {
    #[serde(flatten)]
    pub invoice: Invoice,
    pub patient_number: String,
    pub patient_name: String,
    /// Computed from non-voided payments (never stored).
    pub paid_total: i64,
    /// `total - paid_total`, computed.
    pub balance: i64,
    /// First not-fully-paid charge step (consultation / lab / medicine),
    /// so the cashier list can say what the balance is for. Computed.
    #[serde(default)]
    pub next_due_type: Option<String>,
    #[serde(default)]
    pub next_due_label: Option<String>,
    #[serde(default)]
    pub next_due_amount: i64,
}

fn default_show_icd_refs() -> bool {
    true
}

/// Facility identity printed on invoices/receipts and lab results.
/// Stored as individual `app_settings` keys; empty fields are hidden.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FacilityProfile {
    pub name: String,
    pub phone: String,
    pub address: String,
    /// Town/city shown alone on narrow thermal receipts (the full
    /// address is too long for 58/80mm paper).
    #[serde(default)]
    pub city: String,
    pub email: String,
    pub website: String,
    pub tax_id: String,
    pub receipt_footer: String,
    /// Paper format for printed invoices: a4 | a5 | thermal80 | thermal58.
    #[serde(default)]
    pub invoice_paper: String,
    /// Paper format for printed lab results; same values as above.
    #[serde(default)]
    pub lab_paper: String,
    /// Show ICD-10 references in consultation forms and printed
    /// documents. Display-only: codes are still stored and still drive
    /// order/dose suggestions. Absent in older payloads means shown.
    #[serde(default = "default_show_icd_refs")]
    pub show_icd_refs: bool,
    /// Uploaded logo as a data URL (admin-supplied, size-capped on save).
    #[serde(default)]
    pub logo_data_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InvoiceItem {
    pub id: Uuid,
    pub invoice_id: Uuid,
    /// Snapshot: later price/name changes never rewrite old invoices.
    pub description: String,
    pub item_type: String,
    pub reference_id: Option<String>,
    pub quantity: i64,
    pub unit_price: i64,
    pub total: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Payment {
    pub id: Uuid,
    pub invoice_id: Uuid,
    pub receipt_number: String,
    pub amount: i64,
    pub payment_method: String,
    pub reference_number: Option<String>,
    pub received_by: Option<String>,
    pub created_at: DateTime<Utc>,
    /// Set when this row is an allocation of a company lump-sum
    /// payment (`account_payments.id`); `None` for desk payments.
    #[serde(default)]
    pub account_payment_id: Option<Uuid>,
    #[serde(default)]
    pub voided_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub void_reason: Option<String>,
    #[serde(default)]
    pub voided_by: Option<String>,
}

/// Payment row with the invoice/patient identity the transactions
/// (day-end) view shows, so history never needs per-row follow-ups.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaymentView {
    #[serde(flatten)]
    pub payment: Payment,
    pub invoice_number: String,
    pub invoice_status: String,
    pub patient_number: String,
    pub patient_name: String,
    /// Username of the cashier who received the money, when resolvable.
    pub received_by_name: Option<String>,
}

/// A completed charge that never reached an invoice (lab verified or
/// medicines dispensed after the invoice was paid). Amount is the
/// charge total waiting to be posted.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnchargedCharge {
    /// "lab_order" | "dispensing"
    pub kind: String,
    pub ref_id: Uuid,
    pub ref_number: String,
    pub patient_name: String,
    pub encounter_id: Option<Uuid>,
    pub amount: i64,
    pub created_at: DateTime<Utc>,
}

/// A single editable catalogue price (whole UGX), shared by the
/// lab-test and medicine price endpoints.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PriceInput {
    pub price_ugx: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PaymentInput {
    /// Whole UGX.
    pub amount: i64,
    pub payment_method: String,
    #[serde(default)]
    pub reference_number: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InvoiceDetail {
    pub invoice: Invoice,
    pub items: Vec<InvoiceItem>,
    pub payments: Vec<Payment>,
    /// Sum of payments so far, computed (never stored).
    pub paid_total: i64,
    /// total − valid payments, computed (never stored).
    pub balance: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiscountInput {
    /// Flat whole UGX off the subtotal (e.g. 5000), absolute —
    /// submitting a new value replaces the current discount.
    pub amount: i64,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AssignAccountInput {
    /// `None` bills the patient directly again (due date is kept).
    #[serde(default)]
    pub billing_account_id: Option<Uuid>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DueDateInput {
    /// Canonical or human date; `None`/empty clears the due date.
    #[serde(default)]
    pub due_date: Option<String>,
}

/// Flat-discount rules: never negative, never more than the subtotal,
/// and the discounted total may not drop below what is already paid
/// (so a discount can complete a partial payment, never overpay it).
pub fn validate_discount(subtotal: i64, paid: i64, input: &DiscountInput) -> Result<()> {
    if input.amount < 0 {
        return Err(AppError::validation("discount must not be negative"));
    }
    if input.amount > subtotal {
        return Err(AppError::validation("discount cannot exceed the subtotal"));
    }
    if subtotal - input.amount < paid {
        return Err(AppError::validation(
            "discount would make the total less than the amount already paid",
        ));
    }
    Ok(())
}

pub fn validate_payment(input: &PaymentInput) -> Result<String> {
    if input.amount <= 0 {
        return Err(AppError::validation("amount must be positive"));
    }
    let method = input.payment_method.trim().to_uppercase();
    if !PAYMENT_METHODS.contains(&method.as_str()) {
        return Err(AppError::validation(format!(
            "payment method must be one of {}",
            PAYMENT_METHODS.join(", ")
        )));
    }
    Ok(method)
}

/// Invoice status from total vs paid so far. A zero total (100%
/// discount) with nothing paid is PAID, not eternally UNPAID.
pub fn status_for(total: i64, paid: i64) -> String {
    if paid >= total {
        INV_PAID.to_string()
    } else if paid <= 0 {
        INV_UNPAID.to_string()
    } else {
        INV_PARTIAL.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payment_validation() {
        let ok = PaymentInput {
            amount: 1000,
            payment_method: "mtN_momo".into(),
            reference_number: None,
        };
        assert_eq!(validate_payment(&ok).unwrap(), "MTN_MOMO");
        assert!(validate_payment(&PaymentInput {
            amount: 0,
            ..Default::default()
        })
        .is_err());
    }

    #[test]
    fn status_transitions() {
        assert_eq!(status_for(100, 0), INV_UNPAID);
        assert_eq!(status_for(100, 40), INV_PARTIAL);
        assert_eq!(status_for(100, 100), INV_PAID);
        assert_eq!(status_for(0, 0), INV_PAID);
    }

    #[test]
    fn discount_validation_bounds() {
        let d = |amount| DiscountInput {
            amount,
            reason: None,
        };
        assert!(validate_discount(50_000, 0, &d(5_000)).is_ok());
        assert!(validate_discount(50_000, 0, &d(50_000)).is_ok());
        assert!(validate_discount(50_000, 0, &d(50_001)).is_err());
        assert!(validate_discount(50_000, 0, &d(-1)).is_err());
        // Completing a partial payment is allowed; over-discounting
        // below what was paid is not.
        assert!(validate_discount(100_000, 95_000, &d(5_000)).is_ok());
        assert!(validate_discount(100_000, 95_000, &d(5_001)).is_err());
    }
}
