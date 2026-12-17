-- Appointments (expected visits), queue (who is waiting now) and
-- encounters (one visit = the hub for clinical/pharmacy/billing).

CREATE TABLE IF NOT EXISTS appointments (
    id TEXT PRIMARY KEY,
    patient_id TEXT NOT NULL REFERENCES patients (id),
    appointment_date TEXT NOT NULL,
    appointment_time TEXT,
    reason TEXT,
    status TEXT NOT NULL DEFAULT 'BOOKED',
    created_by TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS encounters (
    id TEXT PRIMARY KEY,
    patient_id TEXT NOT NULL REFERENCES patients (id),
    encounter_number TEXT NOT NULL UNIQUE,
    encounter_type TEXT NOT NULL DEFAULT 'OUTPATIENT',
    status TEXT NOT NULL DEFAULT 'IN_PROGRESS',
    clinician_id TEXT,
    started_at TEXT NOT NULL,
    closed_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS queue_entries (
    id TEXT PRIMARY KEY,
    patient_id TEXT NOT NULL REFERENCES patients (id),
    appointment_id TEXT REFERENCES appointments (id),
    encounter_id TEXT REFERENCES encounters (id),
    queue_date TEXT NOT NULL,
    department TEXT NOT NULL DEFAULT 'Outpatient',
    priority TEXT NOT NULL DEFAULT 'NORMAL',
    status TEXT NOT NULL DEFAULT 'WAITING',
    created_at TEXT NOT NULL,
    called_at TEXT,
    completed_at TEXT
);

CREATE TABLE IF NOT EXISTS vitals (
    id TEXT PRIMARY KEY,
    encounter_id TEXT NOT NULL REFERENCES encounters (id),
    recorded_by TEXT,
    temperature REAL,
    blood_pressure_systolic INTEGER,
    blood_pressure_diastolic INTEGER,
    pulse INTEGER,
    respiratory_rate INTEGER,
    spo2 INTEGER,
    weight REAL,
    height REAL,
    blood_glucose REAL,
    pain_score INTEGER,
    recorded_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS clinical_notes (
    id TEXT PRIMARY KEY,
    encounter_id TEXT NOT NULL REFERENCES encounters (id),
    author_id TEXT,
    subjective TEXT NOT NULL DEFAULT '',
    objective TEXT NOT NULL DEFAULT '',
    assessment TEXT NOT NULL DEFAULT '',
    plan TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'DRAFT',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    signed_at TEXT
);

CREATE TABLE IF NOT EXISTS diagnoses (
    id TEXT PRIMARY KEY,
    encounter_id TEXT NOT NULL REFERENCES encounters (id),
    icd10_code TEXT NOT NULL,
    description TEXT NOT NULL,
    diagnosis_type TEXT NOT NULL DEFAULT 'PRIMARY',
    created_by TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_appointments_date ON appointments (appointment_date, status);
CREATE INDEX IF NOT EXISTS idx_appointments_patient ON appointments (patient_id);
CREATE INDEX IF NOT EXISTS idx_queue_date_status ON queue_entries (queue_date, status);
CREATE INDEX IF NOT EXISTS idx_queue_patient ON queue_entries (patient_id);
CREATE INDEX IF NOT EXISTS idx_encounters_patient ON encounters (patient_id, started_at DESC);
CREATE INDEX IF NOT EXISTS idx_vitals_encounter ON vitals (encounter_id, recorded_at);
CREATE INDEX IF NOT EXISTS idx_notes_encounter ON clinical_notes (encounter_id);
CREATE INDEX IF NOT EXISTS idx_diagnoses_encounter ON diagnoses (encounter_id);
