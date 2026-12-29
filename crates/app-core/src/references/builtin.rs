//! Built-in reference dataset: the standard catalogue this product
//! already ships as Rust seeds and clinic catalogue rows, imported once
//! into `references.sqlite` so there is a single reference library from
//! day one. Facility rows (custom entries, prices, enabled flags) are
//! never copied here: they stay in the operational database.
//!
//! Stable ids are derived from source codes (ICD-10 code, local lab
//! code, INN, brand+form), never from row position, so later dataset
//! updates can upsert without re-pointing anything.

use crate::error::Result;
use rusqlite::{params, Connection};
use uuid::Uuid;

/// Import the built-in dataset when the reference library has never
/// been populated. Returns whether an import ran. Idempotent.
pub fn import_if_empty(reference: &Connection, app: &Connection) -> Result<bool> {
    let existing: i64 = reference.query_row(
        "SELECT COUNT(*) FROM ref_datasets WHERE dataset = 'builtin'",
        [],
        |row| row.get(0),
    )?;
    if existing > 0 {
        return Ok(false);
    }
    let now = crate::db::support::now_rfc();
    let tx = reference.unchecked_transaction()?;
    let mut count = 0i64;
    count += import_diagnoses(&tx, app, &now)?;
    count += import_laboratories(&tx, app, &now)?;
    count += import_units(&tx, app)?;
    count += import_terms(&tx, app)?;
    count += import_medicines(&tx, app, &now)?;
    rebuild_search(&tx)?;
    tx.execute(
        "INSERT INTO ref_datasets
             (dataset, source, version, release_date, license, checksum,
              record_count, imported_at)
         VALUES ('builtin', ?1, '1', NULL, ?2, '', ?3, ?4)",
        params![
            "Dr Oryx built-in seed",
            "Project seed data (ICD-10 catalogue, laboratory catalogue, drug reference)",
            count,
            now
        ],
    )?;
    tx.execute(
        "INSERT INTO ref_imports (id, dataset, version, status, started_at, finished_at)
         VALUES (?1, 'builtin', '1', 'COMPLETED', ?2, ?2)",
        params![Uuid::new_v4().to_string(), now],
    )?;
    tx.commit()?;
    Ok(true)
}

/// Lowercase, punctuation-collapsed key for readable stable ids.
fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in text.trim().to_lowercase().chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn split_terms(text: &str) -> impl Iterator<Item = &str> {
    text.split(';').map(str::trim).filter(|t| !t.is_empty())
}

/// Diagnosis keywords are stored as space-separated phrases with no
/// delimiter between one keyword and the next (e.g.
/// "high bp htn blood pressure raised bp hypertension"), while other
/// synonym columns use semicolons. Break the phrase stream into single
/// words and adjacent two-word pairs so synonyms are individually
/// addressable rather than one unsearchable blob.
fn keyword_terms(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push = |term: String| {
        if term.len() >= 2 && seen.insert(term.to_lowercase()) {
            out.push(term);
        }
    };
    for group in text.split(';') {
        let words: Vec<&str> = group.split_whitespace().collect();
        if words.len() <= 3 {
            push(group.trim().to_string());
        } else {
            for word in &words {
                push((*word).to_string());
            }
            for pair in words.windows(2) {
                push(format!("{} {}", pair[0], pair[1]));
            }
        }
    }
    out
}

fn import_diagnoses(tx: &Connection, app: &Connection, now: &str) -> Result<i64> {
    let mut stmt = app.prepare_cached(
        "SELECT icd10_code, description, category, subcategory, keywords, is_active
         FROM diagnosis_catalogue
         WHERE is_seeded = 1 AND icd10_code IS NOT NULL AND trim(icd10_code) != ''",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, i64>(5)?,
        ))
    })?;
    let mut count = 0i64;
    for row in rows {
        let (code, description, category, subcategory, keywords, active) = row?;
        let code = code.trim().to_uppercase();
        let id = format!("icd10:{code}");
        tx.execute(
            "INSERT INTO ref_diagnosis
                 (id, dataset, icd10_code, title, definition, chapter,
                  deprecated, updated_at)
             VALUES (?1, 'builtin', ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                code,
                description,
                subcategory,
                category,
                i64::from(active == 0),
                now
            ],
        )?;
        for term in keyword_terms(&keywords) {
            tx.execute(
                "INSERT OR IGNORE INTO ref_diagnosis_synonym (diagnosis_id, term, kind)
                 VALUES (?1, ?2, 'keyword')",
                params![id, term],
            )?;
        }
        count += 1;
    }
    Ok(count)
}

