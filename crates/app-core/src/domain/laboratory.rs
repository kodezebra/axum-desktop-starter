//! Laboratory: local-first test catalogue (LOINC optional), orders,
//! specimen accessioning, results with snapshotted ranges/flags.
//! Staff define tests in plain words; codes/units/ranges are fixed in
//! the catalogue once, then locked at entry so trends stay honest.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const VALUE_NUMERIC: &str = "NUMERIC";
pub const VALUE_CODED: &str = "CODED";
pub const VALUE_TEXT: &str = "TEXT";
pub const VALUE_PANEL: &str = "PANEL";
pub const VALUE_TYPES: [&str; 4] = [VALUE_NUMERIC, VALUE_CODED, VALUE_TEXT, VALUE_PANEL];

/// Tube types printed at the top of the paper request form.
pub const TUBE_EDTA: &str = "EDTA - Purple Top";
pub const TUBE_PLAIN: &str = "Plain - Red Top";
pub const TUBE_FLUORIDE: &str = "Fluoride - Gray Top";
pub const TUBE_CITRATE: &str = "Citrate - Blue Top";
pub const TUBE_TYPES: [&str; 5] = [TUBE_EDTA, TUBE_PLAIN, TUBE_FLUORIDE, TUBE_CITRATE, "Other"];

pub const ORDER_ORDERED: &str = "ORDERED";
pub const ORDER_IN_PROGRESS: &str = "IN_PROGRESS";
pub const ORDER_COMPLETED: &str = "COMPLETED";
pub const ORDER_CANCELLED: &str = "CANCELLED";
pub const ORDER_STATUSES: [&str; 4] = [
    ORDER_ORDERED,
    ORDER_IN_PROGRESS,
    ORDER_COMPLETED,
    ORDER_CANCELLED,
];

pub const RESULT_PRELIMINARY: &str = "PRELIMINARY";
pub const RESULT_VERIFIED: &str = "VERIFIED";
pub const RESULT_AMENDED: &str = "AMENDED";

pub const PRIORITIES: [&str; 3] = ["ROUTINE", "STAT", "URGENT"];
pub const SAMPLE_CONDITIONS: [&str; 2] = ["ACCEPTABLE", "REJECTED"];

/// Interpretation flags (FHIR Observation.interpretation-compatible).
pub const FLAG_NORMAL: &str = "N";
pub const FLAG_LOW: &str = "L";
pub const FLAG_HIGH: &str = "H";
pub const FLAG_CRITICAL_LOW: &str = "LL";
pub const FLAG_CRITICAL_HIGH: &str = "HH";
pub const FLAG_ABNORMAL: &str = "A";
pub const FLAG_POSITIVE: &str = "POS";
pub const FLAG_NEGATIVE: &str = "NEG";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabTest {
    pub id: Uuid,
    /// Stable local identity (never reused); LOINC stays optional.
    pub local_code: String,
    pub display_name: String,
    #[serde(default)]
    pub synonyms: Option<String>,
    pub category: String,
    pub specimen_type: String,
    #[serde(default)]
    pub tube_type: Option<String>,
    #[serde(default)]
    pub loinc_code: Option<String>,
    pub value_type: String,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub ref_low: Option<f64>,
    #[serde(default)]
    pub ref_high: Option<f64>,
    #[serde(default)]
    pub ref_text: Option<String>,
    #[serde(default)]
    pub critical_low: Option<f64>,
    #[serde(default)]
    pub critical_high: Option<f64>,
    /// Coded choices (value types CODED only), stored as JSON arrays.
    #[serde(default)]
    pub allowed_values: Vec<String>,
    #[serde(default)]
    pub normal_values: Vec<String>,
    #[serde(default)]
    pub plain_explanation: Option<String>,
    /// Per-test quick-comment pill phrases (suggested inserts, never
    /// auto-appended). Stored as a JSON array; empty = none defined.
    #[serde(default)]
    pub quick_comments: Vec<String>,
    pub price_ugx: i64,
    pub is_panel: bool,
    #[serde(default)]
    pub is_component_only: bool,
    pub is_active: bool,
    pub is_seeded: bool,
    pub created_at: DateTime<Utc>,
}

