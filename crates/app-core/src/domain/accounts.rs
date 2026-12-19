//! Company / client house accounts ("tabs"): who is billed, on what
//! terms, and when the lump sum arrives. Putting an invoice on an
//! account is NOT a payment — money only moves through `payments`
//! rows, allocated FIFO from `account_payments` (see services).

use crate::domain::billing::PAYMENT_METHODS;
use crate::error::{AppError, Result};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const ACCOUNT_TYPES: [&str; 4] = ["COMPANY", "INDIVIDUAL", "NGO", "SCHOOL"];
pub const PAYMENT_TERMS: [&str; 4] = ["MONTH_END", "NET_15", "NET_30", "CUSTOM_DAYS"];

pub const TERM_MONTH_END: &str = "MONTH_END";
pub const TERM_NET_15: &str = "NET_15";
pub const TERM_NET_30: &str = "NET_30";
pub const TERM_CUSTOM: &str = "CUSTOM_DAYS";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BillingAccount {
    pub id: Uuid,
    pub account_number: String,
    pub name: String,
    pub account_type: String,
    pub contact_person: Option<String>,
    pub phone: Option<String>,
    pub payment_terms: String,
    pub terms_days: Option<i64>,
    pub notes: Option<String>,
    pub active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

fn default_active() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BillingAccountInput {
    pub name: String,
    #[serde(default)]
    pub account_type: String,
    #[serde(default)]
    pub contact_person: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub payment_terms: String,
    #[serde(default)]
    pub terms_days: Option<i64>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default = "default_active")]
    pub active: bool,
}

impl Default for BillingAccountInput {
    fn default() -> Self {
        Self {
            name: String::new(),
            account_type: String::new(),
            contact_person: None,
            phone: None,
            payment_terms: String::new(),
            terms_days: None,
            notes: None,
            active: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountPayment {
    pub id: Uuid,
    pub billing_account_id: Uuid,
    pub receipt_number: String,
    pub amount: i64,
    pub payment_method: String,
    pub reference_number: Option<String>,
    pub received_by: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub voided_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub void_reason: Option<String>,
    #[serde(default)]
    pub voided_by: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AccountPaymentInput {
    /// Whole UGX actually received (may exceed what is owed; the
    /// leftover stays as unallocated account credit).
    pub amount: i64,
    pub payment_method: String,
    #[serde(default)]
    pub reference_number: Option<String>,
}

/// One invoice allocation made from a lump-sum account payment.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountAllocation {
    pub payment_id: Uuid,
    pub invoice_id: Uuid,
    pub invoice_number: String,
    pub amount: i64,
}

/// Result of recording a lump-sum payment: the payment itself, where
/// the money went (oldest invoices first), and credit left over.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountPaymentResult {
    pub payment: AccountPayment,
    pub allocations: Vec<AccountAllocation>,
    pub credit_remaining: i64,
}

/// Computed summary for the accounts list and account page. Nothing
/// here is stored: billed/paid come from invoices+payments, credit
/// from `sum(account_payments) - sum(allocated payments)`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountSummary {
    pub account: BillingAccount,
    pub total_billed: i64,
    pub total_paid: i64,
    pub balance_owed: i64,
    pub unallocated_credit: i64,
    pub overdue_count: i64,
    pub open_invoice_count: i64,
}

fn clean(value: &Option<String>, field: &str, max: usize) -> Result<Option<String>> {
    match value {
        None => Ok(None),
        Some(text) => {
            let trimmed = text.trim().to_string();
            if trimmed.is_empty() {
                return Ok(None);
            }
            if trimmed.chars().count() > max {
                return Err(AppError::validation(format!(
                    "{field} must be at most {max} characters"
                )));
            }
            Ok(Some(trimmed))
        }
    }
}

/// Validate/normalize account input (create and full update share it).
pub fn validate_account_input(input: &BillingAccountInput) -> Result<BillingAccountInput> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation("account name is required"));
    }
    if name.chars().count() > 200 {
        return Err(AppError::validation(
            "account name must be at most 200 characters",
        ));
    }
    let mut account_type = input.account_type.trim().to_uppercase();
    if account_type.is_empty() {
        account_type = "COMPANY".to_string();
    }
    if !ACCOUNT_TYPES.contains(&account_type.as_str()) {
        return Err(AppError::validation(format!(
            "account type must be one of {}",
            ACCOUNT_TYPES.join(", ")
        )));
    }
    let mut terms = input.payment_terms.trim().to_uppercase();
    if terms.is_empty() {
        terms = TERM_MONTH_END.to_string();
    }
    if !PAYMENT_TERMS.contains(&terms.as_str()) {
        return Err(AppError::validation(format!(
            "payment terms must be one of {}",
            PAYMENT_TERMS.join(", ")
        )));
    }
    let terms_days = if terms == TERM_CUSTOM {
        match input.terms_days {
            Some(days) if (1..=365).contains(&days) => Some(days),
            _ => {
                return Err(AppError::validation(
                    "custom terms need a number of days between 1 and 365",
                ));
            }
        }
    } else {
        None
    };
    Ok(BillingAccountInput {
        name,
        account_type,
        contact_person: clean(&input.contact_person, "contact person", 100)?,
        phone: clean(&input.phone, "phone", 30)?,
        payment_terms: terms,
        terms_days,
        notes: clean(&input.notes, "notes", 500)?,
        active: input.active,
    })
}