fn import_laboratories(tx: &Connection, app: &Connection, now: &str) -> Result<i64> {
    let mut stmt = app.prepare_cached(
        "SELECT local_code, display_name, synonyms, category, specimen_type,
                loinc_code, value_type, unit, ref_low, ref_high, ref_text,
                critical_low, critical_high, plain_explanation, is_panel, is_active
         FROM lab_tests WHERE is_seeded = 1",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, String>(6)?,
            row.get::<_, Option<String>>(7)?,
            row.get::<_, Option<f64>>(8)?,
            row.get::<_, Option<f64>>(9)?,
            row.get::<_, Option<String>>(10)?,
            row.get::<_, Option<f64>>(11)?,
            row.get::<_, Option<f64>>(12)?,
            row.get::<_, Option<String>>(13)?,
            row.get::<_, i64>(14)?,
            row.get::<_, i64>(15)?,
        ))
    })?;
    let mut count = 0i64;
    for row in rows {
        let (
            local_code,
            display_name,
            synonyms,
            category,
            specimen,
            loinc,
            value_type,
            unit,
            low,
            high,
            text,
            critical_low,
            critical_high,
            explanation,
            is_panel,
            active,
        ) = row?;
        let id = format!("lab:{local_code}");
        tx.execute(
            "INSERT INTO ref_lab_test
                 (id, dataset, loinc_code, display_name, category, specimen_type,
                  value_type, default_unit, is_panel, deprecated, updated_at)
             VALUES (?1, 'builtin', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                loinc,
                display_name,
                category,
                specimen,
                value_type,
                unit,
                is_panel,
                i64::from(active == 0),
                now
            ],
        )?;
        if low.is_some()
            || high.is_some()
            || text.is_some()
            || critical_low.is_some()
            || critical_high.is_some()
        {
            tx.execute(
                "INSERT INTO ref_lab_interval
                     (id, test_id, unit, low, high, text, critical_low, critical_high)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    format!("{id}:default"),
                    id,
                    unit,
                    low,
                    high,
                    text,
                    critical_low,
                    critical_high
                ],
            )?;
        }
        if let Some(synonyms) = synonyms {
            for term in split_terms(&synonyms) {
                tx.execute(
                    "INSERT OR IGNORE INTO ref_synonym (kind, ref_id, term)
                     VALUES ('lab_test', ?1, ?2)",
                    params![id, term],
                )?;
            }
        }
        if let Some(explanation) = explanation.filter(|e| !e.trim().is_empty()) {
            tx.execute(
                "INSERT OR IGNORE INTO ref_synonym (kind, ref_id, term)
                 VALUES ('lab_test', ?1, ?2)",
                params![id, explanation],
            )?;
        }
        count += 1;
    }
    // Panel membership (seeded panels and components only).
    let mut stmt = app.prepare_cached(
        "SELECT p.local_code, c.local_code, pi.sort_order
         FROM lab_panel_items pi
         JOIN lab_tests p ON p.id = pi.panel_test_id
         JOIN lab_tests c ON c.id = pi.component_test_id
         WHERE p.is_seeded = 1 AND c.is_seeded = 1",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (panel, component, sort) = row?;
        tx.execute(
            "INSERT OR IGNORE INTO ref_lab_panel_item (panel_id, component_id, sort_order)
             VALUES (?1, ?2, ?3)",
            params![format!("lab:{panel}"), format!("lab:{component}"), sort],
        )?;
    }
    Ok(count)
}

