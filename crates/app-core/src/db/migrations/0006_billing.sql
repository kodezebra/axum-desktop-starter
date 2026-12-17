-- Invoices are generated from actual encounter services (dispensing
-- snapshots, consultation fee when configured). Item descriptions and
-- prices are snapshots; changing a medicine price never rewrites them.

CREATE TABLE IF NOT EXISTS invoices (
    id TEXT PRIMARY KEY,
    patient_id TEXT NOT NULL REFERENCES patients (id),
    encounter_id TEXT REFERENCES encounters (id),
    invoice_number TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL DEFAULT 'UNPAID',
    subtotal INTEGER NOT NULL DEFAULT 0,
    discount INTEGER NOT NULL DEFAULT 0,
    total INTEGER NOT NULL DEFAULT 0,
    created_by TEXT,
    created_at TEXT NOT NULL
);

-- One live invoice per encounter (cashier opens it once and pays it).
CREATE UNIQUE INDEX IF NOT EXISTS idx_invoices_encounter_unique
    ON invoices (encounter_id) WHERE encounter_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS invoice_items (
    id TEXT PRIMARY KEY,
    invoice_id TEXT NOT NULL REFERENCES invoices (id),
    description TEXT NOT NULL,
    item_type TEXT NOT NULL,
    reference_id TEXT,
    quantity INTEGER NOT NULL,
    unit_price INTEGER NOT NULL,
    total INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS payments (
    id TEXT PRIMARY KEY,
    invoice_id TEXT NOT NULL REFERENCES invoices (id),
    receipt_number TEXT NOT NULL UNIQUE,
    amount INTEGER NOT NULL,
    payment_method TEXT NOT NULL,
    reference_number TEXT,
    received_by TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_invoices_patient ON invoices (patient_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_invoices_status ON invoices (status);
CREATE INDEX IF NOT EXISTS idx_invoice_items_invoice ON invoice_items (invoice_id);
CREATE INDEX IF NOT EXISTS idx_payments_invoice ON payments (invoice_id, created_at);
