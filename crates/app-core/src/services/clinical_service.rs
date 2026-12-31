//! Clinical documentation on an open encounter: vitals, SOAP notes,
//! diagnoses, encounter detail/close, and the daily dashboard counts.
//! Status rules are enforced here on the host.

use crate::db::{
    diagnosis_catalog_repo, lab_repo, lab_views_repo, note_phrases_repo, patients_repo,
    prescriptions_repo, queue_repo, support, visits_repo,
};
use crate::domain::clinical::*;
use crate::domain::diagnosis_catalog::{
    normalize_code, normalize_description, search_score, DiagnosisCatalogueEntry,
    DiagnosisCatalogueInput, DIAGNOSIS_CATEGORIES, TIERS, TIER_SPECIFIC,
};
use crate::error::{AppError, Result};
use chrono::Utc;
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct ClinicalService {
    db: Arc<Mutex<Connection>>,
}

/// A validated + normalised catalogue-create payload.
struct CleanedCatalogue {
    code: Option<String>,
    description: String,
    category: String,
    subcategory: Option<String>,
    keywords: String,
    tier: String,
}

impl ClinicalService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    pub fn list_note_phrases(&self, user_id: &str) -> Result<Vec<NotePhrase>> {
        let db = self.db.lock().expect("db lock poisoned");
        note_phrases_repo::list_for_user(&db, user_id)
    }

    pub fn save_note_phrase(
        &self,
        user_id: &str,
        input: NotePhraseInput,
    ) -> Result<NotePhrase> {
        let abbreviation = input
            .abbreviation
            .trim()
            .trim_start_matches('.')
            .to_lowercase();
        if abbreviation.len() < 2
            || abbreviation.len() > 24
            || !abbreviation
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(AppError::validation(
                "abbreviation must be 2-24 letters, numbers or dashes (no leading dot needed)",
            ));
        }
        let expansion = input.expansion.trim().to_string();
        if expansion.is_empty() || expansion.chars().count() > 1000 {
            return Err(AppError::validation(
                "expansion must be 1-1000 characters",
            ));
        }
        let now = Utc::now();
        let phrase = NotePhrase {
            id: Uuid::new_v4(),
            user_id: user_id.to_string(),
            abbreviation,
            expansion,
            created_at: now,
            updated_at: now,
        };
        let db = self.db.lock().expect("db lock poisoned");
        note_phrases_repo::upsert(&db, &phrase)
    }

    pub fn delete_note_phrase(&self, user_id: &str, id: Uuid) -> Result<()> {
        let db = self.db.lock().expect("db lock poisoned");
        if !note_phrases_repo::delete_for_user(&db, id, user_id)? {
            return Err(AppError::not_found("note phrase not found"));
        }
        Ok(())
    }

    pub fn vitals_defaults(&self) -> Result<VitalsDefaults> {
        let db = self.db.lock().expect("db lock poisoned");
        let defaults = VitalsDefaults::default();
        let get = |key: &str, fallback: f64| -> f64 {
            support::get_setting(&db, key)
                .ok()
                .flatten()
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(fallback)
        };
        Ok(VitalsDefaults {
            temp_low: get("vitals_temp_low", defaults.temp_low),
            temp_high: get("vitals_temp_high", defaults.temp_high),
            systolic_low: get("vitals_systolic_low", defaults.systolic_low),
            systolic_high: get("vitals_systolic_high", defaults.systolic_high),
            diastolic_low: get("vitals_diastolic_low", defaults.diastolic_low),
            diastolic_high: get("vitals_diastolic_high", defaults.diastolic_high),
            pulse_low: get("vitals_pulse_low", defaults.pulse_low),
            pulse_high: get("vitals_pulse_high", defaults.pulse_high),
            resp_low: get("vitals_resp_low", defaults.resp_low),
            resp_high: get("vitals_resp_high", defaults.resp_high),
            spo2_low: get("vitals_spo2_low", defaults.spo2_low),
            spo2_high: get("vitals_spo2_high", defaults.spo2_high),
            glucose_low: get("vitals_glucose_low", defaults.glucose_low),
            glucose_high: get("vitals_glucose_high", defaults.glucose_high),
            pain_high: get("vitals_pain_high", defaults.pain_high),
        })
    }

    pub fn set_vitals_defaults(&self, input: &VitalsDefaults, actor: &str) -> Result<VitalsDefaults> {
        // Validate each range explicitly (low < high, finite, >= 0).
        let ranges: [(&str, f64, f64); 8] = [
            ("temperature", input.temp_low, input.temp_high),
            ("systolic", input.systolic_low, input.systolic_high),
            ("diastolic", input.diastolic_low, input.diastolic_high),
            ("pulse", input.pulse_low, input.pulse_high),
            ("resp rate", input.resp_low, input.resp_high),
            ("SpO₂", input.spo2_low, input.spo2_high),
            ("glucose", input.glucose_low, input.glucose_high),
            ("pain flag", 0.0, input.pain_high),
        ];
        for (label, low, high) in ranges {
            if !low.is_finite() || !high.is_finite() || low < 0.0 || low >= high {
                return Err(AppError::validation(format!(
                    "{label} range must have low < high (both 0 or more)"
                )));
            }
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        for (key, value) in [
            ("vitals_temp_low", input.temp_low),
            ("vitals_temp_high", input.temp_high),
            ("vitals_systolic_low", input.systolic_low),
            ("vitals_systolic_high", input.systolic_high),
            ("vitals_diastolic_low", input.diastolic_low),
            ("vitals_diastolic_high", input.diastolic_high),
            ("vitals_pulse_low", input.pulse_low),
            ("vitals_pulse_high", input.pulse_high),
            ("vitals_resp_low", input.resp_low),
            ("vitals_resp_high", input.resp_high),
            ("vitals_spo2_low", input.spo2_low),
            ("vitals_spo2_high", input.spo2_high),
            ("vitals_glucose_low", input.glucose_low),
            ("vitals_glucose_high", input.glucose_high),
            ("vitals_pain_high", input.pain_high),
        ] {
            support::set_setting(&tx, key, &value.to_string())?;
        }
        support::audit(
            &tx,
            actor,
            "VITALS_DEFAULTS_SET",
            "app_settings",
            "vitals_defaults",
            None,
        )?;
        tx.commit()?;
        Ok(input.clone())
    }

    fn require_open_encounter(conn: &Connection, encounter_id: Uuid) -> Result<Encounter> {
        let encounter = visits_repo::require_encounter(conn, encounter_id)?;
        if encounter.status != ENCOUNTER_IN_PROGRESS {
            return Err(AppError::validation("encounter is closed"));
        }
        Ok(encounter)
    }

    pub fn get_encounter(&self, id: Uuid) -> Result<Encounter> {
        let db = self.db.lock().expect("db lock poisoned");
        visits_repo::require_encounter(&db, id)
    }

    pub fn list_encounters(&self, patient_id: Uuid) -> Result<Vec<Encounter>> {
        let db = self.db.lock().expect("db lock poisoned");
        visits_repo::list_encounters_for_patient(&db, patient_id)
    }

    pub fn detail(&self, encounter_id: Uuid) -> Result<EncounterDetail> {
        let db = self.db.lock().expect("db lock poisoned");
        let encounter = visits_repo::require_encounter(&db, encounter_id)?;
        let patient = patients_repo::require(&db, encounter.patient_id)?;
        let mut prescription_views = Vec::new();
        for header in prescriptions_repo::list_for_encounter(&db, encounter_id)? {
            if let Some(view) = prescriptions_repo::get_view(&db, header.id)? {
                prescription_views.push(view);
            }
        }
        let mut lab_order_views = Vec::new();
        for header in lab_repo::list_orders_for_encounter(&db, encounter_id)? {
            if let Some(view) = lab_views_repo::get_view(&db, header.id)? {
                lab_order_views.push(view);
            }
        }
        Ok(EncounterDetail {
            vitals: visits_repo::list_vitals(&db, encounter_id)?,
            notes: visits_repo::list_notes(&db, encounter_id)?,
            diagnoses: visits_repo::list_diagnoses(&db, encounter_id)?,
            prescriptions: prescription_views,
            lab_orders: lab_order_views,
            triage_complaint: visits_repo::latest_triage_complaint(&db, encounter_id)?,
            encounter,
            patient,
        })
    }

    pub fn add_vitals(
        &self,
        encounter_id: Uuid,
        input: VitalsInput,
        actor: &str,
    ) -> Result<Vitals> {
        input.validate()?;
        if input.is_empty() {
            return Err(AppError::validation("record at least one vital sign"));
        }
        let db = self.db.lock().expect("db lock poisoned");
        Self::require_open_encounter(&db, encounter_id)?;
        let vitals = Vitals {
            id: Uuid::new_v4(),
            encounter_id,
            recorded_by: Some(actor.to_string()),
            temperature: input.temperature,
            blood_pressure_systolic: input.blood_pressure_systolic,
            blood_pressure_diastolic: input.blood_pressure_diastolic,
            pulse: input.pulse,
            respiratory_rate: input.respiratory_rate,
            spo2: input.spo2,
            weight: input.weight,
            height: input.height,
            blood_glucose: input.blood_glucose,
            pain_score: input.pain_score,
            recorded_at: Utc::now(),
        };
        visits_repo::insert_vitals(&db, &vitals)?;
        // Mirror into triage_vitals when this encounter came from a
        // queue entry, so the queue summary (which reads that table)
        // stays in step with readings recorded from Consultation.
        if let Some(entry) = queue_repo::find_queue_by_encounter(&db, encounter_id)? {
            visits_repo::insert_triage_vitals(
                &db,
                &TriageVitals {
                    id: vitals.id,
                    queue_id: entry.id,
                    encounter_id: Some(encounter_id),
                    chief_complaint: None,
                    recorded_by: vitals.recorded_by.clone(),
                    temperature: vitals.temperature,
                    blood_pressure_systolic: vitals.blood_pressure_systolic,
                    blood_pressure_diastolic: vitals.blood_pressure_diastolic,
                    pulse: vitals.pulse,
                    respiratory_rate: vitals.respiratory_rate,
                    spo2: vitals.spo2,
                    weight: vitals.weight,
                    height: vitals.height,
                    blood_glucose: vitals.blood_glucose,
                    pain_score: vitals.pain_score,
                    recorded_at: vitals.recorded_at,
                },
            )?;
        }
        support::audit(
            &db,
            actor,
            "VITALS_RECORDED",
            "encounter",
            &encounter_id.to_string(),
            None,
        )?;
        Ok(vitals)
    }

    pub fn create_note(
        &self,
        encounter_id: Uuid,
        input: ClinicalNoteInput,
        actor: &str,
    ) -> Result<ClinicalNote> {
        input.validate()?;
        let db = self.db.lock().expect("db lock poisoned");
        Self::require_open_encounter(&db, encounter_id)?;
        let now = Utc::now();
        let note = ClinicalNote {
            id: Uuid::new_v4(),
            encounter_id,
            author_id: Some(actor.to_string()),
            subjective: input.subjective,
            objective: input.objective,
            assessment: input.assessment,
            plan: input.plan,
            chief_complaint: input.chief_complaint,
            hpc: input.hpc,
            ros: input.ros,
            exam_general: input.exam_general,
            exam_local: input.exam_local,
            status: NOTE_DRAFT.to_string(),
            created_at: now,
            updated_at: now,
            signed_at: None,
        };
        visits_repo::insert_note(&db, &note)?;
        support::audit(
            &db,
            actor,
            "NOTE_CREATED",
            "clinical_note",
            &note.id.to_string(),
            Some(encounter_id.to_string()),
        )?;
        Ok(note)
    }

    pub fn update_note(
        &self,
        note_id: Uuid,
        input: ClinicalNoteInput,
        actor: &str,
    ) -> Result<ClinicalNote> {
        input.validate()?;
        let db = self.db.lock().expect("db lock poisoned");
        let mut note = visits_repo::require_note(&db, note_id)?;
        if note.status != NOTE_DRAFT {
            return Err(AppError::validation(
                "signed notes cannot be edited; add an amendment note instead",
            ));
        }
        Self::require_open_encounter(&db, note.encounter_id)?;
        note.subjective = input.subjective;
        note.objective = input.objective;
        note.assessment = input.assessment;
        note.plan = input.plan;
        note.chief_complaint = input.chief_complaint;
        note.hpc = input.hpc;
        note.ros = input.ros;
        note.exam_general = input.exam_general;
        note.exam_local = input.exam_local;
        note.updated_at = Utc::now();
        visits_repo::update_note(&db, &note)?;
        support::audit(
            &db,
            actor,
            "NOTE_UPDATED",
            "clinical_note",
            &note.id.to_string(),
            None,
        )?;
        visits_repo::require_note(&db, note_id)
    }

    pub fn sign_note(&self, note_id: Uuid, actor: &str) -> Result<ClinicalNote> {
        let db = self.db.lock().expect("db lock poisoned");
        let note = visits_repo::require_note(&db, note_id)?;
        if note.status != NOTE_DRAFT {
            return Err(AppError::validation("note is already signed"));
        }
        visits_repo::sign_note(&db, note_id, &Utc::now().to_rfc3339())?;
        support::audit(
            &db,
            actor,
            "NOTE_SIGNED",
            "clinical_note",
            &note.id.to_string(),
            Some(note.encounter_id.to_string()),
        )?;
        visits_repo::require_note(&db, note_id)
    }

    /// Validate + normalise a catalogue-create request. Shared by
    /// the standalone catalogue endpoint and by "save this
    /// diagnosis to the catalogue" on an encounter.
    fn clean_catalogue_input(input: &DiagnosisCatalogueInput) -> Result<CleanedCatalogue> {
        let code = match normalize_code(input.icd10_code.as_deref()) {
            Some(Ok(c)) => Some(c),
            Some(Err(e)) => return Err(AppError::validation(e)),
            None => None,
        };
        let description = normalize_description(&input.description);
        if description.is_empty() || description.chars().count() > 200 {
            return Err(AppError::validation(
                "diagnosis description is required (max 200 characters)",
            ));
        }
        let category = DIAGNOSIS_CATEGORIES
            .iter()
            .find(|c| c.eq_ignore_ascii_case(input.category.trim()))
            .map(|c| c.to_string())
            .ok_or_else(|| {
                AppError::validation(format!(
                    "unknown diagnosis category '{}'",
                    input.category.trim()
                ))
            })?;
        let subcategory = input
            .subcategory
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if subcategory
            .as_deref()
            .is_some_and(|s| s.chars().count() > 80)
        {
            return Err(AppError::validation("subcategory is too long"));
        }
        let keywords = input
            .keywords
            .as_deref()
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| description.to_lowercase());
        if keywords.chars().count() > 500 {
            return Err(AppError::validation("keywords are too long"));
        }
        let tier = match input.tier.as_deref().map(str::trim) {
            None | Some("") => TIER_SPECIFIC.to_string(),
            Some(t) => {
                let upper = t.to_uppercase();
                if TIERS.contains(&upper.as_str()) {
                    upper
                } else {
                    return Err(AppError::validation(format!("unknown tier '{t}'")));
                }
            }
        };
        Ok(CleanedCatalogue {
            code,
            description,
            category,
            subcategory,
            keywords,
            tier,
        })
    }

    /// Return the existing active entry for this code (or for the
    /// same normalised description in the same category), or insert
    /// a new clinic-added entry. Runs inside the caller's
    /// transaction when given one.
    fn create_or_reuse_catalogue(
        conn: &Connection,
        cleaned: CleanedCatalogue,
        actor: &str,
    ) -> Result<DiagnosisCatalogueEntry> {
        let CleanedCatalogue {
            code,
            description,
            category,
            subcategory,
            keywords,
            tier,
        } = cleaned;
        if let Some(code) = &code {
            if let Some(existing) = diagnosis_catalog_repo::get_by_code(conn, code)? {
                return Ok(existing);
            }
        }
        let wanted = description.to_lowercase();
        for existing in diagnosis_catalog_repo::list_active(conn, Some(&category))? {
            if normalize_description(&existing.description).to_lowercase() == wanted {
                return Ok(existing);
            }
        }
        let entry = DiagnosisCatalogueEntry {
            id: Uuid::new_v4(),
            icd10_code: code.clone(),
            description,
            category,
            subcategory,
            keywords,
            tier,
            is_seeded: false,
            is_active: true,
            created_by: Some(actor.to_string()),
            created_at: Utc::now(),
        };
        diagnosis_catalog_repo::insert_entry(conn, &entry)?;
        support::audit(
            conn,
            actor,
            "DIAGNOSIS_CATALOGUE_CREATED",
            "diagnosis_catalogue",
            &entry.id.to_string(),
            Some(code.unwrap_or_else(|| "UNCODED".to_string())),
        )?;
        Ok(entry)
    }

    pub fn list_diagnosis_catalogue(&self) -> Result<Vec<DiagnosisCatalogueEntry>> {
        let db = self.db.lock().expect("db lock poisoned");
        diagnosis_catalog_repo::list_active(&db, None)
    }

    pub fn search_diagnosis_catalogue(
        &self,
        query: &str,
        category: Option<&str>,
        limit: usize,
    ) -> Result<Vec<DiagnosisCatalogueEntry>> {
        let db = self.db.lock().expect("db lock poisoned");
        let mut scored: Vec<(i64, DiagnosisCatalogueEntry)> =
            diagnosis_catalog_repo::list_active(&db, category)?
                .into_iter()
                .filter_map(|e| search_score(&e, query).map(|s| (s, e)))
                .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.description.cmp(&b.1.description))
        });
        scored.truncate(limit.clamp(1, 2000));
        Ok(scored.into_iter().map(|(_, e)| e).collect())
    }

    pub fn create_diagnosis_catalogue(
        &self,
        input: DiagnosisCatalogueInput,
        actor: &str,
    ) -> Result<DiagnosisCatalogueEntry> {
        let cleaned = Self::clean_catalogue_input(&input)?;
        let db = self.db.lock().expect("db lock poisoned");
        Self::create_or_reuse_catalogue(&db, cleaned, actor)
    }

    pub fn add_diagnosis(
        &self,
        encounter_id: Uuid,
        input: DiagnosisInput,
        actor: &str,
    ) -> Result<Diagnosis> {
        let code = match normalize_code(input.icd10_code.as_deref()) {
            Some(Ok(c)) => Some(c),
            Some(Err(e)) => return Err(AppError::validation(e)),
            None => None,
        };
        let description = normalize_description(&input.description);
        if description.is_empty() {
            return Err(AppError::validation("diagnosis description is required"));
        }
        if description.chars().count() > 500 {
            return Err(AppError::validation(
                "diagnosis description is too long (max 500 characters)",
            ));
        }
        let dtype = input
            .diagnosis_type
            .as_deref()
            .unwrap_or("PROVISIONAL")
            .trim()
            .to_uppercase();
        if !DIAGNOSIS_TYPES.contains(&dtype.as_str()) {
            return Err(AppError::validation(format!(
                "diagnosis type must be one of {}",
                DIAGNOSIS_TYPES.join(", ")
            )));
        }
        // Catalogue-save payload, validated before any DB write.
        let catalogue_save = if input.save_to_catalogue && input.catalogue_id.is_none() {
            Some(Self::clean_catalogue_input(&DiagnosisCatalogueInput {
                icd10_code: code.clone(),
                description: description.clone(),
                category: input.category.clone().unwrap_or_default(),
                subcategory: input.subcategory.clone(),
                keywords: None,
                tier: None,
            })?)
        } else {
            None
        };
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        Self::require_open_encounter(&tx, encounter_id)?;
        let entry = if let Some(catalogue_id) = input.catalogue_id {
            let entry = diagnosis_catalog_repo::require_by_id(&tx, catalogue_id)?;
            if !entry.is_active {
                return Err(AppError::validation("that catalogue diagnosis is inactive"));
            }
            if let (Some(typed), Some(known)) = (&code, &entry.icd10_code) {
                if typed != known {
                    return Err(AppError::validation(
                        "ICD-10 code does not match the catalogue entry — \
                         pick the catalogue entry or clear the code",
                    ));
                }
            }
            Some(entry)
        } else if let Some(cleaned) = catalogue_save {
            Some(Self::create_or_reuse_catalogue(&tx, cleaned, actor)?)
        } else {
            None
        };
        let (final_code, final_description, catalogue_id) = match &entry {
            Some(e) => (e.icd10_code.clone(), e.description.clone(), Some(e.id)),
            None => (code, description, None),
        };
        let diagnosis = Diagnosis {
            id: Uuid::new_v4(),
            encounter_id,
            icd10_code: final_code.clone(),
            description: final_description,
            diagnosis_type: dtype,
            catalogue_id,
            created_by: Some(actor.to_string()),
            created_at: Utc::now(),
        };
        visits_repo::insert_diagnosis(&tx, &diagnosis)?;
        support::audit(
            &tx,
            actor,
            "DIAGNOSIS_ADDED",
            "diagnosis",
            &diagnosis.id.to_string(),
            Some(final_code.unwrap_or_else(|| "UNCODED".to_string())),
        )?;
        tx.commit()?;
        Ok(diagnosis)
    }

    pub fn remove_diagnosis(
        &self,
        encounter_id: Uuid,
        diagnosis_id: Uuid,
        actor: &str,
    ) -> Result<Diagnosis> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        Self::require_open_encounter(&tx, encounter_id)?;
        let diagnosis = visits_repo::find_diagnosis_by_id(&tx, diagnosis_id)?
            .ok_or_else(|| AppError::not_found("diagnosis not found"))?;
        if diagnosis.encounter_id != encounter_id {
            return Err(AppError::validation(
                "diagnosis does not belong to this encounter",
            ));
        }
        if !visits_repo::delete_diagnosis(&tx, diagnosis_id)? {
            return Err(AppError::not_found("diagnosis not found"));
        }
        support::audit(
            &tx,
            actor,
            "DIAGNOSIS_REMOVED",
            "diagnosis",
            &diagnosis.id.to_string(),
            Some(diagnosis.description.clone()),
        )?;
        tx.commit()?;
        Ok(diagnosis)
    }

    /// Closing completes the queue entry (and linked appointment).
    pub fn close_encounter(&self, encounter_id: Uuid, actor: &str) -> Result<Encounter> {
        let db = self.db.lock().expect("db lock poisoned");
        Self::require_open_encounter(&db, encounter_id)?;
        if !visits_repo::has_signed_note(&db, encounter_id)? {
            return Err(AppError::validation(
                "sign a clinical note before closing the encounter",
            ));
        }
        let now = Utc::now().to_rfc3339();
        visits_repo::close_encounter(&db, encounter_id, actor, &now)?;
        if let Some(entry) = queue_repo::find_queue_by_encounter(&db, encounter_id)? {
            queue_repo::set_queue_status(
                &db,
                entry.id,
                QUEUE_COMPLETED,
                None,
                Some(now.clone()),
                None,
            )?;
        }
        support::audit(
            &db,
            actor,
            "ENCOUNTER_CLOSED",
            "encounter",
            &encounter_id.to_string(),
            None,
        )?;
        visits_repo::require_encounter(&db, encounter_id)
    }

    // -- Dashboard -----------------------------------------------------

    pub fn dashboard(&self) -> Result<DashboardSummary> {
        let db = self.db.lock().expect("db lock poisoned");
        let today = support::today_local();
        let in_30d = (chrono::Local::now() + chrono::Duration::days(30))
            .format("%Y-%m-%d")
            .to_string();
        let count = |sql: &str, params: &[String]| -> Result<i64> {
            let params: Vec<&dyn rusqlite::ToSql> =
                params.iter().map(|p| p as &dyn rusqlite::ToSql).collect();
            Ok(db.query_row(sql, rusqlite::params_from_iter(params), |r| r.get(0))?)
        };
        let t = vec![today.clone()];
        Ok(DashboardSummary {
            waiting_today: count(
                "SELECT COUNT(*) FROM queue_entries WHERE queue_date = ?1 AND status = 'WAITING'",
                &t,
            )?,
            // started_at is stored UTC; compare on the clinic-local
            // calendar day (localtime), not the UTC date part.
            in_progress_today: count(
                "SELECT COUNT(*) FROM encounters WHERE status = 'IN_PROGRESS' \
                 AND substr(datetime(started_at, 'localtime'), 1, 10) = ?1",
                &t,
            )?,
            encounters_today: count(
                "SELECT COUNT(*) FROM encounters \
                 WHERE substr(datetime(started_at, 'localtime'), 1, 10) = ?1",
                &t,
            )?,
            pending_prescriptions: count(
                "SELECT COUNT(*) FROM prescriptions \
                 WHERE status IN ('PENDING', 'PARTIALLY_DISPENSED')",
                &[],
            )?,
            pending_lab_orders: count(
                "SELECT COUNT(*) FROM lab_orders \
                 WHERE status IN ('ORDERED', 'IN_PROGRESS')",
                &[],
            )?,
            unpaid_invoices: count("SELECT COUNT(*) FROM invoices WHERE status != 'PAID'", &[])?,
            outstanding_ugx: count(
                "SELECT coalesce(SUM(i.total - (SELECT coalesce(SUM(p.amount), 0) \
                 FROM payments p WHERE p.invoice_id = i.id)), 0) \
                 FROM invoices i WHERE i.status != 'PAID'",
                &[],
            )?,
            expiring_batches_30d: count(
                "SELECT COUNT(*) FROM stock_batches WHERE quantity_remaining > 0 \
                 AND expiry_date <= ?1",
                &[in_30d],
            )?,
            low_stock_medicines: count(
                "SELECT COUNT(*) FROM medicines m WHERE m.is_active = 1 AND \
                 coalesce((SELECT SUM(quantity_remaining) FROM stock_batches b \
                           WHERE b.medicine_id = m.id), 0) <= 5",
                &[],
            )?,
        })
    }
}
