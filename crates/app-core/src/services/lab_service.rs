//! Laboratory catalogue, orders, and specimen reception.
//! Result entry/verification lives in `lab_results.rs` (same
//! service, its own module, mirroring pharmacy/dispensing).

use crate::db::{billing_repo, lab_repo, lab_views_repo, patients_repo, support, visits_repo};
use crate::domain::billing::{status_for, InvoiceItem, BILLING_MODE_PER_SERVICE};
use crate::domain::clinical::ENCOUNTER_IN_PROGRESS;
use crate::domain::laboratory::*;
use crate::domain::numbering;
use crate::error::{AppError, Result};
use chrono::Utc;
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct LaboratoryService {
    pub(crate) db: Arc<Mutex<Connection>>,
}

/// Local code from a display name: "Blood Sugar (Random)" ->
/// "LAB-BLOOD-SUGAR-RANDOM" (truncated, suffixed on collision).
fn local_code_for(conn: &Connection, display_name: &str, sequence: usize) -> Result<String> {
    let mut slug = String::new();
    for ch in display_name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_uppercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    let base: String = slug
        .chars()
        .take(24)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string();
    let base = if base.is_empty() {
        "TEST".to_string()
    } else {
        base
    };
    let mut candidate = format!("LAB-{base}");
    let mut n = sequence;
    while lab_repo::get_test_by_code(conn, &candidate)?.is_some() {
        n += 1;
        candidate = format!("LAB-{base}-{n}");
    }
    Ok(candidate)
}

