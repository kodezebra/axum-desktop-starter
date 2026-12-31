//! End-to-end clinic workflow over the dropped-in services (no HTTP):
//! bootstrap admin -> patient -> queue -> encounter -> prescription ->
//! FEFO dispense -> invoice -> payment, plus idempotency and lockout.

use app_core::domain::billing::{FacilityProfile, InvoiceDetail, PaymentInput};
use app_core::domain::clinical::{
    ClinicalNoteInput, DiagnosisInput, Encounter, QueueEntry, QueueInput, TriageVitalsInput,
    VitalsInput, QUEUE_NO_SHOW,
};
use app_core::domain::laboratory::{
    CreateLabOrderInput, LabTestInput, ResultInput, SampleInput, VerifyLabOrderInput,
};
use app_core::domain::patients::{Patient, PatientInput};
use app_core::domain::pharmacy::{
    CreatePrescriptionInput, MedicineInput, PrescriptionItemInput, ReceiveStockBulkInput,
    ReceiveStockInput,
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
        dob_estimated: false,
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
    let svc = Services::in_memory_lite();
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
                ..Default::default()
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
                selling_price: 300,
                drug_product_id: None,
                strength_mg: None,
                aliases: None,
                track_expiry: true,
            },
            &actor,
        )
        .unwrap();
    c.pharmacy
        .receive_stock(
            ReceiveStockInput {
                medicine_id: med.id,
                batch_number: "B1".into(),
                expiry_date: Some("2027-01-01".into()),
                auto_batch_number: false,
                no_expiry_on_pack: false,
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
                    ..Default::default()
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
    let after = c.pharmacy.list_medicines(false, None, None, false).unwrap();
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

/// Bootstrap admin -> patient -> queue -> started encounter.
fn setup_encounter() -> (Services, String, Encounter) {
    let svc = Services::in_memory_lite();
    let (actor, encounter) = {
        let c = &svc.clinic;
        c.users
            .bootstrap_admin(CreateUserInput {
                staff_id: None,
                username: "admin".into(),
                credential: "adminpass1".into(),
                role: "ADMIN".into(),
            })
            .unwrap();
        let login = c.users.login("admin", "adminpass1").unwrap();
        let actor = login.user.user_id.to_string();
        let patient = c.patients.create(patient_input(), &actor, None).unwrap();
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
        (actor, encounter)
    };
    (svc, actor, encounter)
}

/// Encounter with one dispensed medicine line (6 x 300 = 1800 UGX
/// invoice), ready for payment tests.
fn setup_invoice() -> (Services, String, InvoiceDetail) {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;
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
                selling_price: 300,
                drug_product_id: None,
                strength_mg: None,
                aliases: None,
                track_expiry: true,
            },
            &actor,
        )
        .unwrap();
    c.pharmacy
        .receive_stock(
            ReceiveStockInput {
                medicine_id: med.id,
                batch_number: "B1".into(),
                expiry_date: Some("2027-01-01".into()),
                auto_batch_number: false,
                no_expiry_on_pack: false,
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
                    ..Default::default()
                }],
            },
            &actor,
        )
        .unwrap();
    c.pharmacy.dispense(rx.id, None, &actor, None).unwrap();
    let invoice = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    assert_eq!(invoice.invoice.total, 1800);
    (svc, actor, invoice)
}

#[test]
fn diagnosis_types_match_the_consultation_form() {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;
    let add = |diagnosis_type: Option<&str>| {
        c.clinical.add_diagnosis(
            encounter.id,
            DiagnosisInput {
                icd10_code: None,
                description: "Malaria".into(),
                diagnosis_type: diagnosis_type.map(str::to_string),
                catalogue_id: None,
                save_to_catalogue: false,
                category: None,
                subcategory: None,
            },
            &actor,
        )
    };
    // The form's three types, plus legacy values already in old DBs.
    for (given, stored) in [
        ("PROVISIONAL", "PROVISIONAL"),
        ("CONFIRMED", "CONFIRMED"),
        ("DIFFERENTIAL", "DIFFERENTIAL"),
        ("PRIMARY", "PRIMARY"),
        ("SECONDARY", "SECONDARY"),
        ("confirmed", "CONFIRMED"),
    ] {
        assert_eq!(add(Some(given)).unwrap().diagnosis_type, stored);
    }
    // Omitted type defaults to the form's default.
    assert_eq!(add(None).unwrap().diagnosis_type, "PROVISIONAL");
    // Anything else is still rejected.
    assert!(add(Some("FOLLOW_UP")).is_err());
}

#[test]
fn cash_overpayment_records_balance_as_paid_with_change_due_to_patient() {
    let (svc, actor, invoice) = setup_invoice();
    let c = &svc.clinic;
    let invoice_id = invoice.invoice.id;

    // Electronic tenders cannot be given change: excess is rejected.
    let err = c
        .billing
        .record_payment(
            invoice_id,
            PaymentInput {
                amount: 5000,
                payment_method: "MTN_MOMO".into(),
                reference_number: None,
            },
            &actor,
            Some("momo-overpay"),
        )
        .unwrap_err();
    assert!(
        err.to_string().contains("exceeds outstanding balance"),
        "{err}"
    );

    // Cash tendered above the balance succeeds, recording only the
    // 1800 balance (3200 is change handed back, never stored paid).
    let payment = c
        .billing
        .record_payment(
            invoice_id,
            PaymentInput {
                amount: 5000,
                payment_method: "CASH".into(),
                reference_number: None,
            },
            &actor,
            Some("cash-overpay"),
        )
        .unwrap();
    assert_eq!(payment.amount, 1800);
    let detail = c.billing.get_invoice(invoice_id).unwrap();
    assert_eq!(detail.invoice.status, "PAID");
    assert_eq!(detail.paid_total, 1800);
    assert_eq!(detail.balance, 0);

    // Idempotent replay returns the same payment, nothing double-counted.
    let replay = c
        .billing
        .record_payment(
            invoice_id,
            PaymentInput {
                amount: 5000,
                payment_method: "CASH".into(),
                reference_number: None,
            },
            &actor,
            Some("cash-overpay"),
        )
        .unwrap();
    assert_eq!(replay.id, payment.id);
    assert_eq!(c.billing.get_invoice(invoice_id).unwrap().paid_total, 1800);
}

/// Bootstrap admin -> patient -> waiting queue entry (no encounter).
fn setup_queue() -> (Services, String, QueueEntry, Patient) {
    let svc = Services::in_memory_lite();
    let (actor, queue, patient) = {
        let c = &svc.clinic;
        c.users
            .bootstrap_admin(CreateUserInput {
                staff_id: None,
                username: "admin".into(),
                credential: "adminpass1".into(),
                role: "ADMIN".into(),
            })
            .unwrap();
        let login = c.users.login("admin", "adminpass1").unwrap();
        let actor = login.user.user_id.to_string();
        let patient = c.patients.create(patient_input(), &actor, None).unwrap();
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
        (actor, queue, patient)
    };
    (svc, actor, queue, patient)
}

#[test]
fn active_queue_entry_priority_and_department_can_be_edited() {
    let (svc, actor, queue, _patient) = setup_queue();
    let c = &svc.clinic;
    assert!(c.visits.update_queue_entry(queue.id, None, Some("   ".into()), &actor).is_ok());
    let updated = c.visits.update_queue_entry(
        queue.id,
        Some("urgent".into()),
        Some(" Dental ".into()),
        &actor,
    ).unwrap();
    assert_eq!(updated.priority, "URGENT");
    assert_eq!(updated.department, "Dental");
    assert!(c.visits.update_queue_entry(queue.id, Some("BOGUS".into()), None, &actor).is_err());
    let encounter = c.visits.start_queue(queue.id, &actor).unwrap();
    assert!(c.visits.update_queue_entry(queue.id, Some("NORMAL".into()), None, &actor).is_err());
    assert!(!encounter.id.is_nil());
}

