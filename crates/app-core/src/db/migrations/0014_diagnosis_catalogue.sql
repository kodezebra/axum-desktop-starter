-- Diagnosis catalogue: seeded WHO ICD-10 entries plus clinic-added
-- entries (code optional). Encounter diagnoses link here optionally
-- (catalogue_id column added in code, idempotently) and snapshot
-- code + description, so catalogue edits never rewrite history.

CREATE TABLE IF NOT EXISTS diagnosis_catalogue (
    id TEXT PRIMARY KEY,
    icd10_code TEXT,
    description TEXT NOT NULL,
    category TEXT NOT NULL,
    subcategory TEXT,
    keywords TEXT NOT NULL DEFAULT '',
    tier TEXT NOT NULL DEFAULT 'SPECIFIC',
    is_seeded INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_by TEXT,
    created_at TEXT NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_diagnosis_catalogue_code
    ON diagnosis_catalogue (upper(icd10_code))
    WHERE icd10_code IS NOT NULL AND icd10_code != '';

CREATE INDEX IF NOT EXISTS idx_diagnosis_catalogue_category
    ON diagnosis_catalogue (category, is_active, description);