impl LaboratoryService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    /// Effective charge for an orderable test: its own price, or
    /// for a panel with no price of its own, the sum of components.
    pub(crate) fn effective_price(conn: &Connection, test: &LabTest) -> Result<i64> {
        if !test.is_panel || test.price_ugx > 0 {
            return Ok(test.price_ugx);
        }
        let mut total = 0;
        for comp in lab_repo::list_panel_components(conn, test.id)? {
            total += comp.price_ugx;
        }
        Ok(total)
    }

    /// Resolve panel components (must exist, be active, and not
    /// themselves be panels — no nesting in v1).
    fn resolve_panel_components(conn: &Connection, component_ids: &[Uuid]) -> Result<Vec<LabTest>> {
        let mut components: Vec<LabTest> = Vec::new();
        for id in component_ids {
            if components.iter().any(|c| c.id == *id) {
                continue;
            }
            let comp = lab_repo::require_test(conn, *id)?;
            if !comp.is_active {
                return Err(AppError::validation(format!(
                    "component test {} is archived — restore it or choose another part",
                    comp.display_name
                )));
            }
            if comp.is_panel {
                return Err(AppError::validation(
                    "panel components cannot themselves be panels",
                ));
            }
            components.push(comp);
        }
        Ok(components)
    }

    pub fn create_test(&self, input: LabTestInput, actor: &str) -> Result<LabTestDetail> {
        let cleaned = validate_lab_test(&input)?;
        let is_panel = cleaned.value_type.as_deref() == Some(VALUE_PANEL);
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let components = if is_panel {
            Self::resolve_panel_components(&tx, &cleaned.component_ids)?
        } else {
            Vec::new()
        };
        let code = local_code_for(&tx, &cleaned.display_name, 2)?;
        let test = LabTest {
            id: Uuid::new_v4(),
            local_code: code.clone(),
            display_name: cleaned.display_name.clone(),
            synonyms: cleaned.synonyms.clone(),
            category: cleaned
                .category
                .clone()
                .unwrap_or_else(|| "Other".to_string()),
            specimen_type: cleaned
                .specimen_type
                .clone()
                .unwrap_or_else(|| "Blood".to_string()),
            tube_type: cleaned.tube_type.clone(),
            loinc_code: cleaned.loinc_code.clone(),
            value_type: cleaned
                .value_type
                .clone()
                .unwrap_or_else(|| VALUE_NUMERIC.to_string()),
            unit: cleaned.unit.clone(),
            ref_low: cleaned.ref_low,
            ref_high: cleaned.ref_high,
            ref_text: cleaned.ref_text.clone(),
            critical_low: cleaned.critical_low,
            critical_high: cleaned.critical_high,
            allowed_values: cleaned.allowed_values.clone(),
            normal_values: cleaned.normal_values.clone(),
            plain_explanation: cleaned.plain_explanation.clone(),
            quick_comments: cleaned.quick_comments.clone(),
            price_ugx: cleaned.price_ugx,
            is_panel,
            is_component_only: false,
            is_active: true,
            is_seeded: false,
            created_at: Utc::now(),
        };
        lab_repo::insert_test(&tx, &test)?;
        if is_panel {
            lab_repo::insert_panel_items(&tx, test.id, &components)?;
        }
        support::audit(
            &tx,
            actor,
            "LAB_TEST_CREATED",
            "lab_test",
            &test.id.to_string(),
            Some(code),
        )?;
        let detail = lab_repo::get_test_detail(&tx, test.id)?
            .ok_or_else(|| AppError::not_found("lab test not found"))?;
        tx.commit()?;
        Ok(detail)
    }

    /// Edit a catalogue test (seeded or custom): price, ranges,
    /// names, components, etc. Local code, seeded flag, and
    /// created_at are preserved; existing order/invoice snapshots
    /// are untouched — new values apply to future orders.
    pub fn update_test(&self, id: Uuid, input: LabTestInput, actor: &str) -> Result<LabTestDetail> {
        let cleaned = validate_lab_test(&input)?;
        let is_panel = cleaned.value_type.as_deref() == Some(VALUE_PANEL);
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let existing = lab_repo::require_test(&tx, id)?;
        let components = if is_panel {
            Self::resolve_panel_components(&tx, &cleaned.component_ids)?
        } else {
            Vec::new()
        };
        let updated = LabTest {
            id: existing.id,
            local_code: existing.local_code.clone(),
            display_name: cleaned.display_name.clone(),
            synonyms: cleaned.synonyms.clone(),
            category: cleaned
                .category
                .clone()
                .unwrap_or_else(|| "Other".to_string()),
            specimen_type: cleaned
                .specimen_type
                .clone()
                .unwrap_or_else(|| "Blood".to_string()),
            tube_type: cleaned.tube_type.clone(),
            loinc_code: cleaned.loinc_code.clone(),
            value_type: cleaned
                .value_type
                .clone()
                .unwrap_or_else(|| VALUE_NUMERIC.to_string()),
            unit: cleaned.unit.clone(),
            ref_low: cleaned.ref_low,
            ref_high: cleaned.ref_high,
            ref_text: cleaned.ref_text.clone(),
            critical_low: cleaned.critical_low,
            critical_high: cleaned.critical_high,
            allowed_values: cleaned.allowed_values.clone(),
            normal_values: cleaned.normal_values.clone(),
            plain_explanation: cleaned.plain_explanation.clone(),
            quick_comments: cleaned.quick_comments.clone(),
            price_ugx: cleaned.price_ugx,
            is_panel,
            is_component_only: false,
            is_active: existing.is_active,
            is_seeded: existing.is_seeded,
            created_at: existing.created_at,
        };
        lab_repo::update_test(&tx, &updated)?;
        lab_repo::delete_panel_items(&tx, id)?;
        if is_panel {
            lab_repo::insert_panel_items(&tx, id, &components)?;
        }
        support::audit(
            &tx,
            actor,
            "LAB_TEST_UPDATED",
            "lab_test",
            &id.to_string(),
            Some(existing.local_code.clone()),
        )?;
        let detail = lab_repo::get_test_detail(&tx, id)?
            .ok_or_else(|| AppError::not_found("lab test not found"))?;
        tx.commit()?;
        Ok(detail)
    }

    /// Change only a catalogue test's price. Future orders snapshot
    /// the new price; existing orders/invoices are untouched.
    pub fn set_test_price(&self, id: Uuid, price_ugx: i64, actor: &str) -> Result<LabTestDetail> {
        if price_ugx < 0 {
            return Err(AppError::validation("price cannot be negative"));
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let existing = lab_repo::require_test(&tx, id)?;
        lab_repo::set_test_price(&tx, id, price_ugx)?;
        support::audit(
            &tx,
            actor,
            "LAB_TEST_PRICE_UPDATED",
            "lab_test",
            &id.to_string(),
            Some(format!("{} {}", existing.local_code, price_ugx)),
        )?;
        let detail = lab_repo::get_test_detail(&tx, id)?
            .ok_or_else(|| AppError::not_found("lab test not found"))?;
        tx.commit()?;
        Ok(detail)
    }

    /// Remove a catalogue test created by mistake (soft-hide, never
    /// delete): it vanishes from the catalogue and ordering, while
    /// existing orders, results, and invoice snapshots stay intact.
    pub fn archive_test(&self, id: Uuid, actor: &str) -> Result<LabTestDetail> {
        self.set_test_active(id, actor, false)
    }

    /// Undo a removal (mistaken archive): the test returns to the
    /// catalogue and ordering exactly as it was.
    pub fn restore_test(&self, id: Uuid, actor: &str) -> Result<LabTestDetail> {
        self.set_test_active(id, actor, true)
    }

    fn set_test_active(&self, id: Uuid, actor: &str, active: bool) -> Result<LabTestDetail> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let existing = lab_repo::require_test(&tx, id)?;
        if existing.is_active == active {
            return Err(AppError::validation(if active {
                "test is not removed"
            } else {
                "test is already removed"
            }));
        }
        lab_repo::set_test_active(&tx, id, active)?;
        support::audit(
            &tx,
            actor,
            if active {
                "LAB_TEST_RESTORED"
            } else {
                "LAB_TEST_ARCHIVED"
            },
            "lab_test",
            &id.to_string(),
            Some(existing.local_code.clone()),
        )?;
        let detail = lab_repo::get_test_detail(&tx, id)?
            .ok_or_else(|| AppError::not_found("lab test not found"))?;
        tx.commit()?;
        Ok(detail)
    }

    pub fn list_tests(
        &self,
        active_only: bool,
        category: Option<&str>,
        query: Option<&str>,
        limit: Option<usize>,
        priced_only: bool,
    ) -> Result<Vec<LabTest>> {
        let db = self.db.lock().expect("db lock poisoned");
        lab_repo::list_tests(&db, active_only, category, query, limit, priced_only)
    }

    pub fn get_test(&self, id: Uuid) -> Result<LabTestDetail> {
        let db = self.db.lock().expect("db lock poisoned");
        lab_repo::get_test_detail(&db, id)?.ok_or_else(|| AppError::not_found("lab test not found"))
    }

    pub fn create_order(
        &self,
        input: CreateLabOrderInput,
        actor: &str,
        idempotency_key: Option<&str>,
    ) -> Result<LabOrder> {
        let (test_ids, priority) = validate_lab_order(&input)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            if let Some(entity_id) = support::find_idempotency(&db, key)? {
                if let Ok(order_id) = Uuid::parse_str(&entity_id) {
                    if let Some(order) = lab_repo::get_order(&db, order_id)? {
                        return Ok(order);
                    }
                }
            }
        }
        let tx = db.transaction()?;
        let patient_id = match input.encounter_id {
            Some(encounter_id) => {
                let encounter = visits_repo::require_encounter(&tx, encounter_id)?;
                if encounter.status != ENCOUNTER_IN_PROGRESS {
                    return Err(AppError::validation("encounter is closed"));
                }
                if input.patient_id != Uuid::nil() && input.patient_id != encounter.patient_id {
                    return Err(AppError::validation("patient does not match the encounter"));
                }
                encounter.patient_id
            }
            None => {
                patients_repo::require(&tx, input.patient_id)?;
                input.patient_id
            }
        };
        let mut tests: Vec<LabTest> = Vec::new();
        for id in &test_ids {
            let test = lab_repo::require_test(&tx, *id)?;
            if !test.is_active {
                return Err(AppError::validation(format!(
                    "test {} is inactive",
                    test.display_name
                )));
            }
            tests.push(test);
        }
        let basic = numbering::today_basic();
        let seq = support::next_number(&tx, &format!("lab_order:{basic}"))?;
        let order = LabOrder {
            id: Uuid::new_v4(),
            order_number: numbering::format_lab_order(&basic, seq as u64),
            patient_id,
            encounter_id: input.encounter_id,
            ordered_by: Some(actor.to_string()),
            reason: input
                .reason
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            priority,
            status: ORDER_ORDERED.to_string(),
            comment: None,
            critical_notified_to: None,
            critical_notified_at: None,
            verified_by: None,
            verified_at: None,
            charged_at: None,
            created_at: Utc::now(),
        };
        lab_repo::insert_order(&tx, &order)?;
        let mut prices: Vec<i64> = Vec::new();
        for (i, test) in tests.iter().enumerate() {
            let price = Self::effective_price(&tx, test)?;
            prices.push(price);
            lab_repo::insert_order_item(
                &tx,
                &LabOrderItem {
                    id: Uuid::new_v4(),
                    order_id: order.id,
                    test_id: test.id,
                    display_name_snapshot: test.display_name.clone(),
                    local_code_snapshot: test.local_code.clone(),
                    category_snapshot: Some(test.category.clone()),
                    specimen_type_snapshot: Some(test.specimen_type.clone()),
                    tube_type_snapshot: test.tube_type.clone(),
                    price_snapshot: price,
                    sort_order: i as i64,
                },
            )?;
        }
        // Per-service mode: the lab fee lands on the encounter bill
        // at order time (prices just snapshotted above), so the
        // cashier can collect before the sample is taken. The
        // charged_at stamp then stops verification double-posting;
        // checkout mode still charges on completion.
        if let Some(encounter_id) = input.encounter_id {
            if crate::services::billing_service::BillingService::billing_mode_with(&tx)?
                == BILLING_MODE_PER_SERVICE
            {
                let detail = crate::services::billing_service::BillingService::ensure_invoice_with(
                    &tx,
                    encounter_id,
                    actor,
                )?;
                let mut charged_total: i64 = 0;
                for (test, price) in tests.iter().zip(prices.iter()) {
                    if *price <= 0 {
                        continue;
                    }
                    billing_repo::insert_item(
                        &tx,
                        &InvoiceItem {
                            id: Uuid::new_v4(),
                            invoice_id: detail.invoice.id,
                            description: format!(
                                "{} ({}) — {}",
                                test.display_name, test.local_code, order.order_number
                            ),
                            item_type: "LABORATORY".to_string(),
                            reference_id: Some(order.id.to_string()),
                            quantity: 1,
                            unit_price: *price,
                            total: *price,
                        },
                    )?;
                    charged_total += price;
                }
                if charged_total > 0 {
                    billing_repo::mark_lab_order_charged(
                        &tx,
                        order.id,
                        &Utc::now().to_rfc3339(),
                    )?;
                    let items = billing_repo::list_items(&tx, detail.invoice.id)?;
                    let subtotal: i64 = items.iter().map(|i| i.total).sum();
                    let total = subtotal - detail.invoice.discount;
                    let paid = billing_repo::paid_sum(&tx, detail.invoice.id)?;
                    billing_repo::set_totals(
                        &tx,
                        detail.invoice.id,
                        subtotal,
                        total,
                        &status_for(total, paid),
                    )?;
                    if let Some(account_id) = detail.invoice.billing_account_id {
                        crate::services::accounts_service::apply_unallocated_credit(
                            &tx, account_id, actor,
                        )?;
                    }
                    support::audit(
                        &tx,
                        actor,
                        "LAB_ORDER_CHARGED",
                        "lab_order",
                        &order.id.to_string(),
                        Some(format!(
                            "{} {} -> {}",
                            order.order_number, charged_total, detail.invoice.invoice_number
                        )),
                    )?;
                }
            }
        }
        support::audit(
            &tx,
            actor,
            "LAB_ORDER_CREATED",
            "lab_order",
            &order.id.to_string(),
            Some(order.order_number.clone()),
        )?;
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            support::store_idempotency(&tx, key, &order.id.to_string())?;
        }
        tx.commit()?;
        Ok(order)
    }

    /// Cancel an order that has not reached the lab yet (no sample or
    /// results). Removes any still-unpaid pending lab charge and records
    /// the reason in the audit log; verified/paid work is never touched.
    pub fn cancel_order(&self, id: Uuid, reason: &str, actor: &str) -> Result<LabOrder> {
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(AppError::validation("a reason is required to cancel an order"));
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let order = lab_repo::require_order(&tx, id)?;
        if order.status != ORDER_ORDERED {
            return Err(AppError::validation(
                "only an order with no sample or results can be cancelled",
            ));
        }
        // Remove a pending lab charge if one was added to the visit bill.
        if let Some(encounter_id) = order.encounter_id {
            if let Some(invoice) = billing_repo::get_by_encounter(&tx, encounter_id)? {
                let reference = id.to_string();
                let items = billing_repo::list_items(&tx, invoice.id)?;
                let pending_total: i64 = items
                    .iter()
                    .filter(|i| i.reference_id.as_deref() == Some(reference.as_str()))
                    .map(|i| i.total)
                    .sum();
                if pending_total > 0 {
                    let paid = billing_repo::paid_sum(&tx, invoice.id)?;
                    if paid > invoice.total - pending_total {
                        return Err(AppError::validation(
                            "lab fee already collected — void the payment first (refund), then cancel the charge",
                        ));
                    }
                    billing_repo::delete_items_referencing(&tx, &reference)?;
                    let remaining = billing_repo::list_items(&tx, invoice.id)?;
                    let subtotal: i64 = remaining.iter().map(|i| i.total).sum();
                    let total = subtotal - invoice.discount;
                    billing_repo::set_totals(&tx, invoice.id, subtotal, total, &status_for(total, paid))?;
                }
            }
        }
        lab_repo::clear_order_charged(&tx, id)?;
        lab_repo::set_order_status(&tx, id, ORDER_CANCELLED)?;
        support::audit(
            &tx,
            actor,
            "LAB_ORDER_CANCELLED",
            "lab_order",
            &id.to_string(),
            Some(format!("{} — {}", order.order_number, reason)),
        )?;
        let updated = lab_repo::require_order(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Lite worklist rows (single query, no per-order expansion).
    pub fn list_orders(
        &self,
        status: Option<&str>,
        patient_id: Option<Uuid>,
    ) -> Result<Vec<LabOrderSummary>> {
        let db = self.db.lock().expect("db lock poisoned");
        lab_views_repo::list_order_summaries(&db, status, patient_id)
    }

    pub fn get_view(&self, id: Uuid) -> Result<LabOrderView> {
        let db = self.db.lock().expect("db lock poisoned");
        lab_views_repo::get_view(&db, id)?.ok_or_else(|| AppError::not_found("lab order not found"))
    }

    /// Record a received specimen against an order (accessioning).
    pub fn record_sample(
        &self,
        order_id: Uuid,
        input: SampleInput,
        actor: &str,
    ) -> Result<LabSample> {
        let condition = input
            .condition
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("ACCEPTABLE")
            .to_uppercase();
        if !SAMPLE_CONDITIONS.contains(&condition.as_str()) {
            return Err(AppError::validation(format!(
                "sample condition must be one of {}",
                SAMPLE_CONDITIONS.join(", ")
            )));
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let order = lab_repo::require_order(&tx, order_id)?;
        if order.status != ORDER_ORDERED && order.status != ORDER_IN_PROGRESS {
            return Err(AppError::validation(format!(
                "order is {}, cannot receive a sample",
                order.status
            )));
        }
        let items = lab_repo::list_order_items(&tx, order_id)?;
        let specimen_type = input
            .specimen_type
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| items.first().and_then(|i| i.specimen_type_snapshot.clone()))
            .unwrap_or_else(|| "Blood".to_string());
        let tube_type = input
            .tube_type
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| items.first().and_then(|i| i.tube_type_snapshot.clone()));
        let basic = numbering::today_basic();
        let seq = support::next_number(&tx, &format!("lab_accession:{basic}"))?;
        let now = Utc::now();
        let sample = LabSample {
            id: Uuid::new_v4(),
            accession_number: numbering::format_accession(&basic, seq as u64),
            order_id,
            specimen_type,
            tube_type,
            collected_at: input.collected_at,
            received_at: Some(input.received_at.unwrap_or(now)),
            condition: condition.clone(),
            status: if condition == "REJECTED" {
                "REJECTED".to_string()
            } else {
                "RECEIVED".to_string()
            },
            received_by: Some(actor.to_string()),
            created_at: now,
        };
        lab_repo::insert_sample(&tx, &sample)?;
        if order.status == ORDER_ORDERED {
            lab_repo::set_order_status(&tx, order_id, ORDER_IN_PROGRESS)?;
        }
        support::audit(
            &tx,
            actor,
            "LAB_SAMPLE_RECORDED",
            "lab_sample",
            &sample.id.to_string(),
            Some(format!(
                "{} {} ({condition})",
                sample.accession_number, sample.specimen_type
            )),
        )?;
        tx.commit()?;
        Ok(sample)
    }
}
