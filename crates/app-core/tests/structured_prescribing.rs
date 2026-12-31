//! Structured prescribing: medicine snapshots freeze identity at
//! prescribing time, structured dose fields round-trip, and maximum-dose
//! caps require an audited override.

use app_core::domain::clinical::QueueInput;
use app_core::domain::patients::PatientInput;
use app_core::domain::pharmacy::{
    CreatePrescriptionInput, MedicineInput, PrescriptionItemInput,
};
use app_core::Services;

fn medicine_input(name: &str) -> MedicineInput {
    MedicineInput {
        code: "PARA500".into(),
        name: name.into(),
        generic_name: Some("paracetamol".into()),
        strength: Some("500mg".into()),
        dosage_form: Some("tablet".into()),
        unit: None,
        selling_price: 300,
        drug_product_id: None,
        strength_mg: Some(500.0),
        aliases: None,
        track_expiry: true,
    }
}

#[test]
fn structured_prescription_snapshots_identity_and_enforces_caps() {
    let svc = Services::in_memory_lite();
    let c = &svc.clinic;
    let patient = c
        .patients
        .create(
            PatientInput {
                first_name: "Amina".into(),
                middle_name: None,
                last_name: "Nakato".into(),
                sex: "F".into(),
                date_of_birth: Some("1990-05-01".into()),
                dob_estimated: false,
                phone: None,
                address: None,
                next_of_kin: None,
                next_of_kin_phone: None,
                allergies: None,
                blood_group: None,
                chronic_conditions: None,
                billing_account_id: None,
            },
            "actor",
            None,
        )
        .unwrap();
    let queue = c
        .visits
        .create_queue_entry(
            QueueInput {
                patient_id: patient.id,
                appointment_id: None,
                department: None,
                priority: None,
            },
            "actor",
        )
        .unwrap();
    let encounter = c.visits.start_queue(queue.id, "actor").unwrap();
    let med = c
        .pharmacy
        .create_medicine(medicine_input("Paracetamol 500mg"), "actor")
        .unwrap();

    let item = |medicine_id| PrescriptionItemInput {
        medicine_id,
        dose: "500mg".into(),
        route: "oral".into(),
        frequency: "BD".into(),
        duration: "3 days".into(),
        quantity: 6,
        instructions: None,
        ..Default::default()
    };

    // Structured fields round-trip and identity is snapshotted.
    let rx = c
        .pharmacy
        .create_prescription(
            encounter.id,
            CreatePrescriptionInput {
                items: vec![PrescriptionItemInput {
                    dose_amount: Some(500.0),
                    dose_unit: Some("mg".into()),
                    interval_hours: Some(12),
                    duration_days: Some(3),
                    frequency_code: Some("BD".into()),
                    route_code: Some("oral".into()),
                    max_single_dose_mg: Some(1000.0),
                    max_daily_dose_mg: Some(2000.0),
                    dose_calculation: Some("500mg per dose".into()),
                    dose_warnings: Some(vec!["After food".into()]),
                    ..item(med.id)
                }],
            },
            "actor",
        )
        .unwrap();
    let view = c.pharmacy.get_view(rx.id).unwrap();
    let line = &view.items[0];
    assert_eq!(line.medicine_name_snapshot.as_deref(), Some("Paracetamol 500mg"));
    assert_eq!(line.medicine_code_snapshot.as_deref(), Some("PARA500"));
    assert_eq!(line.medicine_strength_snapshot.as_deref(), Some("500mg"));
    assert_eq!(line.medicine_form_snapshot.as_deref(), Some("tablet"));
    assert_eq!(line.medicine_generic_snapshot.as_deref(), Some("paracetamol"));
    assert_eq!(line.dose_amount, Some(500.0));
    assert_eq!(line.dose_unit.as_deref(), Some("mg"));
    assert_eq!(line.interval_hours, Some(12));
    assert_eq!(line.duration_days, Some(3));
    assert_eq!(line.dose_warnings, vec!["After food".to_string()]);
    assert!(!line.prn);

    // Renaming the medicine never rewrites the prescription.
    c.pharmacy
        .update_medicine(med.id, medicine_input("Paracetamol renamed"), "actor")
        .unwrap();
    let view = c.pharmacy.get_view(rx.id).unwrap();
    assert_eq!(
        view.items[0].medicine_name_snapshot.as_deref(),
        Some("Paracetamol 500mg")
    );

    // Single-dose cap: blocked without an override reason...
    let over_cap = |override_reason: Option<&str>| PrescriptionItemInput {
        dose_amount: Some(2000.0),
        dose_unit: Some("mg".into()),
        interval_hours: Some(12),
        max_single_dose_mg: Some(1000.0),
        override_reason: override_reason.map(str::to_string),
        ..item(med.id)
    };
    let err = c
        .pharmacy
        .create_prescription(
            encounter.id,
            CreatePrescriptionInput {
                items: vec![over_cap(None)],
            },
            "actor",
        )
        .expect_err("dose above the single maximum");
    assert!(matches!(err, app_core::AppError::Validation(_)), "{err:?}");

    // ...and accepted (with an audit row) when the clinician overrides.
    c.pharmacy
        .create_prescription(
            encounter.id,
            CreatePrescriptionInput {
                items: vec![over_cap(Some("consultant approved"))],
            },
            "actor",
        )
        .expect("override accepted");
    let db = svc.db();
    let conn = db.lock().unwrap();
    let overrides: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM audit_logs WHERE action = 'PRESCRIPTION_DOSE_OVERRIDE'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(overrides, 1);

    // Daily cap: 600mg q6h = 2400mg/day over the 2000mg cap.
    let err = c
        .pharmacy
        .create_prescription(
            encounter.id,
            CreatePrescriptionInput {
                items: vec![PrescriptionItemInput {
                    dose_amount: Some(600.0),
                    dose_unit: Some("mg".into()),
                    interval_hours: Some(6),
                    max_daily_dose_mg: Some(2000.0),
                    ..item(med.id)
                }],
            },
            "actor",
        )
        .expect_err("daily maximum exceeded");
    assert!(matches!(err, app_core::AppError::Validation(_)), "{err:?}");

    // A structured dose without a unit is invalid.
    let err = c
        .pharmacy
        .create_prescription(
            encounter.id,
            CreatePrescriptionInput {
                items: vec![PrescriptionItemInput {
                    dose_amount: Some(500.0),
                    ..item(med.id)
                }],
            },
            "actor",
        )
        .expect_err("missing dose unit");
    assert!(matches!(err, app_core::AppError::Validation(_)), "{err:?}");
}
