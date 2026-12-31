use crate::config::AppPaths;
use crate::error::Result;
use rusqlite::Connection;
use std::path::Path;

/// Open the host database with the settings every product here needs:
/// WAL for concurrent readers, a busy timeout for local write contention.
pub fn open(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "busy_timeout", 5000)?;
    // WAL + NORMAL sync: commits avoid an fsync per transaction
    // (still atomic; power loss can lose the last commit, never
    // corrupt) — a large win on modest/old disks. Bigger page cache
    // keeps hot indexes/pages in RAM instead of re-reading the file.
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "cache_size", -64000)?;
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(conn)
}

/// Highest clinic schema this build knows. `PRAGMA user_version` is
/// stamped after `init_schema` so the backup in `open_ready` runs only
/// once per upgrade, not on every startup.
pub const SCHEMA_VERSION: i64 = 27;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// One-time rename of the operational database from the template's
/// `droryx.db` to the product's `app.sqlite`.
///
/// Guarded and idempotent: runs only when the old file exists and the
/// new one does not. WAL is checkpointed first, a pre-rename copy is
/// kept under `backups/`, and the old file is left untouched if any
/// step fails.
pub fn migrate_db_filename(paths: &AppPaths) -> Result<()> {
    let new_path = paths.db_path();
    let old_path = paths.data_dir.join("droryx.db");
    if new_path.exists() || !old_path.exists() {
        return Ok(());
    }
    {
        let conn = open(&old_path)?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }
    let backups = paths.data_dir.join("backups");
    std::fs::create_dir_all(&backups)?;
    let copy = backups.join(format!("pre-rename-{}.db", now_ms()));
    std::fs::copy(&old_path, &copy)?;
    std::fs::rename(&old_path, &new_path)?;
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", old_path.display()));
    }
    Ok(())
}

/// Open, back up (when an older schema is detected), initialise, stamp.
/// Databases created by the egui build have `user_version = 0` and the
/// idempotent `IF NOT EXISTS` schema, so they upgrade in place.
pub fn open_ready(path: &Path) -> Result<Connection> {
    let conn = open(path)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(crate::error::AppError::conflict(format!(
            "database version {version} is newer than this app supports ({SCHEMA_VERSION})"
        )));
    }
    if version < SCHEMA_VERSION {
        let populated = std::fs::metadata(path)
            .map(|m| m.len() > 4096)
            .unwrap_or(false);
        if populated {
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
            if let Some(parent) = path.parent() {
                let dir = parent.join("backups");
                let _ = std::fs::create_dir_all(&dir);
                let dest = dir.join(format!("pre-clinic-{version}.{}.bak", now_ms()));
                let _ = std::fs::copy(path, dest);
            }
        }
        init_schema(&conn)?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    // Idempotent column/index ensures run on every open: ALTER-based
    // schema additions must not be stranded on databases already
    // stamped at SCHEMA_VERSION (the v24 drug_products
    // .standard_ref_id incident, where the ALTERs landed after the
    // stamp had already moved to 24).
    ensure_columns(&conn)?;
    Ok(conn)
}

/// Consistent snapshot of the open database via `VACUUM INTO`.
pub fn backup_to(conn: &Connection, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let sql = format!(
        "VACUUM INTO '{}'",
        dest.display().to_string().replace('\'', "''")
    );
    conn.execute_batch(&sql)?;
    Ok(())
}

pub fn integrity_check(conn: &Connection) -> Result<String> {
    let out: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    Ok(out)
}

/// Verify a database file without touching the live one (restore uploads).
pub fn verify_db_file(path: &Path) -> Result<String> {
    let conn = Connection::open(path)?;
    integrity_check(&conn)
}

