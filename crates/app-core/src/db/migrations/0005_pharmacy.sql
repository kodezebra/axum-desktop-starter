-- Medicines, FEFO batches, movement ledger (the historical record),
-- prescriptions flowing from an encounter to dispensing.

CREATE TABLE IF NOT EXISTS medicines (
    id TEXT PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    generic_name TEXT,
    strength TEXT,
    dosage_form TEXT,
    unit TEXT NOT NULL DEFAULT 'unit',
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS stock_batches (
    id TEXT PRIMARY KEY,
    medicine_id TEXT NOT NULL REFERENCES medicines (id),
    batch_number TEXT NOT NULL,
    -- Nullable since 0021: NULL = received with no expiry on the pack.
    expiry_date TEXT,
    purchase_price INTEGER NOT NULL DEFAULT 0,
    selling_price INTEGER NOT NULL DEFAULT 0,
    quantity_received INTEGER NOT NULL,
    quantity_remaining INTEGER NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS stock_movements (
    id TEXT PRIMARY KEY,
    medicine_id TEXT NOT NULL REFERENCES medicines (id),
    batch_id TEXT REFERENCES stock_batches (id),
    movement_type TEXT NOT NULL,
    quantity INTEGER NOT NULL,
    reference_type TEXT,
    reference_id TEXT,
    reason TEXT,
    performed_by TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS prescriptions (
    id TEXT PRIMARY KEY,
    prescription_number TEXT NOT NULL UNIQUE,
    encounter_id TEXT NOT NULL REFERENCES encounters (id),
    patient_id TEXT NOT NULL REFERENCES patients (id),
    prescribed_by TEXT,
    status TEXT NOT NULL DEFAULT 'PENDING',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS prescription_items (
    id TEXT PRIMARY KEY,
    prescription_id TEXT NOT NULL REFERENCES prescriptions (id),
    medicine_id TEXT NOT NULL REFERENCES medicines (id),
    dose TEXT NOT NULL,
    route TEXT NOT NULL,
    frequency TEXT NOT NULL,
    duration TEXT NOT NULL,
    quantity INTEGER NOT NULL,
    instructions TEXT
);

CREATE TABLE IF NOT EXISTS dispensing_records (
    id TEXT PRIMARY KEY,
    prescription_id TEXT NOT NULL REFERENCES prescriptions (id),
    dispensed_by TEXT,
    status TEXT NOT NULL DEFAULT 'COMPLETED',
    dispensed_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS dispensing_items (
    id TEXT PRIMARY KEY,
    dispensing_record_id TEXT NOT NULL REFERENCES dispensing_records (id),
    prescription_item_id TEXT NOT NULL REFERENCES prescription_items (id),
    batch_id TEXT NOT NULL REFERENCES stock_batches (id),
    quantity_dispensed INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_batches_fefo
    ON stock_batches (medicine_id, expiry_date)
    WHERE quantity_remaining > 0;
CREATE INDEX IF NOT EXISTS idx_batches_medicine ON stock_batches (medicine_id);
CREATE INDEX IF NOT EXISTS idx_batches_expiry ON stock_batches (expiry_date)
    WHERE quantity_remaining > 0;
CREATE INDEX IF NOT EXISTS idx_movements_medicine ON stock_movements (medicine_id, created_at);
CREATE INDEX IF NOT EXISTS idx_rx_encounter ON prescriptions (encounter_id);
CREATE INDEX IF NOT EXISTS idx_rx_status ON prescriptions (status, created_at);
CREATE INDEX IF NOT EXISTS idx_rx_items ON prescription_items (prescription_id);
