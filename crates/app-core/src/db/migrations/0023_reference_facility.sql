-- Facility reference configuration (schema 23).
--
-- Standard entries live in references.sqlite; this table records only
-- this facility's decisions about a standard id (enabled, display
-- overrides, category settings such as units, ranges or prescribing
-- defaults). Restoring a standard value deletes the row.
--
-- Facility custom entries stay in the existing local catalogue tables
-- (`diagnosis_catalogue`, `lab_tests`, `drug_dose_rules`, ...) with
-- `is_seeded = 0`; they are never copied into the standard library.
-- Link columns to standard ids are added in connection.rs because
-- ALTER on pre-existing tables needs the PRAGMA guard used there.

CREATE TABLE IF NOT EXISTS ref_facility_entry (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    standard_ref_id TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    display_name_override TEXT,
    description_override TEXT,
    settings_json TEXT NOT NULL DEFAULT '{}',
    updated_by TEXT,
    updated_at TEXT NOT NULL,
    UNIQUE (kind, standard_ref_id)
);

CREATE INDEX IF NOT EXISTS idx_ref_facility_kind
    ON ref_facility_entry (kind, enabled);

-- Facility-validated reference intervals for a local laboratory test.
-- Dimensions are optional (empty = applies to everyone), so one test can
-- carry age/sex/population/method/unit-specific ranges. The exact
-- interval used is snapshotted on the result at verification time.
CREATE TABLE IF NOT EXISTS lab_reference_intervals (
    id TEXT PRIMARY KEY,
    lab_test_id TEXT NOT NULL REFERENCES lab_tests (id),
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
    critical_high REAL,
    source TEXT NOT NULL DEFAULT 'FACILITY',
    active INTEGER NOT NULL DEFAULT 1,
    created_by TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_lab_reference_intervals_test
    ON lab_reference_intervals (lab_test_id, active, sex, age_min_months);
