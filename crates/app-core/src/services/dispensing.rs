//! Dispensing: FEFO allocation, stock movements, prescription status
//! and the invoice charge — all in one transaction on the host.
//! Retrying with the same idempotency key returns the original
//! dispensing instead of deducting stock twice.

use crate::db::{pharmacy_repo, prescriptions_repo, support};
use crate::domain::pharmacy::*;
use crate::error::{AppError, Result};
use chrono::Utc;
use uuid::Uuid;

impl super::pharmacy_service::PharmacyService {
    /// Dispense (all remaining quantities, or the requested ones).
    /// Repeating the call with the same idempotency key returns the
    /// original dispensing instead of deducting stock twice.
    pub fn dispense(
        &self,
        prescription_id: Uuid,
        input: Option<DispenseInput>,
        actor: &str,
        idempotency_key: Option<&str>,
    ) -> Result<DispenseResult> {
        let mut db = self.db.lock().expect("db lock poisoned");
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            if let Some(entity_id) = support::find_idempotency(&db, key)? {
                if let Ok(record_id) = Uuid::parse_str(&entity_id) {
                    if let Some(record) = prescriptions_repo::get_dispensing_record(&db, record_id)?
                    {
                        let rx =
                            prescriptions_repo::require_prescription(&db, record.prescription_id)?;
                        return Ok(DispenseResult {
                            record,
                            prescription: rx,
                        });
                    }
                }
            }
        }
        let rx = prescriptions_repo::require_prescription(&db, prescription_id)?;
        if rx.status != RX_PENDING && rx.status != RX_PARTIAL {
            return Err(AppError::validation(format!(
                "prescription is {}, cannot dispense",
                rx.status
            )));
        }
        let requested: std::collections::HashMap<Uuid, i64> = input
            .as_ref()
            .map(|i| {
                i.items
                    .iter()
                    .map(|it| (it.prescription_item_id, it.quantity))
                    .collect()
            })
            .unwrap_or_default();
        let items = prescriptions_repo::list_items(&db, prescription_id)?;
        // Plan quantities first (default: everything remaining).
        let mut plan: Vec<(PrescriptionItem, i64)> = Vec::new();
        for item in &items {
            let remaining = item.quantity - item.quantity_dispensed;
            let qty = requested.get(&item.id).copied().unwrap_or(remaining);
            if qty <= 0 {
                continue;
            }
            if qty > remaining {
                return Err(AppError::validation(
                    "dispense quantity exceeds the prescribed remaining quantity",
                ));
            }
            plan.push((item.clone(), qty));
        }
        if plan.is_empty() {
            return Err(AppError::validation("nothing to dispense"));
        }

        let tx = db.transaction()?;
        let now = Utc::now();
        let record = DispensingRecord {
            id: Uuid::new_v4(),
            prescription_id,
            dispensed_by: Some(actor.to_string()),
            status: "COMPLETED".to_string(),
            dispensed_at: now,
        };
        prescriptions_repo::insert_dispensing(&tx, &record)?;
        for (item, qty_needed) in &plan {
            let medicine = pharmacy_repo::require_medicine(&tx, item.medicine_id)?;
            let mut left = *qty_needed;
            for batch in pharmacy_repo::fefo_batches(&tx, item.medicine_id)? {
                if left == 0 {
                    break;
                }
                let take = left.min(batch.quantity_remaining);
                if take <= 0 {
                    continue;
                }
                if !pharmacy_repo::decrement_batch(&tx, batch.id, take)? {
                    return Err(AppError::validation(format!(
                        "insufficient stock for {}",
                        medicine.name
                    )));
                }
                prescriptions_repo::insert_dispensing_item(&tx, record.id, item, batch.id, take)?;
                pharmacy_repo::insert_movement(
                    &tx,
                    &StockMovement {
                        id: Uuid::new_v4(),
                        medicine_id: item.medicine_id,
                        batch_id: Some(batch.id),
                        movement_type: MOVE_DISPENSE.to_string(),
                        quantity: -take,
                        reference_type: Some("PRESCRIPTION".to_string()),
                        reference_id: Some(prescription_id.to_string()),
                        reason: None,
                        performed_by: Some(actor.to_string()),
                        created_at: now,
                    },
                )?;
                left -= take;
            }
            if left > 0 {
                return Err(AppError::validation(format!(
                    "insufficient stock for {}: {} short",
                    medicine.name, left
                )));
            }
        }

        let mut all_done = true;
        for item in &items {
            let planned = plan
                .iter()
                .find(|(i, _)| i.id == item.id)
                .map(|(_, q)| *q)
                .unwrap_or(0);
            if item.quantity_dispensed + planned < item.quantity {
                all_done = false;
            }
        }
        prescriptions_repo::set_status(
            &tx,
            prescription_id,
            if all_done { RX_DISPENSED } else { RX_PARTIAL },
        )?;

        // The charge lands on the encounter bill immediately
        // (created when missing, reopened when already PAID, and
        // covered by company credit when on an account). Pharmacy
        // hands over once the cashier has collected (soft prompt).
        crate::services::billing_service::BillingService::ensure_invoice_with(
            &tx,
            rx.encounter_id,
            actor,
        )?;

        support::audit(
            &tx,
            actor,
            "PRESCRIPTION_DISPENSED",
            "prescription",
            &prescription_id.to_string(),
            Some(record.id.to_string()),
        )?;
        if let Some(key) = idempotency_key.filter(|k| !k.trim().is_empty()) {
            support::store_idempotency(&tx, key, &record.id.to_string())?;
        }
        let prescription = prescriptions_repo::require_prescription(&tx, prescription_id)?;
        tx.commit()?;
        Ok(DispenseResult {
            record,
            prescription,
        })
    }
}
