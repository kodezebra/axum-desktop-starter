-- Full-text index for patient search (number, name in any order, phone).
-- Standalone FTS5 table keyed by the patients rowid (ids are UUID text);
-- `pid` is stored unindexed for a cheap join back. Triggers keep the
-- index in sync with inserts, updates (incl. archive/restore edits)
-- and deletes. The backfill is guarded so re-running this idempotent
-- migration on every startup is a no-op for existing rows.

CREATE VIRTUAL TABLE IF NOT EXISTS patients_fts USING fts5(
    pid UNINDEXED,
    patient_number,
    names,
    phone,
    tokenize = 'unicode61 remove_diacritics 2'
);

INSERT INTO patients_fts (rowid, pid, patient_number, names, phone)
SELECT p.rowid, p.id, p.patient_number,
       trim(coalesce(p.first_name, '') || ' ' || coalesce(p.middle_name, '') || ' ' || coalesce(p.last_name, '')),
       coalesce(p.phone, '')
FROM patients p
WHERE NOT EXISTS (SELECT 1 FROM patients_fts f WHERE f.rowid = p.rowid);

CREATE TRIGGER IF NOT EXISTS patients_fts_ai AFTER INSERT ON patients BEGIN
    INSERT INTO patients_fts (rowid, pid, patient_number, names, phone)
    VALUES (new.rowid, new.id, new.patient_number,
            trim(coalesce(new.first_name, '') || ' ' || coalesce(new.middle_name, '') || ' ' || coalesce(new.last_name, '')),
            coalesce(new.phone, ''));
END;

CREATE TRIGGER IF NOT EXISTS patients_fts_au AFTER UPDATE ON patients BEGIN
    DELETE FROM patients_fts WHERE rowid = old.rowid;
    INSERT INTO patients_fts (rowid, pid, patient_number, names, phone)
    VALUES (new.rowid, new.id, new.patient_number,
            trim(coalesce(new.first_name, '') || ' ' || coalesce(new.middle_name, '') || ' ' || coalesce(new.last_name, '')),
            coalesce(new.phone, ''));
END;

CREATE TRIGGER IF NOT EXISTS patients_fts_ad AFTER DELETE ON patients BEGIN
    DELETE FROM patients_fts WHERE rowid = old.rowid;
END;
