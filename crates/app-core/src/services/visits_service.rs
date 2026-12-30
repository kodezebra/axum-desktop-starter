//! Appointments, queue, encounters, vitals, notes, diagnoses.
//! Status transitions are enforced here on the host.

use crate::db::{patients_repo, queue_repo, support, visits_repo};
use crate::domain::clinical::*;
use crate::domain::numbering;
use crate::error::{AppError, Result};
use chrono::Utc;
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub const QUEUE_PRIORITIES: [&str; 5] = ["LOW", "NORMAL", "HIGH", "URGENT", "EMERGENCY"];

#[derive(Clone)]
pub struct VisitsService {
    db: Arc<Mutex<Connection>>,
}

impl VisitsService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    // -- Appointments -------------------------------------------------

    pub fn create_appointment(&self, input: AppointmentInput, actor: &str) -> Result<Appointment> {
        let appointment_date = crate::domain::dates::normalize_date(&input.appointment_date)
            .map_err(|_| {
                AppError::validation(
                    "appointment date must be a valid date (e.g. 2026-12-15 or 15/12/2026)",
                )
            })?;
        let appointment_time = match &input.appointment_time {
            Some(raw) if !raw.trim().is_empty() => {
                Some(crate::domain::dates::parse_time(raw).map_err(|_| {
                    AppError::validation("appointment time must look like 09:00 or 9:30 AM")
                })?)
            }
            _ => None,
        };
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let patient = patients_repo::require(&tx, input.patient_id)?;
        if patient.archived_at.is_some() {
            return Err(AppError::validation("patient is archived"));
        }
        let appt = Appointment {
            id: Uuid::new_v4(),
            patient_id: input.patient_id,
            appointment_date,
            appointment_time,
            reason: input.reason.filter(|r| !r.trim().is_empty()),
            status: APPT_BOOKED.to_string(),
            created_by: Some(actor.to_string()),
            created_at: Utc::now(),
        };
        queue_repo::insert_appointment(&tx, &appt)?;
        support::audit(
            &tx,
            actor,
            "APPOINTMENT_CREATED",
            "appointment",
            &appt.id.to_string(),
            Some(format!(
                "{} {}",
                appt.appointment_date,
                appt.appointment_time.as_deref().unwrap_or("")
            )),
        )?;
        tx.commit()?;
        Ok(appt)
    }

    pub fn list_appointments(
        &self,
        date: Option<&str>,
        patient_id: Option<Uuid>,
    ) -> Result<Vec<AppointmentView>> {
        let mut db = self.db.lock().expect("db lock poisoned");
        // Lazy end-of-day sweep: past-due bookings become NO_SHOW
        // the first time anyone lists appointments on a later day.
        {
            let tx = db.transaction()?;
            let swept = queue_repo::sweep_stale_appointments(&tx, &support::today_local())?;
            if swept > 0 {
                support::audit(
                    &tx,
                    "system",
                    "APPOINTMENTS_SWEEP",
                    "appointment",
                    "stale",
                    Some(format!("{swept} past-due booked appointments marked no-show")),
                )?;
            }
            tx.commit()?;
        }
        queue_repo::list_appointments(&db, date, patient_id)
    }

    pub fn cancel_appointment(&self, id: Uuid, actor: &str) -> Result<Appointment> {
        let db = self.db.lock().expect("db lock poisoned");
        let appt = queue_repo::require_appointment(&db, id)?;
        if appt.status == APPT_COMPLETED || appt.status == APPT_CANCELLED {
            return Err(AppError::validation(format!(
                "appointment already {}",
                appt.status.to_lowercase()
            )));
        }
        queue_repo::set_appointment_status(&db, id, APPT_CANCELLED)?;
        support::audit(
            &db,
            actor,
            "APPOINTMENT_CANCELLED",
            "appointment",
            &id.to_string(),
            None,
        )?;
        queue_repo::require_appointment(&db, id)
    }

    /// Check-in turns a booked appointment into today's queue entry.
    pub fn check_in_appointment(&self, id: Uuid, actor: &str) -> Result<QueueEntry> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let appt = queue_repo::require_appointment(&tx, id)?;
        // Idempotent retry / already queued via walk-in: return the
        // active entry instead of creating a duplicate.
        if appt.status == APPT_CHECKED_IN {
            if let Some(existing) = queue_repo::find_active_for_patient_date(
                &tx,
                appt.patient_id,
                &support::today_local(),
            )? {
                return Ok(existing);
            }
        }
        if appt.status != APPT_BOOKED {
            return Err(AppError::validation(format!(
                "appointment is {}, not BOOKED",
                appt.status
            )));
        }
        if let Some(existing) =
            queue_repo::find_active_for_patient_date(&tx, appt.patient_id, &support::today_local())?
        {
            queue_repo::set_appointment_status(&tx, id, APPT_CHECKED_IN)?;
            support::audit(
                &tx,
                actor,
                "APPOINTMENT_CHECKED_IN",
                "appointment",
                &id.to_string(),
                Some(existing.id.to_string()),
            )?;
            tx.commit()?;
            return Ok(existing);
        }
        queue_repo::set_appointment_status(&tx, id, APPT_CHECKED_IN)?;
        let mut entry = new_queue_entry(appt.patient_id, Some(id), "Outpatient", "NORMAL");
        if let Some(encounter) = precreate_encounter_bill(&tx, entry.patient_id, actor)? {
            entry.encounter_id = Some(encounter.id);
        }
        queue_repo::insert_queue(&tx, &entry, Some(id))?;
        support::audit(
            &tx,
            actor,
            "APPOINTMENT_CHECKED_IN",
            "appointment",
            &id.to_string(),
            Some(entry.id.to_string()),
        )?;
        tx.commit()?;
        Ok(entry)
    }

    // -- Queue --------------------------------------------------------

    pub fn create_queue_entry(&self, input: QueueInput, actor: &str) -> Result<QueueEntry> {
        let priority = input
            .priority
            .as_deref()
            .unwrap_or("NORMAL")
            .trim()
            .to_uppercase();
        if !QUEUE_PRIORITIES.contains(&priority.as_str()) {
            return Err(AppError::validation(format!(
                "priority must be one of {}",
                QUEUE_PRIORITIES.join(", ")
            )));
        }
        let department = input
            .department
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| "Outpatient".to_string());
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let patient = patients_repo::require(&tx, input.patient_id)?;
        if patient.archived_at.is_some() {
            return Err(AppError::validation("patient is archived — restore the patient before queueing a visit"));
        }
        // Duplicate guard: an active entry for today blocks a second
        // one — said plainly instead of silently returning the old
        // entry as if a fresh visit had been queued. An IN_PROGRESS
        // entry means the earlier visit was started but never
        // closed: finish that encounter first (the queue row links
        // straight to it), then re-add for a new visit.
        // Completed/cancelled/no-show entries do not block a later
        // visit the same day.
        if let Some(existing) = queue_repo::find_active_for_patient_date(
            &tx,
            input.patient_id,
            &support::today_local(),
        )? {
            let message = if existing.status == QUEUE_IN_PROGRESS {
                "patient already has an open encounter from today's queue — open it from the queue row, finish and close that visit, then re-add if another visit is needed"
                    .to_string()
            } else {
                format!("patient is already in today's queue ({})", existing.status)
            };
            support::audit(
                &tx,
                actor,
                "QUEUE_DUPLICATE_IGNORED",
                "queue_entry",
                &existing.id.to_string(),
                Some(existing.status.clone()),
            )?;
            tx.commit()?;
            return Err(AppError::validation(message));
        }
        let mut entry = new_queue_entry(
            input.patient_id,
            input.appointment_id,
            &department,
            &priority,
        );
        if let Some(encounter) = precreate_encounter_bill(&tx, entry.patient_id, actor)? {
            entry.encounter_id = Some(encounter.id);
        }
        queue_repo::insert_queue(&tx, &entry, input.appointment_id)?;
        support::audit(
            &tx,
            actor,
            "QUEUE_CREATED",
            "queue_entry",
            &entry.id.to_string(),
            Some(format!("{department} {priority}")),
        )?;
        tx.commit()?;
        Ok(entry)
    }

    /// Latest vitals recorded at triage for a queue entry, if any.
    pub fn latest_triage_vitals(&self, queue_id: Uuid) -> Result<Option<TriageVitals>> {
        let db = self.db.lock().expect("db lock poisoned");
        Ok(visits_repo::list_triage_vitals(&db, queue_id)?.pop())
    }

    /// Record vitals (+ optional chief complaint) at triage against
    /// the queue entry. Before Start, no encounter exists yet: the
    /// clinician's Start creates it and adopts these rows (see
    /// `start_queue`). After Start (entry `IN_PROGRESS`), each save
    /// appends a new reading straight into the open encounter and a
    /// matching triage breadcrumb so the queue summary stays fresh;
    /// once the encounter is closed this is rejected.
    pub fn record_triage_vitals(
        &self,
        queue_id: Uuid,
        input: TriageVitalsInput,
        actor: &str,
    ) -> Result<TriageVitals> {
        input.vitals.validate()?;
        let complaint = input
            .chief_complaint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(c) = &complaint {
            if c.chars().count() > 500 {
                return Err(AppError::validation(
                    "chief complaint is too long (max 500 characters)",
                ));
            }
        }
        if input.vitals.is_empty() && complaint.is_none() {
            return Err(AppError::validation(
                "record at least one vital sign or a chief complaint",
            ));
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let entry = queue_repo::require_queue(&tx, queue_id)?;
        if entry.status == QUEUE_IN_PROGRESS {
            // The encounter has started: append a new reading to it
            // (reception/nurse may still need to add or re-take a
            // vital mid-visit) until the clinician closes the visit.
            let encounter_id = entry.encounter_id.ok_or_else(|| {
                AppError::validation("queue entry is in progress without an encounter")
            })?;
            let encounter = visits_repo::require_encounter(&tx, encounter_id)?;
            if encounter.status != ENCOUNTER_IN_PROGRESS {
                return Err(AppError::validation(
                    "encounter is closed — vitals can no longer be recorded",
                ));
            }
            let now = Utc::now();
            let id = Uuid::new_v4();
            let any_vitals = input.vitals.temperature.is_some()
                || input.vitals.blood_pressure_systolic.is_some()
                || input.vitals.blood_pressure_diastolic.is_some()
                || input.vitals.pulse.is_some()
                || input.vitals.respiratory_rate.is_some()
                || input.vitals.spo2.is_some()
                || input.vitals.weight.is_some()
                || input.vitals.height.is_some()
                || input.vitals.blood_glucose.is_some()
                || input.vitals.pain_score.is_some();
            if any_vitals {
                visits_repo::insert_vitals(
                    &tx,
                    &Vitals {
                        id,
                        encounter_id,
                        recorded_by: Some(actor.to_string()),
                        temperature: input.vitals.temperature,
                        blood_pressure_systolic: input.vitals.blood_pressure_systolic,
                        blood_pressure_diastolic: input.vitals.blood_pressure_diastolic,
                        pulse: input.vitals.pulse,
                        respiratory_rate: input.vitals.respiratory_rate,
                        spo2: input.vitals.spo2,
                        weight: input.vitals.weight,
                        height: input.vitals.height,
                        blood_glucose: input.vitals.blood_glucose,
                        pain_score: input.vitals.pain_score,
                        recorded_at: now,
                    },
                )?;
            }
            let row = TriageVitals {
                id,
                queue_id,
                encounter_id: Some(encounter_id),
                chief_complaint: complaint.clone(),
                recorded_by: Some(actor.to_string()),
                temperature: input.vitals.temperature,
                blood_pressure_systolic: input.vitals.blood_pressure_systolic,
                blood_pressure_diastolic: input.vitals.blood_pressure_diastolic,
                pulse: input.vitals.pulse,
                respiratory_rate: input.vitals.respiratory_rate,
                spo2: input.vitals.spo2,
                weight: input.vitals.weight,
                height: input.vitals.height,
                blood_glucose: input.vitals.blood_glucose,
                pain_score: input.vitals.pain_score,
                recorded_at: now,
            };
            visits_repo::insert_triage_vitals(&tx, &row)?;
            support::audit(
                &tx,
                actor,
                "TRIAGE_VITALS_RECORDED",
                "queue_entry",
                &queue_id.to_string(),
                Some(complaint.as_deref().unwrap_or("vitals").to_string()),
            )?;
            tx.commit()?;
            return Ok(row);
        }
        if !matches!(
            entry.status.as_str(),
            QUEUE_WAITING | QUEUE_TRIAGED | QUEUE_CALLED
        ) {
            return Err(AppError::validation(format!(
                "queue entry is {}, cannot be triaged",
                entry.status
            )));
        }
        let existing = visits_repo::list_triage_vitals(&tx, queue_id)?
            .into_iter()
            .rev()
            .find(|t| t.encounter_id.is_none());
        let row = TriageVitals {
            id: existing.as_ref().map(|t| t.id).unwrap_or_else(Uuid::new_v4),
            queue_id,
            encounter_id: None,
            chief_complaint: complaint.clone(),
            recorded_by: Some(actor.to_string()),
            temperature: input.vitals.temperature,
            blood_pressure_systolic: input.vitals.blood_pressure_systolic,
            blood_pressure_diastolic: input.vitals.blood_pressure_diastolic,
            pulse: input.vitals.pulse,
            respiratory_rate: input.vitals.respiratory_rate,
            spo2: input.vitals.spo2,
            weight: input.vitals.weight,
            height: input.vitals.height,
            blood_glucose: input.vitals.blood_glucose,
            pain_score: input.vitals.pain_score,
            recorded_at: Utc::now(),
        };
        if existing.is_some() {
            visits_repo::update_triage_vitals(&tx, &row)?;
        } else {
            visits_repo::insert_triage_vitals(&tx, &row)?;
        }
        if entry.status == QUEUE_WAITING {
            queue_repo::set_queue_status(&tx, queue_id, QUEUE_TRIAGED, None, None, None)?;
        }
        support::audit(
            &tx,
            actor,
            "TRIAGE_VITALS_RECORDED",
            "queue_entry",
            &queue_id.to_string(),
            Some(complaint.as_deref().unwrap_or("vitals").to_string()),
        )?;
        tx.commit()?;
        Ok(row)
    }

    pub fn list_queue(&self, date: Option<&str>) -> Result<Vec<QueueEntryView>> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let today = support::today_local();
        // Lazy end-of-day sweep: unstarted entries from earlier
        // days become NO_SHOW instead of lingering as ghosts.
        {
            let tx = db.transaction()?;
            let swept = queue_repo::sweep_stale_queue(&tx, &today)?;
            if swept > 0 {
                support::audit(
                    &tx,
                    "system",
                    "QUEUE_SWEEP",
                    "queue_entry",
                    "stale",
                    Some(format!("{swept} unstarted entries from earlier days marked no-show")),
                )?;
            }
            tx.commit()?;
        }
        queue_repo::list_queue_day(&db, date.unwrap_or(&today))
    }

    /// Update priority and/or department while a patient is still active
    /// in the queue (waiting, called or triaged).
    pub fn update_queue_entry(
        &self,
        id: Uuid,
        priority: Option<String>,
        department: Option<String>,
        actor: &str,
    ) -> Result<QueueEntry> {
        let db = self.db.lock().expect("db lock poisoned");
        let entry = queue_repo::require_queue(&db, id)?;
        if entry.status != QUEUE_WAITING
            && entry.status != QUEUE_CALLED
            && entry.status != crate::domain::clinical::QUEUE_TRIAGED
        {
            return Err(AppError::validation(
                "only an active queue entry can be edited",
            ));
        }
        let next_priority = priority
            .map(|p| p.trim().to_ascii_uppercase())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| entry.priority.clone());
        if !["NORMAL", "URGENT", "EMERGENCY"].contains(&next_priority.as_str()) {
            return Err(AppError::validation("unknown queue priority"));
        }
        let next_department = department
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| entry.department.clone());
        if next_department.len() > 80 {
            return Err(AppError::validation("department must be 80 characters or fewer"));
        }
        queue_repo::update_queue_entry(&db, id, &next_priority, Some(&next_department))?;
        support::audit(
            &db,
            actor,
            "QUEUE_UPDATED",
            "queue_entry",
            &id.to_string(),
            Some(format!("{} · {}", next_priority, next_department)),
        )?;
        queue_repo::require_queue(&db, id)
    }

    pub fn call_queue(&self, id: Uuid, actor: &str) -> Result<QueueEntry> {
        let db = self.db.lock().expect("db lock poisoned");
        let entry = queue_repo::require_queue(&db, id)?;
        // CALLED may be re-called (announce again) and updates called_at;
        // other statuses cannot be called from the waiting room.
        if entry.status != QUEUE_WAITING && entry.status != QUEUE_CALLED {
            return Err(AppError::validation(format!(
                "queue entry is {}, not WAITING or CALLED",
                entry.status
            )));
        }
        queue_repo::set_queue_status(
            &db,
            id,
            QUEUE_CALLED,
            Some(Utc::now().to_rfc3339()),
            None,
            None,
        )?;
        support::audit(
            &db,
            actor,
            "QUEUE_CALLED",
            "queue_entry",
            &id.to_string(),
            None,
        )?;
        queue_repo::require_queue(&db, id)
    }

    /// Starting a queue entry (the clinician picking the patient up)
    /// creates the encounter for the visit and adopts any triage
    /// vitals recorded against the queue entry into it, preserving
    /// ids, timestamps and who recorded them. Triage is optional: a
    /// visit started without it behaves exactly as before.
    pub fn start_queue(&self, id: Uuid, actor: &str) -> Result<Encounter> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let entry = queue_repo::require_queue(&tx, id)?;
        if entry.status != QUEUE_WAITING
            && entry.status != QUEUE_TRIAGED
            && entry.status != QUEUE_CALLED
        {
            return Err(AppError::validation(format!(
                "queue entry is {}, cannot start",
                entry.status
            )));
        }
        // Prepaid check-in already opened the encounter (and its
        // bill); the clinician's start reuses it.
        let encounter = match entry.encounter_id {
            Some(encounter_id) => visits_repo::require_encounter(&tx, encounter_id)?,
            None => {
                let basic = numbering::today_basic();
                let seq = support::next_number(&tx, &format!("visit:{basic}"))?;
                let now = Utc::now();
                let encounter = Encounter {
                    id: Uuid::new_v4(),
                    patient_id: entry.patient_id,
                    encounter_number: numbering::format_visit(&basic, seq as u64),
                    encounter_type: "OUTPATIENT".to_string(),
                    status: ENCOUNTER_IN_PROGRESS.to_string(),
                    clinician_id: None,
                    started_at: now,
                    closed_at: None,
                    created_at: now,
                };
                visits_repo::insert_encounter(&tx, &encounter)?;
                encounter
            }
        };
        // Adopt triage readings taken before the encounter existed.
        // All-null rows (complaint only) carry no vitals to copy; the
        // complaint itself stays reachable via the triage breadcrumb.
        for t in visits_repo::list_triage_vitals(&tx, id)? {
            if t.encounter_id.is_some() {
                continue;
            }
            let vitals = Vitals {
                id: t.id,
                encounter_id: encounter.id,
                recorded_by: t.recorded_by,
                temperature: t.temperature,
                blood_pressure_systolic: t.blood_pressure_systolic,
                blood_pressure_diastolic: t.blood_pressure_diastolic,
                pulse: t.pulse,
                respiratory_rate: t.respiratory_rate,
                spo2: t.spo2,
                weight: t.weight,
                height: t.height,
                blood_glucose: t.blood_glucose,
                pain_score: t.pain_score,
                recorded_at: t.recorded_at,
            };
            let any = vitals.temperature.is_some()
                || vitals.blood_pressure_systolic.is_some()
                || vitals.pulse.is_some()
                || vitals.respiratory_rate.is_some()
                || vitals.spo2.is_some()
                || vitals.weight.is_some()
                || vitals.height.is_some()
                || vitals.blood_glucose.is_some()
                || vitals.pain_score.is_some();
            if any {
                visits_repo::insert_vitals(&tx, &vitals)?;
            }
        }
        visits_repo::mark_triage_transferred(&tx, id, encounter.id)?;
        queue_repo::set_queue_status(&tx, id, QUEUE_IN_PROGRESS, None, None, Some(encounter.id))?;
        if entry.encounter_id.is_none() {
            support::audit(
                &tx,
                actor,
                "ENCOUNTER_CREATED",
                "encounter",
                &encounter.id.to_string(),
                Some(encounter.encounter_number.clone()),
            )?;
        }
        tx.commit()?;
        Ok(encounter)
    }

    pub fn end_queue(&self, id: Uuid, status: &str, actor: &str) -> Result<QueueEntry> {
        if !matches!(status, QUEUE_CANCELLED | QUEUE_NO_SHOW) {
            return Err(AppError::validation("invalid queue end status"));
        }
        let db = self.db.lock().expect("db lock poisoned");
        let entry = queue_repo::require_queue(&db, id)?;
        if entry.status != QUEUE_WAITING
            && entry.status != QUEUE_TRIAGED
            && entry.status != QUEUE_CALLED
        {
            return Err(AppError::validation(format!(
                "queue entry is {}, cannot be ended",
                entry.status
            )));
        }
        // A prepaid check-in encounter that was never started is
        // closed with the queue visit (its bill stays for the
        // cashier to refund/void as needed).
        if let Some(encounter_id) = entry.encounter_id {
            if let Some(encounter) = visits_repo::get_encounter(&db, encounter_id)? {
                if encounter.status == ENCOUNTER_IN_PROGRESS {
                    visits_repo::close_encounter(
                        &db,
                        encounter_id,
                        actor,
                        &Utc::now().to_rfc3339(),
                    )?;
                }
            }
        }
        queue_repo::set_queue_status(&db, id, status, None, Some(Utc::now().to_rfc3339()), None)?;
        support::audit(
            &db,
            actor,
            "QUEUE_ENDED",
            "queue_entry",
            &id.to_string(),
            Some(status.to_string()),
        )?;
        queue_repo::require_queue(&db, id)
    }
}

