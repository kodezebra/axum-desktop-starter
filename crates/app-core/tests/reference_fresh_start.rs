//! Fresh-install behaviour: the standard library is complete, but the
//! diagnosis and laboratory working catalogues stay disabled until the
//! clinic enables entries in the Reference Library. Existing installs
//! keep their data.

use app_core::domain::reference::FacilityReferenceInput;
use app_core::{AppPaths, Services};

fn enable(enabled: bool) -> FacilityReferenceInput {
    FacilityReferenceInput {
        enabled,
        display_name_override: None,
        description_override: None,
        settings: None,
    }
}

fn count(services: &Services, sql: &str) -> i64 {
    let db = services.db();
    let conn = db.lock().unwrap();
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn fresh_install_has_the_standard_library_but_no_enabled_catalogue() {
    let services = Services::in_memory_fresh();
    assert_eq!(
        count(
            &services,
            "SELECT COUNT(*) FROM diagnosis_catalogue WHERE is_active = 1"
        ),
        0
    );
    assert_eq!(
        count(&services, "SELECT COUNT(*) FROM lab_tests WHERE is_active = 1"),
        0
    );

    // The standard library itself is complete and searchable...
    let hits = services
        .references
        .search("", Some("diagnosis"), 50)
        .unwrap();
    assert!(!hits.is_empty());
    // ...but every gated entry starts disabled.
    assert!(hits.iter().all(|hit| !hit.enabled));

    // Working screens start empty.
    assert!(services
        .clinic
        .clinical
        .search_diagnosis_catalogue("hypertension", None, 20)
        .unwrap()
        .is_empty());
    assert!(services
        .clinic
        .laboratory
        .list_tests(true, None, Some("Haemoglobin"), Some(10), false)
        .unwrap()
        .is_empty());

    // Shared vocabulary (units) is not gated.
    let units = services.references.search("", Some("unit"), 10).unwrap();
    assert!(!units.is_empty());
    assert!(units.iter().all(|hit| hit.enabled));
}

#[test]
fn enabling_populates_the_catalogue_and_disabling_removes_it() {
    let services = Services::in_memory_fresh();
    services
        .references
        .set_facility_entry("diagnosis", "icd10:I10", enable(true), "user-1")
        .unwrap();
    let hits = services
        .clinic
        .clinical
        .search_diagnosis_catalogue("Essential hypertension", None, 20)
        .unwrap();
    assert!(hits.iter().any(|e| e.icd10_code.as_deref() == Some("I10")));
    let hit = services
        .references
        .search("hypertension", Some("diagnosis"), 20)
        .unwrap()
        .into_iter()
        .find(|h| h.id == "icd10:I10")
        .unwrap();
    assert!(hit.enabled);

    services
        .references
        .set_facility_entry("diagnosis", "icd10:I10", enable(false), "user-1")
        .unwrap();
    assert!(!services
        .clinic
        .clinical
        .search_diagnosis_catalogue("Essential hypertension", None, 20)
        .unwrap()
        .iter()
        .any(|e| e.icd10_code.as_deref() == Some("I10")));
    // The row is kept, just inactive.
    assert_eq!(
        count(
            &services,
            "SELECT COUNT(*) FROM diagnosis_catalogue WHERE upper(icd10_code) = 'I10'"
        ),
        1
    );

    // Same for a laboratory test.
    services
        .references
        .set_facility_entry("lab_test", "lab:LAB-HB", enable(true), "user-1")
        .unwrap();
    assert!(services
        .clinic
        .laboratory
        .list_tests(true, None, Some("Haemoglobin"), Some(10), false)
        .unwrap()
        .iter()
        .any(|t| t.local_code == "LAB-HB"));
    services
        .references
        .set_facility_entry("lab_test", "lab:LAB-HB", enable(false), "user-1")
        .unwrap();
    assert!(services
        .clinic
        .laboratory
        .list_tests(true, None, Some("Haemoglobin"), Some(10), false)
        .unwrap()
        .is_empty());
}

#[test]
fn existing_installation_keeps_its_catalogue() {
    // `in_memory` is the shape of an upgraded installation: seeded rows
    // stay active, so nothing disappears after the update.
    let services = Services::in_memory();
    assert!(
        count(
            &services,
            "SELECT COUNT(*) FROM diagnosis_catalogue WHERE is_active = 1"
        ) > 0
    );
    assert!(count(&services, "SELECT COUNT(*) FROM lab_tests WHERE is_active = 1") > 0);
    let hit = services
        .references
        .search("hypertension", Some("diagnosis"), 20)
        .unwrap()
        .into_iter()
        .find(|h| h.id == "icd10:I10")
        .unwrap();
    assert!(hit.enabled);
}

#[test]
fn only_a_brand_new_database_starts_disabled() {
    let dir = std::env::temp_dir().join(format!(
        "droryx-fresh-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let paths = AppPaths::with_data_dir(dir.clone()).unwrap();

    let services = Services::new(&paths).unwrap();
    assert_eq!(
        count(&services, "SELECT COUNT(*) FROM lab_tests WHERE is_active = 1"),
        0,
        "fresh file database starts disabled"
    );
    services
        .references
        .set_facility_entry("lab_test", "lab:LAB-HB", enable(true), "user-1")
        .unwrap();
    drop(services);

    // Reopening is no longer a fresh install: the enabled test stays.
    let services = Services::new(&paths).unwrap();
    assert_eq!(
        count(&services, "SELECT COUNT(*) FROM lab_tests WHERE is_active = 1"),
        1
    );
    drop(services);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn fresh_install_has_no_active_medicine_reference() {
    let services = Services::in_memory_fresh();
    assert_eq!(
        count(&services, "SELECT COUNT(*) FROM drug_products WHERE is_active = 1"),
        0
    );
    assert_eq!(
        count(
            &services,
            "SELECT COUNT(*) FROM drug_dose_rules WHERE is_active = 1"
        ),
        0
    );
    // Ingredient vocabulary is kept: it is terminology, not a catalogue.
    assert!(count(&services, "SELECT COUNT(*) FROM drug_ingredients") > 0);
    let hits = services
        .references
        .search("Paracetamol 500mg", Some("medicine"), 20)
        .unwrap();
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|hit| !hit.enabled));
}

#[test]
fn enabling_a_standard_medicine_populates_the_drug_reference() {
    let services = Services::in_memory_fresh();
    let hit = services
        .references
        .search("Paracetamol 500mg", Some("medicine"), 20)
        .unwrap()
        .into_iter()
        .find(|hit| hit.title == "Paracetamol 500mg")
        .expect("standard paracetamol product");

    services
        .references
        .set_facility_entry("medicine", &hit.id, enable(true), "user-1")
        .unwrap();
    assert_eq!(
        count(&services, "SELECT COUNT(*) FROM drug_products WHERE is_active = 1"),
        1
    );
    // Paracetamol dosing rules become usable with the product.
    assert!(
        count(
            &services,
            "SELECT COUNT(*) FROM drug_dose_rules
             WHERE is_active = 1 AND standard_ref_id IS NOT NULL"
        ) > 0
    );
    let again = services
        .references
        .search("Paracetamol 500mg", Some("medicine"), 20)
        .unwrap()
        .into_iter()
        .find(|h| h.id == hit.id)
        .unwrap();
    assert!(again.enabled);

    services
        .references
        .set_facility_entry("medicine", &hit.id, enable(false), "user-1")
        .unwrap();
    assert_eq!(
        count(&services, "SELECT COUNT(*) FROM drug_products WHERE is_active = 1"),
        0
    );
}