/// Validate a lump-sum payment; returns the canonical method.
pub fn validate_account_payment(input: &AccountPaymentInput) -> Result<String> {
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

/// Due date for an invoice created on `from` under these terms,
/// as canonical `YYYY-MM-DD`.
pub fn compute_due_date(terms: &str, terms_days: Option<i64>, from: NaiveDate) -> Result<String> {
    let due = match terms {
        TERM_MONTH_END => {
            let (next_year, next_month) = if from.month() == 12 {
                (from.year() + 1, 1)
            } else {
                (from.year(), from.month() + 1)
            };
            NaiveDate::from_ymd_opt(next_year, next_month, 1)
                .and_then(|d| d.checked_sub_days(chrono::Days::new(1)))
                .ok_or_else(|| AppError::validation("invalid date"))?
        }
        TERM_NET_15 => from
            .checked_add_days(chrono::Days::new(15))
            .ok_or_else(|| AppError::validation("invalid date"))?,
        TERM_NET_30 => from
            .checked_add_days(chrono::Days::new(30))
            .ok_or_else(|| AppError::validation("invalid date"))?,
        TERM_CUSTOM => {
            let days = terms_days
                .filter(|d| (1..=365).contains(d))
                .ok_or_else(|| {
                    AppError::validation("custom terms need a number of days between 1 and 365")
                })?;
            from.checked_add_days(chrono::Days::new(days as u64))
                .ok_or_else(|| AppError::validation("invalid date"))?
        }
        _other => {
            return Err(AppError::validation(format!(
                "payment terms must be one of {}",
                PAYMENT_TERMS.join(", ")
            )));
        }
    };
    Ok(due.format("%Y-%m-%d").to_string())
}

/// Human label for a terms value (UI lists/cards).
pub fn terms_label(terms: &str, terms_days: Option<i64>) -> String {
    match terms {
        TERM_MONTH_END => "Month end".to_string(),
        TERM_NET_15 => "15 days".to_string(),
        TERM_NET_30 => "30 days".to_string(),
        TERM_CUSTOM => match terms_days {
            Some(days) => format!("{days} days"),
            None => "Custom days".to_string(),
        },
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn due_dates_follow_terms() {
        assert_eq!(
            compute_due_date("MONTH_END", None, d("2026-12-15")).unwrap(),
            "2026-12-31"
        );
        assert_eq!(
            compute_due_date("MONTH_END", None, d("2026-02-10")).unwrap(),
            "2026-02-28"
        );
        assert_eq!(
            compute_due_date("MONTH_END", None, d("2028-02-10")).unwrap(),
            "2028-02-29"
        );
        assert_eq!(
            compute_due_date("NET_15", None, d("2026-12-20")).unwrap(),
            "2027-01-04"
        );
        assert_eq!(
            compute_due_date("NET_30", None, d("2026-12-20")).unwrap(),
            "2027-01-19"
        );
        assert_eq!(
            compute_due_date("CUSTOM_DAYS", Some(14), d("2026-12-20")).unwrap(),
            "2027-01-03"
        );
        assert!(compute_due_date("CUSTOM_DAYS", None, d("2026-12-20")).is_err());
        assert!(compute_due_date("WHENEVER", None, d("2026-12-20")).is_err());
    }

    #[test]
    fn account_validation_defaults_and_custom_days() {
        let ok = validate_account_input(&BillingAccountInput {
            name: " Acme Ltd ".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(ok.name, "Acme Ltd");
        assert_eq!(ok.account_type, "COMPANY");
        assert_eq!(ok.payment_terms, "MONTH_END");
        assert_eq!(ok.terms_days, None);
        assert!(ok.active);

        let custom = validate_account_input(&BillingAccountInput {
            name: "School".into(),
            payment_terms: "custom_days".into(),
            terms_days: Some(45),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(custom.terms_days, Some(45));

        assert!(validate_account_input(&BillingAccountInput {
            name: "  ".into(),
            ..Default::default()
        })
        .is_err());
        assert!(validate_account_input(&BillingAccountInput {
            name: "X".into(),
            payment_terms: "CUSTOM_DAYS".into(),
            ..Default::default()
        })
        .is_err());
        assert!(validate_account_input(&BillingAccountInput {
            name: "X".into(),
            account_type: "ALIEN".into(),
            ..Default::default()
        })
        .is_err());
    }
}
