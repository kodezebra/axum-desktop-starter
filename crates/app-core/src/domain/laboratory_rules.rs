//! Validation and flag rules for laboratory tests/results.
//! Split from `laboratory` (types/constants) so each file keeps
//! one responsibility; re-exported there for callers.

use crate::domain::laboratory::{
    CreateLabOrderInput, LabTest, LabTestInput, FLAG_ABNORMAL, FLAG_CRITICAL_HIGH,
    FLAG_CRITICAL_LOW, FLAG_HIGH, FLAG_LOW, FLAG_NEGATIVE, FLAG_NORMAL, FLAG_POSITIVE, PRIORITIES,
    VALUE_CODED, VALUE_NUMERIC, VALUE_PANEL, VALUE_TYPES,
};
use crate::error::{AppError, Result};
use uuid::Uuid;

fn clean_required(value: &str, field: &str, max: usize) -> Result<String> {
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        return Err(AppError::validation(format!("{field} is required")));
    }
    if trimmed.chars().count() > max {
        return Err(AppError::validation(format!(
            "{field} must be at most {max} characters"
        )));
    }
    Ok(trimmed)
}

fn clean_optional(value: &Option<String>, max: usize) -> Result<Option<String>> {
    match value {
        None => Ok(None),
        Some(text) => {
            let trimmed = text.trim().to_string();
            if trimmed.is_empty() {
                Ok(None)
            } else if trimmed.chars().count() > max {
                Err(AppError::validation(format!(
                    "field must be at most {max} characters"
                )))
            } else {
                Ok(Some(trimmed))
            }
        }
    }
}

fn clean_values(values: &[String], field: &str) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() > 60 {
            return Err(AppError::validation(format!(
                "{field} value must be at most 60 characters"
            )));
        }
        if !out.iter().any(|v| v.eq_ignore_ascii_case(&trimmed)) {
            out.push(trimmed);
        }
    }
    Ok(out)
}

/// Quick-comment phrases for a test: trimmed, de-duplicated,
/// at most 12 phrases of at most 160 characters each.
fn clean_quick_comments(values: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() > 160 {
            return Err(AppError::validation(
                "quick comment must be at most 160 characters",
            ));
        }
        if !out.iter().any(|v| v.eq_ignore_ascii_case(&trimmed)) {
            out.push(trimmed);
        }
    }
    if out.len() > 12 {
        return Err(AppError::validation(
            "a test can have at most 12 quick comments",
        ));
    }
    Ok(out)
}

/// Validate/normalize a (possibly custom, possibly LOINC-less) test
/// definition. Only the display name is truly required.
pub fn validate_lab_test(input: &LabTestInput) -> Result<LabTestInput> {
    let value_type = input
        .value_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(VALUE_NUMERIC)
        .to_uppercase();
    if !VALUE_TYPES.contains(&value_type.as_str()) {
        return Err(AppError::validation(format!(
            "result type must be one of {}",
            VALUE_TYPES.join(", ")
        )));
    }
    if let (Some(lo), Some(hi)) = (input.ref_low, input.ref_high) {
        if lo > hi {
            return Err(AppError::validation("normal range low cannot exceed high"));
        }
    }
    if let (Some(lo), Some(hi)) = (input.critical_low, input.critical_high) {
        if lo > hi {
            return Err(AppError::validation(
                "critical range low cannot exceed high",
            ));
        }
    }
    if input.price_ugx < 0 {
        return Err(AppError::validation("price cannot be negative"));
    }
    let allowed = clean_values(&input.allowed_values, "allowed")?;
    let normal = clean_values(&input.normal_values, "normal")?;
    let quick_comments = clean_quick_comments(&input.quick_comments)?;
    if value_type == VALUE_CODED {
        if allowed.is_empty() {
            return Err(AppError::validation(
                "a choice-type test needs at least one allowed value",
            ));
        }
        for value in &normal {
            if !allowed.iter().any(|a| a.eq_ignore_ascii_case(value)) {
                return Err(AppError::validation(format!(
                    "normal value '{value}' is not one of the allowed values"
                )));
            }
        }
    }
    if value_type == VALUE_PANEL && input.component_ids.is_empty() {
        return Err(AppError::validation(
            "a panel needs at least one component test",
        ));
    }
    Ok(LabTestInput {
        display_name: clean_required(&input.display_name, "test name", 200)?,
        synonyms: clean_optional(&input.synonyms, 500)?,
        category: Some(clean_optional(&input.category, 80)?.unwrap_or_else(|| "Other".to_string())),
        specimen_type: Some(
            clean_optional(&input.specimen_type, 60)?.unwrap_or_else(|| "Blood".to_string()),
        ),
        tube_type: clean_optional(&input.tube_type, 60)?,
        loinc_code: clean_optional(&input.loinc_code, 30)?,
        value_type: Some(value_type.clone()),
        unit: clean_optional(&input.unit, 30)?,
        ref_low: input.ref_low,
        ref_high: input.ref_high,
        ref_text: clean_optional(&input.ref_text, 300)?,
        critical_low: input.critical_low,
        critical_high: input.critical_high,
        allowed_values: if value_type == VALUE_CODED {
            allowed
        } else {
            Vec::new()
        },
        normal_values: if value_type == VALUE_CODED {
            normal
        } else {
            Vec::new()
        },
        plain_explanation: clean_optional(&input.plain_explanation, 300)?,
        quick_comments,
        price_ugx: input.price_ugx,
        component_ids: input.component_ids.clone(),
    })
}

