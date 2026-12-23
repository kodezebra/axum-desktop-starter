//! Facility-side reference configuration.
//!
//! Standard entries live in the reference library; a facility can only
//! override how they appear and whether they are enabled, and can add
//! its own entries through the existing local catalogue tables
//! (`is_seeded = 0`). Nothing here ever modifies the standard library.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Reference categories the facility layer can configure.
pub const REFERENCE_KINDS: [&str; 6] = [
    "diagnosis",
    "lab_test",
    "medicine",
    "dose_template",
    "unit",
    "term",
];

pub fn is_known_kind(kind: &str) -> bool {
    REFERENCE_KINDS.contains(&kind)
}

/// One facility override of a standard reference entry.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FacilityReferenceEntry {
    pub id: Uuid,
    pub kind: String,
    pub standard_ref_id: String,
    pub enabled: bool,
    pub display_name_override: Option<String>,
    pub description_override: Option<String>,
    /// Category-specific configuration (units, ranges, prescribing
    /// defaults...), kept as JSON so one table serves every kind.
    pub settings: serde_json::Value,
    pub updated_by: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FacilityReferenceInput {
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub display_name_override: Option<String>,
    #[serde(default)]
    pub description_override: Option<String>,
    #[serde(default)]
    pub settings: Option<serde_json::Value>,
}

fn default_enabled() -> bool {
    true
}

/// One merged search result. Screens get a single list and do not need
/// to resolve where an entry came from; `origin`/`overridden` exist for
/// the management UI's filters.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceHit {
    pub id: String,
    pub kind: String,
    pub code: Option<String>,
    pub title: String,
    pub subtitle: Option<String>,
    /// `standard` or `custom` (a facility override keeps `standard`
    /// and sets `overridden`).
    pub origin: String,
    pub enabled: bool,
    pub overridden: bool,
    pub deprecated: bool,
}

/// Facility-validated reference interval for a local laboratory test.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabReferenceInterval {
    pub id: Uuid,
    pub lab_test_id: Uuid,
    pub age_min_months: Option<i64>,
    pub age_max_months: Option<i64>,
    pub sex: String,
    pub population: String,
    pub method: String,
    pub unit: Option<String>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub text: Option<String>,
    pub critical_low: Option<f64>,
    pub critical_high: Option<f64>,
    pub source: String,
    pub active: bool,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LabReferenceIntervalInput {
    #[serde(default)]
    pub age_min_months: Option<i64>,
    #[serde(default)]
    pub age_max_months: Option<i64>,
    #[serde(default)]
    pub sex: Option<String>,
    #[serde(default)]
    pub population: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub low: Option<f64>,
    #[serde(default)]
    pub high: Option<f64>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub critical_low: Option<f64>,
    #[serde(default)]
    pub critical_high: Option<f64>,
}
