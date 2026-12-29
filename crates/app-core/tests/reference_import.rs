//! Standard dataset import: atomicity, deprecation instead of deletion,
//! search rebuild, and compatibility checks.

use app_core::references::ReferenceStore;
use app_core::AppError;
use serde_json::json;

fn store() -> ReferenceStore {
    ReferenceStore::in_memory().expect("reference library")
}

fn count(store: &ReferenceStore, sql: &str) -> i64 {
    store
        .with_conn(|conn| Ok(conn.query_row(sql, [], |row| row.get(0))?))
        .unwrap()
}

#[test]
fn curated_datasets_are_imported_once_on_startup() {
    let store = store();
    assert_eq!(store.import_curated_if_missing().expect("curated import"), 3);
    assert!(count(&store, "SELECT COUNT(*) FROM ref_lab_test WHERE loinc_code IS NOT NULL") > 0);
    assert!(count(&store, "SELECT COUNT(*) FROM ref_diagnosis WHERE icd11_code IS NOT NULL") > 0);
    assert!(count(&store, "SELECT COUNT(*) FROM ref_medicine_product") > 0);
    assert!(count(&store, "SELECT COUNT(*) FROM ref_dose_template") > 0);
    assert!(count(&store, "SELECT COUNT(*) FROM ref_unit_conversion") > 0);
    let diagnoses = count(&store, "SELECT COUNT(*) FROM ref_diagnosis");
    // Startup is idempotent: a second call must not change existing rows.
    assert_eq!(store.import_curated_if_missing().expect("curated re-check"), 0);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_diagnosis"), diagnoses);
}

#[test]
fn dataset_import_is_searchable_and_reimport_deprecates_without_deleting() {
    let store = store();
    let v1 = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "test_clinical",
        "source": "unit test",
        "version": "1",
        "license": "test",
        "diagnoses": [
            {
                "id": "dx-1",
                "icd11Code": "1A00",
                "title": "Cholera",
                "definition": "Acute diarrhoeal infection",
                "synonyms": [{ "term": "cholera" }]
            },
            {
                "id": "dx-2",
                "icd11Code": "1A01",
                "title": "Typhoid fever"
            }
        ],
        "labTests": [
            {
                "id": "lab-cbc",
                "displayName": "Complete Blood Count",
                "isPanel": true,
                "components": ["lab-hb"]
            },
            {
                "id": "lab-hb",
                "displayName": "Haemoglobin",
                "defaultUnit": "g/dL",
                "intervals": [{ "low": 12.0, "high": 16.0, "unit": "g/dL" }]
            }
        ],
        "units": [{ "code": "g/dL", "display": "g/dL" }],
        "terms": [{ "kind": "specimen", "code": "Blood", "display": "Blood" }]
    });
    let outcome = store
        .import_dataset_json(v1.to_string().as_bytes())
        .expect("first import");
    assert_eq!(outcome.dataset, "test_clinical");
    assert_eq!(outcome.version, "1");
    assert_eq!(outcome.record_count, 6);
    assert!(!outcome.checksum.is_empty());

    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_diagnosis"), 2);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_lab_panel_item"), 1);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_lab_interval"), 1);
    assert!(
        count(
            &store,
            "SELECT COUNT(*) FROM ref_search WHERE ref_search MATCH 'cholera'"
        ) > 0
    );

    // Re-import the same dataset with dx-2 removed: it is deprecated,
    // not deleted, and dx-1 is updated in place.
    let v2 = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "test_clinical",
        "version": "2",
        "diagnoses": [
            {
                "id": "dx-1",
                "icd11Code": "1A00",
                "title": "Cholera (updated)"
            }
        ]
    });
    let outcome = store
        .import_dataset_json(v2.to_string().as_bytes())
        .expect("second import");
    assert_eq!(outcome.deprecated, 1, "dx-2 deprecated");
    store
        .with_conn(|conn| {
            let title: String =
                conn.query_row("SELECT title FROM ref_diagnosis WHERE id = 'dx-1'", [], |r| {
                    r.get(0)
                })?;
            assert_eq!(title, "Cholera (updated)");
            let deprecated: i64 = conn.query_row(
                "SELECT deprecated FROM ref_diagnosis WHERE id = 'dx-2'",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(deprecated, 1);
            // Deprecated rows leave the search index.
            let hits: i64 = conn.query_row(
                "SELECT COUNT(*) FROM ref_search WHERE ref_search MATCH 'typhoid'",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(hits, 0);
            Ok(())
        })
        .unwrap();
    // Lab tests from the same dataset are untouched: the second
    // manifest did not include the category.
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_lab_test"), 2);
}

#[test]
fn failed_import_rolls_back_everything_and_is_recorded() {
    let store = store();
    let duplicate_ids = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "broken",
        "version": "1",
        "diagnoses": [
            { "id": "dx-1", "title": "First" },
            { "id": "dx-1", "title": "Duplicate" }
        ]
    });
    let err = store
        .import_dataset_json(duplicate_ids.to_string().as_bytes())
        .expect_err("duplicate ids must fail");
    assert!(matches!(err, AppError::Validation(_)), "{err:?}");
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_diagnosis"), 0);
    let history = store.import_history(10).unwrap();
    assert!(history
        .iter()
        .any(|h| h.status == "FAILED" && h.dataset == "broken"));

    let err = store
        .import_dataset_json(b"not a dataset")
        .expect_err("malformed JSON must fail");
    assert!(matches!(err, AppError::Validation(_)), "{err:?}");
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_diagnosis"), 0);
}

#[test]
fn dangling_reference_rolls_back_the_whole_dataset() {
    let store = store();
    let dangling = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "medicines",
        "version": "1",
        "medicineProducts": [{
            "id": "prod-1",
            "displayName": "Test product",
            "ingredients": [{ "ingredientId": "missing-ingredient", "amount": 5.0 }]
        }]
    });
    let err = store
        .import_dataset_json(dangling.to_string().as_bytes())
        .expect_err("dangling ingredient must fail at commit");
    assert!(matches!(err, AppError::Db(_)), "{err:?}");
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_medicine_product"), 0);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_product_ingredient"), 0);

    // With the ingredient present the same product imports cleanly.
    let valid = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "medicines",
        "version": "2",
        "ingredients": [{ "id": "ing-1", "inn": "paracetamol" }],
        "medicineProducts": [{
            "id": "prod-1",
            "displayName": "Test product",
            "ingredients": [{ "ingredientId": "ing-1", "amount": 5.0 }]
        }],
        "doseTemplates": [{
            "id": "dose-1",
            "indication": "Pain",
            "ingredientId": "ing-1",
            "mgPerKg": 15.0,
            "maxSingleDose": 1000.0
        }]
    });
    let outcome = store
        .import_dataset_json(valid.to_string().as_bytes())
        .expect("valid import");
    assert_eq!(outcome.record_count, 3);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_dose_template"), 1);
}

#[test]
fn unsupported_format_version_is_rejected_without_writes() {
    let store = store();
    let future = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 99,
        "dataset": "future",
        "version": "1",
        "diagnoses": [{ "id": "dx-1", "title": "Future" }]
    });
    let err = store
        .import_dataset_json(future.to_string().as_bytes())
        .expect_err("future format must fail");
    assert!(matches!(err, AppError::Validation(_)), "{err:?}");
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ref_diagnosis"), 0);

    let wrong_format = json!({
        "format": "something-else",
        "formatVersion": 1,
        "dataset": "future",
        "version": "1"
    });
    assert!(store
        .import_dataset_json(wrong_format.to_string().as_bytes())
        .is_err());
}