/// Prepaid consultation: when a consultation fee is configured,
/// check-in opens the encounter and its bill (fee line included)
/// straight away, so the cashier can collect before the doctor
/// starts. Returns `None` (legacy timing) when no fee is set. The
/// clinician's start later reuses this encounter.
fn precreate_encounter_bill(
    tx: &Connection,
    patient_id: Uuid,
    actor: &str,
) -> Result<Option<Encounter>> {
    if support::get_setting_i64(tx, "consultation_fee_ugx", 0)? <= 0 {
        return Ok(None);
    }
    let basic = numbering::today_basic();
    let seq = support::next_number(tx, &format!("visit:{basic}"))?;
    let encounter = Encounter {
        id: Uuid::new_v4(),
        patient_id,
        encounter_number: numbering::format_visit(&basic, seq as u64),
        encounter_type: "OUTPATIENT".to_string(),
        status: ENCOUNTER_IN_PROGRESS.to_string(),
        clinician_id: None,
        started_at: Utc::now(),
        closed_at: None,
        created_at: Utc::now(),
    };
    visits_repo::insert_encounter(tx, &encounter)?;
    crate::services::billing_service::BillingService::ensure_invoice_with(
        tx,
        encounter.id,
        actor,
    )?;
    support::audit(
        tx,
        actor,
        "ENCOUNTER_CREATED",
        "encounter",
        &encounter.id.to_string(),
        Some(encounter.encounter_number.clone()),
    )?;
    Ok(Some(encounter))
}

fn new_queue_entry(
    patient_id: Uuid,
    _appointment_id: Option<Uuid>,
    department: &str,
    priority: &str,
) -> QueueEntry {
    let now = Utc::now();
    QueueEntry {
        id: Uuid::new_v4(),
        patient_id,
        encounter_id: None,
        queue_date: support::today_local(),
        department: department.to_string(),
        priority: priority.to_string(),
        status: QUEUE_WAITING.to_string(),
        created_at: now,
        called_at: None,
        completed_at: None,
    }
}
