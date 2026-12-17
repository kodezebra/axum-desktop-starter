//! Flexible human date/time parsing. Reception staff type dates the
//! way they are written on paper — day-first (`15/12/2026`,
//! `15 Dec 2026`, `9:30 AM`) — so the host accepts the common shapes
//! and stores one canonical form: dates as `YYYY-MM-DD`, times as
//! 24-hour `HH:MM`. Day-first is the rule everywhere (Uganda/UK
//! convention); two-digit years pivot at 70 (`26` → 2026, `99` → 1999).

use crate::error::{AppError, Result};
use chrono::NaiveDate;

fn invalid_date(input: &str) -> AppError {
    AppError::validation(format!(
        "invalid date '{input}' (expected e.g. 2026-12-15 or 15/12/2026)"
    ))
}

fn pivot_year(year: i64) -> i32 {
    if year < 100 {
        if year <= 69 {
            (2000 + year) as i32
        } else {
            (1900 + year) as i32
        }
    } else {
        year as i32
    }
}

fn month_number(token: &str) -> Option<u32> {
    let lower = token.to_ascii_lowercase();
    let prefix = &lower[..lower.len().min(3)];
    match prefix {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

fn strip_ordinal(token: &str) -> &str {
    for suffix in ["st", "nd", "rd", "th"] {
        if let Some(core) = token.to_ascii_lowercase().strip_suffix(suffix) {
            // Only strip when the rest is all digits; leak-free check
            // via returning the matching slice of the original.
            if core.chars().all(|c| c.is_ascii_digit()) && !core.is_empty() {
                return &token[..core.len()];
            }
        }
    }
    token
}

/// Parse a human date into a `NaiveDate`. Accepted shapes:
/// `2026-12-15`, `20261215`, `15/12/2026`, `15-12-2026`, `15.12.2026`,
/// `2026/12/15`, `15 Dec 2026`, `15 December 2026`, `Dec 15, 2026`,
/// `15th December 2026`, with 2- or 4-digit years.
pub fn parse_date(input: &str) -> Result<NaiveDate> {
    let text = input.trim();
    if text.is_empty() {
        return Err(invalid_date(input));
    }
    // Month-name forms.
    let cleaned = text.replace(',', " ");
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let has_month_word = words.iter().any(|w| month_number(w).is_some());
    if has_month_word && words.len() == 3 {
        let parsed = (|| {
            let a = strip_ordinal(words[0]);
            let b = strip_ordinal(words[1]);
            let c = strip_ordinal(words[2]);
            if let (Ok(day), Some(month), Ok(year)) =
                (a.parse::<u32>(), month_number(words[1]), c.parse::<i64>())
            {
                return Some((pivot_year(year), month, day));
            }
            if let (Some(month), Ok(day), Ok(year)) =
                (month_number(words[0]), b.parse::<u32>(), c.parse::<i64>())
            {
                return Some((pivot_year(year), month, day));
            }
            None
        })();
        return match parsed.and_then(|(y, m, d)| NaiveDate::from_ymd_opt(y, m, d)) {
            Some(date) => Ok(date),
            None => Err(invalid_date(input)),
        };
    }
    // Compact YYYYMMDD.
    if text.len() == 8 && text.chars().all(|c| c.is_ascii_digit()) {
        let year: i32 = text[..4].parse().map_err(|_| invalid_date(input))?;
        let month: u32 = text[4..6].parse().map_err(|_| invalid_date(input))?;
        let day: u32 = text[6..8].parse().map_err(|_| invalid_date(input))?;
        return NaiveDate::from_ymd_opt(year, month, day).ok_or_else(|| invalid_date(input));
    }
    // Numeric groups separated by /, -, . or spaces.
    let groups: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty())
        .collect();
    if groups.len() != 3 {
        return Err(invalid_date(input));
    }
    let nums: Vec<i64> = groups
        .iter()
        .map(|g| g.parse::<i64>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| invalid_date(input))?;
    let (year, month, day) = if groups[0].len() == 4 {
        (pivot_year(nums[0]), nums[1] as u32, nums[2] as u32)
    } else {
        (pivot_year(nums[2]), nums[1] as u32, nums[0] as u32)
    };
    NaiveDate::from_ymd_opt(year, month, day).ok_or_else(|| invalid_date(input))
}

/// Parse and canonicalize a date to `YYYY-MM-DD`.
pub fn normalize_date(input: &str) -> Result<String> {
    Ok(parse_date(input)?.format("%Y-%m-%d").to_string())
}

fn invalid_time(input: &str) -> AppError {
    AppError::validation(format!(
        "invalid time '{input}' (expected e.g. 09:00, 9:30 AM or 14:00)"
    ))
}

/// Parse a human time into canonical 24-hour `HH:MM`.
/// Accepted: `09:00`, `9:00`, `9am`, `9:30 AM`, `14:00`, `2pm`, `9.30`.
pub fn parse_time(input: &str) -> Result<String> {
    let lowered = input.trim().to_ascii_lowercase();
    let compact: String = lowered.chars().filter(|c| !c.is_whitespace()).collect();
    let (core, meridiem) = if let Some(core) = compact.strip_suffix("a.m.") {
        (core, Some(true))
    } else if let Some(core) = compact.strip_suffix("p.m.") {
        (core, Some(false))
    } else if let Some(core) = compact.strip_suffix("am") {
        (core, Some(true))
    } else if let Some(core) = compact.strip_suffix("pm") {
        (core, Some(false))
    } else {
        (compact.as_str(), None)
    };
    let core = core.replace('.', ":");
    let parts: Vec<&str> = core.split(':').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() || parts.len() > 2 {
        return Err(invalid_time(input));
    }
    let hour_raw: i64 = parts[0].parse().map_err(|_| invalid_time(input))?;
    let minute: i64 = if parts.len() == 2 {
        parts[1].parse().map_err(|_| invalid_time(input))?
    } else {
        0
    };
    if !(0..=59).contains(&minute) {
        return Err(invalid_time(input));
    }
    let hour = match meridiem {
        Some(is_am) => {
            if !(1..=12).contains(&hour_raw) {
                return Err(invalid_time(input));
            }
            if is_am {
                if hour_raw == 12 {
                    0
                } else {
                    hour_raw
                }
            } else if hour_raw == 12 {
                12
            } else {
                hour_raw + 12
            }
        }
        None => {
            if !(0..=23).contains(&hour_raw) {
                return Err(invalid_time(input));
            }
            hour_raw
        }
    };
    Ok(format!("{hour:02}:{minute:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ymd(text: &str) -> String {
        normalize_date(text).unwrap()
    }

    #[test]
    fn date_formats_all_mean_the_same_day() {
        for input in [
            "2026-12-15",
            "15/12/2026",
            "15-12-2026",
            "15.12.2026",
            "2026/12/15",
            "20261215",
            "15 Dec 2026",
            "15 December 2026",
            "Dec 15, 2026",
            "15th December 2026",
            "5/1/2026",
        ] {
            let expected = if input == "5/1/2026" {
                "2026-01-05"
            } else {
                "2026-12-15"
            };
            assert_eq!(ymd(input), expected, "input: {input}");
        }
    }

    #[test]
    fn two_digit_years_pivot_at_70() {
        assert_eq!(ymd("15/12/26"), "2026-12-15");
        assert_eq!(ymd("15/12/99"), "1999-12-15");
        assert_eq!(ymd("15 Dec 69"), "2069-12-15");
    }

    #[test]
    fn invalid_dates_rejected() {
        for input in [
            "31/02/2026",
            "2026-13-01",
            "32/01/2026",
            "hello",
            "",
            "15/2026",
        ] {
            assert!(parse_date(input).is_err(), "input: {input}");
        }
    }

    #[test]
    fn time_formats() {
        let cases = [
            ("09:00", "09:00"),
            ("9:00", "09:00"),
            ("9am", "09:00"),
            ("9:30 AM", "09:30"),
            ("2pm", "14:00"),
            ("14:00", "14:00"),
            ("12am", "00:00"),
            ("12pm", "12:00"),
            ("9.30", "09:30"),
            ("9", "09:00"),
        ];
        for (input, expected) in cases {
            assert_eq!(parse_time(input).unwrap(), expected, "input: {input}");
        }
        for input in ["25:00", "9:99", "13pm", "noonish", ""] {
            assert!(parse_time(input).is_err(), "input: {input}");
        }
    }
}
