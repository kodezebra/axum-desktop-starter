//! Laboratory integration: standard lab tests drive the existing local
//! catalogue used by orders and results, and facility decisions
//! (enable/disable/rename/restore) flow into it.

use app_core::domain::laboratory::{LabTest, LabTestInput};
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

fn find_test(services: &Services, query: &str) -> LabTest {
    services
        .clinic
        .laboratory
        .list_tests(false, None, Some(query), Some(20), false)
        .unwrap()
        .into_iter()
        .find(|t| t.local_code == "LAB-HB")
        .expect("LAB-HB")
}

#[test]
fn seeded_lab_tests_are_linked_to_standard_ids() {
    let services = Services::in_memory();
    let test = find_test(&services, "Haemoglobin");
    let db = services.db();
    let conn = db.lock().unwrap();
    let standard: Option<String> = conn
        .query_row(
            "SELECT standard_ref_id FROM lab_tests WHERE id = ?1",
            [test.id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(standard.as_deref(), Some("lab:LAB-HB"));
}

#[test]
fn disabling_a_standard_lab_test_hides_it_and_restore_brings_it_back() {
    let services = Services::in_memory();
    assert!(find_test(&services, "Haemoglobin").is_active);

    services
        .references
        .set_facility_entry("lab_test", "lab:LAB-HB", input(false, None), "user-1")
        .unwrap();
    assert!(!find_test(&services, "Haemoglobin").is_active);

    services
        .references
        .set_facility_entry(
            "lab_test",
            "lab:LAB-HB",
            input(true, Some("Hb (local name)")),
            "user-1",
        )
        .unwrap();
    let test = find_test(&services, "Hb (local name)");
    assert_eq!(test.display_name, "Hb (local name)");
    assert!(test.is_active);

    services
        .references
        .restore_facility_entry("lab_test", "lab:LAB-HB", "user-1")
        .unwrap();
    let test = find_test(&services, "Haemoglobin");
    assert_eq!(test.display_name, "Haemoglobin");
    assert!(test.is_active);
}

#[test]
fn enabling_an_unmirrored_standard_lab_test_adds_it_to_the_catalogue() {
    let services = Services::in_memory();
    let dataset = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "test_labs",
        "version": "1",
        "labTests": [{
            "id": "loinc:99999-9",
            "loincCode": "99999-9",
            "displayName": "Zorblax assay",
            "category": "Clinical Chemistry",
            "specimenType": "Serum",
            "valueType": "NUMERIC",
            "defaultUnit": "mmol/L",
            "intervals": [{ "low": 1.0, "high": 5.0, "unit": "mmol/L" }]
        }]
    });
    services
        .references
        .import_dataset_json(dataset.to_string().as_bytes())
        .unwrap();
    let find = |query: &str| {
        services
            .clinic
            .laboratory
            .list_tests(false, None, Some(query), Some(20), false)
            .unwrap()
    };
    assert!(find("Zorblax assay").is_empty(), "not enabled yet");

    services
        .references
        .set_facility_entry("lab_test", "loinc:99999-9", input(true, None), "user-1")
        .unwrap();
    let test = find("Zorblax assay")
        .into_iter()
        .find(|t| t.local_code == "LOINC-99999-9")
        .expect("enabled standard lab test");
    assert_eq!(test.loinc_code.as_deref(), Some("99999-9"));
    assert_eq!(test.unit.as_deref(), Some("mmol/L"));
    assert_eq!(test.ref_low, Some(1.0));
    assert_eq!(test.ref_high, Some(5.0));
}

