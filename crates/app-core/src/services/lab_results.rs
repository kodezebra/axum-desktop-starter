//! Result entry, verification (with critical-value gate and
//! invoice charging), amendments, and patient result/trend reads.
//! Flags and ranges are snapshotted from the catalogue at entry;
//! verified rows are immutable — corrections amend.

use crate::db::{billing_repo, lab_repo, lab_results_repo, lab_views_repo, patients_repo, support};
use crate::domain::billing::{status_for, InvoiceItem, INV_PAID};
use crate::domain::laboratory::*;
use crate::error::{AppError, Result};
use chrono::Utc;
use rusqlite::Connection;
use uuid::Uuid;

impl super::lab_service::LaboratoryService {
    /// (order item, component test) pairs a result may be entered
    /// against: panel items expand to their components.
    fn expanded_components(
        conn: &Connection,
        order_id: Uuid,
    ) -> Result<Vec<(LabOrderItem, LabTest)>> {
        let mut out = Vec::new();
        for item in lab_repo::list_order_items(conn, order_id)? {
            let test = lab_repo::require_test(conn, item.test_id)?;
            if test.is_panel {
                for comp in lab_repo::list_panel_components(conn, test.id)? {
                    out.push((item.clone(), comp));
                }
            } else {
                out.push((item, test));
            }
        }
        Ok(out)
    }