/// Validate/normalize an order; returns the deduplicated test ids
/// and canonical priority.
pub fn validate_lab_order(input: &CreateLabOrderInput) -> Result<(Vec<Uuid>, String)> {
    if input.test_ids.is_empty() {
        return Err(AppError::validation("choose at least one test to order"));
    }
    let priority = input
        .priority
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("ROUTINE")
        .to_uppercase();
    if !PRIORITIES.contains(&priority.as_str()) {
        return Err(AppError::validation(format!(
            "priority must be one of {}",
            PRIORITIES.join(", ")
        )));
    }
    if let Some(reason) = &input.reason {
        if reason.trim().chars().count() > 500 {
            return Err(AppError::validation(
                "reason must be at most 500 characters",
            ));
        }
    }
    let mut ids: Vec<Uuid> = Vec::new();
    for id in &input.test_ids {
        if !ids.contains(id) {
            ids.push(*id);
        }
    }
    Ok((ids, priority))
}

/// Compute the interpretation flag + plain-words label from the
/// snapshotted ranges/values of a test definition.
pub fn compute_flag(
    test: &LabTest,
    value_numeric: Option<f64>,
    value_code: Option<&str>,
) -> (String, String) {
    match test.value_type.as_str() {
        VALUE_NUMERIC => {
            let Some(v) = value_numeric else {
                return (String::new(), String::new());
            };
            if let Some(crit) = test.critical_low {
                if v < crit {
                    return (FLAG_CRITICAL_LOW.into(), "Dangerously low".into());
                }
            }
            if let Some(crit) = test.critical_high {
                if v > crit {
                    return (FLAG_CRITICAL_HIGH.into(), "Dangerously high".into());
                }
            }
            if let Some(lo) = test.ref_low {
                if v < lo {
                    return (FLAG_LOW.into(), "Lower than normal".into());
                }
            }
            if let Some(hi) = test.ref_high {
                if v > hi {
                    return (FLAG_HIGH.into(), "Higher than normal".into());
                }
            }
            if test.ref_low.is_some() || test.ref_high.is_some() {
                (FLAG_NORMAL.into(), "Within normal range".into())
            } else {
                (String::new(), String::new())
            }
        }
        VALUE_CODED => {
            let Some(code) = value_code.map(str::trim).filter(|s| !s.is_empty()) else {
                return (String::new(), String::new());
            };
            if test
                .normal_values
                .iter()
                .any(|n| n.eq_ignore_ascii_case(code))
            {
                (FLAG_NORMAL.into(), "Normal".into())
            } else if code.eq_ignore_ascii_case("positive")
                || code.to_lowercase().starts_with("positive")
            {
                (FLAG_POSITIVE.into(), "Positive".into())
            } else if code.eq_ignore_ascii_case("negative") {
                (FLAG_NEGATIVE.into(), "Negative".into())
            } else {
                (FLAG_ABNORMAL.into(), "Abnormal".into())
            }
        }
        _ => (String::new(), String::new()),
    }
}

