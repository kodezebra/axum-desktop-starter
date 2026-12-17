-- Facility settings, business-number counters, and payment/dispensing
-- idempotency ledger (patients/appointments do not need it).

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

INSERT OR IGNORE INTO app_settings (key, value, updated_at) VALUES
    ('facility_name', 'DrOryx', '1970-01-01T00:00:00+00:00'),
    ('facility_phone', '', '1970-01-01T00:00:00+00:00'),
    ('facility_address', '', '1970-01-01T00:00:00+00:00'),
    ('currency', 'UGX', '1970-01-01T00:00:00+00:00'),
    ('consultation_fee_ugx', '0', '1970-01-01T00:00:00+00:00'),
    ('receipt_footer', 'Thank you.', '1970-01-01T00:00:00+00:00');

-- Counters are incremented inside the caller's transaction, so a
-- rolled-back insert consumes no number (no gaps from failures).
CREATE TABLE IF NOT EXISTS number_counters (
    key TEXT PRIMARY KEY,
    value INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS clinic_idempotency (
    key TEXT PRIMARY KEY,
    entity_id TEXT NOT NULL,
    created_at TEXT NOT NULL
);