    fn validated_values(
        test: &LabTest,
        numeric: Option<f64>,
        text: Option<&str>,
        code: Option<&str>,
    ) -> Result<(Option<f64>, Option<String>, Option<String>)> {
        match test.value_type.as_str() {
            VALUE_NUMERIC => {
                let Some(v) = numeric.filter(|v| v.is_finite()) else {
                    return Err(AppError::validation(format!(
                        "enter a numeric result for {}",
                        test.display_name
                    )));
                };
                Ok((Some(v), None, None))
            }
            VALUE_CODED => {
                let raw = code
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        AppError::validation(format!("choose a result for {}", test.display_name))
                    })?;
                let canonical = if test.allowed_values.is_empty() {
                    raw.to_string()
                } else {
                    match test
                        .allowed_values
                        .iter()
                        .find(|a| a.eq_ignore_ascii_case(raw))
                    {
                        Some(a) => a.clone(),
                        None => {
                            return Err(AppError::validation(format!(
                                "'{raw}' is not an allowed result for {} (allowed: {})",
                                test.display_name,
                                test.allowed_values.join(", ")
                            )))
                        }
                    }
                };
                // Optional free-text detail alongside the coded value
                // (e.g. malaria "Positive 2+" + "2-3 mps, Pf
                // trophozoites"): the code keeps flagging/trending,
                // the detail carries what a list cannot enumerate.
                let detail = text.map(str::trim).filter(|s| !s.is_empty());
                if let Some(d) = detail {
                    if d.chars().count() > 500 {
                        return Err(AppError::validation(
                            "result detail must be at most 500 characters",
                        ));
                    }
                }
                Ok((None, detail.map(str::to_string), Some(canonical)))
            }
            _ => {
                let trimmed = text
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        AppError::validation(format!("write a result for {}", test.display_name))
                    })?;
                if trimmed.chars().count() > 5000 {
                    return Err(AppError::validation(
                        "result text must be at most 5000 characters",
                    ));
                }
                Ok((None, Some(trimmed.to_string()), None))
            }
        }
    }

    fn check_sample(
        conn: &Connection,
        order_id: Uuid,
        sample_id: Option<Uuid>,
    ) -> Result<Option<Uuid>> {
        match sample_id {
            // Results must attach to a recorded sample: with no explicit
            // sample, fall back to the latest acceptable one — and refuse
            // outright when the order has none yet.
            None => {
                let samples = lab_repo::list_samples_for_order(conn, order_id)?;
                match samples
                    .iter()
                    .rev()
                    .find(|s| s.condition != "REJECTED" && s.status != "REJECTED")
                {
                    Some(sample) => Ok(Some(sample.id)),
                    None => Err(AppError::validation(
                        "record a sample before entering results",
                    )),
                }
            }
            Some(id) => {
                let sample = lab_repo::get_sample(conn, id)?
                    .ok_or_else(|| AppError::not_found("lab sample not found"))?;
                if sample.order_id != order_id {
                    return Err(AppError::validation("sample does not belong to this order"));
                }
                if sample.condition == "REJECTED" || sample.status == "REJECTED" {
                    return Err(AppError::validation(
                        "sample was rejected — collect a new sample before entering results",
                    ));
                }
                Ok(Some(id))
            }
        }
    }

    pub fn enter_result(
        &self,
        order_id: Uuid,
        input: ResultInput,
        actor: &str,
    ) -> Result<LabResult> {
        if input.component_test_id == Uuid::nil() {
            return Err(AppError::validation("choose a test to enter a result for"));
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let order = lab_repo::require_order(&tx, order_id)?;
        if order.status != ORDER_ORDERED && order.status != ORDER_IN_PROGRESS {
            return Err(AppError::validation(format!(
                "order is {}, cannot enter results",
                order.status
            )));
        }
        let expanded = Self::expanded_components(&tx, order_id)?;
        let Some((item, test)) = expanded
            .iter()
            .find(|(_, t)| t.id == input.component_test_id)
        else {
            return Err(AppError::validation(
                "that test is not part of this lab order",
            ));
        };
        let item = item.clone();
        let test = test.clone();
        let sample_id = Self::check_sample(&tx, order_id, input.sample_id)?;
        let (numeric, text, code) = Self::validated_values(
            &test,
            input.value_numeric,
            input.value_text.as_deref(),
            input.value_code.as_deref(),
        )?;
        let (flag, flag_label) = compute_flag(&test, numeric, code.as_deref());
        let now = Utc::now();
        let existing = lab_results_repo::live_result_for_component(&tx, item.id, test.id)?;
        let result = match existing {
            Some(mut current) => {
                if current.status == RESULT_VERIFIED {
                    return Err(AppError::validation(
                        "result is already verified; amend it instead of editing",
                    ));
                }
                current.sample_id = sample_id;
                current.value_numeric = numeric;
                current.value_text = text;
                current.value_code = code;
                current.unit_snapshot = test.unit.clone();
                current.ref_low_snapshot = test.ref_low;
                current.ref_high_snapshot = test.ref_high;
                current.ref_text_snapshot = test.ref_text.clone();
                current.flag = flag;
                current.flag_label = flag_label;
                current.entered_by = Some(actor.to_string());
                current.updated_at = now;
                lab_results_repo::update_result(&tx, &current)?;
                current
            }
            None => {
                let fresh = LabResult {
                    id: Uuid::new_v4(),
                    order_id,
                    order_item_id: item.id,
                    patient_id: order.patient_id,
                    component_test_id: test.id,
                    sample_id,
                    display_name_snapshot: test.display_name.clone(),
                    value_numeric: numeric,
                    value_text: text,
                    value_code: code,
                    unit_snapshot: test.unit.clone(),
                    ref_low_snapshot: test.ref_low,
                    ref_high_snapshot: test.ref_high,
                    ref_text_snapshot: test.ref_text.clone(),
                    flag,
                    flag_label,
                    status: RESULT_PRELIMINARY.to_string(),
                    entered_by: Some(actor.to_string()),
                    verified_by: None,
                    verified_at: None,
                    supersedes_id: None,
                    amendment_reason: None,
                    created_at: now,
                    updated_at: now,
                };
                lab_results_repo::insert_result(&tx, &fresh)?;
                fresh
            }
        };
        if order.status == ORDER_ORDERED {
            lab_repo::set_order_status(&tx, order_id, ORDER_IN_PROGRESS)?;
        }
        support::audit(
            &tx,
            actor,
            "LAB_RESULT_ENTERED",
            "lab_result",
            &result.id.to_string(),
            Some(format!(
                "{} {}",
                order.order_number, result.display_name_snapshot
            )),
        )?;
        tx.commit()?;
        Ok(result)
    }

    /// Verify all preliminary results on the order. The order
    /// completes (and is charged to the encounter invoice) only
    /// when every ordered component has a verified result.
    pub fn verify_order(
        &self,
        order_id: Uuid,
        input: VerifyLabOrderInput,
        actor: &str,
        idempotency_key: Option<&str>,
    ) -> Result<LabOrderView> {
        let mut db = self.db.lock().expect("db lock poisoned");
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            if let Some(entity_id) = support::find_idempotency(&db, key)? {
                if let Ok(existing_id) = Uuid::parse_str(&entity_id) {
                    if let Some(view) = lab_views_repo::get_view(&db, existing_id)? {
                        return Ok(view);
                    }
                }
            }
        }
        let tx = db.transaction()?;
        let order = lab_repo::require_order(&tx, order_id)?;
        if order.status != ORDER_ORDERED && order.status != ORDER_IN_PROGRESS {
            return Err(AppError::validation(format!(
                "order is {}, cannot verify",
                order.status
            )));
        }
        let preliminary: Vec<LabResult> = lab_results_repo::list_results_for_order(&tx, order_id)?
            .into_iter()
            .filter(|r| r.status == RESULT_PRELIMINARY)
            .collect();
        if preliminary.is_empty() {
            return Err(AppError::validation(
                "enter at least one result before verifying",
            ));
        }
        let criticals: Vec<&LabResult> = preliminary
            .iter()
            .filter(|r| is_critical(&r.flag))
            .collect();
        let notified_to = input
            .critical_notified_to
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if !criticals.is_empty() && notified_to.is_none() {
            let names: Vec<String> = criticals
                .iter()
                .map(|r| format!("{} ({})", r.display_name_snapshot, r.flag))
                .collect();
            return Err(AppError::validation(format!(
                "critical result(s) {}: record who was notified before verifying",
                names.join(", ")
            )));
        }
        let now = Utc::now();
        let now_rfc = now.to_rfc3339();
        for r in &preliminary {
            lab_results_repo::set_result_verified(&tx, r.id, actor, &now_rfc)?;
        }
        // Complete only when every expanded component is verified.
        let verified = lab_results_repo::list_results_for_order(&tx, order_id)?
            .into_iter()
            .filter(|r| r.status == RESULT_VERIFIED)
            .map(|r| (r.order_item_id, r.component_test_id))
            .collect::<Vec<_>>();
        let required: Vec<(Uuid, Uuid)> = Self::expanded_components(&tx, order_id)?
            .iter()
            .map(|(item, test)| (item.id, test.id))
            .collect();
        let complete = !required.is_empty() && required.iter().all(|key| verified.contains(key));
        let comment = input
            .comment
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        // The charge posts only to an existing, unpaid encounter
        // invoice — and charged_at is stamped only when it actually
        // posts. With no invoice yet, or a PAID one, the order still
        // verifies (results must reach the clinician) but stays
        // unstamped: ensure_invoice backfills it when the invoice is
        // generated, and a PAID invoice surfaces it under Billing ->
        // Uncharged items for manual posting. Stamping without
        // posting would hide the charge from both paths.
        let encounter_invoice = match order.encounter_id {
            Some(encounter_id) => billing_repo::get_by_encounter(&tx, encounter_id)?,
            None => None,
        };
        let charge_blocked_by_paid_invoice = complete
            && order.charged_at.is_none()
            && matches!(
                encounter_invoice.as_ref(),
                Some(invoice) if invoice.status == INV_PAID
            );
        let will_post_charge = complete
            && order.charged_at.is_none()
            && matches!(
                encounter_invoice.as_ref(),
                Some(invoice) if invoice.status != INV_PAID
            );
        lab_repo::set_order_verified(
            &tx,
            order_id,
            if complete {
                ORDER_COMPLETED
            } else {
                ORDER_IN_PROGRESS
            },
            actor,
            &now_rfc,
            &comment,
            &notified_to,
            &notified_to.as_ref().map(|_| now_rfc.clone()),
            &if will_post_charge {
                Some(now_rfc.clone())
            } else {
                None
            },
        )?;

        // Post laboratory charges to the encounter invoice when
        // one already exists and is not PAID (dispensing pattern).
        // Invoices opened later backfill via ensure_invoice.
        if will_post_charge {
            if let Some(invoice) = encounter_invoice.as_ref() {
                let invoice_id = invoice.id;
                let discount = invoice.discount;
                let billing_account_id = invoice.billing_account_id;
                for charge in lab_views_repo::charges_for_order(&tx, order_id)? {
                    billing_repo::insert_item(
                        &tx,
                        &InvoiceItem {
                            id: Uuid::new_v4(),
                            invoice_id,
                            description: charge.description,
                            item_type: "LABORATORY".to_string(),
                            reference_id: Some(charge.reference_id),
                            quantity: 1,
                            unit_price: charge.unit_price,
                            total: charge.unit_price,
                        },
                    )?;
                }
                let items_now = billing_repo::list_items(&tx, invoice_id)?;
                let subtotal: i64 = items_now.iter().map(|i| i.total).sum();
                let total = subtotal - discount;
                let paid = billing_repo::paid_sum(&tx, invoice_id)?;
                billing_repo::set_totals(
                    &tx,
                    invoice_id,
                    subtotal,
                    total,
                    &status_for(total, paid),
                )?;
                if let Some(account_id) = billing_account_id {
                    super::accounts_service::apply_unallocated_credit(&tx, account_id, actor)?;
                }
            }
        }

        support::audit(
            &tx,
            actor,
            "LAB_ORDER_VERIFIED",
            "lab_order",
            &order_id.to_string(),
            Some(format!(
                "{} ({} verified, complete={complete}, charge_blocked={charge_blocked_by_paid_invoice})",
                order.order_number,
                preliminary.len()
            )),
        )?;
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            support::store_idempotency(&tx, key, &order_id.to_string())?;
        }
        let view = lab_views_repo::get_view(&tx, order_id)?
            .ok_or_else(|| AppError::not_found("lab order not found"))?;
        tx.commit()?;
        Ok(view)
    }

    /// Amend a verified result: creates a new VERIFIED row and
    /// marks the original AMENDED. The original is never edited.
    pub fn amend_result(
        &self,
        result_id: Uuid,
        input: AmendResultInput,
        actor: &str,
    ) -> Result<LabResult> {
        let reason = input.reason.trim().to_string();
        if reason.is_empty() || reason.chars().count() > 500 {
            return Err(AppError::validation(
                "an amendment reason is required (max 500 characters)",
            ));
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let old = lab_results_repo::require_result(&tx, result_id)?;
        if old.status != RESULT_VERIFIED {
            return Err(AppError::validation(
                "only a verified result can be amended",
            ));
        }
        let test = lab_repo::require_test(&tx, old.component_test_id)?;
        let (numeric, text, code) = Self::validated_values(
            &test,
            input.value_numeric,
            input.value_text.as_deref(),
            input.value_code.as_deref(),
        )?;
        let sample_id = match input.sample_id {
            Some(id) => Some(Self::check_sample(&tx, old.order_id, Some(id))?.unwrap()),
            None => old.sample_id,
        };
        let (flag, flag_label) = compute_flag(&test, numeric, code.as_deref());
        let now = Utc::now();
        let amended = LabResult {
            id: Uuid::new_v4(),
            order_id: old.order_id,
            order_item_id: old.order_item_id,
            patient_id: old.patient_id,
            component_test_id: old.component_test_id,
            sample_id,
            display_name_snapshot: old.display_name_snapshot.clone(),
            value_numeric: numeric,
            value_text: text,
            value_code: code,
            unit_snapshot: test.unit.clone(),
            ref_low_snapshot: test.ref_low,
            ref_high_snapshot: test.ref_high,
            ref_text_snapshot: test.ref_text.clone(),
            flag,
            flag_label,
            status: RESULT_VERIFIED.to_string(),
            entered_by: Some(actor.to_string()),
            verified_by: Some(actor.to_string()),
            verified_at: Some(now),
            supersedes_id: Some(old.id),
            amendment_reason: Some(reason.clone()),
            created_at: now,
            updated_at: now,
        };
        lab_results_repo::insert_result(&tx, &amended)?;
        lab_results_repo::set_result_status(&tx, old.id, RESULT_AMENDED)?;
        support::audit(
            &tx,
            actor,
            "LAB_RESULT_AMENDED",
            "lab_result",
            &amended.id.to_string(),
            Some(format!("{}: {reason}", old.id)),
        )?;
        tx.commit()?;
        Ok(amended)
    }

    /// Patient flowsheet source rows (verified only by default).
    pub fn patient_results(&self, patient_id: Uuid, verified_only: bool) -> Result<Vec<LabResult>> {
        let db = self.db.lock().expect("db lock poisoned");
        patients_repo::require(&db, patient_id)?;
        lab_results_repo::list_patient_results(&db, patient_id, verified_only)
    }

    /// Chronological verified values for one test (trend view).
    pub fn trend(&self, patient_id: Uuid, component_test_id: Uuid) -> Result<Vec<LabResult>> {
        let db = self.db.lock().expect("db lock poisoned");
        patients_repo::require(&db, patient_id)?;
        let mut rows = lab_results_repo::list_patient_results(&db, patient_id, true)?;
        rows.retain(|r| r.component_test_id == component_test_id);
        Ok(rows)
    }
}
