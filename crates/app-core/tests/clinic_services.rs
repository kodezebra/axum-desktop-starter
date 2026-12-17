//! End-to-end clinic workflow over the dropped-in services (no HTTP):
//! bootstrap admin -> patient -> queue -> encounter -> prescription ->
//! FEFO dispense -> invoice -> payment, plus idempotency and lockout.

use app_core::domain::billing::PaymentInput;
use app_core::domain::clinical::{ClinicalNoteInput, QueueInput, VitalsInput};
use app_core::domain::patients::PatientInput;
use app_core::domain::pharmacy::{
    CreatePrescriptionInput, MedicineInput, PrescriptionItemInput, ReceiveStockInput,
};
use app_core::domain::users::CreateUserInput;
use app_core::Services;

fn patient_input() -> PatientInput {
    PatientInput {
        first_name: "Amina".into(),
        middle_name: None,
        last_name: "Nakato".into(),
        sex: "F".into(),
        date_of_birth: Some("1990-05-01".into()),
        phone: None,
        address: None,
        next_of_kin: None,
        next_of_kin_phone: None,
        allergies: Some("penicillin".into()),
        blood_group: Some("O+".into()),
        chronic_conditions: None,
        billing_account_id: None,
    }
}

#[test]
fn full_clinic_workflow_and_idempotency() {
    let svc = Services::in_memory();
    let c = &svc.clinic;

    // Bootstrap + login + session validation.
    assert!(c.users.needs_setup().unwrap());
    let admin = c
        .users
        .bootstrap_admin(CreateUserInput {
            staff_id: None,
            username: "admin".into(),
            credential: "adminpass1".into(),
            role: "ADMIN".into(),
        })
        .unwrap();
    let login = c.users.login("admin", "adminpass1").unwrap();
    assert_eq!(login.user.user_id, admin.id);
    let me = c.users.validate_session(&login.token).unwrap();
    assert_eq!(me.role, "ADMIN");
    let actor = me.user_id.to_string();

    // Patient numbering is lifetime + Luhn-checked.
    let patient = c
        .patients
        .create(patient_input(), &actor, Some("pat-1"))
        .unwrap();
    assert!(patient.patient_number.starts_with("PT-000001-"));
    // Idempotent replay returns the same patient, no new number burned.
    let again = c
        .patients
        .create(patient_input(), &actor, Some("pat-1"))
        .unwrap();
    assert_eq!(again.id, patient.id);

    // Walk-in queue -> start creates the encounter.
    let queue = c
        .visits
        .create_queue_entry(
            QueueInput {
                patient_id: patient.id,
                appointment_id: None,
                department: None,
                priority: None,
            },
            &actor,
        )
        .unwrap();
    let encounter = c.visits.start_queue(queue.id, &actor).unwrap();

    // Vitals + SOAP note.
    c.clinical
        .add_vitals(
            encounter.id,
            VitalsInput {
                temperature: Some(36.6),
                blood_pressure_systolic: Some(120),
                blood_pressure_diastolic: Some(80),
                pulse: Some(72),
                spo2: Some(98),
                weight: Some(65.0),
                ..Default::default()
            },
            &actor,
        )
        .unwrap();
    c.clinical
        .create_note(
            encounter.id,
            ClinicalNoteInput {
                subjective: "headache".into(),
                objective: String::new(),
                assessment: "migraine".into(),
                plan: "analgesia".into(),
            },
            &actor,
        )
        .unwrap();

    // Medicine + FEFO stock + prescription + dispense (twice, idempotent).
    let med = c
        .pharmacy
        .create_medicine(
            MedicineInput {
                code: "PARA500".into(),
                name: "Paracetamol 500mg".into(),
                generic_name: None,
                strength: None,
                dosage_form: None,
                unit: None,
            },
            &actor,
        )
        .unwrap();
    c.pharmacy
        .receive_stock(
            ReceiveStockInput {
                medicine_id: med.id,
                batch_number: "B1".into(),
                expiry_date: "2027-01-01".into(),
                purchase_price: 100,
                selling_price: 300,
                quantity: 50,
            },
            &actor,
        )
        .unwrap();
    let rx = c
        .pharmacy
        .create_prescription(
            encounter.id,
            CreatePrescriptionInput {
                items: vec![PrescriptionItemInput {
                    medicine_id: med.id,
                    dose: "500mg".into(),
                    route: "oral".into(),
                    frequency: "BD".into(),
                    duration: "3 days".into(),
                    quantity: 6,
                    instructions: None,
                }],
            },
            &actor,
        )
        .unwrap();
    let d1 = c
        .pharmacy
        .dispense(rx.id, None, &actor, Some("dispense-1"))
        .unwrap();
    let d2 = c
        .pharmacy
        .dispense(rx.id, None, &actor, Some("dispense-1"))
        .unwrap();
    assert_eq!(d1.record.id, d2.record.id);
    let after = c.pharmacy.list_medicines(false).unwrap();
    let stock: i64 = after.iter().map(|m| m.quantity_remaining).sum();
    assert_eq!(stock, 44, "stock deducted exactly once");

    // Invoice from actual dispensed services -> pay in full (idempotent).
    let invoice = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    assert_eq!(invoice.invoice.total, 6 * 300);
    let payment = c
        .billing
        .record_payment(
            invoice.invoice.id,
            PaymentInput {
                amount: 1800,
                payment_method: "CASH".into(),
                reference_number: None,
            },
            &actor,
            Some("pay-1"),
        )
        .unwrap();
    let replay = c
        .billing
        .record_payment(
            invoice.invoice.id,
            PaymentInput {
                amount: 1800,
                payment_method: "CASH".into(),
                reference_number: None,
            },
            &actor,
            Some("pay-1"),
        )
        .unwrap();
    assert_eq!(payment.id, replay.id);
    let detail = c.billing.get_invoice(invoice.invoice.id).unwrap();
    assert_eq!(detail.invoice.status, "PAID");
    assert_eq!(detail.paid_total, 1800);
}

#[test]
fn login_lockout_after_repeated_failures() {
    let svc = Services::in_memory();
    let c = &svc.clinic;
    c.users
        .bootstrap_admin(CreateUserInput {
            staff_id: None,
            username: "admin".into(),
            credential: "adminpass1".into(),
            role: "ADMIN".into(),
        })
        .unwrap();
    c.users
        .create_user(
            "admin",
            CreateUserInput {
                staff_id: None,
                username: "nurse1".into(),
                credential: "1234".into(),
                role: "NURSE".into(),
            },
        )
        .unwrap();
    for _ in 0..5 {
        assert!(c.users.login("nurse1", "9999").is_err());
    }
    // Locked: even the correct PIN is refused now.
    assert!(c.users.login("nurse1", "1234").is_err());
}
