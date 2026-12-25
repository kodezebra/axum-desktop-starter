//! Facility reference configuration: overrides are per facility, survive
//! standard dataset updates, are restorable, and are audited. Custom
//! entries never enter the standard library.

use app_core::domain::diagnosis_catalog::DiagnosisCatalogueInput;
use app_core::domain::reference::FacilityReferenceInput;
use app_core::{AppPaths, Services};
use serde_json::json;

fn temp_dir(label: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("droryx-{label}-{}-{stamp}", std::process::id()))
}

fn override_input() -> FacilityReferenceInput {
    FacilityReferenceInput {
        enabled: false,
        display_name_override: Some("HTN (local name)".into()),
        description_override: Some("Local description".into()),
        settings: Some(json!({ "highlight": true })),
    }
}

#[test]
fn facility_override_survives_dataset_updates_and_restores_with_history() {
    let services = Services::in_memory();
    let entry = services
        .references
        .set_facility_entry("diagnosis", "icd10:I10", override_input(), "user-1")
        .expect("set override");
    assert!(!entry.enabled);
    assert_eq!(
        entry.display_name_override.as_deref(),
        Some("HTN (local name)")
    );
    assert_eq!(entry.settings, json!({ "highlight": true }));

    // A standard dataset update imports new entries: the facility
    // decision is untouched because it lives in the operational DB.
    let update = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "test_update",
        "version": "1",
        "diagnoses": [{ "id": "dx-new", "icd11Code": "1A00", "title": "Cholera" }]
    });
    services
        .references
        .import_dataset_json(update.to_string().as_bytes())
        .expect("dataset update");

    let entries = services
        .references
        .list_facility_entries(Some("diagnosis"))
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].standard_ref_id, "icd10:I10");
    assert!(!entries[0].enabled);

    let history = services
        .references
        .reference_history(Some("diagnosis"), Some("icd10:I10"))
        .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].action, "REFERENCE_UPDATE");
    assert_eq!(history[0].actor_device_id, "user-1");

    // Restore removes the override and keeps both changes in history.
    assert!(services
        .references
        .restore_facility_entry("diagnosis", "icd10:I10", "user-1")
        .unwrap());
    assert!(services
        .references
        .list_facility_entries(Some("diagnosis"))
        .unwrap()
        .is_empty());
    let history = services
        .references
        .reference_history(Some("diagnosis"), Some("icd10:I10"))
        .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].action, "REFERENCE_RESTORE");

    // Restoring again is a no-op (and not audited).
    assert!(!services
        .references
        .restore_facility_entry("diagnosis", "icd10:I10", "user-1")
        .unwrap());
    assert_eq!(
        services
            .references
            .reference_history(Some("diagnosis"), Some("icd10:I10"))
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn facility_overrides_are_isolated_between_facilities() {
    let dir_a = temp_dir("facility-a");
    let dir_b = temp_dir("facility-b");
    let services_a = Services::new(&AppPaths::with_data_dir(dir_a.clone()).unwrap()).unwrap();
    let services_b = Services::new(&AppPaths::with_data_dir(dir_b.clone()).unwrap()).unwrap();

    services_a
        .references
        .set_facility_entry("diagnosis", "icd10:I10", override_input(), "user-a")
        .unwrap();
    assert_eq!(
        services_a
            .references
            .list_facility_entries(None)
            .unwrap()
            .len(),
        1
    );
    assert!(services_b
        .references
        .list_facility_entries(None)
        .unwrap()
        .is_empty());

    drop(services_a);
    drop(services_b);
    std::fs::remove_dir_all(&dir_a).ok();
    std::fs::remove_dir_all(&dir_b).ok();
}

#[test]
fn custom_entries_never_enter_the_standard_library() {
    let services = Services::in_memory();
    let standard_before: i64 = services
        .references
        .with_conn(|conn| Ok(conn.query_row("SELECT COUNT(*) FROM ref_diagnosis", [], |r| r.get(0))?))
        .unwrap();

    let custom = services
        .clinic
        .clinical
        .create_diagnosis_catalogue(
            DiagnosisCatalogueInput {
                icd10_code: Some("Z99.9".into()),
                description: "Zorblax local diagnosis".into(),
                category: "Symptoms & ill-defined".into(),
                subcategory: None,
                keywords: Some("zorblax".into()),
                tier: None,
            },
            "user-1",
        )
        .expect("custom diagnosis");
    assert!(!custom.is_seeded);

    let standard_after: i64 = services
        .references
        .with_conn(|conn| Ok(conn.query_row("SELECT COUNT(*) FROM ref_diagnosis", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(standard_before, standard_after);
    let fts_hits: i64 = services
        .references
        .with_conn(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM ref_search WHERE ref_search MATCH 'zorblax'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(fts_hits, 0, "custom entries stay out of the standard index");

    // The custom row still lives in the operational catalogue.
    let db = services.db();
    let conn = db.lock().unwrap();
    let local: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM diagnosis_catalogue WHERE description = 'Zorblax local diagnosis'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(local, 1);
}

#[test]
fn unknown_standard_ids_and_kinds_are_rejected() {
    let services = Services::in_memory();
    let err = services
        .references
        .set_facility_entry("diagnosis", "does-not-exist", override_input(), "user-1")
        .expect_err("unknown standard id");
    assert!(matches!(err, app_core::AppError::NotFound(_)), "{err:?}");

    let err = services
        .references
        .set_facility_entry("not-a-kind", "x", override_input(), "user-1")
        .expect_err("unknown kind");
    assert!(matches!(err, app_core::AppError::Validation(_)), "{err:?}");
}
