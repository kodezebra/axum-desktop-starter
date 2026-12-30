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
        let dose_template = if kind == "dose_template" {
            self.standard_dose_template(standard_ref_id)?
        } else {
            None
        };
        let dose_templates = if medicine.is_some() || dose_template.is_some() {
            self.all_dose_templates()?
        } else {
            Vec::new()
        };
        if diagnosis.is_none()
            && lab.is_none()
            && medicine.is_none()
            && dose_template.is_none()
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
            mirror_medicine(&tx, standard, &stored, &dose_templates)?;
        }
        if let Some(standard) = &dose_template {
            mirror_dose_template(&tx, standard, &dose_templates, stored.enabled)?;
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
        let dose_template = if kind == "dose_template" {
            self.standard_dose_template(standard_ref_id)?
        } else {
            None
        };
        let dose_templates = if medicine.is_some() || dose_template.is_some() {
            self.all_dose_templates()?
        } else {
            Vec::new()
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
            restore_medicine(&tx, standard, &dose_templates)?;
        }
        if let Some(standard) = &dose_template {
            mirror_dose_template(&tx, standard, &dose_templates, true)?;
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
        let (codes, labs, ingredients, products, doses, dose_templates) =
            self.references.with_conn(|conn| {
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
            drop(stmt);
            let out_templates = load_all_dose_templates(conn)?;
            Ok((
                out_codes,
                out_labs,
                out_ingredients,
                out_products,
                out_doses,
                out_templates,
            ))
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
        // Materialise imported dose templates for ingredients the clinic
        // already has; new rules stay inactive until a product or the
        // template itself is enabled.
        linked += apply_dose_templates(&tx, &dose_templates, None)?;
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

    /// Standard dose template used when a facility enables it so the
    /// dose calculator can pick it up.
    fn standard_dose_template(&self, id: &str) -> Result<Option<StandardDoseTemplate>> {
        self.references.with_conn(|conn| load_dose_template(conn, id))
    }

    fn all_dose_templates(&self) -> Result<Vec<StandardDoseTemplate>> {
        self.references.with_conn(load_all_dose_templates)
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
            let mut out = load_one_standard_lab(conn, id)?;
            if let Some(standard) = out.as_mut() {
                if standard.is_panel {
                    let mut stmt = conn.prepare(
                        "SELECT component_id FROM ref_lab_panel_item
                         WHERE panel_id = ?1 ORDER BY sort_order",
                    )?;
                    let comp_ids: Vec<String> = stmt
                        .query_map([id], |r| r.get(0))?
                        .collect::<std::result::Result<_, _>>()?;
                    for comp_id in comp_ids {
                        if let Some(comp) = load_one_standard_lab(conn, &comp_id)? {
                            standard.components.push(comp);
                        }
                    }
                }
            }
            Ok(out)
        })
    }
}

fn load_one_standard_lab(conn: &Connection, id: &str) -> Result<Option<StandardLab>> {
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
                    components: Vec::new(),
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
    components: Vec<StandardLab>,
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

/// A component materialised for an enabled standard panel must be active,
/// otherwise the panel cannot be ordered, edited, or saved again. Reused
/// local rows are reactivated only in `reuse_existing` mode (panel parts).
fn active_component(tx: &Connection, local: LabTest) -> Result<LabTest> {
    if !local.is_active {
        lab_repo::set_test_active(tx, local.id, true)?;
        return lab_repo::require_test(tx, local.id);
    }
    Ok(local)
}

fn ensure_standard_lab_row(
    tx: &Connection,
    standard: &StandardLab,
    title: &str,
    reuse_existing: bool,
) -> Result<LabTest> {
    if let Some(local) = lab_repo::get_by_standard_ref(tx, &standard.id)? {
        return if reuse_existing {
            active_component(tx, local)
        } else {
            Ok(local)
        };
    }
    let local_code = local_code_for(standard);
    if let Some(existing) = lab_repo::get_test_by_code(tx, &local_code)? {
        if reuse_existing {
            return active_component(tx, existing);
        }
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
        if let Some(existing_id) = tx
            .query_row(
                "SELECT id FROM lab_tests WHERE loinc_code = ?1 LIMIT 1",
                [loinc],
                |row| row.get::<_, String>(0),
            )
            .optional()?
        {
            if reuse_existing {
                if let Ok(uid) = uuid::Uuid::parse_str(&existing_id) {
                    return active_component(tx, lab_repo::require_test(tx, uid)?);
                }
            }
            return Err(AppError::conflict(format!(
                "a local lab test already carries LOINC {loinc}"
            )));
        }
    }
    let test = LabTest {
        id: uuid::Uuid::new_v4(),
        local_code,
        display_name: title.to_string(),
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
        is_component_only: false,
        is_active: true,
        is_seeded: true,
        created_at: chrono::Utc::now(),
    };
    lab_repo::insert_test(tx, &test)?;
    tx.execute(
        "UPDATE lab_tests SET standard_ref_id = ?2 WHERE id = ?1",
        params![test.id.to_string(), standard.id],
    )?;
    Ok(test)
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
    let panel_id = if let Some(local) = lab_repo::get_by_standard_ref(tx, &standard.id)? {
        tx.execute(
            "UPDATE lab_tests SET display_name = ?2, is_active = ?3 WHERE id = ?1",
            params![local.id.to_string(), title, i64::from(entry.enabled)],
        )?;
        local.id
    } else {
        if !entry.enabled {
            return Ok(());
        }
        ensure_standard_lab_row(tx, standard, &title, false)?.id
    };
    if entry.enabled
        && standard.is_panel
        && !standard.components.is_empty()
        && lab_repo::list_panel_components(tx, panel_id)?.is_empty()
    {
        let mut resolved = Vec::with_capacity(standard.components.len());
        for comp in &standard.components {
            resolved.push(ensure_standard_lab_row(tx, comp, &comp.display_name, true)?);
        }
        lab_repo::insert_panel_items(tx, panel_id, &resolved)?;
    }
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
    dose_templates: &[StandardDoseTemplate],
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
            let ingredient_ids: Vec<String> = tx
                .prepare_cached(
                    "SELECT ingredient_id FROM drug_product_ingredients WHERE product_id = ?1",
                )?
                .query_map([&id], |row| row.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            apply_dose_templates(tx, dose_templates, Some(&ingredient_ids))?;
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
    let mut ingredient_ids = Vec::new();
    for (ingredient, amount, unit) in composition {
        tx.execute(
            "INSERT OR REPLACE INTO drug_product_ingredients
                 (product_id, ingredient_id, amount, amount_unit)
             VALUES (?1, ?2, ?3, ?4)",
            params![local_id, ingredient, amount, unit],
        )?;
        ingredient_ids.push(ingredient);
    }
    apply_dose_templates(tx, dose_templates, Some(&ingredient_ids))?;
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

fn restore_medicine(
    tx: &Connection,
    standard: &StandardMedicine,
    dose_templates: &[StandardDoseTemplate],
) -> Result<()> {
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
        let ingredient_ids: Vec<String> = tx
            .prepare_cached(
                "SELECT ingredient_id FROM drug_product_ingredients WHERE product_id = ?1",
            )?
            .query_map([&id], |row| row.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        apply_dose_templates(tx, dose_templates, Some(&ingredient_ids))?;
        activate_rules_for_product(tx, &id)?;
    }
    Ok(())
}

/// One sourced standard dosing template, as loaded from `ref_dose_template`.
struct StandardDoseTemplate {
    id: String,
    ingredient_id: Option<String>,
    ingredient_inn: Option<String>,
    ingredient_atc: Option<String>,
    ingredient_aware: Option<String>,
    indication: String,
    icd10_prefix: Option<String>,
    combo_with_id: Option<String>,
    combo_inn: Option<String>,
    age_min_months: Option<i64>,
    age_max_months: Option<i64>,
    weight_min_kg: f64,
    weight_max_kg: f64,
    fixed_dose: Option<f64>,
    dose_unit: String,
    mg_per_kg: Option<f64>,
    doses_per_day: i64,
    frequency: String,
    route: String,
    duration_days: Option<i64>,
    max_single_dose: Option<f64>,
    max_daily_dose: Option<f64>,
    max_mg_per_kg_day: Option<f64>,
    min_age_warning_months: Option<i64>,
    instructions: String,
    source: String,
}

fn load_dose_template(conn: &Connection, id: &str) -> Result<Option<StandardDoseTemplate>> {
    Ok(conn
        .query_row(
            "SELECT t.id, t.ingredient_id, i.inn, i.atc, i.aware_class,
                    t.indication, t.icd10_prefix, t.combo_with_id, ci.inn,
                    t.age_min_months, t.age_max_months, t.weight_min_kg, t.weight_max_kg,
                    t.fixed_dose, t.dose_unit, t.mg_per_kg, t.doses_per_day, t.frequency,
                    t.route, t.duration_days, t.max_single_dose, t.max_daily_dose,
                    t.max_mg_per_kg_day, t.min_age_warning_months, t.instructions, t.source
             FROM ref_dose_template t
             LEFT JOIN ref_ingredient i ON i.id = t.ingredient_id
             LEFT JOIN ref_ingredient ci ON ci.id = t.combo_with_id
             WHERE t.id = ?1 AND t.deprecated = 0",
            [id],
            |row| {
                Ok(StandardDoseTemplate {
                    id: row.get(0)?,
                    ingredient_id: row.get(1)?,
                    ingredient_inn: row.get(2)?,
                    ingredient_atc: row.get(3)?,
                    ingredient_aware: row.get(4)?,
                    indication: row.get(5)?,
                    icd10_prefix: row.get(6)?,
                    combo_with_id: row.get(7)?,
                    combo_inn: row.get(8)?,
                    age_min_months: row.get(9)?,
                    age_max_months: row.get(10)?,
                    weight_min_kg: row.get(11)?,
                    weight_max_kg: row.get(12)?,
                    fixed_dose: row.get(13)?,
                    dose_unit: row.get(14)?,
                    mg_per_kg: row.get(15)?,
                    doses_per_day: row.get(16)?,
                    frequency: row.get(17)?,
                    route: row.get(18)?,
                    duration_days: row.get(19)?,
                    max_single_dose: row.get(20)?,
                    max_daily_dose: row.get(21)?,
                    max_mg_per_kg_day: row.get(22)?,
                    min_age_warning_months: row.get(23)?,
                    instructions: row.get(24)?,
                    source: row.get(25)?,
                })
            },
        )
        .optional()?)
}

/// Find the local `drug_ingredients` row corresponding to a standard
/// ingredient id, preferring the row explicitly linked by `standard_ref_id`.
fn local_ingredient_id(
    tx: &Connection,
    standard_id: &str,
    inn: Option<&str>,
) -> Result<Option<String>> {
    Ok(tx
        .query_row(
            "SELECT id FROM drug_ingredients
             WHERE standard_ref_id = ?1
                OR (?2 IS NOT NULL AND lower(inn) = lower(?2))
             ORDER BY (standard_ref_id = ?1) DESC LIMIT 1",
            params![standard_id, inn],
            |row| row.get(0),
        )
        .optional()?)
}

/// All non-deprecated standard dosing templates, read from the reference
/// library before the operational transaction begins.
fn load_all_dose_templates(conn: &Connection) -> Result<Vec<StandardDoseTemplate>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM ref_dose_template WHERE deprecated = 0 ORDER BY id",
    )?;
    let ids: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<std::result::Result<_, _>>()?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(template) = load_dose_template(conn, &id)? {
            out.push(template);
        }
    }
    Ok(out)
}

/// Copy standard dosing templates into `drug_dose_rules` so the dose
/// calculator can use them. Existing rules (including hand-edited ones)
/// are never overwritten; new rules start inactive and are activated
/// when a product containing their ingredient is enabled. `only_for`
/// limits the copy to the given local ingredient ids.
fn apply_dose_templates(
    tx: &Connection,
    templates: &[StandardDoseTemplate],
    only_for: Option<&[String]>,
) -> Result<usize> {
    let mut copied = 0;
    for template in templates {
        let Some(std_ing) = template.ingredient_id.as_deref() else {
            continue;
        };
        let Some(local_ing) =
            local_ingredient_id(tx, std_ing, template.ingredient_inn.as_deref())?
        else {
            continue;
        };
        if let Some(only) = only_for {
            if !only.contains(&local_ing) {
                continue;
            }
        }
        let exists: i64 = tx.query_row(
            "SELECT COUNT(*) FROM drug_dose_rules WHERE standard_ref_id = ?1",
            [&template.id],
            |row| row.get(0),
        )?;
        if exists > 0 {
            continue;
        }
        let combo = match template.combo_with_id.as_deref() {
            Some(std_id) => {
                local_ingredient_id(tx, std_id, template.combo_inn.as_deref())?
            }
            None => None,
        };
        // `drug_dose_rules.fixed_mg_per_dose` is always mg; only copy
        // fixed doses expressed in mg (skip IU, mcg, puffs, ...).
        let fixed_mg = if template.dose_unit.trim().eq_ignore_ascii_case("mg") {
            template.fixed_dose
        } else {
            None
        };
        tx.execute(
            "INSERT OR IGNORE INTO drug_dose_rules
                 (id, ingredient_id, indication, icd10_prefix, combo_with_id,
                  age_min_months, age_max_months, weight_min_kg, weight_max_kg,
                  mg_per_kg_per_dose, fixed_mg_per_dose, doses_per_day, frequency,
                  route, duration_days, max_mg_per_kg_day, max_fixed_mg_day,
                  max_fixed_mg_per_dose, min_age_warning_months, instructions,
                  source, is_seeded, is_active, standard_ref_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                     ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, 1, 0, ?1)",
            params![
                template.id,
                local_ing,
                template.indication,
                template.icd10_prefix,
                combo,
                template.age_min_months,
                template.age_max_months,
                template.weight_min_kg,
                template.weight_max_kg,
                template.mg_per_kg,
                fixed_mg,
                template.doses_per_day,
                template.frequency,
                template.route,
                template.duration_days,
                template.max_mg_per_kg_day,
                template.max_daily_dose,
                template.max_single_dose,
                template.min_age_warning_months,
                template.instructions,
                template.source,
            ],
        )?;
        copied += 1;
    }
    Ok(copied)
}

fn ensure_local_ingredient(
    tx: &Connection,
    standard_id: &str,
    inn: Option<&str>,
    atc: Option<&str>,
    aware: Option<&str>,
) -> Result<Option<String>> {
    if let Some(id) = local_ingredient_id(tx, standard_id, inn)? {
        return Ok(Some(id));
    }
    let Some(inn) = inn else {
        return Ok(None);
    };
    tx.execute(
        "INSERT INTO drug_ingredients
             (id, inn, aliases, atc, aware_class, is_seeded, standard_ref_id)
         VALUES (?1, ?2, '', ?3, ?4, 1, ?1)",
        params![
            standard_id,
            inn,
            atc.unwrap_or(""),
            aware.unwrap_or("")
        ],
    )?;
    Ok(Some(standard_id.to_string()))
}

/// Apply a facility decision on one standard dose template: materialise
/// its local dosing rule and flip its active flag.
fn mirror_dose_template(
    tx: &Connection,
    standard: &StandardDoseTemplate,
    templates: &[StandardDoseTemplate],
    enabled: bool,
) -> Result<()> {
    let local_ing = match standard.ingredient_id.as_deref() {
        Some(id) => ensure_local_ingredient(
            tx,
            id,
            standard.ingredient_inn.as_deref(),
            standard.ingredient_atc.as_deref(),
            standard.ingredient_aware.as_deref(),
        )?,
        None => None,
    };
    if let Some(combo_id) = standard.combo_with_id.as_deref() {
        ensure_local_ingredient(
            tx,
            combo_id,
            standard.combo_inn.as_deref(),
            None,
            None,
        )?;
    }
    if let Some(ids) = local_ing.as_ref().map(std::slice::from_ref) {
        apply_dose_templates(tx, templates, Some(ids))?;
    }
    let exists: i64 = tx.query_row(
        "SELECT COUNT(*) FROM drug_dose_rules WHERE standard_ref_id = ?1",
        [&standard.id],
        |row| row.get(0),
    )?;
    if exists > 0 {
        tx.execute(
            "UPDATE drug_dose_rules SET is_active = ?2 WHERE standard_ref_id = ?1",
            params![standard.id, i64::from(enabled)],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::reference::FacilityReferenceInput;

    fn input(enabled: bool) -> FacilityReferenceInput {
        FacilityReferenceInput {
            enabled,
            display_name_override: None,
            description_override: None,
            settings: None,
        }
    }

    #[test]
    fn enabling_medicine_mirrors_and_activates_sourced_dose_rules() {
        let references = ReferenceStore::in_memory().unwrap();
        let app = Connection::open_in_memory().unwrap();
        app.pragma_update(None, "foreign_keys", "ON").unwrap();
        crate::db::connection::init_schema(&app).unwrap();
        let db = Arc::new(Mutex::new(app));
        let svc = ReferenceService::new(references.clone(), db.clone());

        // Curated medicines + builtin seeds + local links, as at startup.
        assert_eq!(references.import_curated_if_missing().unwrap(), 3);
        {
            let app = db.lock().unwrap();
            references.import_builtin_if_empty(&app).unwrap();
        }
        svc.sync_local_links().unwrap();

        // Choose a standard product with a dose template for one of its ingredients.
        let (product_id, template_id): (String, String) = references
            .with_conn(|conn| {
                Ok(conn.query_row(
                    "SELECT p.id, t.id
                     FROM ref_medicine_product p
                     JOIN ref_product_ingredient pi ON pi.product_id = p.id
                     JOIN ref_dose_template t ON t.ingredient_id = pi.ingredient_id
                     WHERE t.deprecated = 0 AND t.dose_unit = 'mg'
                     ORDER BY p.id LIMIT 1",
                    [],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )?)
            })
            .unwrap();

        svc.set_facility_entry("medicine", &product_id, input(true), "test")
            .unwrap();
        let (active, total): (i64, i64) = db.lock().unwrap().query_row(
            "SELECT SUM(is_active), COUNT(*) FROM drug_dose_rules
             WHERE standard_ref_id = ?1",
            [&template_id],
            |row| Ok((row.get::<_, Option<i64>>(0)?.unwrap_or(0), row.get(1)?)),
        ).unwrap();
        assert_eq!(active, 1);
        assert_eq!(total, 1);

        // Re-enabling is idempotent: no duplicate rule rows.
        svc.set_facility_entry("medicine", &product_id, input(true), "test")
            .unwrap();
        let total_after: i64 = db.lock().unwrap().query_row(
            "SELECT COUNT(*) FROM drug_dose_rules WHERE standard_ref_id = ?1",
            [&template_id],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(total_after, 1);

        // Facility can disable and restore a sourced dose template itself.
        svc.set_facility_entry("dose_template", &template_id, input(false), "test")
            .unwrap();
        let active: i64 = db.lock().unwrap().query_row(
            "SELECT is_active FROM drug_dose_rules WHERE standard_ref_id = ?1",
            [&template_id],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(active, 0);
        assert!(svc.restore_facility_entry("dose_template", &template_id, "test").unwrap());
        let active: i64 = db.lock().unwrap().query_row(
            "SELECT is_active FROM drug_dose_rules WHERE standard_ref_id = ?1",
            [&template_id],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(active, 1);
    }

    #[test]
    fn startup_import_order_builtin_then_curated_then_links() {
        let references = ReferenceStore::in_memory().unwrap();
        let app = Connection::open_in_memory().unwrap();
        app.pragma_update(None, "foreign_keys", "ON").unwrap();
        crate::db::connection::init_schema(&app).unwrap();
        assert!(references.import_builtin_if_empty(&app).unwrap());
        assert_eq!(references.import_curated_if_missing().unwrap(), 3);
        let db = Arc::new(Mutex::new(app));
        let svc = ReferenceService::new(references.clone(), db.clone());
        let linked = svc.sync_local_links().unwrap();
        assert!(linked > 0);
        let rules: i64 = references
            .with_conn(|conn| {
                Ok(conn.query_row(
                    "SELECT COUNT(*) FROM ref_dose_template WHERE deprecated = 0",
                    [],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert!(rules > 50);
    }
}
