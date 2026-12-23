//! Diagnosis integration: standard diagnoses drive the existing
//! consultation picker through the local working copy, and facility
//! decisions (enable/disable/rename/restore) flow into it without
//! touching the standard library.

use app_core::domain::diagnosis_catalog::DiagnosisCatalogueInput;
use app_core::domain::reference::FacilityReferenceInput;
use app_core::Services;
use serde_json::json;

fn input(enabled: bool, name: Option<&str>) -> FacilityReferenceInput {
    FacilityReferenceInput {
        enabled,
        display_name_override: name.map(str::to_string),
        description_override: None,
        settings: None,
    }
}

fn catalogue_count(services: &Services, sql: &str) -> i64 {
    let db = services.db();
    let conn = db.lock().unwrap();
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn seeded_catalogue_rows_are_linked_to_standard_ids() {
    let services = Services::in_memory();
    let linked = catalogue_count(
        &services,
        "SELECT COUNT(*) FROM diagnosis_catalogue \
         WHERE is_seeded = 1 AND standard_ref_id IS NOT NULL",
    );
    assert!(linked > 100, "linked rows: {linked}");
    // The link is stable and points at a real standard entry.
    let standard: String = {
        let db = services.db();
        let conn = db.lock().unwrap();
        conn.query_row(
            "SELECT standard_ref_id FROM diagnosis_catalogue WHERE upper(icd10_code) = 'I10'",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert_eq!(standard, "icd10:I10");
}

#[test]
fn disabling_a_standard_diagnosis_hides_it_from_the_picker_and_restore_brings_it_back() {
    let services = Services::in_memory();
    let find = |query: &str| {
        services
            .clinic
            .clinical
            .search_diagnosis_catalogue(query, None, 50)
            .unwrap()
    };
    let has_i10 = |hits: &[app_core::domain::diagnosis_catalog::DiagnosisCatalogueEntry]| {
        hits.iter()
            .any(|e| e.icd10_code.as_deref() == Some("I10"))
    };
    assert!(has_i10(&find("Essential hypertension")));

    services
        .references
        .set_facility_entry("diagnosis", "icd10:I10", input(false, None), "user-1")
        .unwrap();
    assert!(!has_i10(&find("Essential hypertension")));

    // Re-enable with a facility display name: the picker shows it.
    services
        .references
        .set_facility_entry(
            "diagnosis",
            "icd10:I10",
            input(true, Some("Local HTN name")),
            "user-1",
        )
        .unwrap();
    let hits = find("Local HTN name");
    assert!(hits.iter().any(|e| e.description == "Local HTN name"));

    // Restore: standard title and availability come back.
    services
        .references
        .restore_facility_entry("diagnosis", "icd10:I10", "user-1")
        .unwrap();
    assert!(has_i10(&find("Essential hypertension")));
}

#[test]
fn enabling_an_unmirrored_standard_diagnosis_adds_it_to_the_picker() {
    let services = Services::in_memory();
    let dataset = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "test_diagnoses",
        "version": "1",
        "diagnoses": [{
            "id": "dx-new",
            "icd10Code": "Z01.0",
            "title": "Zorblax syndrome",
            "chapter": "Diseases of the circulatory system"
        }]
    });
    services
        .references
        .import_dataset_json(dataset.to_string().as_bytes())
        .unwrap();

    let find = |query: &str| {
        services
            .clinic
            .clinical
            .search_diagnosis_catalogue(query, None, 50)
            .unwrap()
    };
    assert!(find("Zorblax syndrome").is_empty(), "not enabled yet");

    services
        .references
        .set_facility_entry("diagnosis", "dx-new", input(true, None), "user-1")
        .unwrap();
    let hits = find("Zorblax syndrome");
    let hit = hits
        .iter()
        .find(|e| e.icd10_code.as_deref() == Some("Z01.0"))
        .expect("enabled standard diagnosis");
    assert_eq!(hit.category, "Cardiovascular");

    services
        .references
        .set_facility_entry("diagnosis", "dx-new", input(false, None), "user-1")
        .unwrap();
    assert!(!find("Zorblax syndrome")
        .iter()
        .any(|e| e.icd10_code.as_deref() == Some("Z01.0")));
}

#[test]
fn enabling_a_standard_whose_code_is_taken_locally_is_refused() {
    let services = Services::in_memory();
    services
        .clinic
        .clinical
        .create_diagnosis_catalogue(
            DiagnosisCatalogueInput {
                icd10_code: Some("Z99.7".into()),
                description: "Local only diagnosis".into(),
                category: "Symptoms & ill-defined".into(),
                subcategory: None,
                keywords: None,
                tier: None,
            },
            "user-1",
        )
        .unwrap();
    let dataset = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "test_collision",
        "version": "1",
        "diagnoses": [{ "id": "dx-collision", "icd10Code": "Z99.7", "title": "Standard diagnosis" }]
    });
    services
        .references
        .import_dataset_json(dataset.to_string().as_bytes())
        .unwrap();
    let err = services
        .references
        .set_facility_entry("diagnosis", "dx-collision", input(true, None), "user-1")
        .expect_err("code collision");
    assert!(matches!(err, app_core::AppError::Conflict(_)), "{err:?}");
    // The transaction rolled back: no override was stored.
    assert!(services
        .references
        .list_facility_entries(Some("diagnosis"))
        .unwrap()
        .is_empty());
}