/// Map a clinic-displayed unit onto canonical UCUM where the equivalence
/// is well established; everything else is kept as a local display unit.
fn ucum(display: &str) -> Option<(&'static str, &'static str)> {
    Some(match display.trim() {
        "g/dL" => ("g/dL", "g/dL"),
        "mmol/L" => ("mmol/L", "mmol/L"),
        "µmol/L" => ("umol/L", "µmol/L"),
        "U/L" => ("U/L", "U/L"),
        "×10⁹/L" => ("10*9/L", "×10⁹/L"),
        "×10¹²/L" => ("10*12/L", "×10¹²/L"),
        "cells/µL" => ("10*6/L", "cells/µL"),
        "fL" => ("fL", "fL"),
        "pg" => ("pg", "pg"),
        "%" => ("%", "%"),
        "mmHg" => ("mm[Hg]", "mmHg"),
        "mm/hr" => ("mm/h", "mm/hr"),
        "mL/min" => ("mL/min", "mL/min"),
        "ng/mL" => ("ng/mL", "ng/mL"),
        "pH units" => ("[pH]", "pH units"),
        "SG" => ("1", "SG"),
        "mEq/L" => ("meq/L", "mEq/L"),
        "IU/L" => ("[IU]/L", "IU/L"),
        "°C" => ("Cel", "°C"),
        _ => return None,
    })
}

fn import_units(tx: &Connection, app: &Connection) -> Result<i64> {
    let mut units: Vec<String> = Vec::new();
    let mut stmt = app.prepare_cached(
        "SELECT DISTINCT unit FROM lab_tests WHERE unit IS NOT NULL AND trim(unit) != ''",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    for row in rows {
        units.push(row?);
    }
    units.sort();
    units.dedup();
    let mut count = 0i64;
    for display in &units {
        match ucum(display) {
            Some((code, label)) => {
                tx.execute(
                    "INSERT OR IGNORE INTO ref_unit (code, display, system)
                     VALUES (?1, ?2, 'UCUM')",
                    params![code, label],
                )?;
            }
            None => {
                tx.execute(
                    "INSERT OR IGNORE INTO ref_unit (code, display, system)
                     VALUES (?1, ?1, 'LOCAL')",
                    params![display],
                )?;
            }
        }
        count += 1;
    }
    for (code, display) in [
        ("kg", "kg"),
        ("cm", "cm"),
        ("m2", "m²"),
        ("mg", "mg"),
        ("mL", "mL"),
        ("Cel", "°C"),
        ("mm[Hg]", "mmHg"),
    ] {
        tx.execute(
            "INSERT OR IGNORE INTO ref_unit (code, display, system)
             VALUES (?1, ?2, 'UCUM')",
            params![code, display],
        )?;
    }
    Ok(count)
}

fn import_terms(tx: &Connection, app: &Connection) -> Result<i64> {
    let mut count = 0i64;
    for (kind, sql) in [
        (
            "specimen",
            "SELECT DISTINCT specimen_type FROM lab_tests WHERE trim(specimen_type) != ''",
        ),
        (
            "tube",
            "SELECT DISTINCT tube_type FROM lab_tests WHERE tube_type IS NOT NULL AND trim(tube_type) != ''",
        ),
        (
            "route",
            "SELECT DISTINCT route FROM drug_dose_rules WHERE trim(route) != ''",
        ),
        (
            "frequency",
            "SELECT DISTINCT frequency FROM drug_dose_rules WHERE trim(frequency) != ''",
        ),
    ] {
        let mut stmt = app.prepare_cached(sql)?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            let value = row?;
            tx.execute(
                "INSERT OR IGNORE INTO ref_term (kind, code, display)
                 VALUES (?1, ?2, ?2)",
                params![kind, value],
            )?;
            count += 1;
        }
    }
    Ok(count)
}

