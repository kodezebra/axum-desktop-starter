//! Reads for the drug reference + matching clinic stock to it.

use crate::domain::drugs::{fmt_num, DoseRule, DrugIngredient, DrugProduct};
use crate::domain::pharmacy::DrugReferenceHit;
use crate::domain::pharmacy::Medicine;
use crate::error::Result;
use rusqlite::{params, Connection};
use uuid::Uuid;

pub fn load_ingredients(conn: &Connection) -> Result<Vec<DrugIngredient>> {
    let mut stmt = conn.prepare_cached(
        "SELECT inn, aliases, atc, aware_class FROM drug_ingredients ORDER BY inn",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(DrugIngredient {
            inn: r.get(0)?,
            aliases: r.get(1)?,
            atc: r.get(2)?,
            aware_class: r.get(3)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn load_products(conn: &Connection) -> Result<Vec<DrugProduct>> {
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.brand, p.dosage_form, p.min_age_months, p.aliases,
                i.inn, c.amount, c.amount_unit
         FROM drug_products p
         JOIN drug_product_ingredients c ON c.product_id = p.id
         JOIN drug_ingredients i ON i.id = c.ingredient_id
         WHERE p.is_active = 1
         ORDER BY p.brand, i.inn",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<i64>>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, f64>(6)?,
            r.get::<_, String>(7)?,
        ))
    })?;
    let mut out: Vec<DrugProduct> = Vec::new();
    for row in rows {
        let (id, brand, form, min_age, aliases, inn, amount, unit) = row?;
        match out.iter_mut().find(|p| p.id == id) {
            Some(p) => p.composition.push((inn, amount, unit)),
            None => out.push(DrugProduct {
                id,
                brand,
                dosage_form: form,
                min_age_months: min_age,
                aliases,
                composition: vec![(inn, amount, unit)],
            }),
        }
    }
    Ok(out)
}

