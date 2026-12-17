-- Simple monthly payroll: one finalized run per period, with frozen
-- per-person snapshot amounts (PAYE/NSSF/take-home) so later salary
-- or rate edits never rewrite a past month.

CREATE TABLE IF NOT EXISTS payroll_runs (
    id TEXT PRIMARY KEY,
    period TEXT NOT NULL UNIQUE,
    total_gross_ugx INTEGER NOT NULL,
    total_paye_ugx INTEGER NOT NULL,
    total_nssf_employee_ugx INTEGER NOT NULL,
    total_nssf_employer_ugx INTEGER NOT NULL,
    total_net_ugx INTEGER NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS payroll_items (
    id TEXT PRIMARY KEY,
    payroll_run_id TEXT NOT NULL REFERENCES payroll_runs(id),
    staff_id TEXT NOT NULL,
    staff_name TEXT NOT NULL,
    department TEXT NOT NULL,
    gross_ugx INTEGER NOT NULL,
    paye_ugx INTEGER NOT NULL,
    nssf_employee_ugx INTEGER NOT NULL,
    nssf_employer_ugx INTEGER NOT NULL,
    net_ugx INTEGER NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_payroll_items_run ON payroll_items (payroll_run_id);