pub fn is_critical(flag: &str) -> bool {
    flag == FLAG_CRITICAL_LOW || flag == FLAG_CRITICAL_HIGH
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn numeric_with_range() -> LabTest {
        LabTest {
            id: Uuid::nil(),
            local_code: "LAB-HB".into(),
            display_name: "Haemoglobin".into(),
            synonyms: None,
            category: "Hematology".into(),
            specimen_type: "Blood".into(),
            tube_type: None,
            loinc_code: Some("718-7".into()),
            value_type: VALUE_NUMERIC.into(),
            unit: Some("g/dL".into()),
            ref_low: Some(12.0),
            ref_high: Some(16.0),
            ref_text: None,
            critical_low: Some(7.0),
            critical_high: Some(20.0),
            allowed_values: vec![],
            normal_values: vec![],
            plain_explanation: None,
            quick_comments: vec![],
            price_ugx: 0,
            is_panel: false,
            is_component_only: false,
            is_active: true,
            is_seeded: true,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn custom_test_without_loinc_is_valid() {
        let cleaned = validate_lab_test(&LabTestInput {
            display_name: "  Widal Slide  ".into(),
            value_type: Some("coded".into()),
            allowed_values: vec!["Negative".into(), "Positive".into()],
            normal_values: vec!["negative".into()],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(cleaned.display_name, "Widal Slide");
        assert_eq!(cleaned.value_type.as_deref(), Some(VALUE_CODED));
        assert_eq!(cleaned.loinc_code, None);
        assert_eq!(cleaned.category.as_deref(), Some("Other"));
        assert_eq!(cleaned.specimen_type.as_deref(), Some("Blood"));
    }

    #[test]
    fn lab_test_validation_rejects_bad_definitions() {
        assert!(validate_lab_test(&LabTestInput::default()).is_err());
        assert!(validate_lab_test(&LabTestInput {
            display_name: "X".into(),
            value_type: Some("CODED".into()),
            allowed_values: vec!["Negative".into()],
            normal_values: vec!["Positive".into()],
            ..Default::default()
        })
        .is_err());
        assert!(validate_lab_test(&LabTestInput {
            display_name: "X".into(),
            ref_low: Some(10.0),
            ref_high: Some(5.0),
            ..Default::default()
        })
        .is_err());
        assert!(validate_lab_test(&LabTestInput {
            display_name: "X".into(),
            value_type: Some("PANEL".into()),
            ..Default::default()
        })
        .is_err());
    }

    #[test]
    fn numeric_flags_use_ranges_then_critical_limits() {
        let test = numeric_with_range();
        assert_eq!(compute_flag(&test, Some(13.0), None).0, "N");
        assert_eq!(compute_flag(&test, Some(9.8), None).0, "L");
        assert_eq!(compute_flag(&test, Some(17.0), None).0, "H");
        assert_eq!(compute_flag(&test, Some(6.5), None).0, "LL");
        assert_eq!(compute_flag(&test, Some(21.0), None).0, "HH");
        assert_eq!(compute_flag(&test, Some(9.8), None).1, "Lower than normal");
        assert!(is_critical("HH") && !is_critical("H"));
    }

    #[test]
    fn coded_flags_follow_normal_values() {
        let mut test = numeric_with_range();
        test.value_type = VALUE_CODED.into();
        test.normal_values = vec!["Negative".into()];
        assert_eq!(compute_flag(&test, None, Some("Negative")).0, "N");
        assert_eq!(compute_flag(&test, None, Some("Positive")).0, "POS");
        assert_eq!(compute_flag(&test, None, Some("Positive 2+")).0, "POS");
        assert_eq!(compute_flag(&test, None, Some("1+")).0, "A");
    }

    #[test]
    fn order_validation_dedupes_and_defaults_priority() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let (ids, priority) = validate_lab_order(&CreateLabOrderInput {
            patient_id: Uuid::new_v4(),
            test_ids: vec![a, b, a],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(ids, vec![a, b]);
        assert_eq!(priority, "ROUTINE");
        assert!(validate_lab_order(&CreateLabOrderInput::default()).is_err());
    }

    #[test]
    fn quick_comments_deduped_and_capped() {
        let cleaned = validate_lab_test(&LabTestInput {
            display_name: "Malaria Parasite (Thick Smear)".into(),
            quick_comments: vec![
                " Parasites seen. ".into(),
                "parasites seen.".into(),
                "No parasites seen.".into(),
            ],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            cleaned.quick_comments,
            vec!["Parasites seen.", "No parasites seen."]
        );
        assert!(validate_lab_test(&LabTestInput {
            display_name: "X".into(),
            quick_comments: vec!["y".repeat(161)],
            ..Default::default()
        })
        .is_err());
        let too_many: Vec<String> = (0..13).map(|i| format!("Phrase {i}")).collect();
        assert!(validate_lab_test(&LabTestInput {
            display_name: "X".into(),
            quick_comments: too_many,
            ..Default::default()
        })
        .is_err());
    }
}