/// Idempotent ALTER-based schema additions (columns/indexes that
/// cannot live in the `IF NOT EXISTS` migration files). Called from
/// `init_schema` and unconditionally from `open_ready`, so an
/// ALTER-only addition landing after a database was stamped at
/// `SCHEMA_VERSION` still applies on the next startup instead of
/// stranding that database. Table/column names are compile-time
/// constants, never user input. The stock-batch expiry table rebuild
/// stays in `init_schema` only (guarded one-time upgrade).
fn ensure_columns(conn: &Connection) -> Result<()> {
    add_column_if_missing(conn, "diagnosis_catalogue", "standard_ref_id")?;
    add_column_if_missing(conn, "lab_tests", "standard_ref_id")?;
    add_column_if_missing(conn, "drug_dose_rules", "standard_ref_id")?;
    add_column_if_missing(conn, "drug_products", "standard_ref_id")?;
    add_column_if_missing(conn, "drug_ingredients", "standard_ref_id")?;
    add_column_if_missing(conn, "medicines", "standard_product_id")?;
    for column in [
        "medicine_name_snapshot",
        "medicine_code_snapshot",
        "medicine_strength_snapshot",
        "medicine_form_snapshot",
        "medicine_generic_snapshot",
        "dose_unit",
        "frequency_code",
        "route_code",
        "dose_template_id",
        "dose_calculation",
        "dose_warnings",
        "override_reason",
    ] {
        add_column_if_missing(conn, "prescription_items", column)?;
    }
    for column in ["dose_amount", "max_single_dose_mg", "max_daily_dose_mg"] {
        add_real_column_if_missing(conn, "prescription_items", column)?;
    }
    for column in ["interval_hours", "duration_days"] {
        add_optional_int_column_if_missing(conn, "prescription_items", column)?;
    }
    add_int_column_if_missing(conn, "prescription_items", "prn")?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_rx_items_template
             ON prescription_items (dose_template_id);",
    )?;
    add_column_if_missing(conn, "payments", "voided_at")?;
    add_column_if_missing(conn, "payments", "void_reason")?;
    add_column_if_missing(conn, "payments", "voided_by")?;
    add_column_if_missing(conn, "account_payments", "voided_at")?;
    add_column_if_missing(conn, "account_payments", "void_reason")?;
    add_column_if_missing(conn, "account_payments", "voided_by")?;
    add_catalogue_id_column_if_missing(conn)?;
    add_int_column_if_missing(conn, "staff", "monthly_gross_ugx")?;
    rename_column_if_present(conn, "staff", "department", "job_title")?;
    rename_column_if_present(conn, "payroll_items", "department", "job_title")?;
    add_column_if_missing(conn, "lab_tests", "quick_comments")?;
    // Columns on pre-existing tables (0008): ALTER is not idempotent,
    // so add each only when PRAGMA shows it missing.
    add_int_column_if_missing(conn, "medicines", "selling_price")?;
    add_column_if_missing(conn, "medicines", "drug_product_id")?;
    add_column_if_missing(conn, "medicines", "aliases")?;
    add_real_column_if_missing(conn, "medicines", "strength_mg")?;
    add_track_expiry_column_if_missing(conn)?;
    add_receipt_id_column_if_missing(conn)?;
    add_column_if_missing(conn, "patients", "billing_account_id")?;
    add_column_if_missing(conn, "patients", "archived_at")?;
    add_int_column_if_missing(conn, "patients", "dob_estimated")?;
    add_column_if_missing(conn, "invoices", "discount_reason")?;
    add_column_if_missing(conn, "invoices", "billing_account_id")?;
    add_column_if_missing(conn, "invoices", "due_date")?;
    add_column_if_missing(conn, "payments", "account_payment_id")?;
    // Structured note sections (client's note book headings); the legacy
    // subjective/objective text stays populated alongside for old readers.
    // hpi → hpc (history of presenting complaint): rename in place so
    // existing values carry over untouched.
    rename_column_if_present(conn, "clinical_notes", "hpi", "hpc")?;
    for column in ["chief_complaint", "hpc", "ros", "exam_general", "exam_local"] {
        add_column_if_missing(conn, "clinical_notes", column)?;
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_invoices_account
             ON invoices (billing_account_id, created_at);
         CREATE INDEX IF NOT EXISTS idx_invoices_due_date
             ON invoices (due_date);
         CREATE INDEX IF NOT EXISTS idx_payments_account_payment
             ON payments (account_payment_id);",
    )?;
    Ok(())
}

