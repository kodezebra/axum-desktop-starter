-- Company/client house accounts ("tabs") and lump-sum payments.
-- Additive only. Columns added to existing tables (patients /
-- invoices / payments) are applied idempotently in Rust
-- (connection.rs), because this batch re-runs on every startup and
-- a bare ALTER TABLE would fail the second time.

CREATE TABLE IF NOT EXISTS billing_accounts (
    id TEXT PRIMARY KEY,
    account_number TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    account_type TEXT NOT NULL DEFAULT 'COMPANY',
    contact_person TEXT,
    phone TEXT,
    payment_terms TEXT NOT NULL DEFAULT 'MONTH_END',
    terms_days INTEGER,
    notes TEXT,
    active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS account_payments (
    id TEXT PRIMARY KEY,
    billing_account_id TEXT NOT NULL REFERENCES billing_accounts (id),
    receipt_number TEXT NOT NULL UNIQUE,
    amount INTEGER NOT NULL,
    payment_method TEXT NOT NULL,
    reference_number TEXT,
    received_by TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_account_payments_account
    ON account_payments (billing_account_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_billing_accounts_name
    ON billing_accounts (name);
