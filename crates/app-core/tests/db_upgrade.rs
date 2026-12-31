//! Regression: ALTER-added columns must reach databases already
//! stamped at SCHEMA_VERSION. The v24 incident: `standard_ref_id`
//! ALTERs for drug_products/drug_ingredients landed after databases
//! were stamped at version 24, `init_schema` never re-ran for them,
//! and startup failed in `sync_local_links` with
//! "no such column: standard_ref_id".

use app_core::db::{open_ready, SCHEMA_VERSION};
use rusqlite::Connection;
use std::path::PathBuf;

const TABLES: [&str; 5] = [
    "diagnosis_catalogue",
    "lab_tests",
    "drug_dose_rules",
    "drug_products",
    "drug_ingredients",
];

fn temp_db(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("droryx-db-upgrade-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir.join("app.sqlite")
}

fn has_column(conn: &Connection, table: &str, column: &str) -> bool {
    let mut stmt = conn.prepare_cached(&format!("PRAGMA table_info({table})")).expect("pragma");
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .expect("columns")
        .collect::<Result<_, _>>()
        .expect("column names");
    names.iter().any(|n| n == column)
}

fn has_standard_ref_id(conn: &Connection, table: &str) -> bool {
    has_column(conn, table, "standard_ref_id")
}

fn drop_standard_ref_columns(conn: &Connection) {
    for table in TABLES {
        conn.execute(&format!("ALTER TABLE {table} DROP COLUMN standard_ref_id"), [])
            .expect("drop column");
        assert!(!has_standard_ref_id(conn, table), "{table} column dropped");
    }
}

fn assert_columns_present(conn: &Connection) {
    for table in TABLES {
        assert!(has_standard_ref_id(conn, table), "{table}.standard_ref_id restored");
    }
}

#[test]
fn stranded_v24_database_is_repaired_on_open() {
    let path = temp_db("v24");
    {
        let conn = open_ready(&path).expect("fresh open");
        drop_standard_ref_columns(&conn);
        conn.pragma_update(None, "user_version", 24).expect("stamp v24");
    }
    let conn = open_ready(&path).expect("stranded v24 database opens");
    assert_columns_present(&conn);
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).expect("version");
    assert_eq!(version, SCHEMA_VERSION);
    drop(conn);
    let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn note_hpi_column_renames_to_hpc_preserving_values() {
    let path = temp_db("hpc");
    {
        let conn = open_ready(&path).expect("fresh open");
        assert!(has_column(&conn, "clinical_notes", "hpc"), "fresh DB has hpc");
        // Simulate a pre-rename database stamped at the previous version.
        conn.execute("ALTER TABLE clinical_notes RENAME COLUMN hpc TO hpi", [])
            .expect("rename back to hpi");
        conn.execute("PRAGMA foreign_keys = OFF", [])
            .expect("allow note without encounter row");
        conn.execute(
            "INSERT INTO clinical_notes (id, encounter_id, created_at, updated_at, hpi)
             VALUES ('n1', 'e1', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', 'fever since Monday')",
            [],
        )
        .expect("insert legacy note");
        conn.pragma_update(None, "user_version", SCHEMA_VERSION - 1)
            .expect("stamp previous version");
    }
    let conn = open_ready(&path).expect("pre-rename database opens");
    assert!(has_column(&conn, "clinical_notes", "hpc"), "hpc restored by rename");
    assert!(!has_column(&conn, "clinical_notes", "hpi"), "hpi column gone");
    let value: String = conn
        .query_row("SELECT hpc FROM clinical_notes WHERE id = 'n1'", [], |r| r.get(0))
        .expect("legacy value readable");
    assert_eq!(value, "fever since Monday");
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).expect("version");
    assert_eq!(version, SCHEMA_VERSION);
    drop(conn);
    let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn current_version_database_with_missing_column_is_repaired_on_open() {
    let path = temp_db("current");
    {
        let conn = open_ready(&path).expect("fresh open");
        drop_standard_ref_columns(&conn);
        // user_version stays at SCHEMA_VERSION: only the unconditional
        // ensure_columns pass in open_ready can repair this database.
    }
    let conn = open_ready(&path).expect("current-version database opens");
    assert_columns_present(&conn);
    drop(conn);
    let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
}