/// A catalogue test plus its panel components (empty for singles).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabTestDetail {
    #[serde(flatten)]
    pub test: LabTest,
    #[serde(default)]
    pub components: Vec<LabTest>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LabTestInput {
    pub display_name: String,
    #[serde(default)]
    pub synonyms: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub specimen_type: Option<String>,
    #[serde(default)]
    pub tube_type: Option<String>,
    /// Optional. Never required to create or use a test.
    #[serde(default)]
    pub loinc_code: Option<String>,
    #[serde(default)]
    pub value_type: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub ref_low: Option<f64>,
    #[serde(default)]
    pub ref_high: Option<f64>,
    #[serde(default)]
    pub ref_text: Option<String>,
    #[serde(default)]
    pub critical_low: Option<f64>,
    #[serde(default)]
    pub critical_high: Option<f64>,
    #[serde(default)]
    pub allowed_values: Vec<String>,
    #[serde(default)]
    pub normal_values: Vec<String>,
    #[serde(default)]
    pub plain_explanation: Option<String>,
    #[serde(default)]
    pub quick_comments: Vec<String>,
    #[serde(default)]
    pub price_ugx: i64,
    /// Panel components (required when value_type is PANEL).
    #[serde(default)]
    pub component_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabOrder {
    pub id: Uuid,
    pub order_number: String,
    /// Denormalized from the encounter when one is linked.
    pub patient_id: Uuid,
    #[serde(default)]
    pub encounter_id: Option<Uuid>,
    #[serde(default)]
    pub ordered_by: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    pub priority: String,
    pub status: String,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub critical_notified_to: Option<String>,
    #[serde(default)]
    pub critical_notified_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub verified_by: Option<String>,
    #[serde(default)]
    pub verified_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub charged_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabOrderItem {
    pub id: Uuid,
    pub order_id: Uuid,
    pub test_id: Uuid,
    pub display_name_snapshot: String,
    pub local_code_snapshot: String,
    #[serde(default)]
    pub category_snapshot: Option<String>,
    #[serde(default)]
    pub specimen_type_snapshot: Option<String>,
    #[serde(default)]
    pub tube_type_snapshot: Option<String>,
    pub price_snapshot: i64,
    pub sort_order: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabSample {
    pub id: Uuid,
    pub accession_number: String,
    pub order_id: Uuid,
    pub specimen_type: String,
    #[serde(default)]
    pub tube_type: Option<String>,
    #[serde(default)]
    pub collected_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub received_at: Option<DateTime<Utc>>,
    pub condition: String,
    pub status: String,
    #[serde(default)]
    pub received_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabResult {
    pub id: Uuid,
    pub order_id: Uuid,
    pub order_item_id: Uuid,
    pub patient_id: Uuid,
    pub component_test_id: Uuid,
    #[serde(default)]
    pub sample_id: Option<Uuid>,
    pub display_name_snapshot: String,
    #[serde(default)]
    pub value_numeric: Option<f64>,
    #[serde(default)]
    pub value_text: Option<String>,
    #[serde(default)]
    pub value_code: Option<String>,
    #[serde(default)]
    pub unit_snapshot: Option<String>,
    #[serde(default)]
    pub ref_low_snapshot: Option<f64>,
    #[serde(default)]
    pub ref_high_snapshot: Option<f64>,
    #[serde(default)]
    pub ref_text_snapshot: Option<String>,
    pub flag: String,
    pub flag_label: String,
    pub status: String,
    #[serde(default)]
    pub entered_by: Option<String>,
    #[serde(default)]
    pub verified_by: Option<String>,
    #[serde(default)]
    pub verified_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub supersedes_id: Option<Uuid>,
    #[serde(default)]
    pub amendment_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CreateLabOrderInput {
    pub patient_id: Uuid,
    /// Optional: walk-in lab orders may have no open encounter yet.
    #[serde(default)]
    pub encounter_id: Option<Uuid>,
    pub test_ids: Vec<Uuid>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SampleInput {
    #[serde(default)]
    pub specimen_type: Option<String>,
    #[serde(default)]
    pub tube_type: Option<String>,
    #[serde(default)]
    pub collected_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub received_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub condition: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ResultInput {
    pub component_test_id: Uuid,
    #[serde(default)]
    pub sample_id: Option<Uuid>,
    #[serde(default)]
    pub value_numeric: Option<f64>,
    #[serde(default)]
    pub value_text: Option<String>,
    #[serde(default)]
    pub value_code: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VerifyLabOrderInput {
    #[serde(default)]
    pub comment: Option<String>,
    /// Required when any verified result is critical (HH/LL).
    #[serde(default)]
    pub critical_notified_to: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AmendResultInput {
    pub reason: String,
    #[serde(default)]
    pub sample_id: Option<Uuid>,
    #[serde(default)]
    pub value_numeric: Option<f64>,
    #[serde(default)]
    pub value_text: Option<String>,
    #[serde(default)]
    pub value_code: Option<String>,
}

/// One order with everything the lab bench and chart review screens
/// need: items, samples, expanded components, and live results.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabOrderView {
    pub order: LabOrder,
    /// Verifying user's display name (staff full name, else username).
    #[serde(default)]
    pub verified_by_name: Option<String>,
    pub patient_number: String,
    pub patient_name: String,
    #[serde(default)]
    pub encounter_number: Option<String>,
    pub items: Vec<LabOrderItem>,
    pub samples: Vec<LabSample>,
    /// Every result row to enter (panel components expanded).
    pub tests: Vec<LabTest>,
    /// Live results (AMENDED/superseded rows excluded).
    pub results: Vec<LabResult>,
}

/// Lite worklist row: order + patient labels + counts, without the
/// expanded items/samples/tests/results of the full bench view.
/// List endpoints return this; [`LabOrderView`] stays for single orders.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LabOrderSummary {
    pub order: LabOrder,
    pub patient_number: String,
    pub patient_name: String,
    #[serde(default)]
    pub encounter_number: Option<String>,
    pub item_count: i64,
    pub sample_count: i64,
    pub result_count: i64,
    #[serde(default)]
    pub invoice_status: Option<String>,
    #[serde(default)]
    pub invoice_balance: Option<i64>,
    #[serde(default)]
    pub has_billing_account: bool,
}

pub use crate::domain::laboratory_rules::{
    compute_flag, is_critical, validate_lab_order, validate_lab_test,
};