#[test]
fn cancelling_a_new_lab_order_removes_its_pending_charge() {
    let (svc, actor, queue, patient) = setup_queue();
    let c = &svc.clinic;
    let encounter = c.visits.start_queue(queue.id, &actor).unwrap();
    let test = c.laboratory.create_test(
        LabTestInput {
            display_name: "Audit Malaria Test".into(),
            price_ugx: 5000,
            ..Default::default()
        },
        &actor,
    ).unwrap();
    let order = c.laboratory.create_order(
        CreateLabOrderInput {
            patient_id: patient.id,
            encounter_id: Some(encounter.id),
            test_ids: vec![test.test.id],
            priority: None,
            reason: None,
        },
        &actor,
        None,
    ).unwrap();
    assert_eq!(order.status, "ORDERED");
    let invoice = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    assert!(invoice.items.iter().any(|i| i.total == 5000));

    assert!(c.laboratory.cancel_order(order.id, "", &actor).is_err());
    let cancelled = c.laboratory.cancel_order(order.id, "ordered by mistake", &actor).unwrap();
    assert_eq!(cancelled.status, "CANCELLED");
    let invoice = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    assert!(!invoice.items.iter().any(|i| i.total == 5000));
    // Once a sample is recorded the order can no longer be cancelled.
    let order2 = c.laboratory.create_order(
        CreateLabOrderInput {
            patient_id: patient.id,
            encounter_id: Some(encounter.id),
            test_ids: vec![test.test.id],
            priority: None,
            reason: None,
        },
        &actor,
        None,
    ).unwrap();
    c.laboratory.record_sample(order2.id, SampleInput::default(), &actor).unwrap();
    assert!(c.laboratory.cancel_order(order2.id, "too late", &actor).is_err());
}

#[test]
fn a_called_patient_can_be_recalled() {
    let (svc, actor, queue, _patient) = setup_queue();
    let c = &svc.clinic;
    let first = c.visits.call_queue(queue.id, &actor).unwrap();
    assert_eq!(first.status, "CALLED");
    let again = c.visits.call_queue(queue.id, &actor).unwrap();
    assert_eq!(again.status, "CALLED");
    let encounter = c.visits.start_queue(queue.id, &actor).unwrap();
    assert!(c.visits.call_queue(queue.id, &actor).is_err());
    assert!(!encounter.id.is_nil());
}

#[test]
fn triage_vitals_are_adopted_when_the_clinician_starts_the_encounter() {
    let (svc, actor, queue, patient) = setup_queue();
    let c = &svc.clinic;

    // Reception/nurse station: vitals + complaint against the queue
    // entry. No encounter exists yet.
    let first = c
        .visits
        .record_triage_vitals(
            queue.id,
            TriageVitalsInput {
                chief_complaint: Some(" fever two days ".into()),
                vitals: VitalsInput {
                    temperature: Some(38.5),
                    pulse: Some(110),
                    ..Default::default()
                },
            },
            &actor,
        )
        .unwrap();
    assert!(first.encounter_id.is_none());
    assert!(c.clinical.list_encounters(patient.id).unwrap().is_empty());

    let listed = c.visits.list_queue(None).unwrap();
    let row = listed.iter().find(|q| q.entry.id == queue.id).unwrap();
    assert_eq!(row.entry.status, "TRIAGED");
    assert_eq!(row.chief_complaint.as_deref(), Some("fever two days"));
    assert_eq!(row.allergies.as_deref(), Some("penicillin"));
    assert!(row.vitals_summary.as_deref().unwrap().contains("Temp 38.5"));
    assert!(row.vitals_summary.as_deref().unwrap().contains("Pulse 110"));

    // Re-triage updates the untransferred reading in place (no
    // duplicate rows adopted on start).
    c.visits
        .record_triage_vitals(
            queue.id,
            TriageVitalsInput {
                chief_complaint: Some("fever two days".into()),
                vitals: VitalsInput {
                    temperature: Some(37.0),
                    pulse: Some(80),
                    ..Default::default()
                },
            },
            &actor,
        )
        .unwrap();

    // The clinician starts the visit: encounter born now, adopting
    // the triage reading with its original identity.
    let encounter = c.visits.start_queue(queue.id, &actor).unwrap();
    let detail = c.clinical.detail(encounter.id).unwrap();
    assert_eq!(detail.vitals.len(), 1);
    assert_eq!(detail.vitals[0].id, first.id);
    assert_eq!(detail.vitals[0].temperature, Some(37.0));
    assert_eq!(detail.vitals[0].pulse, Some(80));
    assert_eq!(
        detail.vitals[0].recorded_by.as_deref(),
        Some(actor.as_str())
    );
    assert_eq!(detail.triage_complaint.as_deref(), Some("fever two days"));

    // Start is one-shot: a retry cannot duplicate the adopted rows.
    assert!(c.visits.start_queue(queue.id, &actor).is_err());
    assert_eq!(c.clinical.detail(encounter.id).unwrap().vitals.len(), 1);

    // After Start, reception/nurse can still record: the save appends
    // a new reading to the open encounter (first row untouched) and
    // the queue summary follows the latest reading.
    let appended = c
        .visits
        .record_triage_vitals(
            queue.id,
            TriageVitalsInput {
                chief_complaint: Some("fever two days".into()),
                vitals: VitalsInput {
                    temperature: Some(36.6),
                    blood_pressure_systolic: Some(118),
                    blood_pressure_diastolic: Some(76),
                    pulse: Some(74),
                    ..Default::default()
                },
            },
            &actor,
        )
        .unwrap();
    assert_eq!(appended.encounter_id, Some(encounter.id));
    let detail = c.clinical.detail(encounter.id).unwrap();
    assert_eq!(detail.vitals.len(), 2);
    assert_eq!(detail.vitals[0].temperature, Some(37.0));
    assert_eq!(detail.vitals[1].id, appended.id);
    assert_eq!(detail.vitals[1].temperature, Some(36.6));
    assert_eq!(detail.vitals[1].blood_pressure_systolic, Some(118));
    assert_eq!(
        c.visits.latest_triage_vitals(queue.id).unwrap().unwrap().id,
        appended.id
    );

    // A complaint-only save after Start adds no vitals row but updates
    // the complaint breadcrumb; an empty save is rejected.
    c.visits
        .record_triage_vitals(
            queue.id,
            TriageVitalsInput {
                chief_complaint: Some("now with a cough".into()),
                vitals: VitalsInput::default(),
            },
            &actor,
        )
        .unwrap();
    let detail = c.clinical.detail(encounter.id).unwrap();
    assert_eq!(detail.vitals.len(), 2);
    assert_eq!(detail.triage_complaint.as_deref(), Some("now with a cough"));
    assert!(c
        .visits
        .record_triage_vitals(
            queue.id,
            TriageVitalsInput {
                chief_complaint: None,
                vitals: VitalsInput::default(),
            },
            &actor,
        )
        .is_err());

    // Vitals recorded from Consultation mirror into the queue summary.
    let consulted = c
        .clinical
        .add_vitals(
            encounter.id,
            VitalsInput {
                spo2: Some(97),
                pulse: Some(88),
                ..Default::default()
            },
            &actor,
        )
        .unwrap();
    assert_eq!(
        c.visits.latest_triage_vitals(queue.id).unwrap().unwrap().id,
        consulted.id
    );
    let listed = c.visits.list_queue(None).unwrap();
    let row = listed.iter().find(|q| q.entry.id == queue.id).unwrap();
    assert!(row.vitals_summary.as_deref().unwrap().contains("SpO2 97%"));

    // Once the encounter is closed the visit is locked: no more
    // vitals from either surface.
    c.clinical
        .create_note(
            encounter.id,
            ClinicalNoteInput {
                subjective: "review".into(),
                ..Default::default()
            },
            &actor,
        )
        .unwrap();
    let note = c.clinical.detail(encounter.id).unwrap().notes[0].clone();
    c.clinical.sign_note(note.id, &actor).unwrap();
    c.clinical.close_encounter(encounter.id, &actor).unwrap();
    assert!(c
        .visits
        .record_triage_vitals(
            queue.id,
            TriageVitalsInput {
                chief_complaint: None,
                vitals: VitalsInput {
                    temperature: Some(36.6),
                    ..Default::default()
                },
            },
            &actor,
        )
        .is_err());
    assert!(c
        .clinical
        .add_vitals(
            encounter.id,
            VitalsInput {
                temperature: Some(36.6),
                ..Default::default()
            },
            &actor,
        )
        .is_err());
}