#[test]
fn enabling_a_standard_loinc_panel_materializes_its_components() {
    let services = Services::in_memory();
    let dataset = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "test_panels",
        "version": "1",
        "labTests": [
            {
                "id": "loinc:11111-1",
                "loincCode": "11111-1",
                "displayName": "Panel Part A",
                "category": "Urinalysis",
                "specimenType": "Urine",
                "valueType": "TEXT"
            },
            {
                "id": "loinc:22222-2",
                "loincCode": "22222-2",
                "displayName": "Panel Part B",
                "category": "Urinalysis",
                "specimenType": "Urine",
                "valueType": "NUMERIC",
                "defaultUnit": "mg/dL"
            },
            {
                "id": "loinc:33333-3",
                "loincCode": "33333-3",
                "displayName": "Test Urinalysis Panel",
                "category": "Urinalysis",
                "specimenType": "Urine",
                "valueType": "PANEL",
                "isPanel": true,
                "components": ["loinc:11111-1", "loinc:22222-2"]
            }
        ]
    });
    services
        .references
        .import_dataset_json(dataset.to_string().as_bytes())
        .unwrap();

    services
        .references
        .set_facility_entry("lab_test", "loinc:33333-3", input(true, None), "user-1")
        .unwrap();

    let all = services
        .clinic
        .laboratory
        .list_tests(false, None, None, Some(500), false)
        .unwrap();
    let panel = all
        .iter()
        .find(|t| t.loinc_code.as_deref() == Some("33333-3"))
        .expect("panel mirrored");
    assert!(panel.is_panel);
    assert!(!panel.is_component_only);

    let detail = services.clinic.laboratory.get_test(panel.id).unwrap();
    assert_eq!(detail.components.len(), 2);
    assert_eq!(detail.components[0].display_name, "Panel Part A");
    assert_eq!(detail.components[1].display_name, "Panel Part B");

    let part_a = all
        .iter()
        .find(|t| t.loinc_code.as_deref() == Some("11111-1"))
        .unwrap();
    assert!(part_a.is_component_only);
}

#[test]
fn enabling_a_standard_panel_reactivates_archived_components() {
    let services = Services::in_memory();
    let dataset = json!({
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "test_panels",
        "version": "1",
        "labTests": [
            {
                "id": "loinc:44444-4",
                "loincCode": "44444-4",
                "displayName": "Panel Part C",
                "category": "Urinalysis",
                "specimenType": "Urine",
                "valueType": "TEXT"
            },
            {
                "id": "loinc:55555-5",
                "loincCode": "55555-5",
                "displayName": "Panel Part D",
                "category": "Urinalysis",
                "specimenType": "Urine",
                "valueType": "TEXT"
            },
            {
                "id": "loinc:66666-6",
                "loincCode": "66666-6",
                "displayName": "Test Chemistry Panel",
                "category": "Urinalysis",
                "specimenType": "Urine",
                "valueType": "PANEL",
                "isPanel": true,
                "components": ["loinc:44444-4", "loinc:55555-5"]
            }
        ]
    });
    services
        .references
        .import_dataset_json(dataset.to_string().as_bytes())
        .unwrap();

    // Mirror and then archive one component before enabling the panel.
    services
        .references
        .set_facility_entry("lab_test", "loinc:44444-4", input(true, None), "user-1")
        .unwrap();
    services
        .references
        .set_facility_entry("lab_test", "loinc:44444-4", input(false, None), "user-1")
        .unwrap();
    services
        .references
        .set_facility_entry("lab_test", "loinc:66666-6", input(true, None), "user-1")
        .unwrap();

    let all = services
        .clinic
        .laboratory
        .list_tests(false, None, None, Some(500), false)
        .unwrap();
    let panel = all
        .iter()
        .find(|t| t.loinc_code.as_deref() == Some("66666-6"))
        .expect("panel mirrored");
    let detail = services.clinic.laboratory.get_test(panel.id).unwrap();
    assert_eq!(detail.components.len(), 2);
    assert!(detail.components.iter().all(|c| c.is_active));

    // The panel must be re-savable with its own components (the reported bug).
    let saved = services
        .clinic
        .laboratory
        .update_test(
            panel.id,
            LabTestInput {
                display_name: panel.display_name.clone(),
                value_type: Some("PANEL".to_string()),
                price_ugx: panel.price_ugx,
                component_ids: detail.components.iter().map(|c| c.id).collect(),
                ..Default::default()
            },
            "user-1",
        )
        .unwrap();
    assert_eq!(saved.components.len(), 2);
}
