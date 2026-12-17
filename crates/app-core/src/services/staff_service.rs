//! Staff directory rules. No delete: leaving is a status change
//! (ON_LEAVE / INACTIVE) via update, audited like every other write.

use crate::db::{staff_repo, support};
use crate::domain::staff::{validate, StaffInput, StaffMember};
use crate::error::Result;
use chrono::Utc;
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct StaffService {
    db: Arc<Mutex<Connection>>,
}

impl StaffService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    pub fn create(
        &self,
        input: StaffInput,
        actor: &str,
        idempotency_key: Option<&str>,
    ) -> Result<StaffMember> {
        let cleaned = validate(&input)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            if let Some(entity_id) = support::find_idempotency(&db, key)? {
                if let Ok(id) = Uuid::parse_str(&entity_id) {
                    return staff_repo::require(&db, id);
                }
            }
        }
        let tx = db.transaction()?;
        let now = Utc::now();
        let member = StaffMember {
            id: Uuid::new_v4(),
            full_name: cleaned.full_name,
            phone: cleaned.phone,
            job_title: cleaned.job_title,
            status: cleaned.status,
            start_date: cleaned.start_date,
            monthly_gross_ugx: cleaned.monthly_gross_ugx,
            created_at: now,
            updated_at: now,
        };
        staff_repo::insert(&tx, &member)?;
        support::audit(
            &tx,
            actor,
            "STAFF_CREATED",
            "staff",
            &member.id.to_string(),
            Some(member.full_name.clone()),
        )?;
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            support::store_idempotency(&tx, key, &member.id.to_string())?;
        }
        tx.commit()?;
        Ok(member)
    }

    pub fn list(&self, search: Option<&str>) -> Result<Vec<StaffMember>> {
        let db = self.db.lock().expect("db lock poisoned");
        staff_repo::list(&db, search)
    }

    pub fn get(&self, id: Uuid) -> Result<StaffMember> {
        let db = self.db.lock().expect("db lock poisoned");
        staff_repo::require(&db, id)
    }

    pub fn update(&self, id: Uuid, input: StaffInput, actor: &str) -> Result<StaffMember> {
        let cleaned = validate(&input)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let mut member = staff_repo::require(&tx, id)?;
        member.full_name = cleaned.full_name;
        member.phone = cleaned.phone;
        member.job_title = cleaned.job_title;
        member.status = cleaned.status;
        member.start_date = cleaned.start_date;
        member.monthly_gross_ugx = cleaned.monthly_gross_ugx;
        member.updated_at = Utc::now();
        staff_repo::update(&tx, &member)?;
        support::audit(
            &tx,
            actor,
            "STAFF_UPDATED",
            "staff",
            &member.id.to_string(),
            Some(member.full_name.clone()),
        )?;
        tx.commit()?;
        Ok(member)
    }
}
