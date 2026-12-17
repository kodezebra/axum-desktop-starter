-- Laboratory: local-first test catalogue (LOINC optional, seeded from
-- the clinic request form), orders from an encounter, specimen
-- accessioning, results with snapshotted ranges/flags at verification.
-- Verified results are never edited: corrections are amendments
-- (new VERIFIED row, old row becomes AMENDED).

CREATE TABLE IF NOT EXISTS lab_tests (
    id TEXT PRIMARY KEY,
    local_code TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    synonyms TEXT,
    category TEXT NOT NULL DEFAULT 'Other',
    specimen_type TEXT NOT NULL DEFAULT 'Blood',
    tube_type TEXT,
    loinc_code TEXT,
    value_type TEXT NOT NULL DEFAULT 'NUMERIC',
    unit TEXT,
    ref_low REAL,
    ref_high REAL,
    ref_text TEXT,
    critical_low REAL,
    critical_high REAL,
    allowed_values TEXT,
    normal_values TEXT,
    plain_explanation TEXT,
    price_ugx INTEGER NOT NULL DEFAULT 0,
    is_panel INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1,
    is_seeded INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS lab_panel_items (
    panel_test_id TEXT NOT NULL REFERENCES lab_tests (id),
    component_test_id TEXT NOT NULL REFERENCES lab_tests (id),
    sort_order INTEGER NOT NULL,
    PRIMARY KEY (panel_test_id, component_test_id)
);

CREATE TABLE IF NOT EXISTS lab_orders (
    id TEXT PRIMARY KEY,
    order_number TEXT NOT NULL UNIQUE,
    patient_id TEXT NOT NULL REFERENCES patients (id),
    encounter_id TEXT REFERENCES encounters (id),
    ordered_by TEXT,
    reason TEXT,
    priority TEXT NOT NULL DEFAULT 'ROUTINE',
    status TEXT NOT NULL DEFAULT 'ORDERED',
    comment TEXT,
    critical_notified_to TEXT,
    critical_notified_at TEXT,
    verified_by TEXT,
    verified_at TEXT,
    charged_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS lab_order_items (
    id TEXT PRIMARY KEY,
    order_id TEXT NOT NULL REFERENCES lab_orders (id),
    test_id TEXT NOT NULL REFERENCES lab_tests (id),
    display_name_snapshot TEXT NOT NULL,
    local_code_snapshot TEXT NOT NULL,
    category_snapshot TEXT,
    specimen_type_snapshot TEXT,
    tube_type_snapshot TEXT,
    price_snapshot INTEGER NOT NULL DEFAULT 0,
    sort_order INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS lab_samples (
    id TEXT PRIMARY KEY,
    accession_number TEXT NOT NULL UNIQUE,
    order_id TEXT NOT NULL REFERENCES lab_orders (id),
    specimen_type TEXT NOT NULL,
    tube_type TEXT,
    collected_at TEXT,
    received_at TEXT,
    condition TEXT NOT NULL DEFAULT 'ACCEPTABLE',
    status TEXT NOT NULL DEFAULT 'RECEIVED',
    received_by TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS lab_results (
    id TEXT PRIMARY KEY,
    order_id TEXT NOT NULL REFERENCES lab_orders (id),
    order_item_id TEXT NOT NULL REFERENCES lab_order_items (id),
    patient_id TEXT NOT NULL REFERENCES patients (id),
    component_test_id TEXT NOT NULL REFERENCES lab_tests (id),
    sample_id TEXT REFERENCES lab_samples (id),
    display_name_snapshot TEXT NOT NULL,
    value_numeric REAL,
    value_text TEXT,
    value_code TEXT,
    unit_snapshot TEXT,
    ref_low_snapshot REAL,
    ref_high_snapshot REAL,
    ref_text_snapshot TEXT,
    flag TEXT NOT NULL DEFAULT '',
    flag_label TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'PRELIMINARY',
    entered_by TEXT,
    verified_by TEXT,
    verified_at TEXT,
    supersedes_id TEXT,
    amendment_reason TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_lab_tests_category ON lab_tests (category, display_name);
CREATE INDEX IF NOT EXISTS idx_lab_panel_items_component ON lab_panel_items (component_test_id);
CREATE INDEX IF NOT EXISTS idx_lab_orders_status ON lab_orders (status, created_at);
CREATE INDEX IF NOT EXISTS idx_lab_orders_patient ON lab_orders (patient_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_lab_orders_encounter ON lab_orders (encounter_id);
CREATE INDEX IF NOT EXISTS idx_lab_items_order ON lab_order_items (order_id, sort_order);
CREATE INDEX IF NOT EXISTS idx_lab_samples_order ON lab_samples (order_id, created_at);
CREATE INDEX IF NOT EXISTS idx_lab_results_order ON lab_results (order_id, created_at);
CREATE INDEX IF NOT EXISTS idx_lab_results_patient ON lab_results (patient_id, component_test_id, created_at);
CREATE INDEX IF NOT EXISTS idx_lab_results_component ON lab_results (component_test_id, created_at);
