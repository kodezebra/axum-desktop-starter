-- Triage vitals taken at reception/nurse station against the queue
-- entry, before the clinician starts the encounter. At start, the
-- rows are copied into `vitals` under the new encounter and
-- `encounter_id` here is stamped as the transfer breadcrumb, so a
-- row is never copied twice. No-show/cancelled visits keep their
-- triage rows here and never create an encounter.

CREATE TABLE IF NOT EXISTS triage_vitals (
    id TEXT PRIMARY KEY,
    queue_id TEXT NOT NULL REFERENCES queue_entries (id),
    encounter_id TEXT REFERENCES encounters (id),
    chief_complaint TEXT,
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

CREATE INDEX IF NOT EXISTS idx_triage_vitals_queue ON triage_vitals (queue_id, recorded_at);
CREATE INDEX IF NOT EXISTS idx_triage_vitals_encounter ON triage_vitals (encounter_id);
