-- Simple HR: staff directory. One row per person; leaving sets
-- status INACTIVE instead of deleting the record.

CREATE TABLE IF NOT EXISTS staff (
    id TEXT PRIMARY KEY,
    full_name TEXT NOT NULL,
    phone TEXT,
    department TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'ACTIVE',
    start_date TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_staff_status_department ON staff (status, department);
CREATE INDEX IF NOT EXISTS idx_staff_name ON staff (full_name);
