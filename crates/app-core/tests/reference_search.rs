//! Unified reference search: standard entries from the reference library,
//! facility overrides applied on top, and custom entries from the
//! operational catalogue, returned as one list.

use app_core::domain::diagnosis_catalog::DiagnosisCatalogueInput;
use app_core::domain::reference::FacilityReferenceInput;
use app_core::Services;

fn custom_diagnosis(services: &Services, description: &str) -> String {
    services
        .clinic
        .clinical
        .create_diagnosis_catalogue(
            DiagnosisCatalogueInput {
                icd10_code: Some("Z99.8".into()),
                description: description.into(),
                category: "Symptoms & ill-defined".into(),
                subcategory: None,
                keywords: Some("zorblax".into()),
                tier: None,
            },
            "user-1",
        )
        .expect("custom diagnosis")
        .id
        .to_string()
}

#[test]
fn search_matches_standard_entries_by_code_name_and_synonym() {
    let services = Services::in_memory();
    let find = |q: &str, kind: Option<&str>| services.references.search(q, kind, 20).unwrap();

    let by_code = find("I10", Some("diagnosis"));
    assert!(
        by_code.iter().any(|h| h.id == "icd10:I10" && h.origin == "standard"),
        "code lookup: {by_code:?}"
    );
    let by_name = find("hypertension", Some("diagnosis"));
    assert!(by_name.iter().any(|h| h.id == "icd10:I10"));
    let by_synonym = find("high bp", Some("diagnosis"));
    assert!(by_synonym.iter().any(|h| h.id == "icd10:I10"));

    // Punctuation never breaks the FTS query.
    assert!(find("hypertension (raised)!!", Some("diagnosis"))
        .iter()
        .any(|h| h.id == "icd10:I10"));
    // A query with no searchable tokens returns nothing rather than
    // dumping the whole library.
    assert!(find("+++", None).is_empty());
}

#[test]
fn search_applies_facility_overrides() {
    let services = Services::in_memory();
    services
        .references
        .set_facility_entry(
            "diagnosis",
            "icd10:I10",
            FacilityReferenceInput {
                enabled: false,
                display_name_override: Some("Local HTN name".into()),
                description_override: Some("Local description".into()),
                settings: None,
            },
            "user-1",
        )
        .unwrap();
    let hits = services
        .references
        .search("hypertension", Some("diagnosis"), 20)
        .unwrap();
    let hit = hits.iter().find(|h| h.id == "icd10:I10").expect("hit");
    assert_eq!(hit.title, "Local HTN name");
    assert_eq!(hit.subtitle.as_deref(), Some("Local description"));
    assert!(!hit.enabled);
    assert!(hit.overridden);
    assert_eq!(hit.origin, "standard");
}

#[test]
fn search_includes_facility_custom_entries() {
    let services = Services::in_memory();
    let id = custom_diagnosis(&services, "Zorblax local diagnosis");
    let hits = services.references.search("zorblax", None, 20).unwrap();
    let hit = hits
        .iter()
        .find(|h| h.id == id)
        .expect("custom entry in results");
    assert_eq!(hit.origin, "custom");
    assert!(hit.enabled);
    assert!(!hit.overridden);
}

#[test]
fn search_filters_by_kind_and_respects_limit() {
    let services = Services::in_memory();
    let hits = services
        .references
        .search("haemoglobin", Some("lab_test"), 20)
        .unwrap();
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|h| h.kind == "lab_test"));

    let limited = services.references.search("", Some("lab_test"), 5).unwrap();
    assert!(!limited.is_empty());
    assert!(limited.len() <= 5);
}
