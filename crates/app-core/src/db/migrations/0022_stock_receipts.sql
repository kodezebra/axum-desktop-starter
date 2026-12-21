-- Bulk stock receipts (schema 22): one goods-receipt note per
-- delivery, posted atomically. `stock_batches.receipt_id` is added
-- in connection.rs (add_receipt_id_column_if_missing) because ALTER
-- on pre-existing tables needs the PRAGMA guard used there.

CREATE TABLE IF NOT EXISTS stock_receipts (
    id TEXT PRIMARY KEY,
    number TEXT NOT NULL UNIQUE,
    reference TEXT,
    supplier TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_receipts_created ON stock_receipts (created_at);
-- idx_batches_receipt is created in connection.rs after the
-- receipt_id column is added (the column may not exist yet when
-- this file runs on an older database).
