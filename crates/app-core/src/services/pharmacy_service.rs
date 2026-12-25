//! Medicines, stock receiving, and prescriptions. Dispensing itself
//! lives in `dispensing.rs` (same service, its own module).

use crate::db::{pharmacy_repo, prescriptions_repo, support, visits_repo};
use crate::domain::clinical::ENCOUNTER_IN_PROGRESS;
use crate::domain::numbering;
use crate::domain::pharmacy::*;
use crate::error::{AppError, Result};
use chrono::Utc;
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct PharmacyService {
    pub(crate) db: Arc<Mutex<Connection>>,
}

impl PharmacyService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    pub fn create_medicine(&self, input: MedicineInput, actor: &str) -> Result<Medicine> {
        let cleaned = validate_medicine(&input)?;
        let strength_mg = cleaned.strength_mg.or_else(|| {
            crate::db::drug_repo::parse_strength_mg(&cleaned.strength, &cleaned.dosage_form)
        });
        let db = self.db.lock().expect("db lock poisoned");
        let medicine = Medicine {
            id: Uuid::new_v4(),
            code: cleaned.code,
            name: cleaned.name,
            generic_name: cleaned.generic_name,
            strength: cleaned.strength,
            dosage_form: cleaned.dosage_form,
            unit: cleaned.unit.unwrap_or_else(|| "unit".to_string()),
            selling_price: cleaned.selling_price,
            is_active: true,
            created_at: Utc::now(),
            drug_product_id: cleaned.drug_product_id,
            strength_mg,
            aliases: cleaned.aliases,
            track_expiry: cleaned.track_expiry,
        };
        pharmacy_repo::insert_medicine(&db, &medicine)?;
        // Best-effort link to the common-drug reference so brand
        // search and dose guides work without extra setup.
        let _ = crate::db::drug_repo::auto_link_medicines(&db);
        let medicine = pharmacy_repo::require_medicine(&db, medicine.id).unwrap_or(medicine);
        support::audit(
            &db,
            actor,
            "MEDICINE_CREATED",
            "medicine",
            &medicine.id.to_string(),
            Some(medicine.code.clone()),
        )?;
        Ok(medicine)
    }

    /// Change a medicine's master selling price (the receive-stock
    /// default). Batches already received keep their own price.
    pub fn set_medicine_price(
        &self,
        id: Uuid,
        selling_price: i64,
        actor: &str,
    ) -> Result<Medicine> {
        if selling_price < 0 {
            return Err(AppError::validation("selling price cannot be negative"));
        }
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let existing = pharmacy_repo::require_medicine(&tx, id)?;
        pharmacy_repo::set_medicine_price(&tx, id, selling_price)?;
        support::audit(
            &tx,
            actor,
            "MEDICINE_PRICE_UPDATED",
            "medicine",
            &id.to_string(),
            Some(format!("{} {}", existing.code, selling_price)),
        )?;
        let updated = pharmacy_repo::require_medicine(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Correct a medicine's catalogue details (code, name, generic,
    /// strength, form, unit, master price, expiry tracking). Stock
    /// batches, prescription history, the archive flag and the
    /// drug-reference link are untouched. A code already used by
    /// another medicine is rejected by the unique constraint.
    pub fn update_medicine(&self, id: Uuid, input: MedicineInput, actor: &str) -> Result<Medicine> {
        let cleaned = validate_medicine(&input)?;
        let strength_mg = cleaned.strength_mg.or_else(|| {
            crate::db::drug_repo::parse_strength_mg(&cleaned.strength, &cleaned.dosage_form)
        });
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let existing = pharmacy_repo::require_medicine(&tx, id)?;
        let updated = Medicine {
            id,
            code: cleaned.code,
            name: cleaned.name,
            generic_name: cleaned.generic_name,
            strength: cleaned.strength,
            dosage_form: cleaned.dosage_form,
            unit: cleaned.unit.unwrap_or_else(|| "unit".to_string()),
            selling_price: cleaned.selling_price,
            is_active: existing.is_active,
            created_at: existing.created_at,
            drug_product_id: existing.drug_product_id,
            strength_mg,
            aliases: cleaned.aliases,
            track_expiry: cleaned.track_expiry,
        };
        pharmacy_repo::update_medicine(&tx, &updated)?;
        support::audit(
            &tx,
            actor,
            "MEDICINE_UPDATED",
            "medicine",
            &id.to_string(),
            Some(updated.code.clone()),
        )?;
        let result = pharmacy_repo::require_medicine(&tx, id)?;
        tx.commit()?;
        Ok(result)
    }

    /// Remove a medicine created by mistake (soft-hide, never
    /// delete): it vanishes from the catalogue and prescribing,
    /// while its batches and prescription/dispensing history stay
    /// intact. Refused while units remain on the shelf — write the
    /// stock off (adjustment) first, so nothing silently vanishes.
    pub fn archive_medicine(&self, id: Uuid, actor: &str) -> Result<Medicine> {
        self.set_medicine_active(id, actor, false)
    }

    /// Undo a removal (mistaken archive): the medicine returns to
    /// the catalogue and prescribing exactly as it was.
    pub fn restore_medicine(&self, id: Uuid, actor: &str) -> Result<Medicine> {
        self.set_medicine_active(id, actor, true)
    }

    fn set_medicine_active(&self, id: Uuid, actor: &str, active: bool) -> Result<Medicine> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let existing = pharmacy_repo::require_medicine(&tx, id)?;
        if existing.is_active == active {
            return Err(AppError::validation(if active {
                "medicine is not removed"
            } else {
                "medicine is already removed"
            }));
        }
        if !active {
            let remaining = pharmacy_repo::medicine_stock_remaining(&tx, id)?;
            if remaining > 0 {
                return Err(AppError::validation(format!(
                    "medicine {} still has {remaining} in stock — adjust or write off the stock before removing it",
                    existing.code
                )));
            }
        }
        pharmacy_repo::set_medicine_active(&tx, id, active)?;
        support::audit(
            &tx,
            actor,
            if active {
                "MEDICINE_RESTORED"
            } else {
                "MEDICINE_ARCHIVED"
            },
            "medicine",
            &id.to_string(),
            Some(existing.code.clone()),
        )?;
        let updated = pharmacy_repo::require_medicine(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    pub fn list_medicines(
        &self,
        active_only: bool,
        query: Option<&str>,
        limit: Option<usize>,
        priced_only: bool,
    ) -> Result<Vec<MedicineStock>> {
        let db = self.db.lock().expect("db lock poisoned");
        pharmacy_repo::list_medicines(&db, active_only, query, limit, priced_only)
    }

    /// Sourced dose guide for a stocked medicine (see
    /// `domain::drugs`). Returns `None` when the medicine does not
    /// match a reference product or no rule fits the patient context.
    pub fn suggest_dose(
        &self,
        medicine_id: Uuid,
        weight_kg: Option<f64>,
        age_months: Option<i64>,
        icd10_codes: &[String],
    ) -> Result<Option<crate::domain::drugs::DoseSuggestion>> {
        let db = self.db.lock().expect("db lock poisoned");
        let medicine = pharmacy_repo::require_medicine(&db, medicine_id)?;
        let ingredients = crate::db::drug_repo::load_ingredients(&db)?;
        let products = crate::db::drug_repo::load_products(&db)?;
        let Some(product) =
            crate::db::drug_repo::resolve_product(&medicine, &products, &ingredients)
        else {
            return Ok(None);
        };
        let rules = crate::db::drug_repo::load_rules(&db)?;
        Ok(crate::domain::drugs::suggest_dose(
            &product,
            &rules,
            &ingredients,
            weight_kg,
            age_months,
            icd10_codes,
        ))
    }

    /// Search the common-drug reference for the Add-medicine
    /// search-&-fill picker (brand, aliases, ingredient names).
    pub fn search_drug_reference(&self, query: &str) -> Result<Vec<DrugReferenceHit>> {
        let db = self.db.lock().expect("db lock poisoned");
        crate::db::drug_repo::search_reference(&db, query, 20)
    }

    /// Preview of the next internal batch number (`RCV0001`, …)
    /// without consuming it — the receive form's "Generate" button.
    /// Posting still allocates authoritatively in its transaction.
    pub fn next_batch_number(&self) -> Result<String> {
        let db = self.db.lock().expect("db lock poisoned");
        Ok(format!(
            "RCV{:04}",
            support::peek_next_number(&db, "stock_batch")?
        ))
    }

    pub fn receive_stock(&self, input: ReceiveStockInput, actor: &str) -> Result<StockBatch> {
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let batch = Self::receive_one(&tx, &input, actor, None)?;
        tx.commit()?;
        Ok(batch)
    }

    /// Post a whole delivery (goods-receipt note) atomically: every
    /// line lands in stock in one transaction, or none do. Retrying
    /// with the same idempotency key returns the original receipt.
    pub fn receive_stock_bulk(
        &self,
        input: ReceiveStockBulkInput,
        actor: &str,
        idempotency_key: Option<&str>,
    ) -> Result<StockReceiptView> {
        if input.lines.is_empty() {
            return Err(AppError::validation("a receipt needs at least one line"));
        }
        if input.lines.len() > 200 {
            return Err(AppError::validation("a receipt can have at most 200 lines"));
        }
        let clean = |value: &Option<String>, field: &str, max: usize| -> Result<Option<String>> {
            let cleaned = value
                .as_ref()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty());
            if let Some(v) = &cleaned {
                if v.chars().count() > max {
                    return Err(AppError::validation(format!(
                        "{field} must be at most {max} characters"
                    )));
                }
            }
            Ok(cleaned)
        };
        let reference = clean(&input.reference, "delivery note reference", 100)?;
        let supplier = clean(&input.supplier, "supplier", 200)?;
        let key = idempotency_key
            .filter(|k| !k.trim().is_empty())
            .map(str::to_string);

        let mut db = self.db.lock().expect("db lock poisoned");
        if let Some(key) = &key {
            if let Some(entity_id) = support::find_idempotency(&db, key)? {
                if let Ok(receipt_id) = Uuid::parse_str(&entity_id) {
                    if let Some(receipt) = pharmacy_repo::get_receipt(&db, receipt_id)? {
                        let batches = pharmacy_repo::receipt_batches(&db, receipt_id)?;
                        return Ok(StockReceiptView { receipt, batches });
                    }
                }
            }
        }
        let tx = db.transaction()?;
        let basic = numbering::today_basic();
        let seq = support::next_number(&tx, &format!("stock_receipt:{basic}"))?;
        let receipt = StockReceipt {
            id: Uuid::new_v4(),
            number: numbering::format_goods_receipt(&basic, seq as u64),
            reference,
            supplier,
            created_at: Utc::now(),
        };
        pharmacy_repo::insert_receipt(&tx, &receipt)?;
        let mut batches = Vec::new();
        for (i, line) in input.lines.iter().enumerate() {
            let batch =
                Self::receive_one(&tx, line, actor, Some(receipt.id)).map_err(|e| match e {
                    AppError::Validation(m) | AppError::NotFound(m) => {
                        AppError::validation(format!("line {}: {m}", i + 1))
                    }
                    other => other,
                })?;
            batches.push(batch);
        }
        let units: i64 = batches.iter().map(|b| b.quantity_received).sum();
        support::audit(
            &tx,
            actor,
            "STOCK_RECEIVED_BULK",
            "stock_receipt",
            &receipt.id.to_string(),
            Some(format!(
                "{} x{} lines, {} units",
                receipt.number,
                batches.len(),
                units
            )),
        )?;
        if let Some(key) = &key {
            support::store_idempotency(&tx, key, &receipt.id.to_string())?;
        }
        tx.commit()?;
        Ok(StockReceiptView { receipt, batches })
    }

    /// Insert one batch + movement (+ audit for single receipts)
    /// inside the caller's transaction.
    fn receive_one(
        tx: &Connection,
        input: &ReceiveStockInput,
        actor: &str,
        receipt_id: Option<Uuid>,
    ) -> Result<StockBatch> {
        let expiry_date = validate_receive(input)?;
        let medicine = pharmacy_repo::require_medicine(tx, input.medicine_id)?;
        // Undated stock is the exception, never the silent default:
        // allowed when the medicine does not track expiry, or when
        // the receiver explicitly confirms the pack shows no date.
        if expiry_date.is_none() && medicine.track_expiry && !input.no_expiry_on_pack {
            return Err(AppError::validation(
                "expiry date is required — enter the date printed on the pack, \
                 or tick \"no expiry date on pack\" if it truly has none",
            ));
        }
        // Internal lot for packs with no printed batch. The RCV
        // prefix keeps it unmistakable next to manufacturer lots.
        let batch_number = if input.auto_batch_number && input.batch_number.trim().is_empty() {
            format!("RCV{:04}", support::next_number(tx, "stock_batch")?)
        } else {
            input.batch_number.trim().to_string()
        };
        let undated_reason = match expiry_date {
            Some(_) => None,
            None if input.no_expiry_on_pack => Some("NO_EXPIRY_ON_PACK".to_string()),
            None => Some("EXPIRY_NOT_TRACKED".to_string()),
        };
        let batch = StockBatch {
            id: Uuid::new_v4(),
            medicine_id: input.medicine_id,
            batch_number,
            expiry_date,
            purchase_price: input.purchase_price,
            selling_price: input.selling_price,
            quantity_received: input.quantity,
            quantity_remaining: input.quantity,
            created_at: Utc::now(),
            receipt_id,
        };
        pharmacy_repo::insert_batch(tx, &batch)?;
        let (reference_type, reference_id) = match receipt_id {
            Some(id) => ("STOCK_RECEIPT".to_string(), id.to_string()),
            None => ("STOCK_BATCH".to_string(), batch.id.to_string()),
        };
        pharmacy_repo::insert_movement(
            tx,
            &StockMovement {
                id: Uuid::new_v4(),
                medicine_id: batch.medicine_id,
                batch_id: Some(batch.id),
                movement_type: MOVE_PURCHASE.to_string(),
                quantity: batch.quantity_received,
                reference_type: Some(reference_type),
                reference_id: Some(reference_id),
                reason: undated_reason,
                performed_by: Some(actor.to_string()),
                created_at: Utc::now(),
            },
        )?;
        if receipt_id.is_none() {
            support::audit(
                tx,
                actor,
                "STOCK_RECEIVED",
                "stock_batch",
                &batch.id.to_string(),
                Some(format!(
                    "{} x{}",
                    batch.batch_number, batch.quantity_received
                )),
            )?;
        }
        Ok(batch)
    }

    pub fn create_prescription(
        &self,
        encounter_id: Uuid,
        input: CreatePrescriptionInput,
        actor: &str,
    ) -> Result<Prescription> {
        validate_prescription_items(&input.items)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        let encounter = visits_repo::require_encounter(&tx, encounter_id)?;
        if encounter.status != ENCOUNTER_IN_PROGRESS {
            return Err(AppError::validation("encounter is closed"));
        }
        for item in &input.items {
            let medicine = pharmacy_repo::require_medicine(&tx, item.medicine_id)?;
            if !medicine.is_active {
                return Err(AppError::validation(format!(
                    "medicine {} is inactive",
                    medicine.code
                )));
            }
        }
        let basic = numbering::today_basic();
        let seq = support::next_number(&tx, &format!("prescription:{basic}"))?;
        let rx = Prescription {
            id: Uuid::new_v4(),
            prescription_number: numbering::format_prescription(&basic, seq as u64),
            encounter_id,
            patient_id: encounter.patient_id,
            prescribed_by: Some(actor.to_string()),
            status: RX_PENDING.to_string(),
            created_at: Utc::now(),
        };
        prescriptions_repo::insert_prescription(&tx, &rx)?;
        for item in &input.items {
            let medicine = pharmacy_repo::require_medicine(&tx, item.medicine_id)?;
            let item_id = Uuid::new_v4();
            let warnings = item.dose_warnings.clone().unwrap_or_default();
            let override_reason = item
                .override_reason
                .as_deref()
                .map(str::trim)
                .filter(|reason| !reason.is_empty())
                .map(str::to_string);
            prescriptions_repo::insert_item(
                &tx,
                &PrescriptionItem {
                    id: item_id,
                    prescription_id: rx.id,
                    medicine_id: item.medicine_id,
                    dose: item.dose.trim().to_string(),
                    route: item.route.trim().to_string(),
                    frequency: item.frequency.trim().to_string(),
                    duration: item.duration.trim().to_string(),
                    quantity: item.quantity,
                    instructions: item
                        .instructions
                        .as_ref()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    quantity_dispensed: 0,
                    medicine_name_snapshot: Some(medicine.name.clone()),
                    medicine_code_snapshot: Some(medicine.code.clone()),
                    medicine_strength_snapshot: medicine.strength.clone(),
                    medicine_form_snapshot: medicine.dosage_form.clone(),
                    medicine_generic_snapshot: medicine.generic_name.clone(),
                    dose_amount: item.dose_amount,
                    dose_unit: item
                        .dose_unit
                        .as_ref()
                        .map(|u| u.trim().to_string())
                        .filter(|u| !u.is_empty()),
                    frequency_code: item
                        .frequency_code
                        .as_ref()
                        .map(|f| f.trim().to_string())
                        .filter(|f| !f.is_empty()),
                    interval_hours: item.interval_hours,
                    duration_days: item.duration_days,
                    route_code: item
                        .route_code
                        .as_ref()
                        .map(|r| r.trim().to_string())
                        .filter(|r| !r.is_empty()),
                    prn: item.prn.unwrap_or(false),
                    max_single_dose_mg: item.max_single_dose_mg,
                    max_daily_dose_mg: item.max_daily_dose_mg,
                    dose_template_id: item
                        .dose_template_id
                        .as_ref()
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty()),
                    dose_calculation: item.dose_calculation.clone(),
                    dose_warnings: warnings.clone(),
                    override_reason: override_reason.clone(),
                },
            )?;
            if let Some(reason) = override_reason {
                support::audit(
                    &tx,
                    actor,
                    "PRESCRIPTION_DOSE_OVERRIDE",
                    "prescription_item",
                    &item_id.to_string(),
                    Some(
                        serde_json::json!({
                            "prescriptionId": rx.id,
                            "reason": reason,
                            "warnings": warnings,
                        })
                        .to_string(),
                    ),
                )?;
            }
        }
        support::audit(
            &tx,
            actor,
            "PRESCRIPTION_CREATED",
            "prescription",
            &rx.id.to_string(),
            Some(rx.prescription_number.clone()),
        )?;
        tx.commit()?;
        Ok(rx)
    }

    pub fn list_pending(&self) -> Result<Vec<PrescriptionView>> {
        let db = self.db.lock().expect("db lock poisoned");
        prescriptions_repo::list_pending_views(&db)
    }

    pub fn get_view(&self, id: Uuid) -> Result<PrescriptionView> {
        let db = self.db.lock().expect("db lock poisoned");
        prescriptions_repo::get_view(&db, id)?
            .ok_or_else(|| AppError::not_found("prescription not found"))
    }
}
