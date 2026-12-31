//! Seeding the common-drug reference from `domain::drugs`.
//! Seeded IDs are hashed from stable keys (INN / brand+form / rule
//! identity), never row position — same pattern as the diagnosis
//! catalogue, so reordering seed rows cannot re-point links.

use crate::domain::drugs::{DoseRule, DrugIngredient, DrugProduct, DOSE_RULES, INGREDIENTS, PRODUCTS};
use crate::error::Result;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn seed_uuid(ns: &str, key: &str) -> Uuid {
    let digest = Sha256::digest(format!("droryx-{ns}:{key}").as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

pub fn ingredient_id(inn: &str) -> Uuid {
    seed_uuid("drug-ingredient", &inn.to_lowercase())
}

pub fn product_id(brand: &str, form: &str) -> Uuid {
    seed_uuid("drug-product", &format!("{}|{}", brand.to_lowercase(), form.to_lowercase()))
}

fn rule_id(rule: &DoseRule) -> Uuid {
    seed_uuid(
        "dose-rule",
        &format!(
            "{}|{}|{}|{}|{}|{}",
            rule.ingredient.to_lowercase(),
            rule.indication.to_lowercase(),
            rule.icd10_prefix.clone().unwrap_or_default(),
            rule.combo_with.clone().unwrap_or_default(),
            rule.weight_min_kg,
            rule.age_min_months.unwrap_or(-1)
        ),
    )
}

pub fn seed_drugs(conn: &Connection) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    for (inn, aliases, atc, aware) in INGREDIENTS {
        tx.execute(
            "INSERT INTO drug_ingredients (id, inn, aliases, atc, aware_class, is_seeded)
             VALUES (?1, ?2, ?3, ?4, ?5, 1)
             ON CONFLICT(id) DO UPDATE SET aliases = excluded.aliases,
                 atc = excluded.atc, aware_class = excluded.aware_class",
            params![ingredient_id(inn).to_string(), inn, aliases, atc, aware],
        )?;
    }
    for (brand, form, min_age, aliases, composition) in PRODUCTS {
        let pid = product_id(brand, form);
        tx.execute(
            "INSERT INTO drug_products (id, brand, dosage_form, min_age_months, aliases, is_seeded, is_active)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, 1)
             ON CONFLICT(id) DO UPDATE SET brand = excluded.brand,
                 dosage_form = excluded.dosage_form, min_age_months = excluded.min_age_months,
                 aliases = excluded.aliases, is_active = 1",
            params![pid.to_string(), brand, form, min_age, aliases],
        )?;
        tx.execute(
            "DELETE FROM drug_product_ingredients WHERE product_id = ?1",
            params![pid.to_string()],
        )?;
        for (inn, amount, unit) in *composition {
            tx.execute(
                "INSERT INTO drug_product_ingredients (product_id, ingredient_id, amount, amount_unit)
                 VALUES (?1, ?2, ?3, ?4)",
                params![pid.to_string(), ingredient_id(inn).to_string(), amount, unit],
            )?;
        }
    }
    for r in DOSE_RULES {
        let rule = DoseRule {
            ingredient: r.0.to_string(),
            indication: r.1.to_string(),
            icd10_prefix: r.2.map(str::to_string),
            combo_with: r.3.map(str::to_string),
            age_min_months: r.4,
            age_max_months: r.5,
            weight_min_kg: r.6,
            weight_max_kg: r.7,
            mg_per_kg_per_dose: r.8,
            fixed_mg_per_dose: r.9,
            doses_per_day: r.10,
            frequency: r.11.to_string(),
            route: r.12.to_string(),
            duration_days: r.13,
            max_mg_per_kg_day: r.14,
            max_fixed_mg_day: r.15,
            max_fixed_mg_per_dose: r.16,
            min_age_warning_months: r.17,
            instructions: r.18.to_string(),
            source: r.19.to_string(),
        };
        tx.execute(
            "INSERT INTO drug_dose_rules (id, ingredient_id, indication, icd10_prefix, combo_with_id,
                age_min_months, age_max_months, weight_min_kg, weight_max_kg,
                mg_per_kg_per_dose, fixed_mg_per_dose, doses_per_day, frequency, route,
                duration_days, max_mg_per_kg_day, max_fixed_mg_day, max_fixed_mg_per_dose,
                min_age_warning_months, instructions, source, is_seeded, is_active)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, 1, 1)
             ON CONFLICT(id) DO UPDATE SET indication = excluded.indication,
                 icd10_prefix = excluded.icd10_prefix, combo_with_id = excluded.combo_with_id,
                 age_min_months = excluded.age_min_months, age_max_months = excluded.age_max_months,
                 weight_min_kg = excluded.weight_min_kg, weight_max_kg = excluded.weight_max_kg,
                 mg_per_kg_per_dose = excluded.mg_per_kg_per_dose,
                 fixed_mg_per_dose = excluded.fixed_mg_per_dose,
                 doses_per_day = excluded.doses_per_day, frequency = excluded.frequency,
                 route = excluded.route, duration_days = excluded.duration_days,
                 max_mg_per_kg_day = excluded.max_mg_per_kg_day,
                 max_fixed_mg_day = excluded.max_fixed_mg_day,
                 max_fixed_mg_per_dose = excluded.max_fixed_mg_per_dose,
                 min_age_warning_months = excluded.min_age_warning_months,
                 instructions = excluded.instructions, source = excluded.source, is_active = 1",
            params![
                rule_id(&rule).to_string(),
                ingredient_id(&rule.ingredient).to_string(),
                rule.indication,
                rule.icd10_prefix,
                rule.combo_with.as_ref().map(|i| ingredient_id(i).to_string()),
                rule.age_min_months,
                rule.age_max_months,
                rule.weight_min_kg,
                rule.weight_max_kg,
                rule.mg_per_kg_per_dose,
                rule.fixed_mg_per_dose,
                rule.doses_per_day,
                rule.frequency,
                rule.route,
                rule.duration_days,
                rule.max_mg_per_kg_day,
                rule.max_fixed_mg_day,
                rule.max_fixed_mg_per_dose,
                rule.min_age_warning_months,
                rule.instructions,
                rule.source,
            ],
        )?;
    }
    tx.execute(
        "INSERT INTO ref_versions (dataset, source, version, updated_at)
         VALUES ('drug_reference',
                 'WHO AWaRe Antibiotic Book 2022; MSF Essential Drugs guide 2024; WHO Model Formulary for Children',
                 '2026.1', datetime('now'))
         ON CONFLICT(dataset) DO UPDATE SET source = excluded.source,
             version = excluded.version, updated_at = excluded.updated_at",
        [],
    )?;
    // Link existing clinic medicines to products where the match is
    // unambiguous (brand/INN appears in name, generic, or aliases).
    crate::db::drug_repo::auto_link_medicines(&tx)?;
    tx.commit()?;
    Ok(())
}

pub fn seeded_product_rows() -> Vec<DrugProduct> {
    PRODUCTS
        .iter()
        .map(|r| DrugProduct {
            id: product_id(r.0, r.1).to_string(),
            brand: r.0.to_string(),
            dosage_form: r.1.to_string(),
            min_age_months: r.2,
            aliases: r.3.to_string(),
            composition: r.4.iter().map(|(i, a, u)| (i.to_string(), *a, u.to_string())).collect(),
        })
        .collect()
}

pub fn seeded_ingredients() -> Vec<DrugIngredient> {
    crate::domain::drugs::seed_ingredients()
}
