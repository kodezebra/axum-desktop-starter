//! Versioned standard-dataset import for the reference library.
//!
//! A dataset is a JSON manifest (`format: droryx-reference-dataset`)
//! describing standard entries for one or more categories. Import is
//! transactional: validation, upserts, deprecation and the search-index
//! rebuild either all commit or all roll back, and a failed attempt is
//! recorded without touching the library.
//!
//! Update rules:
//! - entries are upserted by stable id, never deleted;
//! - entries owned by a dataset (diagnoses, lab tests, medicine
//!   products, dose templates) that are missing from a re-import of
//!   the same dataset are marked deprecated;
//! - shared vocabulary (ingredients, units, terms) is only deprecated
//!   when the manifest says so explicitly (`deprecations`);
//! - child rows of an entry (parents, synonyms, mappings, intervals,
//!   panel members, composition) are replaced for that entry only.
//!
//! Facility configuration and custom entries live in the operational
//! database and are never read or written here.

use crate::error::{AppError, Result};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Highest dataset manifest format this build understands.
pub const SUPPORTED_DATASET_FORMAT_VERSION: u32 = 1;
pub const DATASET_FORMAT: &str = "droryx-reference-dataset";

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub dataset: String,
    pub version: String,
    pub record_count: i64,
    pub deprecated: i64,
    pub checksum: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceDataset {
    pub format: String,
    pub format_version: u32,
    pub dataset: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub min_reference_schema: Option<i64>,
    #[serde(default)]
    pub diagnoses: Option<Vec<DiagnosisRecord>>,
    #[serde(default)]
    pub lab_tests: Option<Vec<LabTestRecord>>,
    #[serde(default)]
    pub units: Option<Vec<UnitRecord>>,
    #[serde(default)]
    pub unit_conversions: Option<Vec<UnitConversionRecord>>,
    #[serde(default)]
    pub ingredients: Option<Vec<IngredientRecord>>,
    #[serde(default)]
    pub medicine_products: Option<Vec<MedicineProductRecord>>,
    #[serde(default)]
    pub dose_templates: Option<Vec<DoseTemplateRecord>>,
    #[serde(default)]
    pub terms: Option<Vec<TermRecord>>,
    #[serde(default)]
    pub deprecations: Vec<DeprecationRecord>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosisRecord {
    pub id: String,
    #[serde(default)]
    pub who_entity_id: Option<String>,
    #[serde(default)]
    pub who_uri: Option<String>,
    #[serde(default)]
    pub icd11_code: Option<String>,
    #[serde(default)]
    pub icd10_code: Option<String>,
    pub title: String,
    #[serde(default)]
    pub definition: Option<String>,
    #[serde(default)]
    pub chapter: Option<String>,
    #[serde(default)]
    pub release: Option<String>,
    #[serde(default)]
    pub replaced_by: Option<String>,
    #[serde(default)]
    pub parents: Vec<String>,
    #[serde(default)]
    pub synonyms: Vec<SynonymRecord>,
    #[serde(default)]
    pub icd10_mappings: Vec<Icd10MappingRecord>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynonymRecord {
    pub term: String,
    #[serde(default)]
    pub kind: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Icd10MappingRecord {
    pub code: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabTestRecord {
    pub id: String,
    #[serde(default)]
    pub loinc_code: Option<String>,
    pub display_name: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub specimen_type: Option<String>,
    #[serde(default)]
    pub value_type: Option<String>,
    #[serde(default)]
    pub default_unit: Option<String>,
    #[serde(default)]
    pub is_panel: Option<bool>,
    #[serde(default)]
    pub replaced_by: Option<String>,
    #[serde(default)]
    pub components: Option<Vec<String>>,
    #[serde(default)]
    pub synonyms: Option<Vec<String>>,
    #[serde(default)]
    pub intervals: Option<Vec<LabIntervalRecord>>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabIntervalRecord {
    #[serde(default)]
    pub id: Option<String>,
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

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitRecord {
    pub code: String,
    pub display: String,
    #[serde(default)]
    pub property: Option<String>,
    #[serde(default)]
    pub dimension: Option<String>,
    #[serde(default)]
    pub system: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitConversionRecord {
    pub from_unit: String,
    pub to_unit: String,
    pub factor: f64,
    #[serde(default)]
    pub offset: f64,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngredientRecord {
    pub id: String,
    pub inn: String,
    #[serde(default)]
    pub atc: Option<String>,
    #[serde(default)]
    pub aware_class: Option<String>,
    #[serde(default)]
    pub synonyms: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MedicineProductRecord {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub dosage_form: Option<String>,
    #[serde(default)]
    pub route: Option<String>,
    #[serde(default)]
    pub strength_text: Option<String>,
    #[serde(default)]
    pub min_age_months: Option<i64>,
    #[serde(default)]
    pub replaced_by: Option<String>,
    #[serde(default)]
    pub ingredients: Option<Vec<CompositionRecord>>,
    #[serde(default)]
    pub synonyms: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositionRecord {
    pub ingredient_id: String,
    pub amount: f64,
    #[serde(default)]
    pub unit: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoseTemplateRecord {
    pub id: String,
    pub indication: String,
    #[serde(default)]
    pub product_id: Option<String>,
    #[serde(default)]
    pub ingredient_id: Option<String>,
    #[serde(default)]
    pub icd11_prefix: Option<String>,
    #[serde(default)]
    pub icd10_prefix: Option<String>,
    #[serde(default)]
    pub combo_with_id: Option<String>,
    #[serde(default)]
    pub age_min_months: Option<i64>,
    #[serde(default)]
    pub age_max_months: Option<i64>,
    #[serde(default)]
    pub weight_min_kg: Option<f64>,
    #[serde(default)]
    pub weight_max_kg: Option<f64>,
    #[serde(default)]
    pub bsa_min_m2: Option<f64>,
    #[serde(default)]
    pub bsa_max_m2: Option<f64>,
    #[serde(default)]
    pub fixed_dose: Option<f64>,
    #[serde(default)]
    pub dose_unit: Option<String>,
    #[serde(default)]
    pub mg_per_kg: Option<f64>,
    #[serde(default)]
    pub mg_per_m2: Option<f64>,
    #[serde(default)]
    pub doses_per_day: Option<i64>,
    #[serde(default)]
    pub frequency: Option<String>,
    #[serde(default)]
    pub interval_hours: Option<i64>,
    #[serde(default)]
    pub duration_days: Option<i64>,
    #[serde(default)]
    pub route: Option<String>,
    #[serde(default)]
    pub prn: Option<bool>,
    #[serde(default)]
    pub max_single_dose: Option<f64>,
    #[serde(default)]
    pub max_daily_dose: Option<f64>,
    #[serde(default)]
    pub max_mg_per_kg_day: Option<f64>,
    #[serde(default)]
    pub infusion_duration_min: Option<i64>,
    #[serde(default)]
    pub titration_json: Option<String>,
    #[serde(default)]
    pub min_age_warning_months: Option<i64>,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub instructions: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub validation_status: Option<String>,
    #[serde(default)]
    pub replaced_by: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TermRecord {
    pub kind: String,
    pub code: String,
    pub display: String,
    #[serde(default)]
    pub parent_code: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeprecationRecord {
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub subkind: Option<String>,
    #[serde(default)]
    pub replaced_by: Option<String>,
}

fn list<T>(records: &Option<Vec<T>>) -> &[T] {
    records.as_deref().unwrap_or(&[])
}

fn require(value: &str, field: &str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(AppError::validation(format!("{field} is required")));
    }
    Ok(())
}

fn checksum(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn validate(dataset: &ReferenceDataset) -> Result<()> {
    if dataset.format != DATASET_FORMAT {
        return Err(AppError::validation(format!(
            "not a reference dataset (format '{}', expected '{DATASET_FORMAT}')",
            dataset.format
        )));
    }
    if dataset.format_version == 0 || dataset.format_version > SUPPORTED_DATASET_FORMAT_VERSION {
        return Err(AppError::validation(format!(
            "dataset format version {} is not supported (this app supports up to {SUPPORTED_DATASET_FORMAT_VERSION})",
            dataset.format_version
        )));
    }
    if let Some(min) = dataset.min_reference_schema {
        if min > super::store::REFERENCE_SCHEMA_VERSION {
            return Err(AppError::validation(format!(
                "dataset needs reference schema {min}, this app has {}",
                super::store::REFERENCE_SCHEMA_VERSION
            )));
        }
    }
    require(&dataset.dataset, "dataset name")?;
    require(&dataset.version, "dataset version")?;
    Ok(())
}

/// Parse, validate and atomically import a dataset manifest.
pub fn import_dataset_json(conn: &Connection, bytes: &[u8]) -> Result<ImportOutcome> {
    let dataset: ReferenceDataset = serde_json::from_slice(bytes)
        .map_err(|e| AppError::validation(format!("invalid reference dataset JSON: {e}")))?;
    let checksum = checksum(bytes);
    if let Err(err) = validate(&dataset) {
        record_failure(conn, &dataset.dataset, &dataset.version, &err);
        return Err(err);
    }
    let now = crate::db::support::now_rfc();
    let tx = conn.unchecked_transaction()?;
    // Parent/child references may point forward inside one manifest;
    // check them at COMMIT instead of on every insert.
    tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
    tx.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS _import_seen (
             kind TEXT NOT NULL,
             id TEXT NOT NULL,
             PRIMARY KEY (kind, id)
         );
         DELETE FROM _import_seen;",
    )?;
    let applied = apply(&tx, &dataset, &checksum, &now);
    match applied {
        Ok(outcome) => {
            tx.commit()?;
            Ok(outcome)
        }
        Err(err) => {
            drop(tx);
            record_failure(conn, &dataset.dataset, &dataset.version, &err);
            Err(err)
        }
    }
}

fn apply(
    tx: &Connection,
    dataset: &ReferenceDataset,
    checksum: &str,
    now: &str,
) -> Result<ImportOutcome> {
    let mut record_count = 0i64;
    let mut deprecated = 0i64;

    for rec in list(&dataset.diagnoses) {
        require(&rec.id, "diagnosis id")?;
        require(&rec.title, "diagnosis title")?;
        mark_seen(tx, "diagnosis", &rec.id)?;
        tx.execute(
            "INSERT INTO ref_diagnosis
                 (id, dataset, who_entity_id, who_uri, icd11_code, icd10_code,
                  title, definition, chapter, release, deprecated, replaced_by, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                 dataset = excluded.dataset,
                 who_entity_id = excluded.who_entity_id,
                 who_uri = excluded.who_uri,
                 icd11_code = excluded.icd11_code,
                 icd10_code = excluded.icd10_code,
                 title = excluded.title,
                 definition = excluded.definition,
                 chapter = excluded.chapter,
                 release = excluded.release,
                 deprecated = 0,
                 replaced_by = excluded.replaced_by,
                 updated_at = excluded.updated_at",
            params![
                rec.id,
                dataset.dataset,
                rec.who_entity_id,
                rec.who_uri,
                rec.icd11_code,
                rec.icd10_code,
                rec.title,
                rec.definition,
                rec.chapter,
                rec.release,
                rec.replaced_by,
                now
            ],
        )?;
        tx.execute(
            "DELETE FROM ref_diagnosis_parent WHERE child_id = ?1",
            params![rec.id],
        )?;
        for parent in &rec.parents {
            tx.execute(
                "INSERT OR IGNORE INTO ref_diagnosis_parent (child_id, parent_id, relation)
                 VALUES (?1, ?2, 'mms')",
                params![rec.id, parent],
            )?;
        }
        tx.execute(
            "DELETE FROM ref_diagnosis_synonym WHERE diagnosis_id = ?1",
            params![rec.id],
        )?;
        for syn in &rec.synonyms {
            let term = syn.term.trim();
            if term.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR IGNORE INTO ref_diagnosis_synonym (diagnosis_id, term, kind)
                 VALUES (?1, ?2, ?3)",
                params![rec.id, term, syn.kind.as_deref().unwrap_or("synonym")],
            )?;
        }
        tx.execute(
            "DELETE FROM ref_icd10_map WHERE diagnosis_id = ?1",
            params![rec.id],
        )?;
        for map in &rec.icd10_mappings {
            let code = map.code.trim().to_uppercase();
            if code.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR IGNORE INTO ref_icd10_map (diagnosis_id, icd10_code, map_kind, note)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    rec.id,
                    code,
                    map.kind.as_deref().unwrap_or("approximate"),
                    map.note
                ],
            )?;
        }
        record_count += 1;
    }

    for rec in list(&dataset.lab_tests) {
        require(&rec.id, "lab test id")?;
        require(&rec.display_name, "lab test display name")?;
        mark_seen(tx, "lab_test", &rec.id)?;
        tx.execute(
            "INSERT INTO ref_lab_test
                 (id, dataset, loinc_code, display_name, category, specimen_type,
                  value_type, default_unit, is_panel, deprecated, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10)
             ON CONFLICT(id) DO UPDATE SET
                 dataset = excluded.dataset,
                 loinc_code = excluded.loinc_code,
                 display_name = excluded.display_name,
                 category = excluded.category,
                 specimen_type = excluded.specimen_type,
                 value_type = excluded.value_type,
                 default_unit = excluded.default_unit,
                 is_panel = excluded.is_panel,
                 deprecated = 0,
                 updated_at = excluded.updated_at",
            params![
                rec.id,
                dataset.dataset,
                rec.loinc_code,
                rec.display_name,
                rec.category.as_deref().unwrap_or("Other"),
                rec.specimen_type.as_deref().unwrap_or("Blood"),
                rec.value_type.as_deref().unwrap_or("NUMERIC"),
                rec.default_unit,
                i64::from(rec.is_panel.unwrap_or(false)),
                now
            ],
        )?;
        tx.execute(
            "DELETE FROM ref_lab_interval WHERE test_id = ?1",
            params![rec.id],
        )?;
        for (index, interval) in rec.intervals.iter().flatten().enumerate() {
            let id = interval
                .id
                .clone()
                .unwrap_or_else(|| format!("{}:{index}", rec.id));
            tx.execute(
                "INSERT INTO ref_lab_interval
                     (id, test_id, age_min_months, age_max_months, sex, population,
                      method, unit, low, high, text, critical_low, critical_high)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    id,
                    rec.id,
                    interval.age_min_months,
                    interval.age_max_months,
                    interval.sex.as_deref().unwrap_or(""),
                    interval.population.as_deref().unwrap_or(""),
                    interval.method.as_deref().unwrap_or(""),
                    interval.unit,
                    interval.low,
                    interval.high,
                    interval.text,
                    interval.critical_low,
                    interval.critical_high
                ],
            )?;
        }
        tx.execute(
            "DELETE FROM ref_lab_panel_item WHERE panel_id = ?1",
            params![rec.id],
        )?;
        for (index, component) in rec.components.iter().flatten().enumerate() {
            tx.execute(
                "INSERT OR IGNORE INTO ref_lab_panel_item (panel_id, component_id, sort_order)
                 VALUES (?1, ?2, ?3)",
                params![rec.id, component, index as i64],
            )?;
        }
        tx.execute(
            "DELETE FROM ref_synonym WHERE kind = 'lab_test' AND ref_id = ?1",
            params![rec.id],
        )?;
        for term in rec.synonyms.iter().flatten() {
            let term = term.trim();
            if term.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR IGNORE INTO ref_synonym (kind, ref_id, term)
                 VALUES ('lab_test', ?1, ?2)",
                params![rec.id, term],
            )?;
        }
        record_count += 1;
    }

    for rec in list(&dataset.units) {
        require(&rec.code, "unit code")?;
        require(&rec.display, "unit display")?;
        mark_seen(tx, "unit", &rec.code)?;
        tx.execute(
            "INSERT INTO ref_unit (code, display, property, dimension, system)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(code) DO UPDATE SET
                 display = excluded.display,
                 property = excluded.property,
                 dimension = excluded.dimension,
                 system = excluded.system,
                 deprecated = 0",
            params![
                rec.code,
                rec.display,
                rec.property.as_deref().unwrap_or(""),
                rec.dimension.as_deref().unwrap_or(""),
                rec.system.as_deref().unwrap_or("UCUM")
            ],
        )?;
        record_count += 1;
    }

    for rec in list(&dataset.unit_conversions) {
        require(&rec.from_unit, "unit conversion fromUnit")?;
        require(&rec.to_unit, "unit conversion toUnit")?;
        if !rec.factor.is_finite() || rec.factor <= 0.0 || !rec.offset.is_finite() {
            return Err(AppError::validation(format!(
                "invalid factor/offset for unit conversion {} -> {}",
                rec.from_unit, rec.to_unit
            )));
        }
        tx.execute(
            "INSERT INTO ref_unit_conversion (from_unit, to_unit, factor, offset)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(from_unit, to_unit) DO UPDATE SET
                 factor = excluded.factor,
                 offset = excluded.offset",
            params![rec.from_unit, rec.to_unit, rec.factor, rec.offset],
        )?;
        record_count += 1;
    }

    for rec in list(&dataset.ingredients) {
        require(&rec.id, "ingredient id")?;
        require(&rec.inn, "ingredient INN")?;
        mark_seen(tx, "ingredient", &rec.id)?;
        tx.execute(
            "INSERT INTO ref_ingredient (id, inn, atc, aware_class)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
                 inn = excluded.inn,
                 atc = excluded.atc,
                 aware_class = excluded.aware_class,
                 deprecated = 0",
            params![
                rec.id,
                rec.inn,
                rec.atc.as_deref().unwrap_or(""),
                rec.aware_class.as_deref().unwrap_or("")
            ],
        )?;
        tx.execute(
            "DELETE FROM ref_synonym WHERE kind = 'ingredient' AND ref_id = ?1",
            params![rec.id],
        )?;
        for term in rec.synonyms.iter().flatten() {
            let term = term.trim();
            if term.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR IGNORE INTO ref_synonym (kind, ref_id, term)
                 VALUES ('ingredient', ?1, ?2)",
                params![rec.id, term],
            )?;
        }
        record_count += 1;
    }

    for rec in list(&dataset.medicine_products) {
        require(&rec.id, "medicine product id")?;
        require(&rec.display_name, "medicine product name")?;
        mark_seen(tx, "medicine_product", &rec.id)?;
        tx.execute(
            "INSERT INTO ref_medicine_product
                 (id, dataset, display_name, dosage_form, route, strength_text,
                  min_age_months, deprecated, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)
             ON CONFLICT(id) DO UPDATE SET
                 dataset = excluded.dataset,
                 display_name = excluded.display_name,
                 dosage_form = excluded.dosage_form,
                 route = excluded.route,
                 strength_text = excluded.strength_text,
                 min_age_months = excluded.min_age_months,
                 deprecated = 0,
                 updated_at = excluded.updated_at",
            params![
                rec.id,
                dataset.dataset,
                rec.display_name,
                rec.dosage_form.as_deref().unwrap_or(""),
                rec.route.as_deref().unwrap_or(""),
                rec.strength_text.as_deref().unwrap_or(""),
                rec.min_age_months,
                now
            ],
        )?;
        tx.execute(
            "DELETE FROM ref_product_ingredient WHERE product_id = ?1",
            params![rec.id],
        )?;
        for composition in rec.ingredients.iter().flatten() {
            tx.execute(
                "INSERT OR IGNORE INTO ref_product_ingredient
                     (product_id, ingredient_id, amount, unit)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    rec.id,
                    composition.ingredient_id,
                    composition.amount,
                    composition.unit.as_deref().unwrap_or("mg")
                ],
            )?;
        }
        tx.execute(
            "DELETE FROM ref_synonym WHERE kind = 'medicine' AND ref_id = ?1",
            params![rec.id],
        )?;
        for term in rec.synonyms.iter().flatten() {
            let term = term.trim();
            if term.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR IGNORE INTO ref_synonym (kind, ref_id, term)
                 VALUES ('medicine', ?1, ?2)",
                params![rec.id, term],
            )?;
        }
        record_count += 1;
    }

    for rec in list(&dataset.dose_templates) {
        require(&rec.id, "dose template id")?;
        require(&rec.indication, "dose template indication")?;
        mark_seen(tx, "dose_template", &rec.id)?;
        tx.execute(
            "INSERT INTO ref_dose_template
                 (id, dataset, product_id, ingredient_id, indication, icd11_prefix,
                  icd10_prefix, combo_with_id, age_min_months, age_max_months,
                  weight_min_kg, weight_max_kg, bsa_min_m2, bsa_max_m2, fixed_dose,
                  dose_unit, mg_per_kg, mg_per_m2, doses_per_day, frequency,
                  interval_hours, duration_days, route, prn, max_single_dose,
                  max_daily_dose, max_mg_per_kg_day, infusion_duration_min,
                  titration_json, min_age_warning_months, severity, instructions,
                  source, validation_status, deprecated, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                     ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26,
                     ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, 0, ?35)
             ON CONFLICT(id) DO UPDATE SET
                 dataset = excluded.dataset,
                 product_id = excluded.product_id,
                 ingredient_id = excluded.ingredient_id,
                 indication = excluded.indication,
                 icd11_prefix = excluded.icd11_prefix,
                 icd10_prefix = excluded.icd10_prefix,
                 combo_with_id = excluded.combo_with_id,
                 age_min_months = excluded.age_min_months,
                 age_max_months = excluded.age_max_months,
                 weight_min_kg = excluded.weight_min_kg,
                 weight_max_kg = excluded.weight_max_kg,
                 bsa_min_m2 = excluded.bsa_min_m2,
                 bsa_max_m2 = excluded.bsa_max_m2,
                 fixed_dose = excluded.fixed_dose,
                 dose_unit = excluded.dose_unit,
                 mg_per_kg = excluded.mg_per_kg,
                 mg_per_m2 = excluded.mg_per_m2,
                 doses_per_day = excluded.doses_per_day,
                 frequency = excluded.frequency,
                 interval_hours = excluded.interval_hours,
                 duration_days = excluded.duration_days,
                 route = excluded.route,
                 prn = excluded.prn,
                 max_single_dose = excluded.max_single_dose,
                 max_daily_dose = excluded.max_daily_dose,
                 max_mg_per_kg_day = excluded.max_mg_per_kg_day,
                 infusion_duration_min = excluded.infusion_duration_min,
                 titration_json = excluded.titration_json,
                 min_age_warning_months = excluded.min_age_warning_months,
                 severity = excluded.severity,
                 instructions = excluded.instructions,
                 source = excluded.source,
                 validation_status = excluded.validation_status,
                 deprecated = 0,
                 updated_at = excluded.updated_at",
            params![
                rec.id,
                dataset.dataset,
                rec.product_id,
                rec.ingredient_id,
                rec.indication,
                rec.icd11_prefix,
                rec.icd10_prefix,
                rec.combo_with_id,
                rec.age_min_months,
                rec.age_max_months,
                rec.weight_min_kg.unwrap_or(0.0),
                rec.weight_max_kg.unwrap_or(999.0),
                rec.bsa_min_m2,
                rec.bsa_max_m2,
                rec.fixed_dose,
                rec.dose_unit.as_deref().unwrap_or("mg"),
                rec.mg_per_kg,
                rec.mg_per_m2,
                rec.doses_per_day.unwrap_or(1),
                rec.frequency.as_deref().unwrap_or(""),
                rec.interval_hours,
                rec.duration_days,
                rec.route.as_deref().unwrap_or("oral"),
                i64::from(rec.prn.unwrap_or(false)),
                rec.max_single_dose,
                rec.max_daily_dose,
                rec.max_mg_per_kg_day,
                rec.infusion_duration_min,
                rec.titration_json,
                rec.min_age_warning_months,
                rec.severity.as_deref().unwrap_or("WARNING"),
                rec.instructions.as_deref().unwrap_or(""),
                rec.source.as_deref().unwrap_or(""),
                rec.validation_status.as_deref().unwrap_or("SOURCED"),
                now
            ],
        )?;
        record_count += 1;
    }

    for rec in list(&dataset.terms) {
        require(&rec.kind, "term kind")?;
        require(&rec.code, "term code")?;
        require(&rec.display, "term display")?;
        mark_seen(tx, &format!("term:{}", rec.kind), &rec.code)?;
        tx.execute(
            "INSERT INTO ref_term (kind, code, display, parent_code)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(kind, code) DO UPDATE SET
                 display = excluded.display,
                 parent_code = excluded.parent_code,
                 deprecated = 0",
            params![rec.kind, rec.code, rec.display, rec.parent_code],
        )?;
        record_count += 1;
    }

    // Explicit deprecations for shared vocabulary.
    for dep in &dataset.deprecations {
        deprecated += deprecate_one(tx, dep)?;
    }

    // Dataset-owned entries missing from this re-import are deprecated,
    // never deleted. Only categories present in the manifest are swept,
    // so a partial dataset cannot disable unrelated entries.
    if dataset.diagnoses.is_some() {
        deprecated += tx.execute(
            "UPDATE ref_diagnosis SET deprecated = 1
             WHERE dataset = ?1 AND NOT EXISTS (
                 SELECT 1 FROM _import_seen s
                 WHERE s.kind = 'diagnosis' AND s.id = ref_diagnosis.id)",
            params![dataset.dataset],
        )? as i64;
    }
    if dataset.lab_tests.is_some() {
        deprecated += tx.execute(
            "UPDATE ref_lab_test SET deprecated = 1
             WHERE dataset = ?1 AND NOT EXISTS (
                 SELECT 1 FROM _import_seen s
                 WHERE s.kind = 'lab_test' AND s.id = ref_lab_test.id)",
            params![dataset.dataset],
        )? as i64;
    }
    if dataset.medicine_products.is_some() {
        deprecated += tx.execute(
            "UPDATE ref_medicine_product SET deprecated = 1
             WHERE dataset = ?1 AND NOT EXISTS (
                 SELECT 1 FROM _import_seen s
                 WHERE s.kind = 'medicine_product' AND s.id = ref_medicine_product.id)",
            params![dataset.dataset],
        )? as i64;
    }
    if dataset.dose_templates.is_some() {
        deprecated += tx.execute(
            "UPDATE ref_dose_template SET deprecated = 1
             WHERE dataset = ?1 AND NOT EXISTS (
                 SELECT 1 FROM _import_seen s
                 WHERE s.kind = 'dose_template' AND s.id = ref_dose_template.id)",
            params![dataset.dataset],
        )? as i64;
    }

    super::builtin::rebuild_search(tx)?;

    tx.execute(
        "INSERT INTO ref_datasets
             (dataset, source, version, release_date, license, checksum,
              record_count, imported_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(dataset) DO UPDATE SET
             source = excluded.source,
             version = excluded.version,
             release_date = excluded.release_date,
             license = excluded.license,
             checksum = excluded.checksum,
             record_count = excluded.record_count,
             imported_at = excluded.imported_at",
        params![
            dataset.dataset,
            dataset.source,
            dataset.version,
            dataset.release_date,
            dataset.license,
            checksum,
            record_count,
            now
        ],
    )?;
    tx.execute(
        "INSERT INTO ref_imports (id, dataset, version, status, started_at, finished_at)
         VALUES (?1, ?2, ?3, 'COMPLETED', ?4, ?4)",
        params![Uuid::new_v4().to_string(), dataset.dataset, dataset.version, now],
    )?;

    Ok(ImportOutcome {
        dataset: dataset.dataset.clone(),
        version: dataset.version.clone(),
        record_count,
        deprecated,
        checksum: checksum.to_string(),
    })
}

fn deprecate_one(tx: &Connection, dep: &DeprecationRecord) -> Result<i64> {
    let changed = match dep.kind.as_str() {
        "diagnosis" => tx.execute(
            "UPDATE ref_diagnosis SET deprecated = 1,
                 replaced_by = coalesce(?2, replaced_by) WHERE id = ?1",
            params![dep.id, dep.replaced_by],
        )?,
        "lab_test" => tx.execute(
            "UPDATE ref_lab_test SET deprecated = 1 WHERE id = ?1",
            params![dep.id],
        )?,
        "medicine_product" => tx.execute(
            "UPDATE ref_medicine_product SET deprecated = 1 WHERE id = ?1",
            params![dep.id],
        )?,
        "dose_template" => tx.execute(
            "UPDATE ref_dose_template SET deprecated = 1 WHERE id = ?1",
            params![dep.id],
        )?,
        "ingredient" => tx.execute(
            "UPDATE ref_ingredient SET deprecated = 1 WHERE id = ?1",
            params![dep.id],
        )?,
        "unit" => tx.execute(
            "UPDATE ref_unit SET deprecated = 1 WHERE code = ?1",
            params![dep.id],
        )?,
        "term" => tx.execute(
            "UPDATE ref_term SET deprecated = 1 WHERE kind = ?1 AND code = ?2",
            params![dep.subkind.as_deref().unwrap_or(""), dep.id],
        )?,
        other => {
            return Err(AppError::validation(format!(
                "unknown deprecation kind '{other}'"
            )))
        }
    };
    Ok(changed as i64)
}

fn mark_seen(tx: &Connection, kind: &str, id: &str) -> Result<()> {
    tx.execute(
        "INSERT INTO _import_seen (kind, id) VALUES (?1, ?2)",
        params![kind, id],
    )
    .map_err(|err| match err {
        rusqlite::Error::SqliteFailure(e, _)
            if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
                || e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE =>
        {
            AppError::validation(format!("duplicate {kind} id '{id}' in dataset"))
        }
        other => other.into(),
    })?;
    Ok(())
}

/// Record a failed attempt on its own transaction (the import
/// transaction has already rolled back). Best effort: never masks the
/// original error.
fn record_failure(conn: &Connection, dataset: &str, version: &str, error: &AppError) {
    let now = crate::db::support::now_rfc();
    let _ = conn.execute(
        "INSERT INTO ref_imports (id, dataset, version, status, error, started_at, finished_at)
         VALUES (?1, ?2, ?3, 'FAILED', ?4, ?5, ?5)",
        params![
            Uuid::new_v4().to_string(),
            if dataset.trim().is_empty() { "unknown" } else { dataset },
            version,
            error.to_string(),
            now
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::import_dataset_json;
    use crate::references::store::ReferenceStore;

    #[test]
    fn imports_unit_conversions_from_manifest() {
        let store = ReferenceStore::in_memory().unwrap();
        let json = r#"{
            "format": "droryx-reference-dataset",
            "formatVersion": 1,
            "dataset": "unit_test",
            "version": "1.0",
            "unitConversions": [
                {"fromUnit": "mg/dL", "toUnit": "mmol/L", "factor": 0.05551},
                {"fromUnit": "g/dL", "toUnit": "g/L", "factor": 10.0}
            ]
        }"#;
        let outcome = store.with_conn(|conn| import_dataset_json(conn, json.as_bytes())).unwrap();
        assert_eq!(outcome.record_count, 2);
        store
            .with_conn(|conn| {
                let factor: f64 = conn.query_row(
                    "SELECT factor FROM ref_unit_conversion
                     WHERE from_unit = 'mg/dL' AND to_unit = 'mmol/L'",
                    [],
                    |row| row.get(0),
                )?;
                assert!((factor - 0.05551).abs() < 1e-9);
                Ok(())
            })
            .unwrap();
    }
}
