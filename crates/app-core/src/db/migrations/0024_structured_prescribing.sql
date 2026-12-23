-- Structured prescribing (schema 24).
--
-- Prescription items keep their human-readable text fields (dose,
-- route, frequency, duration, instructions) for display and legacy
-- rows, and gain structured dosing plus medicine snapshots through
-- guarded ALTERs in connection.rs (SQLite has no ADD COLUMN IF NOT
-- EXISTS). Snapshots freeze the medicine identity at prescribing time,
-- so renaming or archiving a medicine never rewrites a prescription.
--
-- This file adds the medicine-history lookup index; the template index
-- is created in connection.rs after its column exists.

CREATE INDEX IF NOT EXISTS idx_rx_items_medicine
    ON prescription_items (medicine_id);
