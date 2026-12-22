//! Patient registration/search. Business rules live here, never in
//! handlers or screens. Numbers come from the host counter in the
//! same transaction as the insert (no gaps from failed inserts).

use crate::db::{accounts_repo, patients_repo, support};
use crate::domain::numbering;
use crate::domain::patients::{validate, Patient, PatientInput};
use crate::error::{AppError, Result};
use chrono::Utc;
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct PatientsService {
    db: Arc<Mutex<Connection>>,
}

impl PatientsService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    fn require_billing_account(conn: &Connection, account_id: Option<Uuid>) -> Result<()> {
        if let Some(id) = account_id {
            match accounts_repo::get_account(conn, id)? {
                Some(account) if account.active => Ok(()),
                Some(_) => Err(AppError::validation("billing account is inactive")),
                None => Err(AppError::not_found("billing account not found")),
            }
        } else {
            Ok(())
        }
    }

    pub fn create(
        &self,
        input: PatientInput,
        actor: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Patient> {
        let cleaned = validate(&input)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            if let Some(entity_id) = support::find_idempotency(&db, key)? {
                if let Ok(id) = Uuid::parse_str(&entity_id) {
                    return patients_repo::require(&db, id);
                }
            }
        }
        let tx = db.transaction()?;
        Self::require_billing_account(&tx, cleaned.billing_account_id)?;
        let seq = support::next_number(&tx, "patient")?;
        let now = Utc::now();
        let patient = Patient {
            id: Uuid::new_v4(),
            patient_number: numbering::format_patient(seq as u64),
            first_name: cleaned.first_name,
            middle_name: cleaned.middle_name,
            last_name: cleaned.last_name,
            sex: cleaned.sex,
            date_of_birth: cleaned.date_of_birth,
            dob_estimated: cleaned.dob_estimated,
            phone: cleaned.phone,
            address: cleaned.address,
            next_of_kin: cleaned.next_of_kin,
            next_of_kin_phone: cleaned.next_of_kin_phone,
            allergies: cleaned.allergies,
            blood_group: cleaned.blood_group,
            chronic_conditions: cleaned.chronic_conditions,
            billing_account_id: cleaned.billing_account_id,
            archived_at: None,
            created_at: now,
            updated_at: now,
        };
        patients_repo::insert(&tx, &patient)?;
        support::audit(
            &tx,
            actor,
            "PATIENT_CREATED",
            "patient",
            &patient.id.to_string(),
            Some(patient.patient_number.clone()),
        )?;
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            support::store_idempotency(&tx, key, &patient.id.to_string())?;
        }
        tx.commit()?;
        Ok(patient)
    }

    pub fn list(&self, search: Option<&str>, include_archived: bool) -> Result<Vec<Patient>> {
        let db = self.db.lock().expect("db lock poisoned");
        patients_repo::list(&db, search, include_archived)
    }

    pub fn get(&self, id: Uuid) -> Result<Patient> {
        let db = self.db.lock().expect("db lock poisoned");
        patients_repo::require(&db, id)
    }

    pub fn update(&self, id: Uuid, input: PatientInput, actor: &str) -> Result<Patient> {
        let cleaned = validate(&input)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        Self::require_billing_account(&tx, cleaned.billing_account_id)?;
        let mut patient = patients_repo::require(&tx, id)?;
        patient.first_name = cleaned.first_name;
        patient.middle_name = cleaned.middle_name;
        patient.last_name = cleaned.last_name;
        patient.sex = cleaned.sex;
        patient.date_of_birth = cleaned.date_of_birth;
        patient.dob_estimated = cleaned.dob_estimated;
        patient.phone = cleaned.phone;
        patient.address = cleaned.address;
        patient.next_of_kin = cleaned.next_of_kin;
        patient.next_of_kin_phone = cleaned.next_of_kin_phone;
        patient.allergies = cleaned.allergies;
        patient.blood_group = cleaned.blood_group;
        patient.chronic_conditions = cleaned.chronic_conditions;
        patient.billing_account_id = cleaned.billing_account_id;
        patient.updated_at = Utc::now();
        patients_repo::update(&tx, &patient)?;
        support::audit(
            &tx,
            actor,
            "PATIENT_UPDATED",
            "patient",
            &patient.id.to_string(),
            Some(patient.patient_number.clone()),
        )?;
        tx.commit()?;
        Ok(patient)
    }

    /// Archive a patient (standard EMR practice: hide, never delete).
    /// The record, history, and references stay intact for audit;
    /// archived patients vanish from lists/pickers and cannot be
    /// queued for visits until restored.
    pub fn archive(&self, id: Uuid, actor: &str) -> Result<Patient> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let patient = patients_repo::require(&tx, id)?;
        if patient.archived_at.is_some() {
            return Err(AppError::validation("patient is already archived"));
        }
        patients_repo::set_archived_at(&tx, id, Some(Utc::now()))?;
        support::audit(
            &tx,
            actor,
            "PATIENT_ARCHIVED",
            "patient",
            &patient.id.to_string(),
            Some(patient.patient_number.clone()),
        )?;
        let updated = patients_repo::require(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Undo an archive (mistaken archive / returning patient).
    pub fn restore(&self, id: Uuid, actor: &str) -> Result<Patient> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let patient = patients_repo::require(&tx, id)?;
        if patient.archived_at.is_none() {
            return Err(AppError::validation("patient is not archived"));
        }
        patients_repo::set_archived_at(&tx, id, None)?;
        support::audit(
            &tx,
            actor,
            "PATIENT_RESTORED",
            "patient",
            &patient.id.to_string(),
            Some(patient.patient_number.clone()),
        )?;
        let updated = patients_repo::require(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }
}
