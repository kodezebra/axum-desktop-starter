//! Encounters and the clinical record attached to one visit:
//! appointments, queue, vitals, SOAP notes, diagnoses.

use crate::domain::patients::Patient;
use crate::domain::pharmacy::PrescriptionView;
use crate::error::{AppError, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// Queue / appointment / encounter / note statuses (validated on the host).
pub const QUEUE_WAITING: &str = "WAITING";
/// Vitals (+ optional chief complaint) recorded at the
/// reception/nurse station; the encounter is still only created
/// when the clinician starts the visit.
pub const QUEUE_TRIAGED: &str = "TRIAGED";
pub const QUEUE_CALLED: &str = "CALLED";
pub const QUEUE_IN_PROGRESS: &str = "IN_PROGRESS";
pub const QUEUE_COMPLETED: &str = "COMPLETED";
pub const QUEUE_CANCELLED: &str = "CANCELLED";
pub const QUEUE_NO_SHOW: &str = "NO_SHOW";
pub const QUEUE_STATUSES: [&str; 7] = [
    QUEUE_WAITING,
    QUEUE_TRIAGED,
    QUEUE_CALLED,
    QUEUE_IN_PROGRESS,
    QUEUE_COMPLETED,
    QUEUE_CANCELLED,
    QUEUE_NO_SHOW,
];

pub const APPT_BOOKED: &str = "BOOKED";
pub const APPT_CHECKED_IN: &str = "CHECKED_IN";
pub const APPT_CANCELLED: &str = "CANCELLED";
pub const APPT_COMPLETED: &str = "COMPLETED";

pub const ENCOUNTER_IN_PROGRESS: &str = "IN_PROGRESS";
pub const ENCOUNTER_CLOSED: &str = "CLOSED";
pub const NOTE_DRAFT: &str = "DRAFT";
pub const NOTE_SIGNED: &str = "SIGNED";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Appointment {
    pub id: Uuid,
    pub patient_id: Uuid,
    pub appointment_date: String,
    pub appointment_time: Option<String>,
    pub reason: Option<String>,
    pub status: String,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Appointment row with the patient identity the appointments screen needs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppointmentView {
    #[serde(flatten)]
    pub appointment: Appointment,
    pub patient_number: String,
    pub patient_name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AppointmentInput {
    pub patient_id: Uuid,
    /// ISO date `YYYY-MM-DD`.
    pub appointment_date: String,
    #[serde(default)]
    pub appointment_time: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueueEntry {
    pub id: Uuid,
    pub patient_id: Uuid,
    pub encounter_id: Option<Uuid>,
    pub queue_date: String,
    pub department: String,
    pub priority: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub called_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Queue row with the patient identity the queue screen needs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueueEntryView {
    #[serde(flatten)]
    pub entry: QueueEntry,
    pub patient_number: String,
    pub patient_name: String,
    /// Patient allergies free text, surfaced so the queue can flag them.
    #[serde(default)]
    pub allergies: Option<String>,
    /// Latest triage reading for this visit, e.g. "36.8° · 120/80 · 72".
    #[serde(default)]
    pub vitals_summary: Option<String>,
    #[serde(default)]
    pub vitals_recorded_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub chief_complaint: Option<String>,
    #[serde(default)]
    pub pending_lab_count: i64,
    #[serde(default)]
    pub completed_lab_count: i64,
    #[serde(default)]
    pub invoice_id: Option<Uuid>,
    #[serde(default)]
    pub invoice_status: Option<String>,
    #[serde(default)]
    pub invoice_balance: Option<i64>,
    #[serde(default)]
    pub has_billing_account: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct QueueInput {
    pub patient_id: Uuid,
    #[serde(default)]
    pub appointment_id: Option<Uuid>,
    #[serde(default)]
    pub department: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Encounter {
    pub id: Uuid,
    pub patient_id: Uuid,
    pub encounter_number: String,
    pub encounter_type: String,
    pub status: String,
    pub clinician_id: Option<String>,
    pub started_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Vitals {
    pub id: Uuid,
    pub encounter_id: Uuid,
    pub recorded_by: Option<String>,
    pub temperature: Option<f64>,
    pub blood_pressure_systolic: Option<i64>,
    pub blood_pressure_diastolic: Option<i64>,
    pub pulse: Option<i64>,
    pub respiratory_rate: Option<i64>,
    pub spo2: Option<i64>,
    pub weight: Option<f64>,
    pub height: Option<f64>,
    pub blood_glucose: Option<f64>,
    pub pain_score: Option<i64>,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VitalsInput {
    #[serde(default)]
    pub temperature: Option<f64>,
    #[serde(default)]
    pub blood_pressure_systolic: Option<i64>,
    #[serde(default)]
    pub blood_pressure_diastolic: Option<i64>,
    #[serde(default)]
    pub pulse: Option<i64>,
    #[serde(default)]
    pub respiratory_rate: Option<i64>,
    #[serde(default)]
    pub spo2: Option<i64>,
    #[serde(default)]
    pub weight: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    #[serde(default)]
    pub blood_glucose: Option<f64>,
    #[serde(default)]
    pub pain_score: Option<i64>,
}

impl VitalsInput {
    pub fn validate(&self) -> Result<()> {
        let in_range = |value: Option<f64>, lo: f64, hi: f64, name: &str| -> Result<()> {
            match value {
                Some(v) if v < lo || v > hi => {
                    Err(AppError::validation(format!("{name} out of range")))
                }
                _ => Ok(()),
            }
        };
        in_range(self.temperature, 25.0, 45.0, "temperature")?;
        in_range(self.spo2.map(|v| v as f64), 0.0, 100.0, "spo2")?;
        in_range(self.weight, 0.1, 500.0, "weight")?;
        in_range(self.height, 10.0, 300.0, "height")?;
        in_range(self.blood_glucose, 0.1, 100.0, "blood glucose")?;
        if let (Some(s), Some(d)) = (self.blood_pressure_systolic, self.blood_pressure_diastolic) {
            if s <= 0 || d <= 0 || s < d {
                return Err(AppError::validation(
                    "blood pressure systolic must be >= diastolic",
                ));
            }
        }
        for (value, name) in [
            (self.pain_score, "pain score"),
            (self.pulse, "pulse"),
            (self.respiratory_rate, "respiratory rate"),
        ] {
            if let Some(v) = value {
                if v < 0 {
                    return Err(AppError::validation(format!("{name} cannot be negative")));
                }
            }
        }
        if self.pain_score.is_some_and(|v| v > 10) {
            return Err(AppError::validation("pain score must be at most 10"));
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.temperature.is_none()
            && self.blood_pressure_systolic.is_none()
            && self.blood_pressure_diastolic.is_none()
            && self.pulse.is_none()
            && self.respiratory_rate.is_none()
            && self.spo2.is_none()
            && self.weight.is_none()
            && self.height.is_none()
            && self.blood_glucose.is_none()
            && self.pain_score.is_none()
    }
}

/// Vitals taken at triage (reception/nurse station) against a queue
/// entry, before any encounter exists. When the clinician starts
/// the visit, these rows are copied into `vitals` under the new
/// encounter (same id/timestamps) and `encounter_id` is stamped
/// here as the transfer breadcrumb.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TriageVitals {
    pub id: Uuid,
    pub queue_id: Uuid,
    pub encounter_id: Option<Uuid>,
    pub chief_complaint: Option<String>,
    pub recorded_by: Option<String>,
    pub temperature: Option<f64>,
    pub blood_pressure_systolic: Option<i64>,
    pub blood_pressure_diastolic: Option<i64>,
    pub pulse: Option<i64>,
    pub respiratory_rate: Option<i64>,
    pub spo2: Option<i64>,
    pub weight: Option<f64>,
    pub height: Option<f64>,
    pub blood_glucose: Option<f64>,
    pub pain_score: Option<i64>,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TriageVitalsInput {
    #[serde(default)]
    pub chief_complaint: Option<String>,
    #[serde(flatten)]
    pub vitals: VitalsInput,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClinicalNote {
    pub id: Uuid,
    pub encounter_id: Uuid,
    pub author_id: Option<String>,
    pub subjective: String,
    pub objective: String,
    pub assessment: String,
    pub plan: String,
    /// Structured note sections (client's note book headings), kept
    /// alongside the composed subjective/objective text above.
    #[serde(default)]
    pub chief_complaint: String,
    #[serde(default, alias = "hpi")]
    pub hpc: String,
    #[serde(default)]
    pub ros: String,
    #[serde(default)]
    pub exam_general: String,
    #[serde(default)]
    pub exam_local: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub signed_at: Option<DateTime<Utc>>,
}

/// A clinician's personal note abbreviation (SmartPhrase-lite): typing
/// `.<abbreviation>` + Space/Enter in a SOAP field expands to `expansion`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NotePhrase {
    pub id: Uuid,
    pub user_id: String,
    pub abbreviation: String,
    pub expansion: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NotePhraseInput {
    pub abbreviation: String,
    pub expansion: String,
}

/// Clinic-configurable normal ranges for vitals. A value outside its
/// range flags amber on entry (SpO₂ far below range flags red).
/// Stored as `vitals_<name>_low/_high` app_settings keys.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VitalsDefaults {
    pub temp_low: f64,
    pub temp_high: f64,
    pub systolic_low: f64,
    pub systolic_high: f64,
    pub diastolic_low: f64,
    pub diastolic_high: f64,
    pub pulse_low: f64,
    pub pulse_high: f64,
    pub resp_low: f64,
    pub resp_high: f64,
    pub spo2_low: f64,
    pub spo2_high: f64,
    pub glucose_low: f64,
    pub glucose_high: f64,
    /// Pain scale is 0-10; flag at or above this score.
    pub pain_high: f64,
}

impl Default for VitalsDefaults {
    fn default() -> Self {
        Self {
            temp_low: 36.5,
            temp_high: 37.5,
            systolic_low: 90.0,
            systolic_high: 120.0,
            diastolic_low: 60.0,
            diastolic_high: 80.0,
            pulse_low: 60.0,
            pulse_high: 100.0,
            resp_low: 12.0,
            resp_high: 20.0,
            spo2_low: 94.0,
            spo2_high: 100.0,
            glucose_low: 70.0,
            glucose_high: 140.0,
            pain_high: 7.0,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ClinicalNoteInput {
    #[serde(default)]
    pub subjective: String,
    #[serde(default)]
    pub objective: String,
    #[serde(default)]
    pub assessment: String,
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub chief_complaint: String,
    #[serde(default, alias = "hpi")]
    pub hpc: String,
    #[serde(default)]
    pub ros: String,
    #[serde(default)]
    pub exam_general: String,
    #[serde(default)]
    pub exam_local: String,
}

impl ClinicalNoteInput {
    pub fn validate(&self) -> Result<()> {
        for (value, name) in [
            (&self.subjective, "subjective"),
            (&self.objective, "objective"),
            (&self.assessment, "assessment"),
            (&self.plan, "plan"),
            (&self.chief_complaint, "chief complaint"),
            (&self.hpc, "hpc"),
            (&self.ros, "review of systems"),
            (&self.exam_general, "general examination"),
            (&self.exam_local, "local examination"),
        ] {
            if value.chars().count() > 20_000 {
                return Err(AppError::validation(format!(
                    "{name} is too long (max 20000 characters)"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Diagnosis {
    pub id: Uuid,
    pub encounter_id: Uuid,
    /// WHO ICD-10 code, or `None` when the clinician saved the
    /// diagnosis without knowing/using a code (free text only).
    pub icd10_code: Option<String>,
    pub description: String,
    pub diagnosis_type: String,
    /// Catalogue entry this diagnosis was picked/created from, if any.
    #[serde(default)]
    pub catalogue_id: Option<Uuid>,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiagnosisInput {
    /// Optional: omit when the code is not known. The description
    /// is always required and is what gets stored either way.
    #[serde(default)]
    pub icd10_code: Option<String>,
    pub description: String,
    #[serde(default)]
    pub diagnosis_type: Option<String>,
    /// Set when the clinician picked a catalogue entry; the host
    /// snapshots that entry's code/description server-side.
    #[serde(default)]
    pub catalogue_id: Option<Uuid>,
    /// Also save this (possibly uncoded) diagnosis to the reusable
    /// catalogue so it is searchable next time. Requires `category`.
    #[serde(default)]
    pub save_to_catalogue: bool,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub subcategory: Option<String>,
}

/// Certainty/status types offered in the consultation form, plus the
/// legacy PRIMARY/SECONDARY values already stored in older databases.
pub const DIAGNOSIS_TYPES: [&str; 5] = [
    "PROVISIONAL",
    "CONFIRMED",
    "DIFFERENTIAL",
    "PRIMARY",
    "SECONDARY",
];

/// Everything the consultation workspace shows for one encounter.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EncounterDetail {
    pub encounter: Encounter,
    pub patient: Patient,
    pub vitals: Vec<Vitals>,
    pub notes: Vec<ClinicalNote>,
    pub diagnoses: Vec<Diagnosis>,
    /// Full prescription views (items included) so the workspace can
    /// show medicine names/doses instead of bare prescription numbers.
    pub prescriptions: Vec<PrescriptionView>,
    /// Laboratory order views placed on this encounter (test name
    /// snapshots included; may be empty).
    #[serde(default)]
    pub lab_orders: Vec<crate::domain::laboratory::LabOrderView>,
    /// Latest chief complaint captured at triage for this visit.
    #[serde(default)]
    pub triage_complaint: Option<String>,
}

/// Daily operational exceptions (no dashboard clutter).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DashboardSummary {
    pub waiting_today: i64,
    pub in_progress_today: i64,
    pub encounters_today: i64,
    pub pending_prescriptions: i64,
    pub pending_lab_orders: i64,
    pub unpaid_invoices: i64,
    pub outstanding_ugx: i64,
    pub expiring_batches_30d: i64,
    pub low_stock_medicines: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vitals_ranges_checked() {
        let mut v = VitalsInput {
            temperature: Some(37.0),
            pain_score: Some(11),
            ..Default::default()
        };
        assert!(v.validate().is_err());
        v.pain_score = Some(5);
        assert!(v.validate().is_ok());
        let bad_bp = VitalsInput {
            blood_pressure_systolic: Some(80),
            blood_pressure_diastolic: Some(120),
            ..Default::default()
        };
        assert!(bad_bp.validate().is_err());
    }
}
