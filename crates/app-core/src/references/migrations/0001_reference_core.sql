-- Standard clinical reference library (references.sqlite).
--
-- This file holds reusable standard reference data only: no patients,
-- encounters, orders, results, stock or facility settings. It is
-- read-only during normal operation and written only by a dataset
-- import. Facility configuration, facility custom references and audit
-- history live in the operational database (app.sqlite), so this file
-- can be rebuilt from a dataset without losing clinic decisions.
--
-- Entries are never physically deleted: dataset updates upsert by
-- stable id and mark missing entries deprecated with a replacement.

CREATE TABLE IF NOT EXISTS ref_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- One row per imported dataset (icd11_mms, icd10, loinc, ucum,
-- medicine_reference, builtin...). `version` is the dataset's own
-- release string, not the app version.
CREATE TABLE IF NOT EXISTS ref_datasets (
    dataset TEXT PRIMARY KEY,
    source TEXT NOT NULL DEFAULT '',
    version TEXT NOT NULL DEFAULT '',
    release_date TEXT,
    license TEXT NOT NULL DEFAULT '',
    checksum TEXT NOT NULL DEFAULT '',
    record_count INTEGER NOT NULL DEFAULT 0,
    imported_at TEXT NOT NULL
);

-- Import history: one row per attempt, kept for the update-status UI.
CREATE TABLE IF NOT EXISTS ref_imports (
    id TEXT PRIMARY KEY,
    dataset TEXT NOT NULL,
    version TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL,
    error TEXT,
    started_at TEXT NOT NULL,
    finished_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_ref_imports_dataset
    ON ref_imports (dataset, started_at DESC);

-- ---------------------------------------------------------------- diagnoses
-- ICD-11 MMS is the primary classification. WHO identity (entity id and
-- concept URI), MMS code, title, definition, chapter, release and
-- deprecation are preserved. ICD-10 stays a separate compatibility
-- mapping (ref_icd10_map) because the relationship is not one-to-one.
CREATE TABLE IF NOT EXISTS ref_diagnosis (
    id TEXT PRIMARY KEY,
    dataset TEXT NOT NULL DEFAULT 'builtin',
    who_entity_id TEXT,
    who_uri TEXT,
    icd11_code TEXT,
    icd10_code TEXT,
    title TEXT NOT NULL,
    definition TEXT,
    chapter TEXT,
    release TEXT,
    deprecated INTEGER NOT NULL DEFAULT 0,
    replaced_by TEXT,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ref_diagnosis_icd11
    ON ref_diagnosis (icd11_code) WHERE icd11_code IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_ref_diagnosis_icd10
    ON ref_diagnosis (icd10_code) WHERE icd10_code IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_ref_diagnosis_title
    ON ref_diagnosis (title);
CREATE INDEX IF NOT EXISTS idx_ref_diagnosis_dataset
    ON ref_diagnosis (dataset, deprecated);

-- ICD-11 is polyhierarchical: an entity may have several parents, so
-- parentage is a relation table, not a column.
CREATE TABLE IF NOT EXISTS ref_diagnosis_parent (
    child_id TEXT NOT NULL REFERENCES ref_diagnosis (id),
    parent_id TEXT NOT NULL REFERENCES ref_diagnosis (id),
    relation TEXT NOT NULL DEFAULT 'mms',
    PRIMARY KEY (child_id, parent_id, relation)
);

CREATE INDEX IF NOT EXISTS idx_ref_diagnosis_parent_parent
    ON ref_diagnosis_parent (parent_id);

CREATE TABLE IF NOT EXISTS ref_diagnosis_synonym (
    diagnosis_id TEXT NOT NULL REFERENCES ref_diagnosis (id),
    term TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'synonym',
    PRIMARY KEY (diagnosis_id, term, kind)
);

-- Many-to-many by design (exact / narrower / broader / approximate).
CREATE TABLE IF NOT EXISTS ref_icd10_map (
    diagnosis_id TEXT NOT NULL REFERENCES ref_diagnosis (id),
    icd10_code TEXT NOT NULL,
    map_kind TEXT NOT NULL DEFAULT 'approximate',
    note TEXT,
    PRIMARY KEY (diagnosis_id, icd10_code)
);

CREATE INDEX IF NOT EXISTS idx_ref_icd10_map_code
    ON ref_icd10_map (icd10_code);

-- -------------------------------------------------------------- laboratories
CREATE TABLE IF NOT EXISTS ref_lab_test (
    id TEXT PRIMARY KEY,
    dataset TEXT NOT NULL DEFAULT 'builtin',
    loinc_code TEXT,
    display_name TEXT NOT NULL,
    category TEXT NOT NULL DEFAULT 'Other',
    specimen_type TEXT NOT NULL DEFAULT 'Blood',
    value_type TEXT NOT NULL DEFAULT 'NUMERIC',
    default_unit TEXT,
    is_panel INTEGER NOT NULL DEFAULT 0,
    deprecated INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ref_lab_test_loinc
    ON ref_lab_test (loinc_code) WHERE loinc_code IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_ref_lab_test_category
    ON ref_lab_test (category, display_name);

CREATE TABLE IF NOT EXISTS ref_lab_panel_item (
    panel_id TEXT NOT NULL REFERENCES ref_lab_test (id),
    component_id TEXT NOT NULL REFERENCES ref_lab_test (id),
    sort_order INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (panel_id, component_id)
);

CREATE INDEX IF NOT EXISTS idx_ref_lab_panel_component
    ON ref_lab_panel_item (component_id);

-- Validated reference intervals. Dimensions are optional and empty
-- means "applies to everyone": a facility can narrow by age, sex,
-- population, laboratory method and unit. Not every result has
-- numeric limits, so `text` carries qualitative/categorical guidance.
CREATE TABLE IF NOT EXISTS ref_lab_interval (
    id TEXT PRIMARY KEY,
    test_id TEXT NOT NULL REFERENCES ref_lab_test (id),
    age_min_months INTEGER,
    age_max_months INTEGER,
    sex TEXT NOT NULL DEFAULT '',
    population TEXT NOT NULL DEFAULT '',
    method TEXT NOT NULL DEFAULT '',
    unit TEXT,
    low REAL,
    high REAL,
    text TEXT,
    critical_low REAL,
    critical_high REAL
);

CREATE INDEX IF NOT EXISTS idx_ref_lab_interval_test
    ON ref_lab_interval (test_id, sex, age_min_months);

CREATE TABLE IF NOT EXISTS ref_unit (
    code TEXT PRIMARY KEY,
    display TEXT NOT NULL,
    property TEXT NOT NULL DEFAULT '',
    dimension TEXT NOT NULL DEFAULT '',
    system TEXT NOT NULL DEFAULT 'UCUM',
    deprecated INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS ref_unit_conversion (
    from_unit TEXT NOT NULL,
    to_unit TEXT NOT NULL,
    factor REAL NOT NULL,
    offset REAL NOT NULL DEFAULT 0,
    PRIMARY KEY (from_unit, to_unit)
);

-- ------------------------------------------------------------------ medicines
-- Identity/ingredients, formulation/strength and actual stocked products
-- are three levels. Stock, batches, expiry, suppliers and prices stay in
-- the operational database.
CREATE TABLE IF NOT EXISTS ref_ingredient (
    id TEXT PRIMARY KEY,
    inn TEXT NOT NULL UNIQUE,
    atc TEXT NOT NULL DEFAULT '',
    aware_class TEXT NOT NULL DEFAULT '',
    deprecated INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS ref_medicine_product (
    id TEXT PRIMARY KEY,
    dataset TEXT NOT NULL DEFAULT 'builtin',
    display_name TEXT NOT NULL,
    dosage_form TEXT NOT NULL DEFAULT '',
    route TEXT NOT NULL DEFAULT '',
    strength_text TEXT NOT NULL DEFAULT '',
    min_age_months INTEGER,
    deprecated INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ref_medicine_product_name
    ON ref_medicine_product (display_name);

CREATE TABLE IF NOT EXISTS ref_product_ingredient (
    product_id TEXT NOT NULL REFERENCES ref_medicine_product (id),
    ingredient_id TEXT NOT NULL REFERENCES ref_ingredient (id),
    amount REAL NOT NULL,
    unit TEXT NOT NULL DEFAULT 'mg',
    PRIMARY KEY (product_id, ingredient_id)
);

-- Validated dosing rules. A template never prescribes on its own: the
-- clinician reviews and confirms. `severity` separates advisory
-- warnings from hard safety restrictions; overrides are audited in the
-- operational database.
CREATE TABLE IF NOT EXISTS ref_dose_template (
    id TEXT PRIMARY KEY,
    dataset TEXT NOT NULL DEFAULT 'builtin',
    product_id TEXT,
    ingredient_id TEXT REFERENCES ref_ingredient (id),
    indication TEXT NOT NULL,
    icd11_prefix TEXT,
    icd10_prefix TEXT,
    combo_with_id TEXT,
    age_min_months INTEGER,
    age_max_months INTEGER,
    weight_min_kg REAL NOT NULL DEFAULT 0,
    weight_max_kg REAL NOT NULL DEFAULT 999,
    bsa_min_m2 REAL,
    bsa_max_m2 REAL,
    fixed_dose REAL,
    dose_unit TEXT NOT NULL DEFAULT 'mg',
    mg_per_kg REAL,
    mg_per_m2 REAL,
    doses_per_day INTEGER NOT NULL DEFAULT 1,
    frequency TEXT NOT NULL DEFAULT '',
    interval_hours INTEGER,
    duration_days INTEGER,
    route TEXT NOT NULL DEFAULT 'oral',
    prn INTEGER NOT NULL DEFAULT 0,
    max_single_dose REAL,
    max_daily_dose REAL,
    max_mg_per_kg_day REAL,
    infusion_duration_min INTEGER,
    titration_json TEXT,
    min_age_warning_months INTEGER,
    severity TEXT NOT NULL DEFAULT 'WARNING',
    instructions TEXT NOT NULL DEFAULT '',
    source TEXT NOT NULL DEFAULT '',
    validation_status TEXT NOT NULL DEFAULT 'SOURCED',
    deprecated INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ref_dose_template_ingredient
    ON ref_dose_template (ingredient_id, deprecated);
CREATE INDEX IF NOT EXISTS idx_ref_dose_template_product
    ON ref_dose_template (product_id, deprecated);

-- -------------------------------------------------------- controlled terminology
CREATE TABLE IF NOT EXISTS ref_term (
    kind TEXT NOT NULL,
    code TEXT NOT NULL,
    display TEXT NOT NULL,
    parent_code TEXT,
    deprecated INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (kind, code)
);

CREATE TABLE IF NOT EXISTS ref_synonym (
    kind TEXT NOT NULL,
    ref_id TEXT NOT NULL,
    term TEXT NOT NULL,
    lang TEXT NOT NULL DEFAULT 'en',
    PRIMARY KEY (kind, ref_id, term, lang)
);

CREATE INDEX IF NOT EXISTS idx_ref_synonym_ref
    ON ref_synonym (kind, ref_id);

-- ------------------------------------------------------------------ search
-- One FTS index across every searchable reference kind. Standalone
-- (not external content) so imports can rebuild it transactionally.
CREATE VIRTUAL TABLE IF NOT EXISTS ref_search USING fts5(
    kind UNINDEXED,
    ref_id UNINDEXED,
    code,
    title,
    terms,
    tokenize = 'unicode61 remove_diacritics 2'
);

INSERT OR IGNORE INTO ref_meta (key, value)
VALUES ('library_name', 'Dr Oryx Clinical Reference Library');
