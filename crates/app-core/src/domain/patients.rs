//! Patient registration domain. Registration stays minimal: only
//! names and sex are required; everything else can be completed later.

use crate::error::{AppError, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const BLOOD_GROUPS: [&str; 8] = ["A+", "A-", "B+", "B-", "AB+", "AB-", "O+", "O-"];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Patient {
    pub id: Uuid,
    pub patient_number: String,
    pub first_name: String,
    pub middle_name: Option<String>,
    pub last_name: String,
    pub sex: String,
    pub date_of_birth: Option<String>,
    /// True when date_of_birth was derived from a stated age because the
    /// real date is unknown (shown with a "~" and never treated as exact).
    #[serde(default)]
    pub dob_estimated: bool,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub next_of_kin: Option<String>,
    pub next_of_kin_phone: Option<String>,
    pub allergies: Option<String>,
    pub blood_group: Option<String>,
    pub chronic_conditions: Option<String>,
    /// Default company/client account for this patient's visits,
    /// if the patient belongs to one (staff dependants, school…).
    #[serde(default)]
    pub billing_account_id: Option<Uuid>,
    /// Archived (soft-hidden from lists/pickers) patients are never
    /// hard-deleted: history and references stay intact for audit.
    #[serde(default)]
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PatientInput {
    pub first_name: String,
    #[serde(default)]
    pub middle_name: Option<String>,
    pub last_name: String,
    pub sex: String,
    #[serde(default)]
    pub date_of_birth: Option<String>,
    /// Set by the form when the date was derived from a stated age.
    #[serde(default)]
    pub dob_estimated: bool,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub next_of_kin: Option<String>,
    #[serde(default)]
    pub next_of_kin_phone: Option<String>,
    #[serde(default)]
    pub allergies: Option<String>,
    #[serde(default)]
    pub blood_group: Option<String>,
    #[serde(default)]
    pub chronic_conditions: Option<String>,
    #[serde(default)]
    pub billing_account_id: Option<Uuid>,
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

fn required(value: &str, field: &str, max: usize) -> Result<String> {
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        return Err(AppError::validation(format!("{field} is required")));
    }
    if trimmed.chars().count() > max {
        return Err(AppError::validation(format!(
            "{field} must be at most {max} characters"
        )));
    }
    Ok(trimmed)
}

/// Validate/normalize input. Returns the cleaned fields to store.
pub fn validate(input: &PatientInput) -> Result<PatientInput> {
    let dob_raw = clean(&input.date_of_birth, "date of birth", 20)?;
    let dob = match &dob_raw {
        Some(raw) => Some(crate::domain::dates::normalize_date(raw).map_err(|_| {
            AppError::validation(
                "date of birth must be a valid date (e.g. 2026-12-15 or 15/12/2026)",
            )
        })?),
        None => None,
    };
    let blood = clean(&input.blood_group, "blood group", 3)?;
    if let Some(group) = &blood {
        if !BLOOD_GROUPS.contains(&group.to_uppercase().as_str()) {
            return Err(AppError::validation(format!(
                "blood group must be one of {}",
                BLOOD_GROUPS.join(", ")
            )));
        }
    }
    Ok(PatientInput {
        first_name: required(&input.first_name, "first name", 100)?,
        middle_name: clean(&input.middle_name, "middle name", 100)?,
        last_name: required(&input.last_name, "last name", 100)?,
        sex: required(&input.sex, "sex", 20)?,
        date_of_birth: dob,
        // An estimate only makes sense alongside a date.
        dob_estimated: input.dob_estimated && input.date_of_birth.is_some(),
        phone: clean(&input.phone, "phone", 30)?,
        address: clean(&input.address, "address", 300)?,
        next_of_kin: clean(&input.next_of_kin, "next of kin", 100)?,
        next_of_kin_phone: clean(&input.next_of_kin_phone, "next of kin phone", 30)?,
        allergies: clean(&input.allergies, "allergies", 500)?,
        blood_group: blood.map(|g| g.to_uppercase()),
        chronic_conditions: clean(&input.chronic_conditions, "chronic conditions", 500)?,
        // Existence/activity is checked by the service (needs the DB).
        billing_account_id: input.billing_account_id,
    })
}

impl Patient {
    pub fn full_name(&self) -> String {
        match &self.middle_name {
            Some(middle) if !middle.is_empty() => {
                format!("{} {} {}", self.first_name, middle, self.last_name)
            }
            _ => format!("{} {}", self.first_name, self.last_name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> PatientInput {
        PatientInput {
            first_name: " Jane ".into(),
            last_name: "Doe".into(),
            sex: "F".into(),
            ..Default::default()
        }
    }

    #[test]
    fn minimal_registration_is_valid() {
        let cleaned = validate(&input()).unwrap();
        assert_eq!(cleaned.first_name, "Jane");
        assert_eq!(cleaned.phone, None);
    }

    #[test]
    fn names_are_required() {
        let mut bad = input();
        bad.first_name = "  ".into();
        assert!(validate(&bad).is_err());
    }

    #[test]
    fn bad_dob_and_blood_group_rejected() {
        let mut bad = input();
        bad.date_of_birth = Some("31/02/1990".into());
        assert!(validate(&bad).is_err());
        let mut bad = input();
        bad.blood_group = Some("X+".into());
        assert!(validate(&bad).is_err());
    }
}
