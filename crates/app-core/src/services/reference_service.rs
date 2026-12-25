//! Reference service: the one facade the server uses for the standard
//! library and the facility's configuration of it. Screens never need to
//! know whether an entry is standard, overridden or custom.

use crate::db::reference_config_repo;
use crate::db::support::like_pattern;
use crate::db::{diagnosis_catalog_repo, lab_interval_repo, lab_repo};
use crate::domain::audit::AuditLog;
use crate::domain::diagnosis_catalog::{DiagnosisCatalogueEntry, DIAGNOSIS_CATEGORIES};
use crate::domain::laboratory::LabTest;
use crate::domain::reference::{
    is_known_kind, FacilityReferenceEntry, FacilityReferenceInput, LabReferenceInterval,
    LabReferenceIntervalInput, ReferenceHit,
};
use crate::error::{AppError, Result};
use crate::references::{
    DatasetInfo, ImportHistory, ImportOutcome, ReferenceStore,
};
use rusqlite::{params, Connection, OptionalExtension};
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
        // Standard details are read first (reference lock), then dropped
        // before the operational lock: both locks are never held at once.
        let diagnosis = if kind == "diagnosis" {
            let standard = self.standard_diagnosis(standard_ref_id)?;
            if standard.is_none() {
                return Err(AppError::not_found(format!(
                    "standard diagnosis '{standard_ref_id}' is not in the reference library"
                )));
            }
            standard
        } else {
            None
        };
        let lab = if kind == "lab_test" {
            let standard = self.standard_lab(standard_ref_id)?;
            if standard.is_none() {
                return Err(AppError::not_found(format!(
                    "standard lab test '{standard_ref_id}' is not in the reference library"
                )));
            }
            standard
        } else {
            None
        };
        let medicine = if kind == "medicine" {
            let standard = self.standard_medicine(standard_ref_id)?;
            if standard.is_none() {
                return Err(AppError::not_found(format!(
                    "standard medicine '{standard_ref_id}' is not in the reference library"
                )));
            }
            standard
        } else {
            None
        };
        if diagnosis.is_none()
            && lab.is_none()
            && medicine.is_none()
            && !self.standard_exists(kind, standard_ref_id)?
        {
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
        if let Some(standard) = &diagnosis {
            mirror_diagnosis(&tx, standard, &stored, actor)?;
        }
        if let Some(standard) = &lab {
            mirror_lab(&tx, standard, &stored, actor)?;
        }
        if let Some(standard) = &medicine {
            mirror_medicine(&tx, standard, &stored)?;
        }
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
        let diagnosis = if kind == "diagnosis" {
            self.standard_diagnosis(standard_ref_id)?
        } else {
            None
        };
        let lab = if kind == "lab_test" {
            self.standard_lab(standard_ref_id)?
        } else {
            None
        };
        let medicine = if kind == "medicine" {
            self.standard_medicine(standard_ref_id)?
        } else {
            None
        };
        let guard = self.db.lock().expect("db lock poisoned");
        let tx = guard.unchecked_transaction()?;
        let removed = reference_config_repo::delete(&tx, kind, standard_ref_id)?;
        if let Some(standard) = &diagnosis {
            restore_diagnosis(&tx, standard)?;
        }
        if let Some(standard) = &lab {
            restore_lab(&tx, standard)?;
        }
        if let Some(standard) = &medicine {
            restore_medicine(&tx, standard)?;
        }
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

    /// Link existing seeded local catalogue rows to their standard ids.
    /// Idempotent; run once at startup.
    pub fn sync_local_links(&self) -> Result<usize> {
        let (codes, labs, ingredients, products, doses) = self.references.with_conn(|conn| {
            let mut out_codes = Vec::new();
            let mut stmt = conn.prepare(
                "SELECT icd10_code FROM ref_diagnosis
                 WHERE deprecated = 0 AND icd10_code IS NOT NULL
                   AND trim(icd10_code) != ''",
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            for row in rows {
                out_codes.push(row?);
            }
            drop(stmt);
            let mut out_labs = Vec::new();
            let mut stmt = conn.prepare(
                "SELECT id, coalesce(loinc_code, '') FROM ref_lab_test WHERE deprecated = 0",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                out_labs.push(row?);
            }
            drop(stmt);
            let mut out_ingredients = Vec::new();
            let mut stmt = conn.prepare(
                "SELECT id, inn FROM ref_ingredient WHERE deprecated = 0",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                out_ingredients.push(row?);
            }
            drop(stmt);
            let mut out_products = Vec::new();
            let mut stmt = conn.prepare(
                "SELECT id, display_name, dosage_form
                 FROM ref_medicine_product WHERE deprecated = 0",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                out_products.push(row?);
            }
            drop(stmt);
            let mut out_doses = Vec::new();
            let mut stmt = conn.prepare("SELECT id FROM ref_dose_template WHERE deprecated = 0")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            for row in rows {
                out_doses.push(row?);
            }
            Ok((out_codes, out_labs, out_ingredients, out_products, out_doses))
        })?;
        let guard = self.db.lock().expect("db lock poisoned");
        let tx = guard.unchecked_transaction()?;
        let mut linked = 0;
        for code in codes {
            let code = code.trim().to_uppercase();
            linked += tx.execute(
                "UPDATE diagnosis_catalogue SET standard_ref_id = ?2
                 WHERE standard_ref_id IS NULL AND is_seeded = 1
                   AND upper(icd10_code) = ?1",
                params![code, format!("icd10:{code}")],
            )?;
        }
        for (id, loinc) in labs {
            let local_code = id.strip_prefix("lab:").unwrap_or(&id);
            linked += tx.execute(
                "UPDATE lab_tests SET standard_ref_id = ?2
                 WHERE standard_ref_id IS NULL AND is_seeded = 1
                   AND (local_code = ?1 OR (?3 != '' AND loinc_code = ?3))",
                params![local_code, id, loinc],
            )?;
        }
        for (id, inn) in ingredients {
            linked += tx.execute(
                "UPDATE drug_ingredients SET standard_ref_id = ?2
                 WHERE standard_ref_id IS NULL AND lower(inn) = lower(?1)",
                params![inn, id],
            )?;
        }
        for (id, display_name, dosage_form) in products {
            linked += tx.execute(
                "UPDATE drug_products SET standard_ref_id = ?2
                 WHERE standard_ref_id IS NULL
                   AND lower(brand) = lower(?1) AND lower(dosage_form) = lower(?3)",
                params![display_name, id, dosage_form],
            )?;
        }
        for id in doses {
            if let Some(local) = id.strip_prefix("dose:") {
                linked += tx.execute(
                    "UPDATE drug_dose_rules SET standard_ref_id = ?2
                     WHERE standard_ref_id IS NULL AND id = ?1",
                    params![local, id],
                )?;
            }
        }
        tx.commit()?;
        Ok(linked)
    }

    // ---- facility laboratory intervals ------------------------------

    pub fn list_lab_intervals(
        &self,
        lab_test_id: uuid::Uuid,
    ) -> Result<Vec<LabReferenceInterval>> {
        let guard = self.db.lock().expect("db lock poisoned");
        lab_interval_repo::list(&guard, lab_test_id)
    }

    /// Add a facility-validated interval for one local lab test. Audited
    /// in the same transaction; results snapshot the resolved values.
    pub fn set_lab_interval(
        &self,
        lab_test_id: uuid::Uuid,
        input: LabReferenceIntervalInput,
        actor: &str,
    ) -> Result<LabReferenceInterval> {
        let guard = self.db.lock().expect("db lock poisoned");
        let tx = guard.unchecked_transaction()?;
        lab_repo::require_test(&tx, lab_test_id)?;
        let interval = lab_interval_repo::insert(&tx, lab_test_id, &input, actor)?;
        crate::db::support::audit(
            &tx,
            actor,
            "LAB_REFERENCE_INTERVAL_SET",
            "reference_interval",
            &interval.id.to_string(),
            Some(
                serde_json::json!({
                    "labTestId": lab_test_id,
                    "sex": interval.sex,
                    "ageMinMonths": interval.age_min_months,
                    "ageMaxMonths": interval.age_max_months,
                    "unit": interval.unit,
                    "low": interval.low,
                    "high": interval.high,
                    "text": interval.text,
                    "criticalLow": interval.critical_low,
                    "criticalHigh": interval.critical_high,
                })
                .to_string(),
            ),
        )?;
        tx.commit()?;
        Ok(interval)
    }

    /// Hide an interval; the row is kept because verified results may
    /// have snapshotted its values.
    pub fn deactivate_lab_interval(&self, id: uuid::Uuid, actor: &str) -> Result<bool> {
        let guard = self.db.lock().expect("db lock poisoned");
        let tx = guard.unchecked_transaction()?;
        let removed = lab_interval_repo::deactivate(&tx, id)?;
        if removed {
            crate::db::support::audit(
                &tx,
                actor,
                "LAB_REFERENCE_INTERVAL_REMOVED",
                "reference_interval",
                &id.to_string(),
                None,
            )?;
        }
        tx.commit()?;
        Ok(removed)
    }

    // ---- unified search ---------------------------------------------

    /// Search standard, facility-overridden and custom entries as one
    /// list. An empty query browses the selected categories.
    pub fn search(
        &self,
        query: &str,
        kind: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ReferenceHit>> {
        let kind = kind.map(str::trim).filter(|k| !k.is_empty());
        if let Some(kind) = kind {
            ensure_kind(kind)?;
        }
        let limit = limit.clamp(1, 100);
        let query = query.trim();
        let fts = fts_query(query);
        if !query.is_empty() && fts.is_empty() {
            return Ok(Vec::new());
        }
        let mut hits = self.search_standard(&fts, kind, limit)?;
        {
            let guard = self.db.lock().expect("db lock poisoned");
            let overrides = reference_config_repo::list(&guard, kind)?;
            let active = active_standard_ids(&guard, kind)?;
            apply_overrides(&mut hits, &overrides, &active);
            hits.extend(custom_hits(&guard, query, kind, limit)?);
        }
        Ok(rank(hits, query, limit))
    }

    fn search_standard(
        &self,
        fts: &str,
        kind: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ReferenceHit>> {
        self.references.with_conn(|conn| {
            let mut sql =
                String::from("SELECT kind, ref_id, code, title FROM ref_search WHERE 1 = 1");
            let mut args: Vec<String> = Vec::new();
            if let Some(kind) = kind {
                args.push(kind.to_string());
                sql.push_str(&format!(" AND kind = ?{}", args.len()));
            }
            if !fts.is_empty() {
                args.push(fts.to_string());
                sql.push_str(&format!(" AND ref_search MATCH ?{}", args.len()));
            }
            sql.push_str(&format!(" LIMIT {}", (limit * 2).clamp(1, 400)));
            let mut stmt = conn.prepare(&sql)?;
            let refs: Vec<&dyn rusqlite::ToSql> =
                args.iter().map(|a| a as &dyn rusqlite::ToSql).collect();
            let rows = stmt.query_map(rusqlite::params_from_iter(refs), |row| {
                let code: String = row.get(2)?;
                Ok(ReferenceHit {
                    id: row.get(1)?,
                    kind: row.get(0)?,
                    code: (!code.trim().is_empty()).then_some(code),
                    title: row.get(3)?,
                    subtitle: None,
                    origin: "standard".to_string(),
                    enabled: false,
                    overridden: false,
                    deprecated: false,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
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

    /// Standard medicine product with its ingredients, used when a
    /// facility enables it.
    fn standard_medicine(&self, id: &str) -> Result<Option<StandardMedicine>> {
        self.references.with_conn(|conn| {
            let mut product = conn
                .query_row(
                    "SELECT id, display_name, dosage_form, min_age_months
                     FROM ref_medicine_product WHERE id = ?1 AND deprecated = 0",
                    [id],
                    |row| {
                        Ok(StandardMedicine {
                            id: row.get(0)?,
                            display_name: row.get(1)?,
                            dosage_form: row.get(2)?,
                            min_age_months: row.get(3)?,
                            ingredients: Vec::new(),
                        })
                    },
                )
                .optional()?;
            if let Some(product) = product.as_mut() {
                let mut stmt = conn.prepare_cached(
                    "SELECT i.id, i.inn, i.atc, i.aware_class, pi.amount, pi.unit
                     FROM ref_product_ingredient pi
                     JOIN ref_ingredient i ON i.id = pi.ingredient_id
                     WHERE pi.product_id = ?1",
                )?;
                let rows = stmt.query_map([id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, f64>(4)?,
                        row.get::<_, String>(5)?,
                    ))
                })?;
                for row in rows {
                    product.ingredients.push(row?);
                }
            }
            Ok(product)
        })
    }

    /// Standard diagnosis summary used to keep the local working copy
    /// in step (title, category, code).
    fn standard_diagnosis(&self, id: &str) -> Result<Option<StandardDiagnosis>> {        self.references.with_conn(|conn| {
            Ok(conn
                .query_row(
                    "SELECT id, title, chapter, icd10_code, icd11_code
                     FROM ref_diagnosis WHERE id = ?1 AND deprecated = 0",
                    [id],
                    |row| {
                        Ok(StandardDiagnosis {
                            id: row.get(0)?,
                            title: row.get(1)?,
                            chapter: row.get(2)?,
                            icd10_code: row.get(3)?,
                            icd11_code: row.get(4)?,
                        })
                    },
                )
                .optional()?)
        })
    }

    /// Standard laboratory test summary plus its default interval (the
    /// one with no age/sex/method dimension), used when a facility first
    /// enables it.
    fn standard_lab(&self, id: &str) -> Result<Option<StandardLab>> {
        self.references.with_conn(|conn| {
            let mut out = conn
                .query_row(
                    "SELECT id, display_name, category, specimen_type, value_type,
                            default_unit, is_panel, loinc_code
                     FROM ref_lab_test WHERE id = ?1 AND deprecated = 0",
                    [id],
                    |row| {
                        Ok(StandardLab {
                            id: row.get(0)?,
                            display_name: row.get(1)?,
                            category: row.get(2)?,
                            specimen_type: row.get(3)?,
                            value_type: row.get(4)?,
                            unit: row.get(5)?,
                            is_panel: row.get::<_, i64>(6)? != 0,
                            loinc_code: row.get(7)?,
                            low: None,
                            high: None,
                            ref_text: None,
                            critical_low: None,
                            critical_high: None,
                        })
                    },
                )
                .optional()?;
            if let Some(standard) = out.as_mut() {
                let interval = conn
                    .query_row(
                        "SELECT unit, low, high, text, critical_low, critical_high
                         FROM ref_lab_interval
                         WHERE test_id = ?1 AND sex = '' AND age_min_months IS NULL
                         ORDER BY id LIMIT 1",
                        [id],
                        |row| {
                            Ok((
                                row.get::<_, Option<String>>(0)?,
                                row.get::<_, Option<f64>>(1)?,
                                row.get::<_, Option<f64>>(2)?,
                                row.get::<_, Option<String>>(3)?,
                                row.get::<_, Option<f64>>(4)?,
                                row.get::<_, Option<f64>>(5)?,
                            ))
                        },
                    )
                    .optional()?;
                if let Some((unit, low, high, text, critical_low, critical_high)) = interval {
                    standard.unit = unit.or_else(|| standard.unit.clone());
                    standard.low = low;
                    standard.high = high;
                    standard.ref_text = text;
                    standard.critical_low = critical_low;
                    standard.critical_high = critical_high;
                }
            }
            Ok(out)
        })
    }
}

fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// FTS5 prefix query from free text: every alphanumeric token becomes a
/// quoted prefix term, so punctuation or FTS operators in user input can
/// never break the query.
fn fts_query(query: &str) -> String {
    query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| format!("\"{token}\"*"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn apply_overrides(
    hits: &mut [ReferenceHit],
    overrides: &[FacilityReferenceEntry],
    active: &std::collections::HashSet<(String, String)>,
) {
    for hit in hits.iter_mut() {
        let entry = overrides
            .iter()
            .find(|o| o.kind == hit.kind && o.standard_ref_id == hit.id);
        // Diagnosis, lab and medicine entries are enabled set members:
        // an explicit facility decision wins, otherwise an active local
        // working copy counts, otherwise the entry is disabled. Shared
        // vocabulary (units, terms) is always available.
        let gated = matches!(
            hit.kind.as_str(),
            "diagnosis" | "lab_test" | "medicine" | "dose_template"
        );
        hit.enabled = if !gated {
            true
        } else {
            match entry {
                Some(entry) => entry.enabled,
                None => active.contains(&(hit.kind.clone(), hit.id.clone())),
            }
        };
        let Some(entry) = entry else {
            continue;
        };
        hit.overridden = true;
        if let Some(name) = &entry.display_name_override {
            hit.title.clone_from(name);
        }
        if let Some(description) = &entry.description_override {
            hit.subtitle = Some(description.clone());
        }
    }
}

/// Standard ids whose local working copy is currently active. On a fresh
/// install the catalogues are disabled, so this set is empty until the
/// clinic enables something.
fn active_standard_ids(
    conn: &Connection,
    kind: Option<&str>,
) -> Result<std::collections::HashSet<(String, String)>> {
    let mut out = std::collections::HashSet::new();
    if kind.is_none() || kind == Some("diagnosis") {
        let mut stmt = conn.prepare_cached(
            "SELECT standard_ref_id FROM diagnosis_catalogue
             WHERE standard_ref_id IS NOT NULL AND is_active = 1",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            out.insert(("diagnosis".to_string(), row?));
        }
    }
    if kind.is_none() || kind == Some("lab_test") {
        let mut stmt = conn.prepare_cached(
            "SELECT standard_ref_id FROM lab_tests
             WHERE standard_ref_id IS NOT NULL AND is_active = 1",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            out.insert(("lab_test".to_string(), row?));
        }
    }
    if kind.is_none() || kind == Some("medicine") {
        let mut stmt = conn.prepare_cached(
            "SELECT standard_ref_id FROM drug_products
             WHERE standard_ref_id IS NOT NULL AND is_active = 1",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            out.insert(("medicine".to_string(), row?));
        }
    }
    if kind.is_none() || kind == Some("dose_template") {
        let mut stmt = conn.prepare_cached(
            "SELECT standard_ref_id FROM drug_dose_rules
             WHERE standard_ref_id IS NOT NULL AND is_active = 1",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            out.insert(("dose_template".to_string(), row?));
        }
    }
    Ok(out)
}

/// Facility-owned entries live in the existing local catalogue tables
/// (`is_seeded = 0`), never in the standard library.
fn custom_hits(
    conn: &Connection,
    query: &str,
    kind: Option<&str>,
    limit: usize,
) -> Result<Vec<ReferenceHit>> {
    let has_query = i64::from(!query.is_empty());
    let like = like_pattern(query);
    let limit = limit as i64;
    let mut out = Vec::new();

    if kind.is_none() || kind == Some("diagnosis") {
        let mut stmt = conn.prepare_cached(
            "SELECT id, coalesce(icd10_code, ''), description, category, subcategory
             FROM diagnosis_catalogue
             WHERE is_seeded = 0 AND is_active = 1
               AND (CAST(?1 AS INTEGER) = 0 OR description LIKE ?2 ESCAPE '\\'
                    OR keywords LIKE ?2 ESCAPE '\\'
                    OR coalesce(icd10_code, '') LIKE ?2 ESCAPE '\\')
             ORDER BY description LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![has_query, like, limit], |row| {
            let category: String = row.get(3)?;
            let subcategory: Option<String> = row.get(4)?;
            Ok(ReferenceHit {
                id: row.get(0)?,
                kind: "diagnosis".to_string(),
                code: none_if_empty(row.get(1)?),
                title: row.get(2)?,
                subtitle: joined_subtitle(&category, subcategory.as_deref()),
                origin: "custom".to_string(),
                enabled: true,
                overridden: false,
                deprecated: false,
            })
        })?;
        for row in rows {
            out.push(row?);
        }
    }

    if kind.is_none() || kind == Some("lab_test") {
        let mut stmt = conn.prepare_cached(
            "SELECT id, local_code, display_name, category FROM lab_tests
             WHERE is_seeded = 0 AND is_active = 1
               AND (CAST(?1 AS INTEGER) = 0 OR display_name LIKE ?2 ESCAPE '\\'
                    OR synonyms LIKE ?2 ESCAPE '\\'
                    OR local_code LIKE ?2 ESCAPE '\\')
             ORDER BY display_name LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![has_query, like, limit], |row| {
            let category: String = row.get(3)?;
            Ok(ReferenceHit {
                id: row.get(0)?,
                kind: "lab_test".to_string(),
                code: none_if_empty(row.get(1)?),
                title: row.get(2)?,
                subtitle: joined_subtitle(&category, None),
                origin: "custom".to_string(),
                enabled: true,
                overridden: false,
                deprecated: false,
            })
        })?;
        for row in rows {
            out.push(row?);
        }
    }

    if kind.is_none() || kind == Some("medicine") {
        let mut stmt = conn.prepare_cached(
            "SELECT id, brand, dosage_form FROM drug_products
             WHERE is_seeded = 0 AND is_active = 1
               AND (CAST(?1 AS INTEGER) = 0 OR brand LIKE ?2 ESCAPE '\\'
                    OR aliases LIKE ?2 ESCAPE '\\')
             ORDER BY brand LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![has_query, like, limit], |row| {
            let form: String = row.get(2)?;
            Ok(ReferenceHit {
                id: row.get(0)?,
                kind: "medicine".to_string(),
                code: None,
                title: row.get(1)?,
                subtitle: joined_subtitle(&form, None),
                origin: "custom".to_string(),
                enabled: true,
                overridden: false,
                deprecated: false,
            })
        })?;
        for row in rows {
            out.push(row?);
        }
    }

    Ok(out)
}

fn joined_subtitle(first: &str, second: Option<&str>) -> Option<String> {
    let first = first.trim();
    let second = second.map(str::trim).filter(|s| !s.is_empty());
    match (first.is_empty(), second) {
        (true, None) => None,
        (true, Some(second)) => Some(second.to_string()),
        (false, None) => Some(first.to_string()),
        (false, Some(second)) => Some(format!("{first} · {second}")),
    }
}

fn none_if_empty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

fn rank(mut hits: Vec<ReferenceHit>, query: &str, limit: usize) -> Vec<ReferenceHit> {
    hits.sort_by(|a, b| {
        score(b, query)
            .cmp(&score(a, query))
            .then_with(|| a.title.cmp(&b.title))
    });
    let mut seen = std::collections::HashSet::new();
    hits.retain(|hit| seen.insert((hit.kind.clone(), hit.id.clone())));
    hits.truncate(limit);
    hits
}

/// Exact code beats code prefix beats title prefix beats substring.
fn score(hit: &ReferenceHit, query: &str) -> i64 {
    if query.is_empty() {
        return 0;
    }
    let query = query.to_lowercase();
    let title = hit.title.to_lowercase();
    let code = hit.code.as_deref().unwrap_or("").to_lowercase();
    let mut score = 10;
    if code == query {
        score += 1000;
    } else if code.starts_with(&query) {
        score += 400;
    } else if code.contains(&query) {
        score += 150;
    }
    if title == query {
        score += 800;
    } else if title.starts_with(&query) {
        score += 500;
    } else if title.contains(&query) {
        score += 200;
    }
    score
}

/// Standard diagnosis fields the local working copy mirrors.
struct StandardDiagnosis {
    id: String,
    title: String,
    chapter: Option<String>,
    icd10_code: Option<String>,
    icd11_code: Option<String>,
}

/// Keep `diagnosis_catalogue` (the consultation picker's source) in step
/// with a facility decision about a standard diagnosis: enable/disable and
/// apply the display override. The standard library itself is untouched.
fn mirror_diagnosis(
    tx: &Connection,
    standard: &StandardDiagnosis,
    entry: &FacilityReferenceEntry,
    actor: &str,
) -> Result<()> {
    let title = entry
        .display_name_override
        .clone()
        .unwrap_or_else(|| standard.title.clone());
    if let Some(local) = diagnosis_catalog_repo::get_by_standard_ref(tx, &standard.id)? {
        tx.execute(
            "UPDATE diagnosis_catalogue SET description = ?2, is_active = ?3 WHERE id = ?1",
            params![local.id.to_string(), title, i64::from(entry.enabled)],
        )?;
        return Ok(());
    }
    if !entry.enabled {
        return Ok(());
    }
    if let Some(code) = standard
        .icd10_code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
    {
        if let Some(existing) = diagnosis_catalog_repo::get_by_code(tx, code)? {
            return Err(AppError::conflict(format!(
                "a local diagnosis '{}' already uses code {code}; rename or link it first",
                existing.description
            )));
        }
    }
    let local = DiagnosisCatalogueEntry {
        id: uuid::Uuid::new_v4(),
        icd10_code: standard.icd10_code.clone(),
        description: title,
        category: category_for_chapter(standard.chapter.as_deref().unwrap_or("")).to_string(),
        subcategory: standard.chapter.clone(),
        keywords: format!(
            "{} {}",
            standard.title.to_lowercase(),
            standard.icd11_code.clone().unwrap_or_default()
        )
        .trim()
        .to_string(),
        tier: "SPECIFIC".to_string(),
        is_seeded: true,
        is_active: true,
        created_by: Some(actor.to_string()),
        created_at: chrono::Utc::now(),
    };
    diagnosis_catalog_repo::insert_entry(tx, &local)?;
    tx.execute(
        "UPDATE diagnosis_catalogue SET standard_ref_id = ?2 WHERE id = ?1",
        params![local.id.to_string(), standard.id],
    )?;
    Ok(())
}

/// Restore the standard title and re-enable the working copy.
fn restore_diagnosis(tx: &Connection, standard: &StandardDiagnosis) -> Result<()> {
    if let Some(local) = diagnosis_catalog_repo::get_by_standard_ref(tx, &standard.id)? {
        tx.execute(
            "UPDATE diagnosis_catalogue SET description = ?2, is_active = 1 WHERE id = ?1",
            params![local.id.to_string(), standard.title],
        )?;
    }
    Ok(())
}

/// Map a standard chapter onto the clinic's fixed category vocabulary.
/// Existing catalogue categories pass through unchanged; ICD-11 chapters
/// are matched by their subject words.
fn category_for_chapter(chapter: &str) -> &'static str {
    let chapter = chapter.trim();
    if let Some(exact) = DIAGNOSIS_CATEGORIES.iter().find(|c| **c == chapter) {
        return exact;
    }
    let c = chapter.to_lowercase();
    if c.contains("infect") || c.contains("parasitic") {
        "Infectious & tropical"
    } else if c.contains("neoplasm") {
        "Neoplasms & rare"
    } else if c.contains("blood") || c.contains("immune") {
        "Blood & immune"
    } else if c.contains("endocrine") || c.contains("metabolic") {
        "Endocrine & metabolic"
    } else if c.contains("mental") || c.contains("behaviour") || c.contains("sleep") {
        "Psychiatric"
    } else if c.contains("nervous") {
        "Neurology"
    } else if c.contains("visual") || c.contains("ear") {
        "Eye & ENT"
    } else if c.contains("circulatory") {
        "Cardiovascular"
    } else if c.contains("respiratory") {
        "Respiratory"
    } else if c.contains("digestive") {
        "Gastrointestinal & liver"
    } else if c.contains("skin") {
        "Skin"
    } else if c.contains("musculoskeletal") || c.contains("connective") {
        "Musculoskeletal"
    } else if c.contains("genitourinary") || c.contains("sexual") {
        "Genitourinary & STI"
    } else if c.contains("pregnancy") || c.contains("childbirth") || c.contains("puerperium") {
        "Maternal & gynaecological"
    } else if c.contains("perinatal") || c.contains("developmental") || c.contains("paediatric") {
        "Paediatric & nutrition"
    } else if c.contains("oral") || c.contains("dental") {
        "Oral & dental"
    } else if c.contains("injury") || c.contains("poisoning") || c.contains("external") {
        "Injury & poisoning"
    } else {
        "Symptoms & ill-defined"
    }
}

/// Standard laboratory fields mirrored into the local catalogue.
struct StandardLab {
    id: String,
    display_name: String,
    category: String,
    specimen_type: String,
    value_type: String,
    unit: Option<String>,
    is_panel: bool,
    loinc_code: Option<String>,
    low: Option<f64>,
    high: Option<f64>,
    ref_text: Option<String>,
    critical_low: Option<f64>,
    critical_high: Option<f64>,
}

/// Local code for a standard test that is not mirrored yet: the built-in
/// catalogue code when there is one, otherwise a LOINC-derived code.
fn local_code_for(standard: &StandardLab) -> String {
    if let Some(rest) = standard.id.strip_prefix("lab:") {
        return rest.to_string();
    }
    if let Some(loinc) = standard
        .loinc_code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
    {
        return format!("LOINC-{loinc}");
    }
    standard.id.clone()
}

/// Keep the local laboratory catalogue in step with a facility decision:
/// enable/disable and display-name override. Existing order/result
/// snapshots are never touched.
fn mirror_lab(
    tx: &Connection,
    standard: &StandardLab,
    entry: &FacilityReferenceEntry,
    _actor: &str,
) -> Result<()> {
    let title = entry
        .display_name_override
        .clone()
        .unwrap_or_else(|| standard.display_name.clone());
    if let Some(local) = lab_repo::get_by_standard_ref(tx, &standard.id)? {
        tx.execute(
            "UPDATE lab_tests SET display_name = ?2, is_active = ?3 WHERE id = ?1",
            params![local.id.to_string(), title, i64::from(entry.enabled)],
        )?;
        return Ok(());
    }
    if !entry.enabled {
        return Ok(());
    }
    let local_code = local_code_for(standard);
    if lab_repo::get_test_by_code(tx, &local_code)?.is_some() {
        return Err(AppError::conflict(format!(
            "a local lab test already uses code '{local_code}'; rename or link it first"
        )));
    }
    if let Some(loinc) = standard
        .loinc_code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
    {
        let existing: i64 = tx.query_row(
            "SELECT COUNT(*) FROM lab_tests WHERE loinc_code = ?1",
            [loinc],
            |row| row.get(0),
        )?;
        if existing > 0 {
            return Err(AppError::conflict(format!(
                "a local lab test already carries LOINC {loinc}"
            )));
        }
    }
    let test = LabTest {
        id: uuid::Uuid::new_v4(),
        local_code,
        display_name: title,
        synonyms: None,
        category: standard.category.clone(),
        specimen_type: standard.specimen_type.clone(),
        tube_type: None,
        loinc_code: standard.loinc_code.clone(),
        value_type: standard.value_type.clone(),
        unit: standard.unit.clone(),
        ref_low: standard.low,
        ref_high: standard.high,
        ref_text: standard.ref_text.clone(),
        critical_low: standard.critical_low,
        critical_high: standard.critical_high,
        allowed_values: Vec::new(),
        normal_values: Vec::new(),
        plain_explanation: None,
        quick_comments: Vec::new(),
        price_ugx: 0,
        is_panel: standard.is_panel,
        is_active: true,
        is_seeded: true,
        created_at: chrono::Utc::now(),
    };
    lab_repo::insert_test(tx, &test)?;
    tx.execute(
        "UPDATE lab_tests SET standard_ref_id = ?2 WHERE id = ?1",
        params![test.id.to_string(), standard.id],
    )?;
    Ok(())
}

/// Restore the standard display name and re-enable the working copy.
fn restore_lab(tx: &Connection, standard: &StandardLab) -> Result<()> {
    if let Some(local) = lab_repo::get_by_standard_ref(tx, &standard.id)? {
        tx.execute(
            "UPDATE lab_tests SET display_name = ?2, is_active = 1 WHERE id = ?1",
            params![local.id.to_string(), standard.display_name],
        )?;
    }
    Ok(())
}

/// Standard medicine product mirrored into the local drug reference.
struct StandardMedicine {
    id: String,
    display_name: String,
    dosage_form: String,
    min_age_months: Option<i64>,
    /// (standard ingredient id, INN, ATC, AWaRe class, amount, unit)
    ingredients: Vec<(String, String, String, String, f64, String)>,
}

/// Enable/disable a standard medicine in the local drug reference. The
/// first enable materialises the product (and any missing ingredients);
/// later changes only flip its active flag. Stock and prices are never
/// touched here.
fn mirror_medicine(
    tx: &Connection,
    standard: &StandardMedicine,
    entry: &FacilityReferenceEntry,
) -> Result<()> {
    let title = entry
        .display_name_override
        .clone()
        .unwrap_or_else(|| standard.display_name.clone());
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM drug_products WHERE standard_ref_id = ?1",
            [&standard.id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        tx.execute(
            "UPDATE drug_products SET brand = ?2, is_active = ?3 WHERE id = ?1",
            params![id, title, i64::from(entry.enabled)],
        )?;
        if entry.enabled {
            activate_rules_for_product(tx, &id)?;
        }
        return Ok(());
    }
    if !entry.enabled {
        return Ok(());
    }
    let mut composition = Vec::new();
    for (standard_id, inn, atc, aware, amount, unit) in &standard.ingredients {
        let local: Option<String> = tx
            .query_row(
                "SELECT id FROM drug_ingredients
                 WHERE standard_ref_id = ?1 OR lower(inn) = lower(?2)
                 ORDER BY (standard_ref_id = ?1) DESC LIMIT 1",
                params![standard_id, inn],
                |row| row.get(0),
            )
            .optional()?;
        let local_id = match local {
            Some(id) => {
                tx.execute(
                    "UPDATE drug_ingredients
                     SET standard_ref_id = coalesce(standard_ref_id, ?2)
                     WHERE id = ?1",
                    params![id, standard_id],
                )?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO drug_ingredients
                         (id, inn, aliases, atc, aware_class, is_seeded, standard_ref_id)
                     VALUES (?1, ?2, '', ?3, ?4, 1, ?1)",
                    params![standard_id, inn, atc, aware],
                )?;
                standard_id.clone()
            }
        };
        composition.push((local_id, *amount, unit.clone()));
    }
    let local_id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO drug_products
             (id, brand, dosage_form, min_age_months, aliases, is_seeded, is_active,
              standard_ref_id)
         VALUES (?1, ?2, ?3, ?4, '', 1, 1, ?5)",
        params![
            local_id,
            title,
            standard.dosage_form,
            standard.min_age_months,
            standard.id
        ],
    )?;
    for (ingredient, amount, unit) in composition {
        tx.execute(
            "INSERT OR REPLACE INTO drug_product_ingredients
                 (product_id, ingredient_id, amount, amount_unit)
             VALUES (?1, ?2, ?3, ?4)",
            params![local_id, ingredient, amount, unit],
        )?;
    }
    activate_rules_for_product(tx, &local_id)?;
    Ok(())
}

/// Make the dosing rules that belong to a product's ingredients usable.
/// Rules without a standard link are left alone (custom rules).
fn activate_rules_for_product(tx: &Connection, product_id: &str) -> Result<()> {
    tx.execute(
        "UPDATE drug_dose_rules SET is_active = 1
         WHERE standard_ref_id IS NOT NULL
           AND ingredient_id IN (
               SELECT ingredient_id FROM drug_product_ingredients
               WHERE product_id = ?1)",
        params![product_id],
    )?;
    Ok(())
}

fn restore_medicine(tx: &Connection, standard: &StandardMedicine) -> Result<()> {
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM drug_products WHERE standard_ref_id = ?1",
            [&standard.id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        tx.execute(
            "UPDATE drug_products SET brand = ?2, is_active = 1 WHERE id = ?1",
            params![id, standard.display_name],
        )?;
        activate_rules_for_product(tx, &id)?;
    }
    Ok(())
}