fn import_medicines(tx: &Connection, app: &Connection, now: &str) -> Result<i64> {
    let mut count = 0i64;
    let mut stmt = app.prepare_cached(
        "SELECT inn, aliases, atc, aware_class FROM drug_ingredients",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (inn, aliases, atc, aware) = row?;
        let id = format!("ing:{}", slug(&inn));
        tx.execute(
            "INSERT OR IGNORE INTO ref_ingredient (id, inn, atc, aware_class)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, inn, atc, aware],
        )?;
        for term in split_terms(&aliases) {
            tx.execute(
                "INSERT OR IGNORE INTO ref_synonym (kind, ref_id, term)
                 VALUES ('ingredient', ?1, ?2)",
                params![id, term],
            )?;
        }
        count += 1;
    }

    let mut stmt = app.prepare_cached(
        "SELECT brand, dosage_form, min_age_months, aliases FROM drug_products",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<i64>>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (brand, form, min_age, aliases) = row?;
        let id = format!("prod:{}:{}", slug(&brand), slug(&form));
        tx.execute(
            "INSERT OR IGNORE INTO ref_medicine_product
                 (id, dataset, display_name, dosage_form, min_age_months, updated_at)
             VALUES (?1, 'builtin', ?2, ?3, ?4, ?5)",
            params![id, brand, form, min_age, now],
        )?;
        for term in split_terms(&aliases) {
            tx.execute(
                "INSERT OR IGNORE INTO ref_synonym (kind, ref_id, term)
                 VALUES ('medicine', ?1, ?2)",
                params![id, term],
            )?;
        }
        count += 1;
    }

    let mut stmt = app.prepare_cached(
        "SELECT p.brand, p.dosage_form, i.inn, c.amount, c.amount_unit
         FROM drug_product_ingredients c
         JOIN drug_products p ON p.id = c.product_id
         JOIN drug_ingredients i ON i.id = c.ingredient_id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, f64>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (brand, form, inn, amount, unit) = row?;
        tx.execute(
            "INSERT OR IGNORE INTO ref_product_ingredient
                 (product_id, ingredient_id, amount, unit)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                format!("prod:{}:{}", slug(&brand), slug(&form)),
                format!("ing:{}", slug(&inn)),
                amount,
                unit
            ],
        )?;
    }

    let mut stmt = app.prepare_cached(
        "SELECT r.id, i.inn, r.indication, r.icd10_prefix, ci.inn,
                r.age_min_months, r.age_max_months, r.weight_min_kg,
                r.weight_max_kg, r.mg_per_kg_per_dose, r.fixed_mg_per_dose,
                r.doses_per_day, r.frequency, r.route, r.duration_days,
                r.max_mg_per_kg_day, r.max_fixed_mg_day, r.max_fixed_mg_per_dose,
                r.min_age_warning_months, r.instructions, r.source
         FROM drug_dose_rules r
         JOIN drug_ingredients i ON i.id = r.ingredient_id
         LEFT JOIN drug_ingredients ci ON ci.id = r.combo_with_id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<i64>>(5)?,
            row.get::<_, Option<i64>>(6)?,
            row.get::<_, f64>(7)?,
            row.get::<_, f64>(8)?,
            row.get::<_, Option<f64>>(9)?,
            row.get::<_, Option<f64>>(10)?,
            row.get::<_, i64>(11)?,
            row.get::<_, String>(12)?,
            row.get::<_, String>(13)?,
            row.get::<_, Option<i64>>(14)?,
            row.get::<_, Option<f64>>(15)?,
            row.get::<_, Option<f64>>(16)?,
            row.get::<_, Option<f64>>(17)?,
            row.get::<_, Option<i64>>(18)?,
            row.get::<_, String>(19)?,
            row.get::<_, String>(20)?,
        ))
    })?;
    for row in rows {
        let (
            id,
            inn,
            indication,
            icd10_prefix,
            combo_inn,
            age_min,
            age_max,
            weight_min,
            weight_max,
            mg_per_kg,
            fixed,
            doses_per_day,
            frequency,
            route,
            duration_days,
            max_mg_per_kg_day,
            max_daily,
            max_single,
            min_age_warning,
            instructions,
            source,
        ) = row?;
        tx.execute(
            "INSERT INTO ref_dose_template
                 (id, dataset, ingredient_id, indication, icd10_prefix,
                  combo_with_id, age_min_months, age_max_months, weight_min_kg,
                  weight_max_kg, fixed_dose, mg_per_kg, doses_per_day, frequency,
                  duration_days, route, max_single_dose, max_daily_dose,
                  max_mg_per_kg_day, min_age_warning_months, severity,
                  instructions, source, validation_status, updated_at)
             VALUES (?1, 'builtin', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                     ?13, ?14, ?15, ?16, ?17, ?18, ?19, 'WARNING', ?20, ?21, 'SOURCED', ?22)",
            params![
                format!("dose:{id}"),
                format!("ing:{}", slug(&inn)),
                indication,
                icd10_prefix,
                combo_inn.map(|i| format!("ing:{}", slug(&i))),
                age_min,
                age_max,
                weight_min,
                weight_max,
                fixed,
                mg_per_kg,
                doses_per_day,
                frequency,
                duration_days,
                route,
                max_single,
                max_daily,
                max_mg_per_kg_day,
                min_age_warning,
                instructions,
                source,
                now
            ],
        )?;
        count += 1;
    }
    Ok(count)
}