#[test]
fn note_input_accepts_legacy_hpi_key() {
    // Clients/drafts from before the hpi → hpc rename still parse.
    let legacy: ClinicalNoteInput =
        serde_json::from_str(r#"{"hpi":"fever since Monday"}"#).unwrap();
    assert_eq!(legacy.hpc, "fever since Monday");
    let modern: ClinicalNoteInput = serde_json::from_str(r#"{"hpc":"now"}"#).unwrap();
    assert_eq!(modern.hpc, "now");
}

#[test]
fn triage_without_vitals_or_complaint_and_no_show_paths() {
    let (svc, actor, queue, patient) = setup_queue();
    let c = &svc.clinic;

    // Empty triage is rejected; a complaint alone is enough.
    assert!(c
        .visits
        .record_triage_vitals(
            queue.id,
            TriageVitalsInput {
                chief_complaint: Some("  ".into()),
                vitals: VitalsInput::default(),
            },
            &actor,
        )
        .is_err());
    c.visits
        .record_triage_vitals(
            queue.id,
            TriageVitalsInput {
                chief_complaint: Some("headache".into()),
                vitals: VitalsInput::default(),
            },
            &actor,
        )
        .unwrap();

    // No-show after triage: visit ends, no encounter is ever created.
    c.visits.end_queue(queue.id, QUEUE_NO_SHOW, &actor).unwrap();
    assert!(c.clinical.list_encounters(patient.id).unwrap().is_empty());
    assert!(c.visits.start_queue(queue.id, &actor).is_err());
}

#[test]
fn consultation_fee_applies_to_new_invoices_only() {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;
    assert_eq!(c.billing.consultation_fee().unwrap(), 0);
    c.billing.set_consultation_fee(5_000, &actor).unwrap();
    let invoice = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    assert_eq!(invoice.invoice.total, 5_000);
    // The billing list view joins patient identity onto the invoice.
    let views = c.billing.list_invoice_views(None).unwrap();
    let view = views
        .iter()
        .find(|v| v.invoice.id == invoice.invoice.id)
        .unwrap();
    assert_eq!(view.patient_name, "Amina Nakato");
    assert_eq!(view.patient_number, "PT-000001-8");
    assert_eq!(view.next_due_type.as_deref(), Some("CONSULTATION"));
    assert_eq!(view.next_due_label.as_deref(), Some("Consultation"));
    assert_eq!(view.next_due_amount, 5_000);
    // Raising the fee afterwards never rewrites an existing invoice.
    c.billing.set_consultation_fee(7_000, &actor).unwrap();
    let again = c.billing.get_invoice(invoice.invoice.id).unwrap();
    assert_eq!(again.invoice.total, 5_000);
    assert!(c.billing.set_consultation_fee(-1, &actor).is_err());
}

#[test]
fn facility_profile_roundtrips_and_validates_logo() {
    let (svc, actor, _encounter) = setup_encounter();
    let c = &svc.clinic;

    // Seeded defaults: migration name, everything else empty.
    let initial = c.billing.facility_profile().unwrap();
    assert_eq!(initial.name, "DrOryx");
    assert!(initial.logo_data_url.is_none());

    let saved = c
        .billing
        .set_facility_profile(
            &FacilityProfile {
                name: " Sunrise Clinic ".into(),
                phone: "+256 772 000 000".into(),
                address: "14 Acacia Ave".into(),
                city: "Mukono".into(),
                email: "care@sunrise.example".into(),
                website: "sunrise.example".into(),
                tax_id: "1001234567".into(),
                receipt_footer: "Thank you for visiting.".into(),
                invoice_paper: "thermal80".into(),
                lab_paper: "a5".into(),
                show_icd_refs: false,
                logo_data_url: Some("data:image/png;base64,iVBORw0KGgo=".into()),
            },
            &actor,
        )
        .unwrap();
    assert_eq!(saved.name, "Sunrise Clinic");
    let loaded = c.billing.facility_profile().unwrap();
    assert!(!loaded.show_icd_refs);
    assert_eq!(loaded.tax_id, "1001234567");
    assert_eq!(loaded.city, "Mukono");
    assert_eq!(loaded.receipt_footer, "Thank you for visiting.");
    assert_eq!(loaded.invoice_paper, "thermal80");
    assert_eq!(loaded.lab_paper, "a5");
    let bad_paper = FacilityProfile {
        invoice_paper: "letter".into(),
        ..loaded.clone()
    };
    assert!(c.billing.set_facility_profile(&bad_paper, &actor).is_err());
    assert_eq!(
        loaded.logo_data_url.as_deref(),
        Some("data:image/png;base64,iVBORw0KGgo=")
    );

    // Non-image or oversized logos are rejected.
    let bad = FacilityProfile {
        logo_data_url: Some("data:text/html;base64,PHNjcmlwdD4=".into()),
        ..loaded.clone()
    };
    assert!(c.billing.set_facility_profile(&bad, &actor).is_err());
    let huge = FacilityProfile {
        logo_data_url: Some(format!("data:image/png;base64,{}", "A".repeat(600_001))),
        ..loaded
    };
    assert!(c.billing.set_facility_profile(&huge, &actor).is_err());
}

#[test]
fn note_phrases_are_per_user_and_normalised() {
    let (svc, actor, _encounter) = setup_encounter();
    let c = &svc.clinic;

    let saved = c
        .clinical
        .save_note_phrase(
            &actor,
            app_core::domain::clinical::NotePhraseInput {
                abbreviation: ".Fever-Plan".into(),
                expansion: "Fever plan: fluids, review in 3 days.".into(),
            },
        )
        .unwrap();
    assert_eq!(saved.abbreviation, "fever-plan");

    // Upsert on the same abbreviation updates in place.
    let updated = c
        .clinical
        .save_note_phrase(
            &actor,
            app_core::domain::clinical::NotePhraseInput {
                abbreviation: "fever-plan".into(),
                expansion: "Fever plan v2.".into(),
            },
        )
        .unwrap();
    assert_eq!(updated.expansion, "Fever plan v2.");
    let list = c.clinical.list_note_phrases(&actor).unwrap();
    assert_eq!(list.len(), 1);

    // Another user sees none of them.
    assert!(c
        .clinical
        .list_note_phrases("someone-else")
        .unwrap()
        .is_empty());

    // Invalid abbreviations/expansions are refused.
    assert!(c
        .clinical
        .save_note_phrase(
            &actor,
            app_core::domain::clinical::NotePhraseInput {
                abbreviation: "x".into(),
                expansion: "too short".into(),
            },
        )
        .is_err());
    assert!(c
        .clinical
        .save_note_phrase(
            &actor,
            app_core::domain::clinical::NotePhraseInput {
                abbreviation: "ok-abbr".into(),
                expansion: "  ".into(),
            },
        )
        .is_err());

    c.clinical.delete_note_phrase(&actor, saved.id).unwrap();
    assert!(c.clinical.list_note_phrases(&actor).unwrap().is_empty());
    assert!(c.clinical.delete_note_phrase(&actor, saved.id).is_err());
}

#[test]
fn vitals_defaults_roundtrip_and_validate_ranges() {
    let (svc, actor, _encounter) = setup_encounter();
    let c = &svc.clinic;

    let initial = c.clinical.vitals_defaults().unwrap();
    assert_eq!(initial.temp_high, 37.5);
    assert_eq!(initial.spo2_low, 94.0);
    assert_eq!(initial.pain_high, 7.0);

    let saved = c
        .clinical
        .set_vitals_defaults(
            &app_core::domain::clinical::VitalsDefaults {
                temp_high: 38.2,
                spo2_low: 92.0,
                ..initial.clone()
            },
            &actor,
        )
        .unwrap();
    assert_eq!(saved.temp_high, 38.2);
    assert_eq!(c.clinical.vitals_defaults().unwrap().spo2_low, 92.0);

    let bad = app_core::domain::clinical::VitalsDefaults {
        pulse_low: 100.0,
        pulse_high: 60.0,
        ..saved
    };
    assert!(c.clinical.set_vitals_defaults(&bad, &actor).is_err());
}

#[test]
fn payments_list_filters_and_open_invoices_exclude_paid() {
    let (svc, actor, invoice) = setup_invoice();
    let c = &svc.clinic;
    let inv = &invoice.invoice;
    let pay = |amount: i64, method: &str, reference: Option<&str>, key: &str| {
        c.billing.record_payment(
            inv.id,
            PaymentInput {
                amount,
                payment_method: method.into(),
                reference_number: reference.map(str::to_string),
            },
            &actor,
            Some(key),
        )
        .unwrap()
    };
    assert!(inv.total >= 1800, "fixture invoice should cover both payments");
    pay(800, "CASH", None, "tx-list-cash");
    let momo = pay(1000, "MTN_MOMO", Some("MOMO-REF-1"), "tx-list-momo");
    c.billing.void_payment(inv.id, momo.id, "wrong reference", &actor).unwrap();

    let all = c.billing.list_payments(None, None, None, None).unwrap();
    assert_eq!(all.len(), 2);
    let voided = all.iter().find(|p| p.payment.id == momo.id).unwrap();
    assert!(voided.payment.voided_at.is_some());
    assert_eq!(voided.received_by_name.as_deref(), Some("admin"));
    assert!(!voided.patient_name.is_empty());

    let cash = c.billing.list_payments(None, None, Some("CASH"), None).unwrap();
    assert_eq!(cash.len(), 1);
    assert_eq!(cash[0].payment.amount, 800);

    let by_receipt = c
        .billing
        .list_payments(None, None, None, Some(&momo.receipt_number))
        .unwrap();
    assert_eq!(by_receipt.len(), 1);
    assert_eq!(by_receipt[0].payment.id, momo.id);

    let wide = c.billing.list_payments(Some("2000-01-01"), Some("2999-01-01"), None, None).unwrap();
    assert_eq!(wide.len(), 2);
    let future = c.billing.list_payments(Some("2999-01-01"), None, None, None).unwrap();
    assert!(future.is_empty());

    // Only the cash part stands, so the invoice is still open.
    let open = c.billing.list_invoice_views(Some("OPEN")).unwrap();
    assert!(open.iter().any(|v| v.invoice.id == inv.id));
    let open_view = open.iter().find(|v| v.invoice.id == inv.id).unwrap();
    assert_eq!(open_view.next_due_type.as_deref(), Some("MEDICINE"));
    assert_eq!(open_view.next_due_label.as_deref(), Some("Medicine"));
    assert_eq!(open_view.next_due_amount, 1_000);
    pay(inv.total - 800, "CASH", None, "tx-list-rest");
    let open_after = c.billing.list_invoice_views(Some("OPEN")).unwrap();
    assert!(!open_after.iter().any(|v| v.invoice.id == inv.id));
    let paid = c.billing.list_invoice_views(Some("PAID")).unwrap();
    assert!(paid.iter().any(|v| v.invoice.id == inv.id));
}

#[test]
fn payment_void_reopens_invoice_and_discount_requires_reason() {
    let (svc, actor, invoice) = setup_invoice();
    let c = &svc.clinic;
    let inv = &invoice.invoice;
    assert!(inv.total > 0);

    // Discounts must carry a reason.
    assert!(c
        .billing
        .apply_discount(
            inv.id,
            app_core::domain::billing::DiscountInput {
                amount: 100,
                reason: None
            },
            &actor,
        )
        .is_err());

    let payment = c
        .billing
        .record_payment(
            inv.id,
            PaymentInput {
                amount: inv.total,
                payment_method: "CASH".into(),
                reference_number: None,
            },
            &actor,
            Some("void-test-pay"),
        )
        .unwrap();
    assert_eq!(
        c.billing.get_invoice(inv.id).unwrap().invoice.status,
        "PAID"
    );

    // Voiding reverses the payment; history stays, sums exclude it.
    let voided = c
        .billing
        .void_payment(inv.id, payment.id, "wrong amount recorded", &actor)
        .unwrap();
    assert!(voided.voided_at.is_some());
    assert_eq!(voided.void_reason.as_deref(), Some("wrong amount recorded"));
    let after = c.billing.get_invoice(inv.id).unwrap();
    assert_eq!(after.invoice.status, "UNPAID");
    assert_eq!(after.paid_total, 0);
    assert!(c
        .billing
        .void_payment(inv.id, payment.id, "again", &actor)
        .is_err());
    assert!(c
        .billing
        .void_payment(inv.id, payment.id, "", &actor)
        .is_err());
}

#[test]
fn lab_charge_lands_at_order_and_never_doubles() {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;
    let hb = c
        .laboratory
        .list_tests(true, None, Some("Haemoglobin"), None, false)
        .unwrap()
        .into_iter()
        .find(|t| t.local_code == "LAB-HB")
        .unwrap();
    c.laboratory.set_test_price(hb.id, 4_000, &actor).unwrap();

    let make_order = |actor: &str| {
        let order = c
            .laboratory
            .create_order(
                CreateLabOrderInput {
                    patient_id: encounter.patient_id,
                    encounter_id: Some(encounter.id),
                    test_ids: vec![hb.id],
                    priority: None,
                    reason: None,
                },
                actor,
                None,
            )
            .unwrap();
        c.laboratory
            .record_sample(
                order.id,
                SampleInput {
                    specimen_type: Some("Blood".into()),
                    tube_type: None,
                    collected_at: None,
                    received_at: None,
                    condition: Some("ACCEPTABLE".into()),
                },
                actor,
            )
            .unwrap();
        c.laboratory
            .enter_result(
                order.id,
                ResultInput {
                    component_test_id: hb.id,
                    sample_id: None,
                    value_numeric: Some(13.0),
                    value_text: None,
                    value_code: None,
                },
                actor,
            )
            .unwrap();
        order
    };

    // Two orders verified while the invoice is open: charges post once each.
    let first = make_order(&actor);
    c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    c.laboratory
        .verify_order(
            first.id,
            VerifyLabOrderInput {
                comment: None,
                critical_notified_to: None,
            },
            &actor,
            Some("v1"),
        )
        .unwrap();
    let second = make_order(&actor);
    c.laboratory
        .verify_order(
            second.id,
            VerifyLabOrderInput {
                comment: None,
                critical_notified_to: None,
            },
            &actor,
            Some("v2"),
        )
        .unwrap();
    let detail = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    let lab_items = detail
        .items
        .iter()
        .filter(|i| i.item_type == "LABORATORY")
        .count();
    assert_eq!(
        lab_items, 2,
        "each order charged exactly once: {:?}",
        detail.items
    );
    assert_eq!(detail.invoice.total, 8_000);

    // Third order: in per-service mode (the default) the fee lands
    // at order time, before payment, and verification never doubles it.
    let third = make_order(&actor);
    let with_third = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    assert_eq!(with_third.invoice.total, 12_000);
    c.billing
        .record_payment(
            detail.invoice.id,
            PaymentInput {
                amount: with_third.invoice.total,
                payment_method: "CASH".into(),
                reference_number: None,
            },
            &actor,
            Some("pay-full-then-lab"),
        )
        .unwrap();
    c.laboratory
        .verify_order(
            third.id,
            VerifyLabOrderInput {
                comment: None,
                critical_notified_to: None,
            },
            &actor,
            Some("v3"),
        )
        .unwrap();
    let after = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    assert_eq!(after.invoice.total, 12_000);
    assert_eq!(after.invoice.status, "PAID");
    assert_eq!(
        after.items.iter().filter(|i| i.item_type == "LABORATORY").count(),
        3
    );
    assert!(c
        .billing
        .list_uncharged()
        .unwrap()
        .iter()
        .all(|u| u.ref_id != third.id));
    // Already serviced: the pending charge can no longer be cancelled.
    assert!(c.billing.cancel_pending_lab_charge(third.id, &actor).is_err());
}

#[test]
fn lab_verified_before_invoice_charges_automatically() {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;
    let hb = c
        .laboratory
        .list_tests(true, None, Some("Haemoglobin"), None, false)
        .unwrap()
        .into_iter()
        .find(|t| t.local_code == "LAB-HB")
        .unwrap();
    c.laboratory.set_test_price(hb.id, 4_000, &actor).unwrap();
    c.billing.set_billing_mode("checkout", &actor).unwrap();
    let order = c
        .laboratory
        .create_order(
            CreateLabOrderInput {
                patient_id: encounter.patient_id,
                encounter_id: Some(encounter.id),
                test_ids: vec![hb.id],
                priority: None,
                reason: None,
            },
            &actor,
            None,
        )
        .unwrap();
    c.laboratory
        .record_sample(
            order.id,
            SampleInput {
                specimen_type: Some("Blood".into()),
                tube_type: None,
                collected_at: None,
                received_at: None,
                condition: Some("ACCEPTABLE".into()),
            },
            &actor,
        )
        .unwrap();
    c.laboratory
        .enter_result(
            order.id,
            ResultInput {
                component_test_id: hb.id,
                sample_id: None,
                value_numeric: Some(13.0),
                value_text: None,
                value_code: None,
            },
            &actor,
        )
        .unwrap();
    // Verify BEFORE any invoice exists (checkout mode): completion
    // creates the bill and charges exactly once, automatically.
    let view = c
        .laboratory
        .verify_order(
            order.id,
            VerifyLabOrderInput {
                comment: None,
                critical_notified_to: None,
            },
            &actor,
            Some("v-before-invoice"),
        )
        .unwrap();
    assert_eq!(view.order.status, "COMPLETED");
    assert!(view.order.charged_at.is_some());
    let detail = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    let lab_items: Vec<_> = detail
        .items
        .iter()
        .filter(|i| i.item_type == "LABORATORY")
        .collect();
    assert_eq!(lab_items.len(), 1, "{:?}", detail.items);
    assert_eq!(lab_items[0].total, 4_000);
    assert_eq!(detail.invoice.total, 4_000);
    let views = c.billing.list_invoice_views(Some("OPEN")).unwrap();
    let view = views.iter().find(|v| v.invoice.id == detail.invoice.id).unwrap();
    assert_eq!(view.next_due_type.as_deref(), Some("LABORATORY"));
    assert_eq!(view.next_due_label.as_deref(), Some("Lab test"));
    assert_eq!(view.next_due_amount, 4_000);
    let again = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    assert_eq!(
        again
            .items
            .iter()
            .filter(|i| i.item_type == "LABORATORY")
            .count(),
        1
    );
    assert_eq!(again.invoice.total, 4_000);
    assert!(c
        .billing
        .list_uncharged()
        .unwrap()
        .iter()
        .all(|u| u.ref_id != order.id));
    assert!(c.billing.post_uncharged("lab_order", order.id, &actor).is_err());
}

#[test]
fn lab_price_applies_to_future_orders_only_and_imaging_is_seeded() {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;

    // Imaging orderables are seeded (price set by the clinic later).
    let imaging = c
        .laboratory
        .list_tests(true, Some("Imaging"), None, None, false)
        .unwrap();
    let codes: Vec<&str> = imaging.iter().map(|t| t.local_code.as_str()).collect();
    for code in ["IMG-CXR", "IMG-ABD-US", "IMG-PELV-US", "IMG-OBS-US"] {
        assert!(codes.contains(&code), "missing imaging seed {code}");
    }
    assert!(imaging.iter().all(|t| t.value_type == "TEXT"));

    let hb = c
        .laboratory
        .list_tests(true, None, Some("Haemoglobin"), None, false)
        .unwrap()
        .into_iter()
        .find(|t| t.local_code == "LAB-HB")
        .unwrap();
    let order = |c: &app_core::ClinicServices| {
        c.laboratory
            .create_order(
                CreateLabOrderInput {
                    patient_id: encounter.patient_id,
                    encounter_id: Some(encounter.id),
                    test_ids: vec![hb.id],
                    priority: None,
                    reason: None,
                },
                &actor,
                None,
            )
            .unwrap()
    };
    let first = order(c);
    let first_view = c.laboratory.get_view(first.id).unwrap();
    assert_eq!(first_view.items[0].price_snapshot, 0);

    c.laboratory.set_test_price(hb.id, 4_000, &actor).unwrap();
    let second = order(c);
    let second_view = c.laboratory.get_view(second.id).unwrap();
    assert_eq!(second_view.items[0].price_snapshot, 4_000);
    // The first order's snapshot is untouched.
    assert_eq!(
        c.laboratory.get_view(first.id).unwrap().items[0].price_snapshot,
        0
    );
    assert!(c.laboratory.set_test_price(hb.id, -1, &actor).is_err());
}

#[test]
fn medicine_master_price_defaults_and_updates() {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;
    let med = c
        .pharmacy
        .create_medicine(
            MedicineInput {
                code: "AMOX500".into(),
                name: "Amoxicillin".into(),
                generic_name: None,
                strength: Some("500mg".into()),
                dosage_form: None,
                unit: None,
                selling_price: 250,
                drug_product_id: None,
                strength_mg: None,
                aliases: None,
                track_expiry: true,
            },
            &actor,
        )
        .unwrap();
    assert_eq!(med.selling_price, 250);
    let _ = encounter;
    let updated = c.pharmacy.set_medicine_price(med.id, 300, &actor).unwrap();
    assert_eq!(updated.selling_price, 300);
    let listed = c.pharmacy.list_medicines(false, None, None, false).unwrap();
    assert_eq!(
        listed
            .iter()
            .find(|m| m.medicine.id == med.id)
            .unwrap()
            .medicine
            .selling_price,
        300
    );
    assert!(c.pharmacy.set_medicine_price(med.id, -5, &actor).is_err());
    assert!(c
        .pharmacy
        .create_medicine(
            MedicineInput {
                code: "BAD1".into(),
                name: "Bad".into(),
                generic_name: None,
                strength: None,
                dosage_form: None,
                unit: None,
                selling_price: -1,
                drug_product_id: None,
                strength_mg: None,
                aliases: None,
                track_expiry: true,
            },
            &actor,
        )
        .is_err());
}

#[test]
fn medicine_update_changes_details_and_rejects_taken_code() {
    let (svc, actor, _encounter) = setup_encounter();
    let c = &svc.clinic;
    let input = |code: &str, name: &str, price: i64| MedicineInput {
        code: code.into(),
        name: name.into(),
        generic_name: Some("Amoxicillin".into()),
        strength: Some("500mg".into()),
        dosage_form: Some("Capsule".into()),
        unit: Some("capsule".into()),
        selling_price: price,
        drug_product_id: None,
        strength_mg: None,
        aliases: None,
        track_expiry: true,
    };
    let med = c.pharmacy.create_medicine(input("AMOX500", "Amoxicillin", 250), &actor).unwrap();
    c.pharmacy.create_medicine(input("PARA500", "Paracetamol", 300), &actor).unwrap();
    let updated = c
        .pharmacy
        .update_medicine(med.id, input("AMOX500C", "Amoxicillin capsules", 350), &actor)
        .unwrap();
    assert_eq!(updated.code, "AMOX500C");
    assert_eq!(updated.name, "Amoxicillin capsules");
    assert_eq!(updated.unit, "capsule");
    assert_eq!(updated.selling_price, 350);
    assert!(updated.is_active);
    // Keeping the same code is fine; taking another medicine's is not.
    assert!(c.pharmacy.update_medicine(med.id, input("AMOX500C", "Amoxicillin capsules", 350), &actor).is_ok());
    assert!(c.pharmacy.update_medicine(med.id, input("PARA500", "Amoxicillin capsules", 350), &actor).is_err());
    assert!(c.pharmacy.update_medicine(med.id, input("AMOX500C", "Amoxicillin capsules", -1), &actor).is_err());
}

#[test]
fn expired_batches_are_never_dispensed_and_zero_selling_price_is_rejected() {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;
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
                selling_price: 300,
                drug_product_id: None,
                strength_mg: None,
                aliases: None,
                track_expiry: true,
            },
            &actor,
        )
        .unwrap();
    // Bought stock must carry a selling price (else dispensing
    // would silently charge UGX 0).
    assert!(c
        .pharmacy
        .receive_stock(
            ReceiveStockInput {
                medicine_id: med.id,
                batch_number: "BAD".into(),
                expiry_date: Some("2027-01-01".into()),
                auto_batch_number: false,
                no_expiry_on_pack: false,
                purchase_price: 100,
                selling_price: 0,
                quantity: 5,
            },
            &actor,
        )
        .is_err());
    // An expired batch (earliest expiry, so FEFO would pick it
    // first) and a fresh batch.
    for (batch, expiry, selling) in [("EXP", "2020-01-01", 111), ("FRESH", "2027-12-31", 300)] {
        c.pharmacy
            .receive_stock(
                ReceiveStockInput {
                    medicine_id: med.id,
                    batch_number: batch.into(),
                    expiry_date: Some(expiry.into()),
                    auto_batch_number: false,
                    no_expiry_on_pack: false,
                    purchase_price: 100,
                    selling_price: selling,
                    quantity: 10,
                },
                &actor,
            )
            .unwrap();
    }
    // Stock counts dispensable (unexpired) units only.
    let listed = c.pharmacy.list_medicines(false, None, None, false).unwrap();
    assert_eq!(
        listed
            .iter()
            .find(|m| m.medicine.id == med.id)
            .unwrap()
            .quantity_remaining,
        10
    );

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
                    ..Default::default()
                }],
            },
            &actor,
        )
        .unwrap();
    c.pharmacy.dispense(rx.id, None, &actor, None).unwrap();

    // Charged from the fresh batch (300), never the expired one (111).
    let invoice = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    let charges: Vec<i64> = invoice
        .items
        .iter()
        .filter(|i| i.item_type == "MEDICINE")
        .map(|i| i.unit_price)
        .collect();
    assert_eq!(charges, vec![300]);
    let listed = c.pharmacy.list_medicines(false, None, None, false).unwrap();
    assert_eq!(
        listed
            .iter()
            .find(|m| m.medicine.id == med.id)
            .unwrap()
            .quantity_remaining,
        4
    );
}