pub fn load_rules(conn: &Connection) -> Result<Vec<DoseRule>> {
    let mut stmt = conn.prepare_cached(
        "SELECT i.inn, r.indication, r.icd10_prefix, ci.inn, r.age_min_months, r.age_max_months,
                r.weight_min_kg, r.weight_max_kg, r.mg_per_kg_per_dose, r.fixed_mg_per_dose,
                r.doses_per_day, r.frequency, r.route, r.duration_days,
                r.max_mg_per_kg_day, r.max_fixed_mg_day, r.max_fixed_mg_per_dose,
                r.min_age_warning_months, r.instructions, r.source
         FROM drug_dose_rules r
         JOIN drug_ingredients i ON i.id = r.ingredient_id
         LEFT JOIN drug_ingredients ci ON ci.id = r.combo_with_id
         WHERE r.is_active = 1",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(DoseRule {
            ingredient: r.get(0)?,
            indication: r.get(1)?,
            icd10_prefix: r.get(2)?,
            combo_with: r.get(3)?,
            age_min_months: r.get(4)?,
            age_max_months: r.get(5)?,
            weight_min_kg: r.get(6)?,
            weight_max_kg: r.get(7)?,
            mg_per_kg_per_dose: r.get(8)?,
            fixed_mg_per_dose: r.get(9)?,
            doses_per_day: r.get(10)?,
            frequency: r.get(11)?,
            route: r.get(12)?,
            duration_days: r.get(13)?,
            max_mg_per_kg_day: r.get(14)?,
            max_fixed_mg_day: r.get(15)?,
            max_fixed_mg_per_dose: r.get(16)?,
            min_age_warning_months: r.get(17)?,
            instructions: r.get(18)?,
            source: r.get(19)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Score how well a clinic medicine matches a reference product.
/// Brand/alias hits beat bare ingredient hits; 0 = no match.
pub fn match_score(
    medicine: &Medicine,
    product: &DrugProduct,
    ingredients: &[DrugIngredient],
) -> i64 {
    let hay = format!(
        "{} {} {} {}",
        medicine.name.to_lowercase(),
        medicine.code.to_lowercase(),
        medicine
            .generic_name
            .clone()
            .unwrap_or_default()
            .to_lowercase(),
        medicine.aliases.clone().unwrap_or_default().to_lowercase()
    );
    let brand = product.brand.to_lowercase();
    // Strip strength/form suffixes for a core brand match ("Panadol Extra" stays whole).
    let core = brand
        .split(|c: char| c.is_ascii_digit())
        .next()
        .unwrap_or(&brand)
        .trim()
        .trim_end_matches(|c: char| !c.is_alphabetic() && c != ' ');
    let mut best = 0;
    if hay.contains(&brand) {
        best = best.max(200 + brand.len() as i64); // longest exact brand wins (Panadol Extra > Panadol)
    }
    if !core.is_empty() && hay.contains(core) {
        best = best.max(100 + core.len() as i64);
    }
    for alias in product.aliases.split(';') {
        let a = alias.trim().to_lowercase();
        if !a.is_empty() && hay.contains(&a) {
            best = best.max(90);
        }
    }
    for inn in product.ingredient_inns() {
        if hay.contains(&inn.to_lowercase()) {
            best = best.max(50);
        }
        if let Some(ing) = ingredients.iter().find(|i| i.inn == *inn) {
            for alias in ing.aliases.split(';') {
                let a = alias.trim().to_lowercase();
                if !a.is_empty() && hay.contains(&a) {
                    best = best.max(40);
                }
            }
        }
    }
    best
}

/// Best-scoring product for a medicine (unambiguous = strictly
/// better than any other product), if any.
pub fn resolve_product(
    medicine: &Medicine,
    products: &[DrugProduct],
    ingredients: &[DrugIngredient],
) -> Option<DrugProduct> {
    if let Some(pid) = medicine.drug_product_id {
        if let Some(p) = products.iter().find(|p| p.id == pid.to_string()) {
            return Some(p.clone());
        }
    }
    let mut scored: Vec<(i64, &DrugProduct)> = products
        .iter()
        .map(|p| (match_score(medicine, p, ingredients), p))
        .filter(|(s, _)| *s > 0)
        .collect();
    scored.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
    match scored.as_slice() {
        [(s, p), ..] if scored.get(1).is_none_or(|(s2, _)| s > s2) => Some((*p).clone()),
        _ => None,
    }
}

/// Link every unlinked medicine whose best product match is clear.
pub fn auto_link_medicines(conn: &Connection) -> Result<()> {
    let products = load_products(conn)?;
    if products.is_empty() {
        return Ok(());
    }
    let ingredients = load_ingredients(conn)?;
    let mut stmt = conn.prepare_cached(
        "SELECT id, code, name, generic_name, strength, dosage_form, unit, is_active, created_at, selling_price, drug_product_id, strength_mg, aliases, track_expiry FROM medicines WHERE drug_product_id IS NULL",
    )?;
    let rows = stmt.query_map([], crate::db::pharmacy_repo::row_to_medicine_public)?;
    let mut meds = Vec::new();
    for r in rows {
        meds.push(r?);
    }
    drop(stmt);
    for med in &meds {
        if let Some(p) = resolve_product(med, &products, &ingredients) {
            conn.execute(
                "UPDATE medicines SET drug_product_id = ?2 WHERE id = ?1",
                params![med.id.to_string(), p.id],
            )?;
        }
    }
    Ok(())
}

/// Search the reference for the Add-medicine picker: brand and
/// alias hits outrank bare ingredient hits. An empty query browses
/// the catalogue alphabetically.
pub fn search_reference(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<DrugReferenceHit>> {
    let products = load_products(conn)?;
    let ingredients = load_ingredients(conn)?;
    let q = query.trim().to_lowercase();
    let score = |p: &DrugProduct| -> i64 {
        if q.is_empty() {
            return 1;
        }
        let mut best = 0;
        if p.brand.to_lowercase().contains(&q) {
            best = best.max(100 + p.brand.len() as i64);
        }
        if p.aliases.to_lowercase().contains(&q) {
            best = best.max(60);
        }
        for inn in p.ingredient_inns() {
            if inn.to_lowercase().contains(&q) {
                best = best.max(40);
            }
            if let Some(ing) = ingredients.iter().find(|i| i.inn == *inn) {
                if ing.aliases.to_lowercase().contains(&q) {
                    best = best.max(30);
                }
            }
        }
        best
    };
    let mut hits: Vec<(i64, DrugProduct)> = products
        .into_iter()
        .map(|p| (score(&p), p))
        .filter(|(s, _)| *s > 0)
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.brand.cmp(&b.1.brand)));
    Ok(hits
        .into_iter()
        .take(limit.clamp(1, 50))
        .filter_map(|(_, p)| {
            let id = Uuid::parse_str(&p.id).ok()?;
            Some(DrugReferenceHit {
                generic_name: p
                    .ingredient_inns()
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join(" + "),
                strength: p
                    .composition
                    .iter()
                    .map(|(_, amt, unit)| format!("{}{}", fmt_num(*amt), unit))
                    .collect::<Vec<_>>()
                    .join(" + "),
                composition_text: p.composition_text(),
                brand: p.brand,
                dosage_form: p.dosage_form,
                id,
            })
        })
        .collect())
}

/// Parse a leading numeric strength ("250mg", "500 mg") — tablets only.
pub fn parse_strength_mg(strength: &Option<String>, form: &Option<String>) -> Option<f64> {
    let s = strength.as_deref()?.to_lowercase();
    let is_liquid = form
        .as_deref()
        .unwrap_or("")
        .to_lowercase()
        .contains("suspension")
        || s.contains("/5ml")
        || s.contains("/ml");
    if is_liquid {
        return None;
    }
    let num: String = s
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if num.is_empty() || !s.contains("mg") && !s.contains("mcg") && !s.contains("g)") {
        return None;
    }
    let v: f64 = num.parse().ok()?;
    if s.contains("mcg") {
        Some(v / 1000.0)
    } else if s.contains('g') && !s.contains("mg") {
        Some(v * 1000.0)
    } else {
        Some(v)
    }
}
