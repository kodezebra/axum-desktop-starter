//! Reference service: the one facade the server uses for the standard
//! library and the facility's configuration of it. Screens never need to
//! know whether an entry is standard, overridden or custom.

use crate::db::reference_config_repo;
use crate::domain::audit::AuditLog;
use crate::domain::reference::{
    is_known_kind, FacilityReferenceEntry, FacilityReferenceInput,
};
use crate::error::{AppError, Result};
use crate::references::{
    DatasetInfo, ImportHistory, ImportOutcome, ReferenceStore,
};
use rusqlite::Connection;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct ReferenceService {
    references: ReferenceStore,
    db: Arc<Mutex<Connection>>,
}

impl ReferenceService {
    pub fn new(references: ReferenceStore, db: Arc<Mutex<Connection>>) -> Self {
        Self { references, db }
    }

    // ---- standard library -------------------------------------------

    pub fn datasets(&self) -> Result<Vec<DatasetInfo>> {
        self.references.datasets()
    }

    pub fn import_history(&self, limit: usize) -> Result<Vec<ImportHistory>> {
        self.references.import_history(limit)
    }

    pub fn import_dataset_json(&self, bytes: &[u8]) -> Result<ImportOutcome> {
        self.references.import_dataset_json(bytes)
    }

    pub fn import_builtin_if_empty(&self, app: &Connection) -> Result<bool> {
        self.references.import_builtin_if_empty(app)
    }

    pub fn integrity_check(&self) -> Result<String> {
        self.references.integrity_check()
    }

    pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        self.references.with_conn(f)
    }

    // ---- facility configuration -------------------------------------

    pub fn list_facility_entries(
        &self,
        kind: Option<&str>,
    ) -> Result<Vec<FacilityReferenceEntry>> {
        if let Some(kind) = kind {
            ensure_kind(kind)?;
        }
        let guard = self.db.lock().expect("db lock poisoned");
        reference_config_repo::list(&guard, kind)
    }

    /// Create or update this facility's override for one standard entry.
    /// Audited in the same transaction.
    pub fn set_facility_entry(
        &self,
        kind: &str,
        standard_ref_id: &str,
        input: FacilityReferenceInput,
        actor: &str,
    ) -> Result<FacilityReferenceEntry> {
        ensure_kind(kind)?;
        let standard_ref_id = standard_ref_id.trim();
        if standard_ref_id.is_empty() {
            return Err(AppError::validation("standard reference id is required"));
        }
        if !self.standard_exists(kind, standard_ref_id)? {
            return Err(AppError::not_found(format!(
                "standard {kind} '{standard_ref_id}' is not in the reference library"
            )));
        }
        let settings = input
            .settings
            .unwrap_or_else(|| serde_json::json!({}));
        if !settings.is_object() {
            return Err(AppError::validation("settings must be a JSON object"));
        }
        let entry = FacilityReferenceEntry {
            id: uuid::Uuid::new_v4(),
            kind: kind.to_string(),
            standard_ref_id: standard_ref_id.to_string(),
            enabled: input.enabled,
            display_name_override: clean(input.display_name_override),
            description_override: clean(input.description_override),
            settings,
            updated_by: Some(actor.to_string()),
            updated_at: chrono::Utc::now(),
        };
        let guard = self.db.lock().expect("db lock poisoned");
        let tx = guard.unchecked_transaction()?;
        reference_config_repo::upsert(&tx, &entry)?;
        let stored = reference_config_repo::get(&tx, kind, standard_ref_id)?
            .ok_or_else(|| AppError::not_found("reference override was not stored"))?;
        let details = serde_json::json!({
            "kind": kind,
            "standardRefId": standard_ref_id,
            "enabled": stored.enabled,
            "displayNameOverride": stored.display_name_override,
            "descriptionOverride": stored.description_override,
            "settings": stored.settings,
        });
        crate::db::support::audit(
            &tx,
            actor,
            "REFERENCE_UPDATE",
            "reference",
            &format!("{kind}:{standard_ref_id}"),
            Some(details.to_string()),
        )?;
        tx.commit()?;
        Ok(stored)
    }

    /// Restore standard values by removing the facility override.
    pub fn restore_facility_entry(
        &self,
        kind: &str,
        standard_ref_id: &str,
        actor: &str,
    ) -> Result<bool> {
        ensure_kind(kind)?;
        let guard = self.db.lock().expect("db lock poisoned");
        let tx = guard.unchecked_transaction()?;
        let removed = reference_config_repo::delete(&tx, kind, standard_ref_id)?;
        if removed {
            crate::db::support::audit(
                &tx,
                actor,
                "REFERENCE_RESTORE",
                "reference",
                &format!("{kind}:{standard_ref_id}"),
                Some(serde_json::json!({ "kind": kind, "standardRefId": standard_ref_id }).to_string()),
            )?;
        }
        tx.commit()?;
        Ok(removed)
    }

    pub fn reference_history(
        &self,
        kind: Option<&str>,
        standard_ref_id: Option<&str>,
    ) -> Result<Vec<AuditLog>> {
        if let Some(kind) = kind {
            ensure_kind(kind)?;
        }
        let guard = self.db.lock().expect("db lock poisoned");
        reference_config_repo::history(&guard, kind, standard_ref_id)
    }
}

fn ensure_kind(kind: &str) -> Result<()> {
    if !is_known_kind(kind) {
        return Err(AppError::validation(format!(
            "unknown reference kind '{kind}'"
        )));
    }
    Ok(())
}

impl ReferenceService {
    /// Whether a standard entry exists (and is not deprecated). Checked
    /// before storing an override so typos cannot create orphan config.
    fn standard_exists(&self, kind: &str, id: &str) -> Result<bool> {
        self.references.with_conn(|conn| {
            let exists: i64 = match kind {
                "diagnosis" => conn.query_row(
                    "SELECT COUNT(*) FROM ref_diagnosis WHERE id = ?1 AND deprecated = 0",
                    [id],
                    |row| row.get(0),
                )?,
                "lab_test" => conn.query_row(
                    "SELECT COUNT(*) FROM ref_lab_test WHERE id = ?1 AND deprecated = 0",
                    [id],
                    |row| row.get(0),
                )?,
                "medicine" => conn.query_row(
                    "SELECT COUNT(*) FROM ref_medicine_product WHERE id = ?1 AND deprecated = 0",
                    [id],
                    |row| row.get(0),
                )?,
                "dose_template" => conn.query_row(
                    "SELECT COUNT(*) FROM ref_dose_template WHERE id = ?1 AND deprecated = 0",
                    [id],
                    |row| row.get(0),
                )?,
                "unit" => conn.query_row(
                    "SELECT COUNT(*) FROM ref_unit WHERE code = ?1 AND deprecated = 0",
                    [id],
                    |row| row.get(0),
                )?,
                "term" => match id.split_once(':') {
                    Some((term_kind, code)) => conn.query_row(
                        "SELECT COUNT(*) FROM ref_term WHERE kind = ?1 AND code = ?2 AND deprecated = 0",
                        rusqlite::params![term_kind, code],
                        |row| row.get(0),
                    )?,
                    None => 0,
                },
                _ => 0,
            };
            Ok(exists > 0)
        })
    }
}

fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}
