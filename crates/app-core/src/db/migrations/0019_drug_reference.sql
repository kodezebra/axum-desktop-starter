-- Common-drug reference (logical separation inside the one clinic
-- database): ingredients, branded/combination products, and sourced
-- dose rules. Patient records never require a reference row:
-- medicines link optionally (medicines.drug_product_id, added in
-- code), prescriptions keep their free-text snapshot instructions.

CREATE TABLE IF NOT EXISTS drug_ingredients (
    id TEXT PRIMARY KEY,
    inn TEXT NOT NULL UNIQUE,
    aliases TEXT NOT NULL DEFAULT '',
    atc TEXT NOT NULL DEFAULT '',
    aware_class TEXT NOT NULL DEFAULT '',
    is_seeded INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS drug_products (
    id TEXT PRIMARY KEY,
    brand TEXT NOT NULL,
    dosage_form TEXT NOT NULL DEFAULT '',
    min_age_months INTEGER,
    aliases TEXT NOT NULL DEFAULT '',
    is_seeded INTEGER NOT NULL DEFAULT 1,
    is_active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS drug_product_ingredients (
    product_id TEXT NOT NULL REFERENCES drug_products (id),
    ingredient_id TEXT NOT NULL REFERENCES drug_ingredients (id),
    amount REAL NOT NULL,
    amount_unit TEXT NOT NULL DEFAULT 'mg',
    PRIMARY KEY (product_id, ingredient_id)
);

CREATE TABLE IF NOT EXISTS drug_dose_rules (
    id TEXT PRIMARY KEY,
    ingredient_id TEXT NOT NULL REFERENCES drug_ingredients (id),
    indication TEXT NOT NULL,
    icd10_prefix TEXT,
    combo_with_id TEXT REFERENCES drug_ingredients (id),
    age_min_months INTEGER,
    age_max_months INTEGER,
    weight_min_kg REAL NOT NULL DEFAULT 0,
    weight_max_kg REAL NOT NULL DEFAULT 999,
    mg_per_kg_per_dose REAL,
    fixed_mg_per_dose REAL,
    doses_per_day INTEGER NOT NULL DEFAULT 1,
    frequency TEXT NOT NULL,
    route TEXT NOT NULL DEFAULT 'oral',
    duration_days INTEGER,
    max_mg_per_kg_day REAL,
    max_fixed_mg_day REAL,
    max_fixed_mg_per_dose REAL,
    min_age_warning_months INTEGER,
    instructions TEXT NOT NULL DEFAULT '',
    source TEXT NOT NULL DEFAULT '',
    is_seeded INTEGER NOT NULL DEFAULT 1,
    is_active INTEGER NOT NULL DEFAULT 1
);

CREATE INDEX IF NOT EXISTS idx_dose_rules_ingredient
    ON drug_dose_rules (ingredient_id, is_active);

CREATE TABLE IF NOT EXISTS ref_versions (
    dataset TEXT PRIMARY KEY,
    source TEXT NOT NULL DEFAULT '',
    version TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);
