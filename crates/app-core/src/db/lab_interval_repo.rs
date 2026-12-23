//! Facility reference intervals for local laboratory tests.
//!
//! Ranges can be narrowed by age, sex, population, method and unit. The
//! resolver picks the most specific applicable row; the chosen values are
//! snapshotted on the result, so later catalogue edits never rewrite
//! history.

use crate::db::support::parse_time;
use crate::domain::laboratory::LabTest;
use crate::domain::reference::{LabReferenceInterval, LabReferenceIntervalInput};
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const COLUMNS: &str = "id, lab_test_id, age_min_months, age_max_months, sex, population, \
    method, unit, low, high, text, critical_low, critical_high, source, active, \
    created_by, created_at";

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}

fn row_to_interval(row: &rusqlite::Row<'_>) -> rusqlite::Result<LabReferenceInterval> {
    Ok(LabReferenceInterval {
        id: parse_uuid(row.get(0)?),
        lab_test_id: parse_uuid(row.get(1)?),
        age_min_months: row.get(2)?,
        age_max_months: row.get(3)?,
        sex: row.get(4)?,
        population: row.get(5)?,
        method: row.get(6)?,
        unit: row.get(7)?,
        low: row.get(8)?,
        high: row.get(9)?,
        text: row.get(10)?,
        critical_low: row.get(11)?,
        critical_high: row.get(12)?,
        source: row.get(13)?,
        active: row.get::<_, i64>(14)? != 0,
        created_by: row.get(15)?,
        created_at: parse_time(row.get(16)?),
    })
}

pub fn list(conn: &Connection, lab_test_id: Uuid) -> Result<Vec<LabReferenceInterval>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM lab_reference_intervals
         WHERE lab_test_id = ?1 AND active = 1
         ORDER BY sex DESC, age_min_months, id"
    ))?;
    let rows = stmt.query_map(params![lab_test_id.to_string()], row_to_interval)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn insert(
    conn: &Connection,
    lab_test_id: Uuid,
    input: &LabReferenceIntervalInput,
    actor: &str,
) -> Result<LabReferenceInterval> {
    validate(input)?;
    let id = Uuid::new_v4();
    let now = chrono::Utc::now();
    conn.execute(
        &format!(
            "INSERT INTO lab_reference_intervals ({COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                     'FACILITY', 1, ?14, ?15)"
        ),
        params![
            id.to_string(),
            lab_test_id.to_string(),
            input.age_min_months,
            input.age_max_months,
            input.sex.clone().unwrap_or_default().trim().to_uppercase(),
            input.population.clone().unwrap_or_default().trim(),
            input.method.clone().unwrap_or_default().trim(),
            input.unit.clone().map(|u| u.trim().to_string()).filter(|u| !u.is_empty()),
            input.low,
            input.high,
            input.text.clone().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()),
            input.critical_low,
            input.critical_high,
            actor,
            now.to_rfc3339()
        ],
    )?;
    require(conn, id)
}

pub fn require(conn: &Connection, id: Uuid) -> Result<LabReferenceInterval> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM lab_reference_intervals WHERE id = ?1"),
        params![id.to_string()],
        row_to_interval,
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("reference interval not found"))
}

/// Soft-remove: intervals are never deleted (results may snapshot them).
pub fn deactivate(conn: &Connection, id: Uuid) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE lab_reference_intervals SET active = 0 WHERE id = ?1 AND active = 1",
        params![id.to_string()],
    )?;
    Ok(changed > 0)
}

fn validate(input: &LabReferenceIntervalInput) -> Result<()> {
    if input.low.is_none()
        && input.high.is_none()
        && input.text.as_deref().unwrap_or("").trim().is_empty()
        && input.critical_low.is_none()
        && input.critical_high.is_none()
    {
        return Err(AppError::validation(
            "an interval needs a low/high limit, text, or a critical threshold",
        ));
    }
    if let (Some(low), Some(high)) = (input.low, input.high) {
        if low > high {
            return Err(AppError::validation("low must not exceed high"));
        }
    }
    if let (Some(min), Some(max)) = (input.age_min_months, input.age_max_months) {
        if min > max {
            return Err(AppError::validation(
                "age minimum must not exceed age maximum",
            ));
        }
    }
    if input.age_min_months.is_some_and(|m| m < 0) {
        return Err(AppError::validation("age must not be negative"));
    }
    Ok(())
}

/// The interval chosen for one patient, with the exact values that will be
/// snapshotted on the result.
#[derive(Clone, Debug)]
pub struct ResolvedInterval {
    pub id: Uuid,
    pub unit: Option<String>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub text: Option<String>,
    pub critical_low: Option<f64>,
    pub critical_high: Option<f64>,
}

fn sex_matches(interval: &str, patient: &str) -> bool {
    let interval = interval.trim().to_uppercase();
    let patient = patient.trim().to_uppercase();
    if interval.is_empty() {
        return true;
    }
    if patient.is_empty() {
        return false;
    }
    let patient = match patient.as_str() {
        "MALE" => "M",
        "FEMALE" => "F",
        other => other,
    };
    interval.starts_with(patient) || patient.starts_with(&interval)
}

fn age_matches(min: Option<i64>, max: Option<i64>, age_months: Option<i64>) -> bool {
    match age_months {
        Some(age) => min.is_none_or(|m| age >= m) && max.is_none_or(|m| age < m),
        // Unknown age: only intervals without age limits apply.
        None => min.is_none() && max.is_none(),
    }
}

/// Most specific active interval applicable to the patient. Sex-specific
/// beats generic, then the narrowest age band wins.
pub fn resolve(
    conn: &Connection,
    test: &LabTest,
    patient_sex: &str,
    age_months: Option<i64>,
) -> Result<Option<ResolvedInterval>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, unit, low, high, text, critical_low, critical_high,
                sex, age_min_months, age_max_months
         FROM lab_reference_intervals
         WHERE lab_test_id = ?1 AND active = 1
         ORDER BY (sex != '') DESC,
                  (age_min_months IS NULL) ASC,
                  (coalesce(age_max_months, 100000) - coalesce(age_min_months, 0)) ASC,
                  id",
    )?;
    let rows = stmt.query_map(params![test.id.to_string()], |row| {
        Ok((
            ResolvedInterval {
                id: parse_uuid(row.get(0)?),
                unit: row.get(1)?,
                low: row.get(2)?,
                high: row.get(3)?,
                text: row.get(4)?,
                critical_low: row.get(5)?,
                critical_high: row.get(6)?,
            },
            row.get::<_, String>(7)?,
            row.get::<_, Option<i64>>(8)?,
            row.get::<_, Option<i64>>(9)?,
        ))
    })?;
    for row in rows {
        let (interval, sex, min, max) = row?;
        if sex_matches(&sex, patient_sex) && age_matches(min, max, age_months) {
            return Ok(Some(interval));
        }
    }
    Ok(None)
}

/// Age in whole months from a stored date of birth.
pub fn age_months(dob: &str) -> Option<i64> {
    use chrono::Datelike;
    let born = crate::domain::dates::parse_date(dob).ok()?;
    let today = chrono::Local::now().date_naive();
    if born > today {
        return None;
    }
    Some(
        ((today.year() - born.year()) * 12 + today.month() as i32 - born.month() as i32) as i64,
    )
}
