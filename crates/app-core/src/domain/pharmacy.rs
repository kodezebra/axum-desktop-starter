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
    /// Whether stock of this medicine must carry an expiry date at
    /// receipt. On for real medicines; off only for non-perishables
    /// stocked through this catalogue.
    #[serde(default = "default_true")]
    pub track_expiry: bool,
}

/// Serde default for fields that must be on unless explicitly opted out
/// (older clients/imports omit them).
pub fn default_true() -> bool {
    true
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
    /// See `Medicine::track_expiry`. Defaults on when omitted.
    #[serde(default = "default_true")]
    pub track_expiry: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StockBatch {
    pub id: Uuid,
    pub medicine_id: Uuid,
    pub batch_number: String,
    /// `None` only for stock received with no expiry on the pack
    /// (or for medicines that do not track expiry).
    pub expiry_date: Option<String>,
    pub purchase_price: i64,
    pub selling_price: i64,
    pub quantity_received: i64,
    pub quantity_remaining: i64,
    pub created_at: DateTime<Utc>,
    /// Bulk receipt this batch arrived on; `None` for single-line
    /// receipts and batches received before receipts existed.
    #[serde(default)]
    pub receipt_id: Option<Uuid>,
}

/// One goods-receipt note: a whole delivery posted atomically.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StockReceipt {
    pub id: Uuid,
    /// `GRN-YYYYMMDD-NNN`, allocated in the posting transaction.
    pub number: String,
    /// Supplier delivery-note number, free text as on the paperwork.
    pub reference: Option<String>,
    /// Supplier name, free text (no supplier master yet).
    pub supplier: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// What a bulk receipt posting returns.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StockReceiptView {
    pub receipt: StockReceipt,
    pub batches: Vec<StockBatch>,
}

/// Bulk receive payload: one delivery, many batch lines, posted
/// all-or-nothing in a single transaction.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReceiveStockBulkInput {
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub supplier: Option<String>,
    pub lines: Vec<ReceiveStockInput>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReceiveStockInput {
    pub medicine_id: Uuid,
    /// Manufacturer batch as printed on the pack. Empty only when
    /// `auto_batch_number` asks the server for an internal lot.
    #[serde(default)]
    pub batch_number: String,
    /// Pack shows no batch number: generate an internal one
    /// (`RCV0001`, …) server-side. Never presented as a manufacturer lot.
    #[serde(default)]
    pub auto_batch_number: bool,
    /// ISO date `YYYY-MM-DD`, or `MM/YYYY` as printed (last day of
    /// that month). `None`/empty only when `no_expiry_on_pack` is set
    /// or the medicine does not track expiry.
    #[serde(default)]
    pub expiry_date: Option<String>,
    /// The pack shows no expiry date. Recorded on the stock movement
    /// so undated stock stays explainable; never invent a date instead.
    #[serde(default)]
    pub no_expiry_on_pack: bool,
    pub purchase_price: i64,
    pub selling_price: i64,
    pub quantity: i64,
}

/// One hit from the common-drug reference, shaped for the
/// Add-medicine search-&-fill picker.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DrugReferenceHit {
    pub id: Uuid,
    pub brand: String,
    pub dosage_form: String,
    /// INNs joined with ` + ` (combination products have several).
    pub generic_name: String,
    /// Amounts as printed per unit, e.g. `500mg` or `20mg + 120mg`.
    pub strength: String,
    /// Full composition text for the picker detail line.
    pub composition_text: String,
}

/// Medicine with its current total stock (what pharmacy screens show).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MedicineStock {
    #[serde(flatten)]
    pub medicine: Medicine,
    pub quantity_remaining: i64,
    pub nearest_expiry: Option<String>,
    /// Purchase price of the most recently received batch, if any —
    /// the receive-stock form's starting point.
    #[serde(default)]
    pub last_purchase_price: Option<i64>,
    /// Units held in batches with no expiry date (badged in the
    /// catalogue: undated stock is invisible to expiry alerts).
    #[serde(default)]
    pub undated_quantity: i64,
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
    // Frozen medicine identity at prescribing time: renaming or
    // archiving a medicine never rewrites a prescription.
    #[serde(default)]
    pub medicine_name_snapshot: Option<String>,
    #[serde(default)]
    pub medicine_code_snapshot: Option<String>,
    #[serde(default)]
    pub medicine_strength_snapshot: Option<String>,
    #[serde(default)]
    pub medicine_form_snapshot: Option<String>,
    #[serde(default)]
    pub medicine_generic_snapshot: Option<String>,
    // Structured dosing (all optional; text fields above stay for
    // display and for rows written before schema 24).
    #[serde(default)]
    pub dose_amount: Option<f64>,
    #[serde(default)]
    pub dose_unit: Option<String>,
    #[serde(default)]
    pub frequency_code: Option<String>,
    #[serde(default)]
    pub interval_hours: Option<i64>,
    #[serde(default)]
    pub duration_days: Option<i64>,
    #[serde(default)]
    pub route_code: Option<String>,
    #[serde(default)]
    pub prn: bool,
    #[serde(default)]
    pub max_single_dose_mg: Option<f64>,
    #[serde(default)]
    pub max_daily_dose_mg: Option<f64>,
    #[serde(default)]
    pub dose_template_id: Option<String>,
    #[serde(default)]
    pub dose_calculation: Option<String>,
    #[serde(default)]
    pub dose_warnings: Vec<String>,
    #[serde(default)]
    pub override_reason: Option<String>,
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
    #[serde(default)]
    pub dose_amount: Option<f64>,
    #[serde(default)]
    pub dose_unit: Option<String>,
    #[serde(default)]
    pub frequency_code: Option<String>,
    #[serde(default)]
    pub interval_hours: Option<i64>,
    #[serde(default)]
    pub duration_days: Option<i64>,
    #[serde(default)]
    pub route_code: Option<String>,
    #[serde(default)]
    pub prn: Option<bool>,
    #[serde(default)]
    pub max_single_dose_mg: Option<f64>,
    #[serde(default)]
    pub max_daily_dose_mg: Option<f64>,
    #[serde(default)]
    pub dose_template_id: Option<String>,
    #[serde(default)]
    pub dose_calculation: Option<String>,
    #[serde(default)]
    pub dose_warnings: Option<Vec<String>>,
    #[serde(default)]
    pub override_reason: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CreatePrescriptionInput {
    pub items: Vec<PrescriptionItemInput>,
}

