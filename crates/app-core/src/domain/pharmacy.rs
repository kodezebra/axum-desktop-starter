//! Pharmacy: medicines, batches (FEFO), prescriptions, dispensing.
//! Dose/route/frequency/duration are free text exactly as prescribed;
//! DrOryx invents no clinical rules.

use crate::error::{AppError, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const RX_PENDING: &str = "PENDING";
pub const RX_PARTIAL: &str = "PARTIALLY_DISPENSED";
pub const RX_DISPENSED: &str = "DISPENSED";

pub const MOVE_PURCHASE: &str = "PURCHASE";
pub const MOVE_DISPENSE: &str = "DISPENSE";
pub const MOVE_RETURN: &str = "RETURN";
pub const MOVE_ADJUSTMENT: &str = "ADJUSTMENT";
pub const MOVE_EXPIRED: &str = "EXPIRED";
pub const MOVE_DAMAGED: &str = "DAMAGED";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Medicine {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub generic_name: Option<String>,
    pub strength: Option<String>,
    pub dosage_form: Option<String>,
    pub unit: String,
    /// Master selling price (UGX): the default prefilled when
    /// receiving stock. The batch price captured at receive time
    /// is still what dispensing charges (snapshot semantics).
    #[serde(default)]
    pub selling_price: i64,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    /// Optional link into the common-drug reference (`drug_products`).
    #[serde(default)]
    pub drug_product_id: Option<Uuid>,
    /// Numeric strength per unit in mg (tablets/capsules), when known.
    #[serde(default)]
    pub strength_mg: Option<f64>,
    /// Extra search terms (brands/aliases), `;`-separated like lab synonyms.
    #[serde(default)]
    pub aliases: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MedicineInput {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub generic_name: Option<String>,
    #[serde(default)]
    pub strength: Option<String>,
    #[serde(default)]
    pub dosage_form: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub selling_price: i64,
    #[serde(default)]
    pub drug_product_id: Option<Uuid>,
    #[serde(default)]
    pub strength_mg: Option<f64>,
    #[serde(default)]
    pub aliases: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StockBatch {
    pub id: Uuid,
    pub medicine_id: Uuid,
    pub batch_number: String,
    pub expiry_date: String,
    pub purchase_price: i64,
    pub selling_price: i64,
    pub quantity_received: i64,
    pub quantity_remaining: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReceiveStockInput {
    pub medicine_id: Uuid,
    pub batch_number: String,
    /// ISO date `YYYY-MM-DD`.
    pub expiry_date: String,
    pub purchase_price: i64,
    pub selling_price: i64,
    pub quantity: i64,
}

/// Medicine with its current total stock (what pharmacy screens show).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MedicineStock {
    #[serde(flatten)]
    pub medicine: Medicine,
    pub quantity_remaining: i64,
    pub nearest_expiry: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StockMovement {
    pub id: Uuid,
    pub medicine_id: Uuid,
    pub batch_id: Option<Uuid>,
    pub movement_type: String,
    pub quantity: i64,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub reason: Option<String>,
    pub performed_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Prescription {
    pub id: Uuid,
    pub prescription_number: String,
    pub encounter_id: Uuid,
    pub patient_id: Uuid,
    pub prescribed_by: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrescriptionItem {
    pub id: Uuid,
    pub prescription_id: Uuid,
    pub medicine_id: Uuid,
    pub dose: String,
    pub route: String,
    pub frequency: String,
    pub duration: String,
    pub quantity: i64,
    pub instructions: Option<String>,
    /// Quantity already dispensed (filled by the repository).
    #[serde(default)]
    pub quantity_dispensed: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PrescriptionItemInput {
    pub medicine_id: Uuid,
    pub dose: String,
    pub route: String,
    pub frequency: String,
    pub duration: String,
    pub quantity: i64,
    #[serde(default)]
    pub instructions: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CreatePrescriptionInput {
    pub items: Vec<PrescriptionItemInput>,
}

/// Pharmacy queue row: prescription + items + who it is for.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrescriptionView {
    pub prescription: Prescription,
    pub patient_number: String,
    pub patient_name: String,
    /// Patient allergies, so the dispensing counter can check before handing over.
    pub allergies: Option<String>,
    pub encounter_number: String,
    pub items: Vec<PrescriptionItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DispensingRecord {
    pub id: Uuid,
    pub prescription_id: Uuid,
    pub dispensed_by: Option<String>,
    pub status: String,
    pub dispensed_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DispenseItemInput {
    pub prescription_item_id: Uuid,
    pub quantity: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DispenseInput {
    /// Empty = dispense all remaining quantities (the pharmacy counter default).
    #[serde(default)]
    pub items: Vec<DispenseItemInput>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DispenseResult {
    pub record: DispensingRecord,
    pub prescription: Prescription,
}

pub fn validate_medicine(input: &MedicineInput) -> Result<MedicineInput> {
    if input.selling_price < 0 {
        return Err(AppError::validation("selling price cannot be negative"));
    }
    let clean = |value: &str, field: &str, max: usize| -> Result<String> {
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
    };
    let optional = |value: &Option<String>| -> Option<String> {
        value
            .as_ref()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    Ok(MedicineInput {
        code: clean(&input.code, "code", 50)?,
        name: clean(&input.name, "name", 200)?,
        generic_name: optional(&input.generic_name),
        strength: optional(&input.strength),
        dosage_form: optional(&input.dosage_form),
        unit: Some(clean(
            optional(&input.unit).as_deref().unwrap_or("unit"),
            "unit",
            30,
        )?),
        selling_price: input.selling_price,
        drug_product_id: input.drug_product_id,
        strength_mg: input.strength_mg.filter(|v| *v > 0.0),
        aliases: optional(&input.aliases),
    })
}

/// Validates receive-stock input; returns the canonical expiry date.
pub fn validate_receive(input: &ReceiveStockInput) -> Result<String> {
    if input.batch_number.trim().is_empty() {
        return Err(AppError::validation("batch number is required"));
    }
    let expiry = crate::domain::dates::normalize_date(input.expiry_date.trim()).map_err(|_| {
        AppError::validation("expiry date must be a valid date (e.g. 2027-12-31 or 31/12/2027)")
    })?;
    if input.quantity <= 0 {
        return Err(AppError::validation("quantity must be positive"));
    }
    if input.purchase_price < 0 || input.selling_price < 0 {
        return Err(AppError::validation("prices cannot be negative"));
    }
    // Stock bought at a cost must carry a selling price: dispensing
    // snapshots the batch price, so 0 here would silently charge 0.
    // (Genuinely free stock is purchase_price 0 as well.)
    if input.selling_price == 0 && input.purchase_price > 0 {
        return Err(AppError::validation(
            "selling price is required — set the medicine's selling price first",
        ));
    }
    Ok(expiry)
}

pub fn validate_prescription_items(items: &[PrescriptionItemInput]) -> Result<()> {
    if items.is_empty() {
        return Err(AppError::validation(
            "a prescription needs at least one item",
        ));
    }
    for item in items {
        if item.quantity <= 0 {
            return Err(AppError::validation("prescribed quantity must be positive"));
        }
        for (value, name) in [
            (&item.dose, "dose"),
            (&item.route, "route"),
            (&item.frequency, "frequency"),
            (&item.duration, "duration"),
        ] {
            if value.trim().is_empty() {
                return Err(AppError::validation(format!("{name} is required")));
            }
        }
    }
    Ok(())
}