/// Product schema. Migrations are versioned files applied in order;
/// every statement is `IF NOT EXISTS`, so re-running on an existing
/// database is a no-op upgrade.
pub fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(include_str!("migrations/0002_settings_counters.sql"))?;
    conn.execute_batch(include_str!("migrations/0003_patients.sql"))?;
    conn.execute_batch(include_str!("migrations/0004_visits.sql"))?;
    conn.execute_batch(include_str!("migrations/0005_pharmacy.sql"))?;
    conn.execute_batch(include_str!("migrations/0006_billing.sql"))?;
    conn.execute_batch(include_str!("migrations/0007_audit.sql"))?;
    conn.execute_batch(include_str!("migrations/0008_accounts_and_discounts.sql"))?;
    conn.execute_batch(include_str!("migrations/0009_laboratory.sql"))?;
    conn.execute_batch(include_str!("migrations/0010_lab_quick_comments.sql"))?;
    conn.execute_batch(include_str!("migrations/0011_staff.sql"))?;
    conn.execute_batch(include_str!("migrations/0012_payroll.sql"))?;
    conn.execute_batch(include_str!("migrations/0013_users.sql"))?;
    conn.execute_batch(include_str!("migrations/0014_diagnosis_catalogue.sql"))?;
    conn.execute_batch(include_str!("migrations/0015_triage_vitals.sql"))?;
    conn.execute_batch(include_str!("migrations/0016_note_phrases.sql"))?;
    conn.execute_batch(include_str!("migrations/0017_payment_voids.sql"))?;
    conn.execute_batch(include_str!("migrations/0018_patient_archive.sql"))?;
    conn.execute_batch(include_str!("migrations/0019_drug_reference.sql"))?;
    conn.execute_batch(include_str!("migrations/0020_patients_fts.sql"))?;
    conn.execute_batch(include_str!("migrations/0021_pharmacy_expiry.sql"))?;
    conn.execute_batch(include_str!("migrations/0022_stock_receipts.sql"))?;
    conn.execute_batch(include_str!("migrations/0023_reference_facility.sql"))?;
    conn.execute_batch(include_str!("migrations/0024_structured_prescribing.sql"))?;
    ensure_columns(conn)?;
    crate::db::lab_seed::seed_catalogue(conn)?;
    crate::db::lab_seed::backfill_imaging_catalogue(conn)?;
    crate::db::diagnosis_seed::seed_catalogue(conn)?;
    crate::db::lab_seed::backfill_quick_comments(conn)?;
    make_stock_batch_expiry_nullable(conn)?;
    crate::db::drug_seed::seed_drugs(conn)?;
    Ok(())
}

/// `ALTER TABLE … ADD COLUMN … INTEGER NOT NULL DEFAULT 0` unless
/// the column already exists (staff salary on pre-existing databases).
fn add_int_column_if_missing(conn: &Connection, table: &str, column: &str) -> Result<()> {
    let mut stmt = conn.prepare_cached(&format!("PRAGMA table_info({table})"))?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    if !names.iter().any(|n| n == column) {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} INTEGER NOT NULL DEFAULT 0"),
            [],
        )?;
    }
    Ok(())
}

/// `ALTER TABLE … RENAME COLUMN` when the old name exists and the
/// new one does not (staff `department` → free-text `job_title`).
fn rename_column_if_present(conn: &Connection, table: &str, old: &str, new: &str) -> Result<()> {
    let mut stmt = conn.prepare_cached(&format!("PRAGMA table_info({table})"))?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    if names.iter().any(|n| n == old) && !names.iter().any(|n| n == new) {
        conn.execute(
            &format!("ALTER TABLE {table} RENAME COLUMN {old} TO {new}"),
            [],
        )?;
    }
    Ok(())
}

/// Add `diagnoses.catalogue_id` (optional link to the diagnosis
/// catalogue) unless present. Uncoded diagnoses keep
/// `icd10_code = ''` in the legacy NOT NULL column and surface as
/// `None` in the domain/API layer — no table rebuild on live DBs.
fn add_catalogue_id_column_if_missing(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare_cached("PRAGMA table_info(diagnoses)")?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    if !names.iter().any(|n| n == "catalogue_id") {
        conn.execute(
            "ALTER TABLE diagnoses ADD COLUMN catalogue_id TEXT \
             REFERENCES diagnosis_catalogue (id)",
            [],
        )?;
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_diagnoses_catalogue \
         ON diagnoses (catalogue_id);",
    )?;
    Ok(())
}

/// REAL variant (medicines.strength_mg).
fn add_real_column_if_missing(conn: &Connection, table: &str, column: &str) -> Result<()> {
    let mut stmt = conn.prepare_cached(&format!("PRAGMA table_info({table})"))?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    if !names.iter().any(|n| n == column) {
        conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {column} REAL"), [])?;
    }
    Ok(())
}

/// Nullable INTEGER variant (prescription interval/duration: NULL means
/// "not structured", which 0 cannot express).
fn add_optional_int_column_if_missing(
    conn: &Connection,
    table: &str,
    column: &str,
) -> Result<()> {
    let mut stmt = conn.prepare_cached(&format!("PRAGMA table_info({table})"))?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    if !names.iter().any(|n| n == column) {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} INTEGER"),
            [],
        )?;
    }
    Ok(())
}

