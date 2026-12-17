-- One row per patient, identified for life by patient_number (MRN).
-- Clinical data hangs off encounters (0004), never directly here.

CREATE TABLE IF NOT EXISTS patients (
    id TEXT PRIMARY KEY,
    patient_number TEXT NOT NULL UNIQUE,
    first_name TEXT NOT NULL,
    middle_name TEXT,
    last_name TEXT NOT NULL,
    sex TEXT NOT NULL,
    date_of_birth TEXT,
    phone TEXT,
    address TEXT,
    next_of_kin TEXT,
    next_of_kin_phone TEXT,
    allergies TEXT,
    blood_group TEXT,
    chronic_conditions TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_patients_last_name ON patients (last_name);
CREATE INDEX IF NOT EXISTS idx_patients_phone ON patients (phone);