#[test]
fn prescription_view_carries_visit_bill_state() {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;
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
                selling_price: 300,
                drug_product_id: None,
                strength_mg: None,
                aliases: None,
                track_expiry: true,
            },
            &actor,
        )
        .unwrap();
    c.pharmacy
        .receive_stock(
            ReceiveStockInput {
                medicine_id: med.id,
                batch_number: "B1".into(),
                expiry_date: Some("2027-01-01".into()),
                auto_batch_number: false,
                no_expiry_on_pack: false,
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
                    ..Default::default()
                }],
            },
            &actor,
        )
        .unwrap();
    let invoice = c.billing.ensure_invoice(encounter.id, &actor).unwrap();

    // Pending queue rows carry the visit bill so pharmacy can show
    // Paid / Unpaid before handover.
    let pending = c.pharmacy.list_pending().unwrap();
    let view = pending.iter().find(|v| v.prescription.id == rx.id).unwrap();
    assert_eq!(view.invoice_status.as_deref(), Some(invoice.invoice.status.as_str()));
    assert_eq!(view.invoice_balance, Some(invoice.balance));
    assert!(!view.has_billing_account);

    // Dispensing charges the bill; the view balance follows.
    c.pharmacy.dispense(rx.id, None, &actor, None).unwrap();
    let view = c.pharmacy.get_view(rx.id).unwrap();
    assert_eq!(view.invoice_balance, Some(invoice.balance + 1800));

    // Paying in full flips the view to a zero balance.
    let total = c.billing.get_invoice(invoice.invoice.id).unwrap().invoice.total;
    c.billing
        .record_payment(
            invoice.invoice.id,
            PaymentInput {
                amount: total,
                payment_method: "CASH".into(),
                reference_number: None,
            },
            &actor,
            Some("rx-view-pay"),
        )
        .unwrap();
    let view = c.pharmacy.get_view(rx.id).unwrap();
    assert_eq!(view.invoice_status.as_deref(), Some("PAID"));
    assert_eq!(view.invoice_balance, Some(0));
}

