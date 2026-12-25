//! Reference library foundation: two independent databases, built-in
//! standard seed, FTS search, idempotent reopen, and the one-time
//! operational database rename.

use app_core::references::ReferenceStore;
use app_core::{AppPaths, Services};

fn temp_dir(label: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "droryx-{label}-{}-{stamp}",
        std::process::id()
    ))
}

#[test]
fn legacy_database_file_is_renamed_once_with_backup() {
    let dir = temp_dir("rename");
    let paths = AppPaths::with_data_dir(dir.clone()).unwrap();
    {
        let conn = app_core::db::open(&dir.join("droryx.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE marker (id TEXT NOT NULL);
             INSERT INTO marker VALUES ('kept');",
        )
        .unwrap();
    }
    app_core::db::migrate_db_filename(&paths).unwrap();
    assert!(paths.db_path().exists(), "app.sqlite created");
    assert!(!dir.join("droryx.db").exists(), "legacy file renamed");
    let backups = dir.join("backups");
    assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);

    {
        let conn = app_core::db::open(&paths.db_path()).unwrap();
        let value: String = conn
            .query_row("SELECT id FROM marker", [], |row| row.get(0))
            .unwrap();
        assert_eq!(value, "kept");
    }

    // Second run is a no-op: no extra backup, nothing renamed.
    app_core::db::migrate_db_filename(&paths).unwrap();
    assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn builtin_reference_library_is_seeded_searchable_and_idempotent() {
    let services = Services::in_memory();
    let datasets = services.references.datasets().unwrap();
    let builtin = datasets
        .iter()
        .find(|d| d.dataset == "builtin")
        .expect("builtin dataset registered");
    assert!(builtin.record_count > 100, "record count {}", builtin.record_count);

    services
        .references
        .with_conn(|conn| {
            let diagnoses: i64 =
                conn.query_row("SELECT COUNT(*) FROM ref_diagnosis", [], |r| r.get(0))?;
            assert!(diagnoses > 100, "diagnoses {diagnoses}");
            let labs: i64 =
                conn.query_row("SELECT COUNT(*) FROM ref_lab_test", [], |r| r.get(0))?;
            assert!(labs >= 50, "labs {labs}");
            let ingredients: i64 =
                conn.query_row("SELECT COUNT(*) FROM ref_ingredient", [], |r| r.get(0))?;
            assert!(ingredients >= 30, "ingredients {ingredients}");

            let name_hits: i64 = conn.query_row(
                "SELECT COUNT(*) FROM ref_search WHERE ref_search MATCH 'malaria'",
                [],
                |r| r.get(0),
            )?;
            assert!(name_hits > 0, "no name hits");
            let code_hits: i64 = conn.query_row(
                "SELECT COUNT(*) FROM ref_search WHERE ref_search MATCH 'I10'",
                [],
                |r| r.get(0),
            )?;
            assert!(code_hits > 0, "no code hits");
            Ok(())
        })
        .unwrap();

    // Re-running the built-in import on a populated library is a no-op.
    let db = services.db();
    let conn = db.lock().unwrap();
    assert!(!services.references.import_builtin_if_empty(&conn).unwrap());
    drop(conn);
    assert_eq!(services.references.datasets().unwrap().len(), datasets.len());
}

#[test]
fn reference_library_reopens_without_reseeding() {
    let dir = temp_dir("reopen");
    let paths = AppPaths::with_data_dir(dir.clone()).unwrap();
    let count = |services: &Services| -> i64 {
        services
            .references
            .with_conn(|conn| {
                Ok(conn.query_row("SELECT COUNT(*) FROM ref_search", [], |r| r.get(0))?)
            })
            .unwrap()
    };
    let services = Services::new(&paths).unwrap();
    let before = count(&services);
    assert!(before > 0);
    drop(services);

    let services = Services::new(&paths).unwrap();
    assert_eq!(count(&services), before, "reopen must not duplicate rows");
    drop(services);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn facility_data_survives_reference_library_rebuild() {
    let dir = temp_dir("rebuild");
    let paths = AppPaths::with_data_dir(dir.clone()).unwrap();
    let services = Services::new(&paths).unwrap();
    {
        let db = services.db();
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value, updated_at)
             VALUES ('facility_marker', 'kept', 'test')",
            [],
        )
        .unwrap();
    }
    drop(services);

    // Simulate a lost/rebuilt reference library: delete it and reopen.
    std::fs::remove_file(paths.reference_db_path()).unwrap();
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(format!(
            "{}{suffix}",
            paths.reference_db_path().display()
        ));
    }
    let services = Services::new(&paths).unwrap();
    {
        let db = services.db();
        let conn = db.lock().unwrap();
        let value: String = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'facility_marker'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(value, "kept", "facility data is never in the reference DB");
    }
    assert!(services
        .references
        .datasets()
        .unwrap()
        .iter()
        .any(|d| d.dataset == "builtin"));
    drop(services);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn reference_library_refuses_a_newer_schema() {
    let dir = temp_dir("version");
    let paths = AppPaths::with_data_dir(dir.clone()).unwrap();
    {
        let conn = app_core::db::open(&paths.reference_db_path()).unwrap();
        conn.pragma_update(None, "user_version", 999_i64).unwrap();
    }
    let err = ReferenceStore::open(&paths.reference_db_path())
        .map(|_| ())
        .expect_err("newer schema must be refused");
    assert!(matches!(err, app_core::AppError::Conflict(_)), "{err:?}");
    std::fs::remove_dir_all(&dir).ok();
}
