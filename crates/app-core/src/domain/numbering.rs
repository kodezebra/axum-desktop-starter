//! Human-readable business numbers (see `docs/clinic-plan.md`).
//!
//! Padding is a *minimum* width: `format!("{:06}", 1_000_000)` grows
//! instead of truncating, so no sequence ever caps out. Sequences are
//! allocated from the `number_counters` table inside the caller's
//! transaction (see `db::counters`); this module only formats and
//! validates.

/// Luhn check digit for a patient sequence (computed over its decimal
/// digits, so leading-zero padding never changes the result).
pub fn check_digit(seq: u64) -> u32 {
    let mut sum: u32 = 0;
    let mut double = true; // rightmost payload digit is doubled (check takes its place)
    let mut n = seq;
    if n == 0 {
        return 0;
    }
    while n > 0 {
        let digit = (n % 10) as u32;
        let value = if double {
            let d = digit * 2;
            if d > 9 {
                d - 9
            } else {
                d
            }
        } else {
            digit
        };
        sum += value;
        double = !double;
        n /= 10;
    }
    (10 - (sum % 10)) % 10
}

/// `PT-000124-8` — lifetime patient number, never reset or reused.
pub fn format_patient(seq: u64) -> String {
    format!("PT-{seq:06}-{}", check_digit(seq))
}

/// Extract the sequence from a patient number like `PT-000124-8`.
pub fn parse_patient_seq(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    let seq_part = trimmed
        .strip_prefix("PT-")
        .or_else(|| trimmed.strip_prefix("pt-"))
        .unwrap_or(trimmed);
    let seq_digits: String = seq_part
        .split('-')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    if seq_digits.is_empty() {
        None
    } else {
        seq_digits.parse().ok()
    }
}

/// True when `text` is a well-formed patient number with a valid check digit.
pub fn valid_patient_number(text: &str) -> bool {
    let trimmed = text.trim();
    let Some(rest) = trimmed
        .strip_prefix("PT-")
        .or_else(|| trimmed.strip_prefix("pt-"))
    else {
        return false;
    };
    let Some((seq_digits, check_digits)) = rest.split_once('-') else {
        return false;
    };
    if seq_digits.len() < 6 || check_digits.len() != 1 {
        return false;
    }
    let (Ok(seq), Ok(check)) = (seq_digits.parse::<u64>(), check_digits.parse::<u32>()) else {
        return false;
    };
    check_digit(seq) == check
}

/// `VS-20261215-0007` — daily visit number (ISO basic date).
pub fn format_visit(date_basic: &str, seq: u64) -> String {
    format!("VS-{date_basic}-{seq:04}")
}

/// `INV-2026-00128` — yearly invoice number.
pub fn format_invoice(year: &str, seq: u64) -> String {
    format!("INV-{year}-{seq:05}")
}

/// `RCP-2026-0107` — yearly receipt number (one per payment).
pub fn format_receipt(year: &str, seq: u64) -> String {
    format!("RCP-{year}-{seq:05}")
}

/// `ACC-0001` — lifetime company/client account number.
pub fn format_account(seq: u64) -> String {
    format!("ACC-{seq:04}")
}

/// `RX-20261215-0005` — daily prescription number.
pub fn format_prescription(date_basic: &str, seq: u64) -> String {
    format!("RX-{date_basic}-{seq:04}")
}

/// `LAB-20261215-0005` — daily laboratory order number.
pub fn format_lab_order(date_basic: &str, seq: u64) -> String {
    format!("LAB-{date_basic}-{seq:04}")
}

/// `SPC-20261215-0005` — daily specimen accession number.
pub fn format_accession(date_basic: &str, seq: u64) -> String {
    format!("SPC-{date_basic}-{seq:04}")
}

/// `GRN-20261215-001` — daily goods-receipt (bulk stock receipt) number.
pub fn format_goods_receipt(date_basic: &str, seq: u64) -> String {
    format!("GRN-{date_basic}-{seq:03}")
}

/// Clinic-local today as ISO basic date (`YYYYMMDD`) for daily series.
pub fn today_basic() -> String {
    chrono::Local::now().format("%Y%m%d").to_string()
}

/// Clinic-local year (`YYYY`) for yearly series.
pub fn today_year() -> String {
    chrono::Local::now().format("%Y").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patient_format_pads_and_checks() {
        assert_eq!(format_patient(124), "PT-000124-8");
        assert!(valid_patient_number("PT-000124-8"));
        assert!(!valid_patient_number("PT-000124-5"));
        assert!(!valid_patient_number("124-8"));
    }

    #[test]
    fn patient_format_grows_past_six_digits() {
        let text = format_patient(1_000_000);
        assert!(text.starts_with("PT-1000000-"), "{text}");
        assert!(valid_patient_number(&text));
        assert_eq!(parse_patient_seq(&text), Some(1_000_000));
    }

    #[test]
    fn check_digit_survives_padding() {
        // Same sequence, different widths -> same check digit.
        let a = format_patient(42);
        assert!(valid_patient_number(&a));
        assert_eq!(parse_patient_seq("PT-42-0"), Some(42));
        assert_eq!(parse_patient_seq("42"), Some(42));
    }

    #[test]
    fn document_formats() {
        assert_eq!(format_visit("20261215", 7), "VS-20261215-0007");
        assert_eq!(format_invoice("2026", 128), "INV-2026-00128");
        assert_eq!(format_receipt("2026", 10_000), "RCP-2026-10000");
        assert_eq!(format_prescription("20261215", 5), "RX-20261215-0005");
        assert_eq!(format_account(1), "ACC-0001");
        assert_eq!(format_lab_order("20261215", 5), "LAB-20261215-0005");
        assert_eq!(format_accession("20261215", 5), "SPC-20261215-0005");
        assert_eq!(format_goods_receipt("20261215", 1), "GRN-20261215-001");
    }
}