/// Rebuild the unified FTS index from the catalogue tables. Runs inside
/// the import transaction so search never sees a half-imported library.
pub fn rebuild_search(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM ref_search", [])?;
    conn.execute(
        "INSERT INTO ref_search (kind, ref_id, code, title, terms)
         SELECT 'diagnosis', d.id, coalesce(d.icd11_code, d.icd10_code, ''),
                d.title,
                trim(coalesce(d.definition, '') || ' ' || coalesce(d.chapter, '') || ' ' ||
                     coalesce((SELECT group_concat(s.term, ' ')
                               FROM ref_diagnosis_synonym s
                               WHERE s.diagnosis_id = d.id), ''))
         FROM ref_diagnosis d WHERE d.deprecated = 0",
        [],
    )?;
    conn.execute(
        "INSERT INTO ref_search (kind, ref_id, code, title, terms)
         SELECT 'lab_test', t.id, coalesce(t.loinc_code, ''),
                t.display_name,
                trim(coalesce(t.category, '') || ' ' || coalesce(t.specimen_type, '') || ' ' ||
                     coalesce((SELECT group_concat(s.term, ' ')
                               FROM ref_synonym s
                               WHERE s.kind = 'lab_test' AND s.ref_id = t.id), ''))
         FROM ref_lab_test t WHERE t.deprecated = 0",
        [],
    )?;
    conn.execute(
        "INSERT INTO ref_search (kind, ref_id, code, title, terms)
         SELECT 'medicine', p.id, '',
                p.display_name,
                trim(coalesce(p.dosage_form, '') || ' ' || coalesce(p.strength_text, '') || ' ' ||
                     coalesce((SELECT group_concat(i.inn, ' ')
                               FROM ref_product_ingredient pi
                               JOIN ref_ingredient i ON i.id = pi.ingredient_id
                               WHERE pi.product_id = p.id), '') || ' ' ||
                     coalesce((SELECT group_concat(s.term, ' ')
                               FROM ref_synonym s
                               WHERE s.kind = 'medicine' AND s.ref_id = p.id), ''))
         FROM ref_medicine_product p WHERE p.deprecated = 0",
        [],
    )?;
    conn.execute(
        "INSERT INTO ref_search (kind, ref_id, code, title, terms)
         SELECT 'ingredient', i.id, i.atc, i.inn,
                coalesce((SELECT group_concat(s.term, ' ')
                          FROM ref_synonym s
                          WHERE s.kind = 'ingredient' AND s.ref_id = i.id), '')
         FROM ref_ingredient i WHERE i.deprecated = 0",
        [],
    )?;
    conn.execute(
        "INSERT INTO ref_search (kind, ref_id, code, title, terms)
         SELECT 'unit', code, code, display, coalesce(property, '')
         FROM ref_unit WHERE deprecated = 0",
        [],
    )?;
    conn.execute(
        "INSERT INTO ref_search (kind, ref_id, code, title, terms)
         SELECT 'term', kind || ':' || code, code, display, kind
         FROM ref_term WHERE deprecated = 0",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::keyword_terms;

    #[test]
    fn diagnosis_keywords_split_into_words_and_phrases() {
        let terms = keyword_terms("high bp htn blood pressure raised bp hypertension");
        assert!(terms.iter().any(|t| t == "high bp"));
        assert!(terms.iter().any(|t| t == "blood pressure"));
        assert!(terms.iter().any(|t| t == "raised bp"));
        assert!(terms.iter().any(|t| t == "htn"));
        assert!(terms.iter().any(|t| t == "hypertension"));
        assert_eq!(terms.iter().filter(|t| *t == "bp").count(), 1);
    }

    #[test]
    fn diagnosis_keywords_keep_short_phrases_and_semicolon_groups() {
        let terms = keyword_terms("chest pain; heart attack");
        assert!(terms.contains(&"chest pain".to_string()));
        assert!(terms.contains(&"heart attack".to_string()));
    }
}