/// Pharmacy queue row: prescription + items + who it is for.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrescriptionView {
    pub prescription: Prescription,
    /// Prescriber display name (staff full name, else username).
    #[serde(default)]
    pub prescribed_by_name: Option<String>,
    pub patient_number: String,
    pub patient_name: String,
    /// Patient allergies, so the dispensing counter can check before handing over.
    pub allergies: Option<String>,
    pub encounter_number: String,
    pub items: Vec<PrescriptionItem>,
    /// Visit-bill state, so the dispensing counter can show payment
    /// status before handover (mirrors the lab worklist summary).
    #[serde(default)]
    pub invoice_status: Option<String>,
    #[serde(default)]
    pub invoice_balance: Option<i64>,
    #[serde(default)]
    pub has_billing_account: bool,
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
        track_expiry: input.track_expiry,
    })
}

/// Parse an expiry as printed on a pack: a full date via
/// `normalize_date`, or month/year (`12/2027`, `2027-12`) meaning
/// the last day of that month.
pub fn parse_expiry(input: &str) -> Result<String> {
    let trimmed = input
        .trim()
        .trim_start_matches("EXP ")
        .trim_start_matches("exp ");
    if let Ok(date) = crate::domain::dates::normalize_date(trimmed) {
        return Ok(date);
    }
    let groups: Vec<&str> = trimmed
        .split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty())
        .collect();
    if groups.len() == 2 {
        let (month_s, year_s) = if groups[0].len() == 4 {
            (groups[1], groups[0])
        } else {
            (groups[0], groups[1])
        };
        let (month, mut year): (u32, i64) = (
            month_s
                .parse()
                .map_err(|_| AppError::validation("expiry month is invalid"))?,
            year_s
                .parse()
                .map_err(|_| AppError::validation("expiry year is invalid"))?,
        );
        if year < 100 {
            year += if year < 70 { 2000 } else { 1900 };
        }
        let last_day = |y: i64, m: u32| -> Option<chrono::NaiveDate> {
            let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            chrono::NaiveDate::from_ymd_opt(ny as i32, nm, 1)?.pred_opt()
        }(year, month);
        if let Some(date) = last_day {
            return Ok(date.format("%Y-%m-%d").to_string());
        }
    }
    Err(AppError::validation(
        "expiry date must be a valid date (e.g. 2027-12-31, 31/12/2027 or 12/2027)",
    ))
}

/// Validates receive-stock input; returns the canonical expiry date
/// (`None` = undated receipt, accepted only under the rules in
/// `receive_stock`). The batch may be empty only when an internal
/// batch number was requested.
pub fn validate_receive(input: &ReceiveStockInput) -> Result<Option<String>> {
    if input.batch_number.trim().is_empty() && !input.auto_batch_number {
        return Err(AppError::validation(
            "batch number is required — type the batch printed on the pack, or generate an internal batch number",
        ));
    }
    let expiry = match input
        .expiry_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(parse_expiry(raw)?),
        None => None,
    };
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
        if let Some(amount) = item.dose_amount {
            if !amount.is_finite() || amount < 0.0 {
                return Err(AppError::validation(
                    "structured dose must be a non-negative number",
                ));
            }
            if item
                .dose_unit
                .as_deref()
                .is_none_or(|unit| unit.trim().is_empty())
            {
                return Err(AppError::validation(
                    "dose unit is required with a structured dose",
                ));
            }
        }
        if item.interval_hours.is_some_and(|hours| hours <= 0) {
            return Err(AppError::validation("dosing interval must be positive"));
        }
        if item.duration_days.is_some_and(|days| days <= 0) {
            return Err(AppError::validation("duration in days must be positive"));
        }
        let override_reason = item
            .override_reason
            .as_deref()
            .map(str::trim)
            .filter(|reason| !reason.is_empty());
        let dose_mg = match (item.dose_amount, item.dose_unit.as_deref()) {
            (Some(amount), Some(unit)) if unit.trim().eq_ignore_ascii_case("mg") => Some(amount),
            _ => None,
        };
        if let (Some(mg), Some(max)) = (dose_mg, item.max_single_dose_mg) {
            if max > 0.0 && mg > max + 0.001 && override_reason.is_none() {
                return Err(AppError::validation(format!(
                    "dose {mg}mg exceeds the maximum single dose {max}mg — an override reason is required"
                )));
            }
        }
        if let (Some(mg), Some(max), Some(interval)) =
            (dose_mg, item.max_daily_dose_mg, item.interval_hours)
        {
            let doses_per_day = (24.0 / interval as f64).ceil().max(1.0);
            if max > 0.0 && mg * doses_per_day > max + 0.001 && override_reason.is_none() {
                return Err(AppError::validation(format!(
                    "{}mg per day exceeds the maximum daily dose {max}mg — an override reason is required",
                    mg * doses_per_day
                )));
            }
        }
    }
    Ok(())
}
