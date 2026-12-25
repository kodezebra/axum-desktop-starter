//! Multi-dimensional laboratory reference intervals: most specific row
//! wins, results resolve by patient age/sex, and removal is soft.

use app_core::domain::laboratory::LabTest;
use app_core::domain::reference::LabReferenceIntervalInput;
use app_core::Services;

fn hb_test(services: &Services) -> LabTest {
    services
        .clinic
        .laboratory
        .list_tests(false, None, Some("Haemoglobin"), Some(20), false)
        .unwrap()
        .into_iter()
        .find(|t| t.local_code == "LAB-HB")
        .expect("LAB-HB")
}

fn input(
    sex: Option<&str>,
    age: Option<(i64, i64)>,
    low: f64,
    high: f64,
    critical_low: Option<f64>,
) -> LabReferenceIntervalInput {
    LabReferenceIntervalInput {
        age_min_months: age.map(|a| a.0),
        age_max_months: age.map(|a| a.1),
        sex: sex.map(str::to_string),
        low: Some(low),
        high: Some(high),
        critical_low,
        unit: Some("g/dL".into()),
        ..Default::default()
    }
}

#[test]
fn most_specific_interval_wins_by_sex_and_age() {
    let services = Services::in_memory();
    let test = hb_test(&services);
    services
        .references
        .set_lab_interval(test.id, input(None, None, 12.0, 16.0, None), "user-1")
        .unwrap();
    services
        .references
        .set_lab_interval(test.id, input(Some("F"), Some((0, 24)), 11.0, 15.0, Some(5.0)), "user-1")
        .unwrap();

    let db = services.db();
    let conn = db.lock().unwrap();
    let resolve = |sex: &str, age: Option<i64>| {
        app_core::db::lab_interval_repo::resolve(&conn, &test, sex, age)
            .unwrap()
            .unwrap()
    };
    let female_infant = resolve("F", Some(6));
    assert_eq!(female_infant.low, Some(11.0));
    assert_eq!(female_infant.high, Some(15.0));
    assert_eq!(female_infant.critical_low, Some(5.0));
    assert_eq!(female_infant.unit.as_deref(), Some("g/dL"));
    // Full word sex matches the single-letter interval too.
    assert_eq!(resolve("FEMALE", Some(6)).low, Some(11.0));

    // Out of the age band, wrong sex, or unknown age: generic interval.
    for (sex, age) in [("F", Some(300)), ("M", Some(6)), ("F", None)] {
        let resolved = resolve(sex, age);
        assert_eq!(resolved.low, Some(12.0), "{sex} {age:?}");
        assert_eq!(resolved.high, Some(16.0));
    }
}

#[test]
fn deactivated_interval_is_kept_but_no_longer_resolved() {
    let services = Services::in_memory();
    let test = hb_test(&services);
    services
        .references
        .set_lab_interval(test.id, input(None, None, 12.0, 16.0, None), "user-1")
        .unwrap();
    let female = services
        .references
        .set_lab_interval(
            test.id,
            input(Some("F"), Some((0, 24)), 11.0, 15.0, None),
            "user-1",
        )
        .unwrap();

    assert!(services
        .references
        .deactivate_lab_interval(female.id, "user-1")
        .unwrap());
    assert_eq!(
        services
            .references
            .list_lab_intervals(test.id)
            .unwrap()
            .len(),
        1
    );
    // The row is kept for history.
    let db = services.db();
    let conn = db.lock().unwrap();
    let kept: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM lab_reference_intervals WHERE id = ?1 AND active = 0",
            [female.id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(kept, 1);
    let resolved = app_core::db::lab_interval_repo::resolve(&conn, &test, "F", Some(6))
        .unwrap()
        .unwrap();
    assert_eq!(resolved.low, Some(12.0));
}

#[test]
fn invalid_intervals_are_rejected() {
    let services = Services::in_memory();
    let test = hb_test(&services);
    let cases = [
        LabReferenceIntervalInput::default(),
        LabReferenceIntervalInput {
            low: Some(5.0),
            high: Some(1.0),
            ..Default::default()
        },
        LabReferenceIntervalInput {
            age_min_months: Some(10),
            age_max_months: Some(2),
            text: Some("positive".into()),
            ..Default::default()
        },
    ];
    for case in cases {
        let err = services
            .references
            .set_lab_interval(test.id, case, "user-1")
            .expect_err("invalid interval");
        assert!(matches!(err, app_core::AppError::Validation(_)), "{err:?}");
    }
}

#[test]
fn age_in_months_is_computed_from_date_of_birth() {
    assert!(app_core::db::lab_interval_repo::age_months("2000-01-01").unwrap() > 300);
    assert!(app_core::db::lab_interval_repo::age_months("not a date").is_none());
    assert!(app_core::db::lab_interval_repo::age_months("2999-01-01").is_none());
}