#[test]
fn undated_and_auto_batch_receipts_follow_fefo_and_reference_search_works() {
    let (svc, actor, encounter) = setup_encounter();
    let c = &svc.clinic;
    let med_input = |code: &str, name: &str, track_expiry: bool| MedicineInput {
        code: code.into(),
        name: name.into(),
        generic_name: None,
        strength: Some("500mg".into()),
        dosage_form: None,
        unit: None,
        selling_price: 300,
        drug_product_id: None,
        strength_mg: None,
        aliases: None,
        track_expiry,
    };
    let tracked = c
        .pharmacy
        .create_medicine(med_input("PARA500", "Paracetamol", true), &actor)
        .unwrap();
    let untracked = c
        .pharmacy
        .create_medicine(med_input("GLOVE1", "Gloves", false), &actor)
        .unwrap();
    assert!(tracked.track_expiry);
    assert!(!untracked.track_expiry);

    let recv = |medicine_id,
                batch: &str,
                auto: bool,
                expiry: Option<&str>,
                no_exp: bool,
                purchase: i64,
                selling: i64,
                qty: i64| {
        ReceiveStockInput {
            medicine_id,
            batch_number: batch.into(),
            auto_batch_number: auto,
            expiry_date: expiry.map(str::to_string),
            no_expiry_on_pack: no_exp,
            purchase_price: purchase,
            selling_price: selling,
            quantity: qty,
        }
    };

    // Neither batch nor auto-batch is still an error.
    assert!(c
        .pharmacy
        .receive_stock(
            recv(
                tracked.id,
                "",
                false,
                Some("2027-01-01"),
                false,
                100,
                301,
                10
            ),
            &actor
        )
        .is_err());

    // Undated receipts for a tracked medicine need no explicit flag;
    // auto batches are short internal numbers, unique and sequential.
    let auto1 = c
        .pharmacy
        .receive_stock(recv(tracked.id, "", true, None, false, 100, 301, 10), &actor)
        .unwrap();
    let auto2 = c
        .pharmacy
        .receive_stock(recv(tracked.id, "", true, None, false, 110, 302, 5), &actor)
        .unwrap();
    assert_eq!(auto1.expiry_date, None);
    let db = svc.db();
    let conn = db.lock().unwrap();
    let reason: Option<String> = conn
        .query_row(
            "SELECT reason FROM stock_movements WHERE batch_id = ?1",
            [auto1.id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(reason.as_deref(), Some("NO_EXPIRY_DATE_GIVEN"));
    drop(conn);
    let seq = |b: &str| b.strip_prefix("RCV").unwrap().parse::<i64>().unwrap();
    assert_eq!(auto1.batch_number.len(), 7);
    assert_eq!(seq(&auto2.batch_number), seq(&auto1.batch_number) + 1);

    // A month/year expiry as printed means the last day of the month.
    let printed = c
        .pharmacy
        .receive_stock(
            recv(
                tracked.id,
                "B2401",
                false,
                Some("12/2027"),
                false,
                120,
                300,
                20,
            ),
            &actor,
        )
        .unwrap();
    assert_eq!(printed.expiry_date.as_deref(), Some("2027-12-31"));

    // Untracked medicines receive undated without any flag.
    let gloves = c
        .pharmacy
        .receive_stock(
            recv(untracked.id, "G1", false, None, false, 50, 500, 7),
            &actor,
        )
        .unwrap();
    assert_eq!(gloves.expiry_date, None);

    let listed = c.pharmacy.list_medicines(false, None, None, false).unwrap();
    let tracked_row = listed.iter().find(|m| m.medicine.id == tracked.id).unwrap();
    assert_eq!(tracked_row.quantity_remaining, 35);
    assert_eq!(tracked_row.undated_quantity, 15);
    assert_eq!(tracked_row.nearest_expiry.as_deref(), Some("2027-12-31"));
    assert_eq!(tracked_row.last_purchase_price, Some(120));

    // FEFO: dated stock first, then the oldest undated batch.
    let rx = c
        .pharmacy
        .create_prescription(
            encounter.id,
            CreatePrescriptionInput {
                items: vec![PrescriptionItemInput {
                    medicine_id: tracked.id,
                    dose: "500mg".into(),
                    route: "oral".into(),
                    frequency: "BD".into(),
                    duration: "3 days".into(),
                    quantity: 25,
                    instructions: None,
                    ..Default::default()
                }],
            },
            &actor,
        )
        .unwrap();
    c.pharmacy.dispense(rx.id, None, &actor, None).unwrap();
    let invoice = c.billing.ensure_invoice(encounter.id, &actor).unwrap();
    let charges: Vec<i64> = invoice
        .items
        .iter()
        .filter(|i| i.item_type == "MEDICINE")
        .map(|i| i.unit_price)
        .collect();
    assert_eq!(charges, vec![300, 301]);
    let listed = c.pharmacy.list_medicines(false, None, None, false).unwrap();
    let tracked_row = listed.iter().find(|m| m.medicine.id == tracked.id).unwrap();
    assert_eq!(tracked_row.quantity_remaining, 10);
    assert_eq!(tracked_row.undated_quantity, 10);
    assert_eq!(tracked_row.nearest_expiry, None);

    // Reference search: brand alias and combination products.
    let hits = c.pharmacy.search_drug_reference("panadol").unwrap();
    assert!(hits
        .iter()
        .any(|h| h.brand.contains("Panadol") && h.generic_name.contains("paracetamol")));
    let hits = c.pharmacy.search_drug_reference("coartem").unwrap();
    assert!(hits
        .iter()
        .any(|h| h.generic_name.contains("artemether + lumefantrine")));
    assert!(c
        .pharmacy
        .search_drug_reference("nonexistentxyz")
        .unwrap()
        .is_empty());
}

#[test]
fn bulk_receipt_is_atomic_and_idempotent() {
    let (svc, actor, _encounter) = setup_encounter();
    let c = &svc.clinic;
    let med = c
        .pharmacy
        .create_medicine(
            MedicineInput {
                code: "PARA500".into(),
                name: "Paracetamol".into(),
                generic_name: None,
                strength: Some("500mg".into()),
                dosage_form: None,
                unit: None,
                selling_price: 300,
                drug_product_id: None,
                strength_mg: None,
                aliases: None,
                track_expiry: true,
            },
            &actor,
        )
        .unwrap();
    let line =
        |batch: &str, auto: bool, expiry: Option<&str>, no_exp: bool, qty: i64| ReceiveStockInput {
            medicine_id: med.id,
            batch_number: batch.into(),
            auto_batch_number: auto,
            expiry_date: expiry.map(str::to_string),
            no_expiry_on_pack: no_exp,
            purchase_price: 100,
            selling_price: 300,
            quantity: qty,
        };
    let bulk = |lines: Vec<ReceiveStockInput>| ReceiveStockBulkInput {
        reference: Some("DN-1042".into()),
        supplier: Some("Joint Medical Store".into()),
        lines,
    };

    // Empty receipt is refused.
    assert!(c
        .pharmacy
        .receive_stock_bulk(bulk(vec![]), &actor, None)
        .is_err());

    // One bad line (line 2: zero quantity, and no batch number)
    // rolls the whole receipt back — line 1 must not land.
    let err = c
        .pharmacy
        .receive_stock_bulk(
            bulk(vec![
                line("B1", false, Some("2028-01-01"), false, 10),
                line("", false, None, false, 0),
            ]),
            &actor,
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("line 2"), "{err}");
    let listed = c.pharmacy.list_medicines(false, None, None, false).unwrap();
    assert_eq!(
        listed
            .iter()
            .find(|m| m.medicine.id == med.id)
            .unwrap()
            .quantity_remaining,
        0
    );

    // The Generate preview peeks without consuming: the rolled-back
    // receipt above burned no batch number, and peeking twice agrees.
    assert_eq!(c.pharmacy.next_batch_number().unwrap(), "RCV0001");
    assert_eq!(c.pharmacy.next_batch_number().unwrap(), "RCV0001");

    // Good receipt: printed batch + auto/undated line, one GRN number.
    let view = c
        .pharmacy
        .receive_stock_bulk(
            bulk(vec![
                line("B2401", false, Some("2028-06-30"), false, 20),
                line("", true, None, true, 8),
            ]),
            &actor,
            Some("bulk-key-1"),
        )
        .unwrap();
    assert!(
        view.receipt.number.starts_with("GRN-"),
        "{}",
        view.receipt.number
    );
    assert_eq!(view.receipt.reference.as_deref(), Some("DN-1042"));
    assert_eq!(
        view.receipt.supplier.as_deref(),
        Some("Joint Medical Store")
    );
    assert_eq!(view.batches.len(), 2);
    assert!(view
        .batches
        .iter()
        .all(|b| b.receipt_id == Some(view.receipt.id)));
    assert!(view.batches[1].batch_number.starts_with("RCV"));
    let listed = c.pharmacy.list_medicines(false, None, None, false).unwrap();
    let row = listed.iter().find(|m| m.medicine.id == med.id).unwrap();
    assert_eq!(row.quantity_remaining, 28);
    assert_eq!(row.undated_quantity, 8);

    // Retry with the same idempotency key returns the same receipt.
    let retry = c
        .pharmacy
        .receive_stock_bulk(
            bulk(vec![line("B2401", false, Some("2028-06-30"), false, 20)]),
            &actor,
            Some("bulk-key-1"),
        )
        .unwrap();
    assert_eq!(retry.receipt.id, view.receipt.id);
    let listed = c.pharmacy.list_medicines(false, None, None, false).unwrap();
    assert_eq!(
        listed
            .iter()
            .find(|m| m.medicine.id == med.id)
            .unwrap()
            .quantity_remaining,
        28
    );
    // Exactly one auto batch was allocated by the posted receipt.
    assert_eq!(c.pharmacy.next_batch_number().unwrap(), "RCV0002");
}

#[test]
fn priced_only_lists_offered_items() {
    let (svc, actor, _encounter) = setup_encounter();
    let c = &svc.clinic;
    let med_input = |code: &str, price: i64| MedicineInput {
        code: code.into(),
        name: code.into(),
        generic_name: None,
        strength: None,
        dosage_form: None,
        unit: None,
        selling_price: price,
        drug_product_id: None,
        strength_mg: None,
        aliases: None,
        track_expiry: true,
    };
    let unpriced = c
        .pharmacy
        .create_medicine(med_input("FREE1", 0), &actor)
        .unwrap();
    let priced = c
        .pharmacy
        .create_medicine(med_input("SELL1", 500), &actor)
        .unwrap();

    let all = c.pharmacy.list_medicines(false, None, None, false).unwrap();
    assert!(all.iter().any(|m| m.medicine.id == unpriced.id));
    let offered = c.pharmacy.list_medicines(false, None, None, true).unwrap();
    assert!(offered.iter().any(|m| m.medicine.id == priced.id));
    assert!(!offered.iter().any(|m| m.medicine.id == unpriced.id));

    // Labs: seeded tests start unpriced (not offered) until priced.
    let malaria = c
        .laboratory
        .list_tests(true, None, Some("Malaria Parasite"), None, false)
        .unwrap()
        .into_iter()
        .find(|t| t.local_code == "LAB-MALARIA")
        .unwrap();
    let offered_labs = c
        .laboratory
        .list_tests(true, None, None, None, true)
        .unwrap();
    assert!(!offered_labs.iter().any(|t| t.id == malaria.id));
    c.laboratory
        .set_test_price(malaria.id, 3_000, &actor)
        .unwrap();
    let offered_labs = c
        .laboratory
        .list_tests(true, None, None, None, true)
        .unwrap();
    assert!(offered_labs.iter().any(|t| t.id == malaria.id));
}

#[test]
fn coded_result_accepts_detail_text() {
    let (svc, actor, invoice) = setup_invoice();
    let c = &svc.clinic;
    let encounter_id = invoice.invoice.encounter_id.unwrap();
    let malaria = c
        .laboratory
        .list_tests(true, None, Some("Malaria Parasite"), None, false)
        .unwrap()
        .into_iter()
        .find(|t| t.local_code == "LAB-MALARIA")
        .unwrap();
    c.laboratory
        .set_test_price(malaria.id, 3_000, &actor)
        .unwrap();
    let order = c
        .laboratory
        .create_order(
            CreateLabOrderInput {
                patient_id: invoice.invoice.patient_id,
                encounter_id: Some(encounter_id),
                test_ids: vec![malaria.id],
                priority: None,
                reason: None,
            },
            &actor,
            None,
        )
        .unwrap();
    let sample = c
        .laboratory
        .record_sample(
            order.id,
            SampleInput {
                specimen_type: Some("Blood".into()),
                tube_type: None,
                collected_at: None,
                received_at: None,
                condition: Some("ACCEPTABLE".into()),
            },
            &actor,
        )
        .unwrap();
    let enter = |code: &str, detail: Option<&str>| ResultInput {
        component_test_id: malaria.id,
        sample_id: Some(sample.id),
        value_numeric: None,
        value_text: detail.map(str::to_string),
        value_code: Some(code.into()),
    };

    // Coded value + free-text detail: code flags, detail rides along.
    let result = c
        .laboratory
        .enter_result(
            order.id,
            enter("Positive 2+", Some("2-3 mps, Pf trophozoites")),
            &actor,
        )
        .unwrap();
    assert_eq!(result.value_code.as_deref(), Some("Positive 2+"));
    assert_eq!(
        result.value_text.as_deref(),
        Some("2-3 mps, Pf trophozoites")
    );
    assert_eq!(result.flag_label, "Positive");

    // Detail is capped; the coded value itself stays list-enforced.
    assert!(c
        .laboratory
        .enter_result(
            order.id,
            enter("Positive 2+", Some(&"x".repeat(501))),
            &actor
        )
        .is_err());
    assert!(c
        .laboratory
        .enter_result(order.id, enter("2-3 mps", None), &actor)
        .is_err());
}

#[test]
fn lab_rejected_sample_blocks_results_and_charge_lands_once() {
    let (svc, actor, invoice) = setup_invoice();
    let c = &svc.clinic;
    let encounter_id = invoice.invoice.encounter_id.unwrap();
    let hb = c
        .laboratory
        .list_tests(true, None, Some("Haemoglobin"), None, false)
        .unwrap()
        .into_iter()
        .find(|t| t.local_code == "LAB-HB")
        .unwrap();
    c.laboratory.set_test_price(hb.id, 4_000, &actor).unwrap();
    let order = c
        .laboratory
        .create_order(
            CreateLabOrderInput {
                patient_id: invoice.invoice.patient_id,
                encounter_id: Some(encounter_id),
                test_ids: vec![hb.id],
                priority: None,
                reason: None,
            },
            &actor,
            None,
        )
        .unwrap();
    let sample = |condition: &str| SampleInput {
        specimen_type: Some("Blood".into()),
        tube_type: None,
        collected_at: None,
        received_at: None,
        condition: Some(condition.into()),
    };
    // No sample recorded yet: results are refused outright.
    assert!(c
        .laboratory
        .enter_result(
            order.id,
            ResultInput {
                component_test_id: hb.id,
                sample_id: None,
                value_numeric: Some(12.5),
                value_text: None,
                value_code: None,
            },
            &actor,
        )
        .is_err());
    let rejected = c
        .laboratory
        .record_sample(order.id, sample("REJECTED"), &actor)
        .unwrap();
    let enter = |sample_id| ResultInput {
        component_test_id: hb.id,
        sample_id: Some(sample_id),
        value_numeric: Some(12.5),
        value_text: None,
        value_code: None,
    };
    // Results against a rejected sample are refused.
    assert!(c
        .laboratory
        .enter_result(order.id, enter(rejected.id), &actor)
        .is_err());
    let good = c
        .laboratory
        .record_sample(order.id, sample("ACCEPTABLE"), &actor)
        .unwrap();
    c.laboratory
        .enter_result(order.id, enter(good.id), &actor)
        .unwrap();
    // Omitting the sample attaches the latest acceptable one.
    c.laboratory
        .enter_result(
            order.id,
            ResultInput {
                component_test_id: hb.id,
                sample_id: None,
                value_numeric: Some(13.0),
                value_text: None,
                value_code: None,
            },
            &actor,
        )
        .unwrap();

    // The lab fee landed at order time (per-service default): pay
    // the current balance in full, then verify — no double charge.
    let current = c.billing.get_invoice(invoice.invoice.id).unwrap();
    assert_eq!(current.invoice.total, 5_800);
    c.billing
        .record_payment(
            invoice.invoice.id,
            PaymentInput {
                amount: current.balance,
                payment_method: "CASH".into(),
                reference_number: None,
            },
            &actor,
            Some("pay-lab-audit"),
        )
        .unwrap();
    let view = c
        .laboratory
        .verify_order(
            order.id,
            VerifyLabOrderInput {
                comment: None,
                critical_notified_to: None,
            },
            &actor,
            Some("verify-audit"),
        )
        .unwrap();
    assert_eq!(view.order.status, "COMPLETED");
    assert!(view.order.charged_at.is_some());
    let after = c.billing.get_invoice(invoice.invoice.id).unwrap();
    assert_eq!(after.invoice.total, 5_800);
    assert_eq!(after.invoice.status, "PAID");
}

#[test]
fn prepaid_consultation_at_checkin_mode_setting_and_pending_lab_cancel() {
    let svc = Services::in_memory_lite();
    let c = &svc.clinic;
    c.users
        .bootstrap_admin(CreateUserInput {
            staff_id: None,
            username: "admin".into(),
            credential: "adminpass1".into(),
            role: "ADMIN".into(),
        })
        .unwrap();
    let login = c.users.login("admin", "adminpass1").unwrap();
    let actor = login.user.user_id.to_string();
    let patient = c.patients.create(patient_input(), &actor, None).unwrap();

    // Mode: absent setting defaults to per-service; invalid rejected.
    assert_eq!(c.billing.billing_mode().unwrap(), "per_service");
    assert!(c.billing.set_billing_mode("whenever", &actor).is_err());

    // Fee set before check-in: the queue entry opens the encounter
    // and its bill (prepaid consultation) right away.
    c.billing.set_consultation_fee(3_000, &actor).unwrap();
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
    let encounter_id = queue.encounter_id.expect("prepaid check-in opens encounter");
    let bill = c.billing.bill_for_encounter(encounter_id).unwrap().unwrap();
    assert_eq!(bill.invoice.total, 3_000);
    assert_eq!(bill.balance, 3_000);
    // The clinician's start reuses the prepaid encounter.
    let encounter = c.visits.start_queue(queue.id, &actor).unwrap();
    assert_eq!(encounter.id, encounter_id);

    // Lab fee lands at order time; the cashier cancels it before
    // any sample is received, and the stamp clears with it.
    let hb = c
        .laboratory
        .list_tests(true, None, Some("Haemoglobin"), None, false)
        .unwrap()
        .into_iter()
        .find(|t| t.local_code == "LAB-HB")
        .unwrap();
    c.laboratory.set_test_price(hb.id, 4_000, &actor).unwrap();
    let order = c
        .laboratory
        .create_order(
            CreateLabOrderInput {
                patient_id: patient.id,
                encounter_id: Some(encounter_id),
                test_ids: vec![hb.id],
                priority: None,
                reason: None,
            },
            &actor,
            None,
        )
        .unwrap();
    assert_eq!(
        c.billing.ensure_invoice(encounter_id, &actor).unwrap().invoice.total,
        7_000
    );
    let cancelled = c.billing.cancel_pending_lab_charge(order.id, &actor).unwrap();
    assert_eq!(cancelled.invoice.total, 3_000);
    assert!(c
        .laboratory
        .get_view(order.id)
        .unwrap()
        .order
        .charged_at
        .is_none());
    assert!(c.billing.cancel_pending_lab_charge(order.id, &actor).is_err());
}

#[test]
fn login_lockout_after_repeated_failures() {
    let svc = Services::in_memory_lite();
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

#[test]
fn archived_patient_is_hidden_not_deleted_and_cannot_queue() {
    let svc = Services::in_memory_lite();
    let c = &svc.clinic;
    let admin = c
        .users
        .bootstrap_admin(CreateUserInput {
            staff_id: None,
            username: "admin".into(),
            credential: "adminpass1".into(),
            role: "ADMIN".into(),
        })
        .unwrap();
    let actor = admin.id.to_string();

    let patient = c.patients.create(patient_input(), &actor, None).unwrap();
    assert!(patient.archived_at.is_none());
    assert_eq!(c.patients.list(None, false).unwrap().len(), 1);

    // Archive: hidden from default lists, still fetchable by id.
    let archived = c.patients.archive(patient.id, &actor).unwrap();
    assert!(archived.archived_at.is_some());
    assert!(c.patients.list(None, false).unwrap().is_empty());
    assert_eq!(c.patients.list(None, true).unwrap().len(), 1);
    assert!(c.patients.get(patient.id).unwrap().archived_at.is_some());

    // Double-archive is an error, and queueing is refused while archived.
    assert!(c.patients.archive(patient.id, &actor).is_err());
    assert!(c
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
        .is_err());

    // Restore brings the patient back to lists and queueing.
    let restored = c.patients.restore(patient.id, &actor).unwrap();
    assert!(restored.archived_at.is_none());
    assert_eq!(c.patients.list(None, false).unwrap().len(), 1);
    assert!(c.patients.restore(patient.id, &actor).is_err());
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
    assert_eq!(queue.patient_id, patient.id);
}

#[test]
fn patient_search_uses_fts_index_name_order_and_number() {
    let svc = Services::in_memory_lite();
    let c = &svc.clinic;
    let admin = c
        .users
        .bootstrap_admin(CreateUserInput {
            staff_id: None,
            username: "admin".into(),
            credential: "adminpass1".into(),
            role: "ADMIN".into(),
        })
        .unwrap();
    let actor = admin.id.to_string();

    let mut input = patient_input();
    input.phone = Some("0700123456".into());
    let patient = c.patients.create(input, &actor, None).unwrap();

    let names = |q: &str| -> Vec<String> {
        c.patients
            .list(Some(q), false)
            .unwrap()
            .iter()
            .map(|p| p.id.to_string())
            .collect()
    };
    // Name in either order, prefix, patient number, phone.
    assert_eq!(names("Amina Nakato"), vec![patient.id.to_string()]);
    assert_eq!(names("Nakato Amina"), vec![patient.id.to_string()]);
    assert_eq!(names("ami"), vec![patient.id.to_string()]);
    assert_eq!(names(&patient.patient_number), vec![patient.id.to_string()]);
    assert_eq!(names("0700123"), vec![patient.id.to_string()]);
    assert!(names("zebra").is_empty());
    // FTS operator words from users must not break the query.
    let _ = c.patients.list(Some("AND OR NOT"), false).unwrap();
    // Archived patients leave search results; restore brings them back.
    c.patients.archive(patient.id, &actor).unwrap();
    assert!(names("Amina").is_empty());
    assert_eq!(c.patients.list(Some("Amina"), true).unwrap().len(), 1);
    c.patients.restore(patient.id, &actor).unwrap();
    assert_eq!(names("Amina"), vec![patient.id.to_string()]);
}
