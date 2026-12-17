//! Simple monthly payroll: gross salary in, statutory deductions
//! (PAYE + NSSF) out, take-home pay. Built for clinic owners, not
//! accountants — one gross figure per person, no allowances,
//! overtime, loans, or ledger entries.
//!
//! Rates live ONLY here. Verify against current URA/NSSF tables
//! before live use and update here (bands effective 2024/25):
//! - NSSF: employee 5%, employer 10% of gross earnings.
//! - PAYE: charged on gross minus the employee NSSF contribution,
//!   monthly bands below.

use crate::error::{AppError, Result};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const NSSF_EMPLOYEE_PCT: i64 = 5;
pub const NSSF_EMPLOYER_PCT: i64 = 10;

/// PAYE monthly bands as (band ceiling, marginal rate %) on taxable
/// income (gross minus employee NSSF). Last band is open-ended.
const PAYE_BANDS: [(i64, i64); 5] = [
    (235_000, 0),
    (335_000, 10),
    (410_000, 20),
    (10_000_000, 30),
    (i64::MAX, 40),
];

/// Whole-shilling percentage, rounded half-up. Integer math only.
fn pct_of(amount: i64, pct: i64) -> i64 {
    if amount <= 0 || pct <= 0 {
        return 0;
    }
    (amount * pct + 50) / 100
}

/// PAYE on a taxable monthly amount, per `PAYE_BANDS`.
pub fn paye_on(taxable: i64) -> i64 {
    let mut tax = 0i64;
    let mut prev_ceiling = 0i64;
    for (ceiling, rate) in PAYE_BANDS {
        if taxable <= prev_ceiling {
            break;
        }
        let in_band = taxable.min(ceiling) - prev_ceiling;
        tax += pct_of(in_band, rate);
        prev_ceiling = ceiling;
    }
    tax
}

/// One person's calculated month. `nssf_employer` is NOT deducted
/// from the person — it is the clinic's cost, shown for totals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayBreakdown {
    pub gross_ugx: i64,
    pub nssf_employee_ugx: i64,
    pub paye_ugx: i64,
    pub nssf_employer_ugx: i64,
    pub net_ugx: i64,
}

pub fn calculate(gross_ugx: i64) -> PayBreakdown {
    let gross = gross_ugx.max(0);
    let nssf_employee = pct_of(gross, NSSF_EMPLOYEE_PCT);
    let paye = paye_on(gross - nssf_employee);
    let nssf_employer = pct_of(gross, NSSF_EMPLOYER_PCT);
    PayBreakdown {
        gross_ugx: gross,
        nssf_employee_ugx: nssf_employee,
        paye_ugx: paye,
        nssf_employer_ugx: nssf_employer,
        net_ugx: gross - nssf_employee - paye,
    }
}

/// Payroll period `YYYY-MM` (validated once, used everywhere).
pub fn validate_period(period: &str) -> Result<String> {
    let trimmed = period.trim();
    let ok = trimmed.len() == 7
        && NaiveDate::parse_from_str(&format!("{trimmed}-01"), "%Y-%m-%d").is_ok();
    if !ok {
        return Err(AppError::validation("payroll month must be YYYY-MM"));
    }
    Ok(trimmed.to_string())
}

/// One preview line. `payable = false` means skipped (no salary set);
/// amounts are zero and the line is excluded from totals and the run.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PayrollPreviewItem {
    pub staff_id: Uuid,
    pub staff_name: String,
    pub job_title: String,
    pub status: String,
    pub payable: bool,
    pub gross_ugx: i64,
    pub paye_ugx: i64,
    pub nssf_employee_ugx: i64,
    pub nssf_employer_ugx: i64,
    pub net_ugx: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PayrollPreview {
    pub period: String,
    pub items: Vec<PayrollPreviewItem>,
    pub total_gross_ugx: i64,
    pub total_paye_ugx: i64,
    pub total_nssf_employee_ugx: i64,
    pub total_nssf_employer_ugx: i64,
    pub total_net_ugx: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PayrollRun {
    pub id: Uuid,
    pub period: String,
    pub total_gross_ugx: i64,
    pub total_paye_ugx: i64,
    pub total_nssf_employee_ugx: i64,
    pub total_nssf_employer_ugx: i64,
    pub total_net_ugx: i64,
    pub created_at: DateTime<Utc>,
}

/// Frozen per-person snapshot of a finalized run. Later salary or
/// rate edits never change past runs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PayrollItem {
    pub id: Uuid,
    pub payroll_run_id: Uuid,
    pub staff_id: Uuid,
    pub staff_name: String,
    pub job_title: String,
    pub gross_ugx: i64,
    pub paye_ugx: i64,
    pub nssf_employee_ugx: i64,
    pub nssf_employer_ugx: i64,
    pub net_ugx: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PayrollRunDetail {
    pub run: PayrollRun,
    pub items: Vec<PayrollItem>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paye_bands_cumulative_at_ceilings() {
        assert_eq!(paye_on(0), 0);
        assert_eq!(paye_on(235_000), 0);
        assert_eq!(paye_on(335_000), 10_000);
        assert_eq!(paye_on(410_000), 25_000);
        assert_eq!(paye_on(10_000_000), 2_902_000);
    }

    #[test]
    fn calculate_below_tax_threshold() {
        let pay = calculate(200_000);
        assert_eq!(pay.nssf_employee_ugx, 10_000);
        assert_eq!(pay.paye_ugx, 0);
        assert_eq!(pay.nssf_employer_ugx, 20_000);
        assert_eq!(pay.net_ugx, 190_000);
    }

    #[test]
    fn calculate_mid_and_high_earners() {
        // 1,000,000 gross: NSSF 50k, taxable 950k,
        // PAYE = 10k + 15k + 30% x 540k = 187k.
        let pay = calculate(1_000_000);
        assert_eq!(pay.nssf_employee_ugx, 50_000);
        assert_eq!(pay.paye_ugx, 187_000);
        assert_eq!(pay.nssf_employer_ugx, 100_000);
        assert_eq!(pay.net_ugx, 763_000);

        // 20,000,000 gross: NSSF 1M, taxable 19M,
        // PAYE = 2,902,000 + 40% x 9,000,000 = 6,502,000.
        let pay = calculate(20_000_000);
        assert_eq!(pay.nssf_employee_ugx, 1_000_000);
        assert_eq!(pay.paye_ugx, 6_502_000);
        assert_eq!(pay.net_ugx, 12_498_000);
    }

    #[test]
    fn rounding_and_zero_are_sane() {
        assert_eq!(calculate(0), PayBreakdown::default());
        assert_eq!(pct_of(150, 5), 8); // 7.5 rounds half-up
        assert_eq!(pct_of(999_999, 5), 50_000);
    }

    #[test]
    fn period_must_be_yyyy_mm() {
        assert_eq!(validate_period(" 2026-12 ").unwrap(), "2026-12");
        assert!(validate_period("2026-13").is_err());
        assert!(validate_period("2026-1").is_err());
        assert!(validate_period("Dec 2026").is_err());
    }
}