/// `stock_batches.receipt_id` (bulk-receipt link) unless present,
/// plus its index. Batches received before receipts keep NULL.
fn add_receipt_id_column_if_missing(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare_cached("PRAGMA table_info(stock_batches)")?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    if !names.iter().any(|n| n == "receipt_id") {
        conn.execute(
            "ALTER TABLE stock_batches ADD COLUMN receipt_id TEXT REFERENCES stock_receipts (id)",
            [],
        )?;
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_batches_receipt ON stock_batches (receipt_id);",
    )?;
    Ok(())
}

/// `medicines.track_expiry INTEGER NOT NULL DEFAULT 1` unless present
/// (existing medicines keep tracking expiry, as before).
fn add_track_expiry_column_if_missing(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare_cached("PRAGMA table_info(medicines)")?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    if !names.iter().any(|n| n == "track_expiry") {
        conn.execute(
            "ALTER TABLE medicines ADD COLUMN track_expiry INTEGER NOT NULL DEFAULT 1",
            [],
        )?;
    }
    Ok(())
}

/// Stock may be received with no expiry date (none printed on the
/// pack, or a medicine that does not track expiry), so
/// `stock_batches.expiry_date` becomes nullable. SQLite cannot drop
/// NOT NULL in place: on databases created before 0021 the table is
/// rebuilt once (guarded by the PRAGMA flag, so re-runs are no-ops).
/// The caller has already taken the pre-upgrade backup.
fn make_stock_batch_expiry_nullable(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare_cached("PRAGMA table_info(stock_batches)")?;
    let expiry_notnull: Vec<i64> = stmt
        .query_map([], |row| {
            let name: String = row.get(1)?;
            let notnull: i64 = row.get(3)?;
            Ok((name == "expiry_date").then_some(notnull))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect();
    drop(stmt);
    if expiry_notnull.first().copied().unwrap_or(0) == 0 {
        return Ok(());
    }
    conn.execute_batch(
        "PRAGMA foreign_keys=OFF;
         BEGIN;
         CREATE TABLE stock_batches_new (
             id TEXT PRIMARY KEY,
             medicine_id TEXT NOT NULL REFERENCES medicines (id),
             batch_number TEXT NOT NULL,
             expiry_date TEXT,
             purchase_price INTEGER NOT NULL DEFAULT 0,
             selling_price INTEGER NOT NULL DEFAULT 0,
             quantity_received INTEGER NOT NULL,
             quantity_remaining INTEGER NOT NULL,
             created_at TEXT NOT NULL
         );
         INSERT INTO stock_batches_new
             (id, medicine_id, batch_number, expiry_date, purchase_price,
              selling_price, quantity_received, quantity_remaining, created_at)
         SELECT id, medicine_id, batch_number, expiry_date, purchase_price,
                selling_price, quantity_received, quantity_remaining, created_at
           FROM stock_batches;
         DROP TABLE stock_batches;
         ALTER TABLE stock_batches_new RENAME TO stock_batches;
         CREATE INDEX IF NOT EXISTS idx_batches_fefo
             ON stock_batches (medicine_id, expiry_date)
             WHERE quantity_remaining > 0;
         CREATE INDEX IF NOT EXISTS idx_batches_medicine ON stock_batches (medicine_id);
         CREATE INDEX IF NOT EXISTS idx_batches_expiry ON stock_batches (expiry_date)
             WHERE quantity_remaining > 0;
         COMMIT;
         PRAGMA foreign_keys=ON;",
    )?;
    Ok(())
}

/// Fresh installs start with the diagnosis and laboratory working
/// catalogues disabled: the standard library is complete, and the clinic
/// enables what it offers from the Reference Library. Rows are kept
/// (inactive) so enabling is instant and legacy links stay intact.
/// Existing installations are never touched by this.
pub fn deactivate_catalogues_for_fresh_install(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "UPDATE diagnosis_catalogue SET is_active = 0;
         UPDATE lab_tests SET is_active = 0;
         UPDATE drug_products SET is_active = 0;
         UPDATE drug_dose_rules SET is_active = 0;",
    )?;
    Ok(())
}

/// `ALTER TABLE … ADD COLUMN` unless the column already exists.
fn add_column_if_missing(conn: &Connection, table: &str, column: &str) -> Result<()> {
    let mut stmt = conn.prepare_cached(&format!("PRAGMA table_info({table})"))?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    if !names.iter().any(|n| n == column) {
        conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {column} TEXT"), [])?;
    }
    Ok(())
}
