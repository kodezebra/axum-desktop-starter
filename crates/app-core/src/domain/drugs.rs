//! Common-drug reference: ingredients, branded/combination products,
//! and sourced dose rules (WHO AWaRe Antibiotic Book 2022, MSF
//! Essential Drugs practical guide, WHO Model Formulary for Children).
//!
//! Reference data only — it never stores patient-specific choices.
//! Dose suggestions are deterministic, offline, and always show their
//! working + source; the prescriber edits before signing. Doses are
//! indication-dependent (the same amoxicillin/weight pair differs for
//! pneumonia vs a mild infection), so rules carry an ICD-10 prefix or
//! a plain indication label, weight/age bands, daily/per-dose caps,
//! and the guideline edition they were transcribed from.

/// One active ingredient (INN). `aware_class` applies to antibiotics.
#[derive(Clone, Debug, PartialEq)]
pub struct DrugIngredient {
    pub inn: String,
    pub aliases: String,
    pub atc: String,
    pub aware_class: String,
}

/// A stocked-label product: brand/generic name as clinics write it,
/// with its full composition (combination products have >1 row).
#[derive(Clone, Debug, PartialEq)]
pub struct DrugProduct {
    pub id: String,
    pub brand: String,
    pub dosage_form: String,
    pub min_age_months: Option<i64>,
    pub aliases: String,
    /// `(ingredient INN, amount per unit, unit)` — amount_unit is
    /// "mg" per tablet/capsule, or "mg/ml" for liquids.
    pub composition: Vec<(String, f64, String)>,
}

impl DrugProduct {
    pub fn composition_text(&self) -> String {
        self.composition
            .iter()
            .map(|(inn, amt, unit)| {
                if unit == "mg/ml" {
                    format!("{inn} {}mg/ml", fmt_num(*amt))
                } else {
                    format!("{inn} {}mg", fmt_num(*amt))
                }
            })
            .collect::<Vec<_>>()
            .join(" + ")
    }

    pub fn ingredient_inns(&self) -> Vec<&str> {
        self.composition.iter().map(|(i, _, _)| i.as_str()).collect()
    }

    /// Amount of `inn` in one unit of this product, if present.
    pub fn amount_of(&self, inn: &str) -> Option<(f64, &str)> {
        self.composition
            .iter()
            .find(|(i, _, _)| i == inn)
            .map(|(_, a, u)| (*a, u.as_str()))
    }
}

/// One sourced dosing rule. Weight band is `[min, max)` kg; age band
/// `[min, max)` months. `0.0`/`999.0` mean unbounded.
#[derive(Clone, Debug, PartialEq)]
pub struct DoseRule {
    pub ingredient: String,
    pub indication: String,
    pub icd10_prefix: Option<String>,
    pub combo_with: Option<String>,
    pub age_min_months: Option<i64>,
    pub age_max_months: Option<i64>,
    pub weight_min_kg: f64,
    pub weight_max_kg: f64,
    pub mg_per_kg_per_dose: Option<f64>,
    pub fixed_mg_per_dose: Option<f64>,
    pub doses_per_day: i64,
    pub frequency: String,
    pub route: String,
    pub duration_days: Option<i64>,
    pub max_mg_per_kg_day: Option<f64>,
    pub max_fixed_mg_day: Option<f64>,
    pub max_fixed_mg_per_dose: Option<f64>,
    pub min_age_warning_months: Option<i64>,
    pub instructions: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct DoseSuggestion {
    pub ingredient: String,
    pub indication: String,
    pub dose_mg: f64,
    /// Units of the stocked product per dose (tablets, ml, puffs…).
    pub units_per_dose: Option<f64>,
    pub unit_label: String,
    pub dose_text: String,
    pub frequency: String,
    pub route: String,
    pub duration_text: String,
    pub quantity: Option<i64>,
    pub instructions: String,
    pub warnings: Vec<String>,
    pub calculation: String,
    pub source: String,
    pub aware_class: String,
    // Structured fields the prescription composer can submit as-is.
    #[serde(default)]
    pub dose_amount: Option<f64>,
    #[serde(default)]
    pub dose_unit: Option<String>,
    #[serde(default)]
    pub interval_hours: Option<i64>,
    #[serde(default)]
    pub max_single_dose_mg: Option<f64>,
    #[serde(default)]
    pub max_daily_dose_mg: Option<f64>,
    #[serde(default)]
    pub prn: bool,
}

pub fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 0.001 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.1}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn round_units(units: f64, liquid: bool) -> f64 {
    if liquid {
        (units * 10.0).round() / 10.0
    } else {
        let r = (units * 2.0).round() / 2.0;
        if r < 0.5 && units > 0.0 { 0.5 } else { r }
    }
}

/// Pick the best rule for `product` given patient context and
/// compute the suggestion. `stocked_strength_mg` is the clinic's
/// tablet/capsule strength when the product composition is unknown
/// for the dosing ingredient.
pub fn suggest_dose(
    product: &DrugProduct,
    rules: &[DoseRule],
    ingredients: &[DrugIngredient],
    weight_kg: Option<f64>,
    age_months: Option<i64>,
    icd10_codes: &[String],
) -> Option<DoseSuggestion> {
    let inns = product.ingredient_inns();
    let mut best: Option<(i64, &DoseRule)> = None;
    for rule in rules {
        if !inns.contains(&rule.ingredient.as_str()) {
            continue;
        }
        if let Some(combo) = &rule.combo_with {
            if !inns.contains(&combo.as_str()) {
                continue;
            }
        }
        if let Some(a) = age_months {
            if rule.age_min_months.is_some_and(|lo| a < lo)
                || rule.age_max_months.is_some_and(|hi| a >= hi)
            {
                continue;
            }
        }
        let needs_weight = rule.mg_per_kg_per_dose.is_some();
        if needs_weight {
            let Some(w) = weight_kg else { continue };
            if w < rule.weight_min_kg || w >= rule.weight_max_kg {
                continue;
            }
        } else if let Some(w) = weight_kg {
            if w < rule.weight_min_kg || w >= rule.weight_max_kg {
                continue;
            }
        }
        let mut score: i64 = 10;
        if let Some(prefix) = &rule.icd10_prefix {
            if icd10_codes
                .iter()
                .any(|c| c.to_uppercase().starts_with(prefix.as_str()))
            {
                score += 100;
            } else {
                continue; // indication-specific rule, wrong encounter
            }
        }
        if rule.fixed_mg_per_dose.is_some() {
            score += 5;
        }
        if rule.combo_with.is_some() {
            score += 20; // combination-specific rule beats plain-ingredient rule
        }
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, rule));
        }
    }
    let rule = best?.1;

    let (dose_mg_raw, calc_parts) = if let Some(per_kg) = rule.mg_per_kg_per_dose {
        let w = weight_kg?;
        let raw = per_kg * w;
        let capped = rule
            .max_fixed_mg_per_dose
            .map(|cap| raw.min(cap))
            .unwrap_or(raw);
        let mut text = format!("{} kg × {} mg/kg/dose = {} mg", fmt_num(w), fmt_num(per_kg), fmt_num(raw));
        if capped < raw {
            text.push_str(&format!(" → capped {} mg/dose", fmt_num(capped)));
        }
        (capped, text)
    } else {
        (rule.fixed_mg_per_dose?, format!("{} mg/dose (fixed)", fmt_num(rule.fixed_mg_per_dose?)))
    };

    let (amount_per_unit, amount_unit) = product
        .amount_of(&rule.ingredient)
        .unwrap_or((0.0, "mg"));
    let liquid = amount_unit == "mg/ml"
        || product
            .dosage_form
            .to_lowercase()
            .contains("suspension");
    let (units_per_dose, unit_label) = if amount_per_unit > 0.0 {
        let is_puff = product.dosage_form.to_lowercase().contains("inhal");
        let label = if amount_unit == "mg/ml" {
            "ml".to_string()
        } else if is_puff {
            "puff(s)".to_string()
        } else {
            "tablet(s)".to_string()
        };
        (Some(round_units(dose_mg_raw / amount_per_unit, liquid)), label)
    } else {
        (None, "tablet(s)".to_string())
    };
    let actual_mg = match units_per_dose {
        Some(u) if amount_per_unit > 0.0 => u * amount_per_unit,
        _ => dose_mg_raw,
    };

    let mut warnings = Vec::new();
    if let Some(min_mo) = rule.min_age_warning_months {
        if age_months.is_some_and(|a| a < min_mo) {
            warnings.push(format!(
                "Usually not for under-{}s — check before prescribing",
                if min_mo % 12 == 0 {
                    format!("{} years", min_mo / 12)
                } else {
                    format!("{min_mo} months")
                }
            ));
        }
    }
    if product.min_age_months.is_some_and(|min_mo| age_months.is_some_and(|a| a < min_mo)) {
        warnings.push(format!(
            "{} not recommended under {} years",
            product.brand,
            product.min_age_months.unwrap() / 12
        ));
    }
    let per_day = actual_mg * rule.doses_per_day as f64;
    if let Some(cap) = rule.max_fixed_mg_day {
        if per_day > cap + 0.001 {
            warnings.push(format!(
                "Guide total {} mg/day exceeds max {} mg/day — adjust",
                fmt_num(per_day),
                fmt_num(cap)
            ));
        }
    }
    if let (Some(w), Some(cap_kg)) = (weight_kg, rule.max_mg_per_kg_day) {
        if per_day > cap_kg * w + 0.001 {
            warnings.push(format!(
                "Guide total {} mg/kg/day exceeds max {} mg/kg/day",
                fmt_num(per_day / w),
                fmt_num(cap_kg)
            ));
        }
    }

    let dose_text = match units_per_dose {
        Some(u) => {
            if unit_label == "ml" {
                format!("{}ml", fmt_num(u))
            } else if unit_label == "puff(s)" {
                format!("{} puff(s)", fmt_num(u))
            } else {
                format!("{} × {}mg", fmt_num(u), fmt_num(amount_per_unit))
            }
        }
        None => format!("{}mg", fmt_num(actual_mg)),
    };
    let duration_text = match rule.duration_days {
        Some(1) => "1 day".to_string(),
        Some(d) if d % 7 == 0 && d >= 7 => format!("{} week{}", d / 7, if d == 7 { "" } else { "s" }),
        Some(d) => format!("{d} days"),
        None => "PRN (as needed)".to_string(),
    };
    let quantity = match (units_per_dose, rule.duration_days) {
        (Some(u), Some(days)) if rule.doses_per_day > 0 => {
            Some((u * rule.doses_per_day as f64 * days as f64).round().max(1.0) as i64)
        }
        _ => None,
    };
    let calculation = format!("{calc_parts} → {}, {} × {}", dose_text, rule.frequency, duration_text);
    let (structured_amount, structured_unit) = match (units_per_dose, unit_label.as_str()) {
        (Some(u), "ml") => (Some(u), Some("mL".to_string())),
        (Some(u), "puff(s)") => (Some(u), Some("puff".to_string())),
        (Some(u), _) => (Some(u), Some("tablet".to_string())),
        (None, _) => (Some(actual_mg), Some("mg".to_string())),
    };

    Some(DoseSuggestion {
        ingredient: rule.ingredient.clone(),
        indication: rule.indication.clone(),
        dose_mg: actual_mg,
        units_per_dose,
        unit_label,
        dose_text,
        frequency: rule.frequency.clone(),
        route: rule.route.clone(),
        duration_text,
        quantity,
        instructions: rule.instructions.clone(),
        warnings,
        calculation,
        source: rule.source.clone(),
        aware_class: ingredients
            .iter()
            .find(|i| i.inn == rule.ingredient)
            .map(|i| i.aware_class.clone())
            .unwrap_or_default(),
        dose_amount: structured_amount,
        dose_unit: structured_unit,
        interval_hours: (rule.doses_per_day > 0).then(|| (24 / rule.doses_per_day).max(1)),
        max_single_dose_mg: rule.max_fixed_mg_per_dose,
        max_daily_dose_mg: rule.max_fixed_mg_day,
        prn: rule.duration_days.is_none(),
    })
}

// ---------- Seed data ----------
// (inn, aliases, ATC, AWaRe class)
pub type IngredientRow = (&'static str, &'static str, &'static str, &'static str);
pub const INGREDIENTS: &[IngredientRow] = &[
    ("amoxicillin", "amoxil;amox", "J01CA04", "ACCESS"),
    ("clavulanic acid", "clavulanate", "", ""),
    ("metronidazole", "flagyl", "J01XD01", "ACCESS"),
    ("ciprofloxacin", "cipro", "J01MA02", "WATCH"),
    ("azithromycin", "zithromax", "J01FA10", "WATCH"),
    ("doxycycline", "vibramycin", "J01AA02", "ACCESS"),
    ("ceftriaxone", "rocephin", "J01DD04", "WATCH"),
    ("paracetamol", "acetaminophen;panadol;pcm", "N02BE01", ""),
    ("caffeine", "", "", ""),
    ("ibuprofen", "brufen;advil", "M01AE01", ""),
    ("diclofenac", "voltaren", "M01AB05", ""),
    ("aspirin", "disprin;acetylsalicylic acid", "N02BA01", ""),
    ("artemether", "coartem component", "P01BF01", ""),
    ("lumefantrine", "", "P01BF02", ""),
    ("quinine", "", "P01BC01", ""),
    ("albendazole", "zentel", "P02CA03", ""),
    ("mebendazole", "vermox", "P02CA01", ""),
    ("sulfamethoxazole", "septrin component", "J01EC01", "ACCESS"),
    ("trimethoprim", "septrin component", "J01EA01", "ACCESS"),
    ("oral rehydration salts", "ors", "A06AD", ""),
    ("zinc sulfate", "zinc", "A12CB01", ""),
    ("fluconazole", "diflucan", "J02AC01", ""),
    ("omeprazole", "losec", "A02BC01", ""),
    ("amlodipine", "", "C08CA01", ""),
    ("metformin", "glucophage", "A10BA02", ""),
    ("salbutamol", "ventolin;salbutamol inhaler", "R03AC02", ""),
    ("chlorpheniramine", "chlorphenamine;piriton", "R06AB04", ""),
    ("cetirizine", "", "R06AE07", ""),
    ("ferrous sulfate", "iron;ferrous fumarate", "B03AA07", ""),
    ("folic acid", "folate", "B03BB01", ""),
    ("penicillin V", "phenoxymethylpenicillin", "J01CE02", "ACCESS"),
    ("ampicillin", "", "J01CA01", "ACCESS"),
    ("gentamicin", "", "J01GB03", "ACCESS"),
];

// (brand, form, min_age_months, aliases, composition[(inn, amount, unit)])
pub type ProductRow = (
    &'static str,
    &'static str,
    Option<i64>,
    &'static str,
    &'static [(&'static str, f64, &'static str)],
);
pub const PRODUCTS: &[ProductRow] = &[
    ("Amoxicillin 250mg", "capsule", None, "amoxil", &[("amoxicillin", 250.0, "mg")]),
    ("Amoxicillin 500mg", "capsule", None, "amoxil", &[("amoxicillin", 500.0, "mg")]),
    ("Amoxicillin suspension 250mg/5ml", "suspension", None, "amoxil suspension", &[("amoxicillin", 50.0, "mg/ml")]),
    ("Augmentin 500/125mg", "tablet", None, "co-amoxiclav;amoxiclav", &[("amoxicillin", 500.0, "mg"), ("clavulanic acid", 125.0, "mg")]),
    ("Metronidazole 400mg", "tablet", None, "flagyl", &[("metronidazole", 400.0, "mg")]),
    ("Metronidazole 200mg", "tablet", None, "flagyl", &[("metronidazole", 200.0, "mg")]),
    ("Ciprofloxacin 500mg", "tablet", None, "cipro", &[("ciprofloxacin", 500.0, "mg")]),
    ("Azithromycin 250mg", "capsule", None, "zithromax", &[("azithromycin", 250.0, "mg")]),
    ("Azithromycin 500mg", "tablet", None, "zithromax", &[("azithromycin", 500.0, "mg")]),
    ("Doxycycline 100mg", "capsule", None, "vibramycin", &[("doxycycline", 100.0, "mg")]),
    ("Ceftriaxone 1g injection", "injection", None, "rocephin", &[("ceftriaxone", 1000.0, "mg")]),
    ("Paracetamol 500mg", "tablet", None, "panadol;pcm500", &[("paracetamol", 500.0, "mg")]),
    ("Panadol 500mg", "tablet", None, "panadol plain", &[("paracetamol", 500.0, "mg")]),
    ("Panadol Extra", "tablet", Some(144), "panadol extra", &[("paracetamol", 500.0, "mg"), ("caffeine", 65.0, "mg")]),
    ("Paracetamol suspension 120mg/5ml", "suspension", None, "calpol;paracetamol syrup", &[("paracetamol", 24.0, "mg/ml")]),
    ("Ibuprofen 400mg", "tablet", None, "brufen", &[("ibuprofen", 400.0, "mg")]),
    ("Ibuprofen 200mg", "tablet", None, "brufen", &[("ibuprofen", 200.0, "mg")]),
    ("Diclofenac 50mg", "tablet", None, "voltaren", &[("diclofenac", 50.0, "mg")]),
    ("Aspirin 300mg", "tablet", Some(192), "disprin", &[("aspirin", 300.0, "mg")]),
    ("Coartem 20/120mg", "tablet", None, "artemether lumefantrine;coartem", &[("artemether", 20.0, "mg"), ("lumefantrine", 120.0, "mg")]),
    ("Quinine 300mg", "tablet", None, "", &[("quinine", 300.0, "mg")]),
    ("Albendazole 400mg", "tablet", None, "zentel", &[("albendazole", 400.0, "mg")]),
    ("Mebendazole 100mg", "tablet", None, "vermox", &[("mebendazole", 100.0, "mg")]),
    ("Septrin 400/80mg", "tablet", None, "co-trimoxazole;cotrimoxazole;trimethoprim sulfamethoxazole", &[("trimethoprim", 80.0, "mg"), ("sulfamethoxazole", 400.0, "mg")]),
    ("ORS sachet", "sachet", None, "oral rehydration salts", &[("oral rehydration salts", 1.0, "sachet")]),
    ("Zinc sulfate 20mg dispersible", "dispersible tablet", None, "zinc", &[("zinc sulfate", 20.0, "mg")]),
    ("Fluconazole 150mg", "capsule", None, "diflucan", &[("fluconazole", 150.0, "mg")]),
    ("Omeprazole 20mg", "capsule", None, "losec", &[("omeprazole", 20.0, "mg")]),
    ("Amlodipine 5mg", "tablet", None, "", &[("amlodipine", 5.0, "mg")]),
    ("Amlodipine 10mg", "tablet", None, "", &[("amlodipine", 10.0, "mg")]),
    ("Metformin 500mg", "tablet", None, "glucophage", &[("metformin", 500.0, "mg")]),
    ("Salbutamol inhaler 100mcg", "inhaler", None, "ventolin inhaler", &[("salbutamol", 0.1, "mg")]),
    ("Chlorpheniramine 4mg", "tablet", None, "chlorphenamine;piriton", &[("chlorpheniramine", 4.0, "mg")]),
    ("Cetirizine 10mg", "tablet", None, "", &[("cetirizine", 10.0, "mg")]),
    ("Ferrous sulfate 200mg", "tablet", None, "iron tablets", &[("ferrous sulfate", 200.0, "mg")]),
    ("Folic acid 5mg", "tablet", None, "folate", &[("folic acid", 5.0, "mg")]),
    ("Penicillin V 250mg", "tablet", None, "phenoxymethylpenicillin", &[("penicillin V", 250.0, "mg")]),
    ("Ampicillin 250mg", "capsule", None, "", &[("ampicillin", 250.0, "mg")]),
    ("Gentamicin 40mg/ml injection", "injection", None, "", &[("gentamicin", 40.0, "mg/ml")]),
];

// (ingredient, indication, icd_prefix, combo_with, age_min_mo, age_max_mo,
//  wt_min, wt_max_exclusive, mg_per_kg_per_dose, fixed_mg_per_dose,
//  doses_per_day, frequency, route, duration_days,
//  max_mg_per_kg_day, max_fixed_mg_day, max_fixed_mg_per_dose,
//  min_age_warning_mo, instructions, source)
pub type RuleRow = (
    &'static str, &'static str, Option<&'static str>, Option<&'static str>,
    Option<i64>, Option<i64>, f64, f64, Option<f64>, Option<f64>,
    i64, &'static str, &'static str, Option<i64>,
    Option<f64>, Option<f64>, Option<f64>, Option<i64>, &'static str, &'static str,
);
const A: &str = "WHO AWaRe Antibiotic Book 2022";
const M: &str = "MSF Essential Drugs guide 2024";
pub const DOSE_RULES: &[RuleRow] = &[
    // Amoxicillin — pneumonia (child, weight-based; ≥20kg fixed per WHO band)
    ("amoxicillin", "Pneumonia (child)", Some("J1"), None, Some(1), Some(216), 3.0, 20.0, Some(40.0), None, 2, "BD", "oral", Some(5), Some(90.0), None, Some(1000.0), None, "After food", A),
    ("amoxicillin", "Pneumonia", Some("J1"), None, None, None, 20.0, 999.0, None, Some(1000.0), 2, "BD", "oral", Some(5), None, Some(2000.0), None, None, "After food", A),
    // Amoxicillin — other infections
    ("amoxicillin", "Other bacterial infection (mild, adult)", None, None, None, None, 40.0, 999.0, None, Some(500.0), 2, "BD", "oral", Some(5), None, Some(1000.0), None, None, "After food", M),
    ("amoxicillin", "Other bacterial infection (child)", None, None, None, Some(144), 3.0, 40.0, Some(15.0), None, 2, "BD", "oral", Some(5), Some(45.0), None, Some(500.0), None, "After food", M),
    // Co-amoxiclav (dosed on amoxicillin component)
    ("amoxicillin", "Moderate infection (adult)", None, Some("clavulanic acid"), None, None, 40.0, 999.0, None, Some(500.0), 3, "TDS", "oral", Some(5), None, Some(1500.0), None, None, "With food", A),
    ("amoxicillin", "Moderate infection (child)", None, Some("clavulanic acid"), None, Some(144), 3.0, 40.0, Some(25.0), None, 2, "BD", "oral", Some(5), None, None, Some(500.0), None, "With food", M),
    // Paracetamol
    ("paracetamol", "Pain/fever (child by weight)", None, None, None, Some(144), 0.0, 50.0, Some(15.0), None, 4, "q4-6h PRN", "oral", None, Some(60.0), None, Some(1000.0), None, "As needed for pain/fever", M),
    ("paracetamol", "Pain/fever (adult)", None, None, Some(144), None, 50.0, 999.0, None, Some(1000.0), 4, "q4-6h PRN", "oral", None, None, Some(4000.0), None, None, "As needed for pain/fever", M),
    ("paracetamol", "Pain/fever (12-15y)", None, None, Some(144), Some(192), 0.0, 50.0, Some(15.0), None, 4, "q4-6h PRN", "oral", None, Some(60.0), None, Some(500.0), None, "As needed for pain/fever", M),
    // Ibuprofen
    ("ibuprofen", "Pain/inflammation (child)", None, None, None, Some(144), 3.0, 999.0, Some(10.0), None, 3, "TDS", "oral", Some(7), Some(30.0), None, Some(400.0), Some(3), "With food", M),
    ("ibuprofen", "Pain/inflammation (adult)", None, None, Some(144), None, 40.0, 999.0, None, Some(400.0), 3, "TDS", "oral", Some(7), None, Some(1200.0), None, None, "With food", M),
    // Metronidazole
    ("metronidazole", "Anaerobic/dental infection (adult)", None, None, Some(144), None, 40.0, 999.0, None, Some(400.0), 3, "TDS", "oral", Some(5), None, Some(1200.0), None, None, "No alcohol", M),
    ("metronidazole", "Anaerobic infection (child)", None, None, None, Some(144), 3.0, 40.0, Some(7.5), None, 3, "TDS", "oral", Some(5), None, None, Some(400.0), None, "", M),
    // Ciprofloxacin / azithromycin / doxycycline
    ("ciprofloxacin", "Bacterial infection (adult)", None, None, Some(216), None, 40.0, 999.0, None, Some(500.0), 2, "BD", "oral", Some(7), None, Some(1000.0), None, None, "", A),
    ("azithromycin", "Respiratory infection (child)", None, None, None, Some(216), 3.0, 999.0, Some(10.0), None, 1, "OD", "oral", Some(3), None, None, Some(500.0), None, "", A),
    ("azithromycin", "Respiratory infection (adult)", None, None, Some(216), None, 40.0, 999.0, None, Some(500.0), 1, "OD", "oral", Some(3), None, Some(500.0), None, None, "", A),
    ("doxycycline", "Bacterial infection (adult)", None, None, Some(96), None, 40.0, 999.0, None, Some(100.0), 2, "BD", "oral", Some(7), None, Some(200.0), None, None, "With water, stay upright", A),
    ("doxycycline", "Bacterial infection (child ≥8y)", None, None, Some(96), Some(216), 20.0, 40.0, Some(2.2), None, 2, "BD", "oral", Some(7), None, None, Some(100.0), None, "With water, stay upright", A),
    // Ceftriaxone / gentamicin (facility)
    ("ceftriaxone", "Severe infection (adult)", None, None, Some(144), None, 40.0, 999.0, None, Some(1000.0), 1, "OD", "IM/IV", Some(7), None, Some(1000.0), None, None, "Facility use", A),
    ("ceftriaxone", "Severe infection (child)", None, None, None, Some(144), 3.0, 40.0, Some(50.0), None, 1, "OD", "IM/IV", Some(7), None, None, Some(2000.0), None, "Facility use", A),
    ("gentamicin", "Severe infection (facility)", None, None, None, None, 2.0, 999.0, Some(7.5), None, 1, "OD", "IM/IV", Some(7), None, None, Some(500.0), None, "Check renal function", A),
    // Artemether-lumefantrine weight bands (dose = artemether component)
    ("artemether", "Malaria (uncomplicated)", Some("B5"), None, None, None, 5.0, 15.0, None, Some(20.0), 2, "BD", "oral", Some(3), None, None, None, None, "With fatty food", M),
    ("artemether", "Malaria (uncomplicated)", Some("B5"), None, None, None, 15.0, 25.0, None, Some(40.0), 2, "BD", "oral", Some(3), None, None, None, None, "With fatty food", M),
    ("artemether", "Malaria (uncomplicated)", Some("B5"), None, None, None, 25.0, 35.0, None, Some(60.0), 2, "BD", "oral", Some(3), None, None, None, None, "With fatty food", M),
    ("artemether", "Malaria (uncomplicated)", Some("B5"), None, None, None, 35.0, 999.0, None, Some(80.0), 2, "BD", "oral", Some(3), None, None, None, None, "With fatty food", M),
    ("quinine", "Malaria (oral, where used)", Some("B5"), None, None, None, 3.0, 999.0, Some(10.0), None, 3, "TDS", "oral", Some(7), None, None, Some(650.0), None, "", M),
    // Deworming
    ("albendazole", "Soil-transmitted helminths (≥2y)", None, None, Some(24), None, 0.0, 999.0, None, Some(400.0), 1, "OD", "oral", Some(1), None, None, None, None, "Single dose; with fatty food", M),
    ("albendazole", "Soil-transmitted helminths (12-24mo)", None, None, Some(12), Some(24), 0.0, 999.0, None, Some(200.0), 1, "OD", "oral", Some(1), None, None, None, None, "Single dose", M),
    ("mebendazole", "Soil-transmitted helminths", None, None, Some(12), None, 0.0, 999.0, None, Some(100.0), 2, "BD", "oral", Some(3), None, None, None, None, "", M),
    // Co-trimoxazole (dosed on trimethoprim component)
    ("trimethoprim", "UTI / moderate infection (adult)", Some("N39"), Some("sulfamethoxazole"), Some(144), None, 40.0, 999.0, None, Some(80.0), 2, "BD", "oral", Some(7), None, None, None, None, "With water", M),
    ("trimethoprim", "UTI (child)", Some("N39"), Some("sulfamethoxazole"), None, Some(144), 3.0, 40.0, Some(4.0), None, 2, "BD", "oral", Some(7), None, None, None, None, "", M),
    // Diarrhoea adjuncts
    ("zinc sulfate", "Acute diarrhoea (<6mo)", Some("A0"), None, None, Some(6), 0.0, 999.0, None, Some(10.0), 1, "OD", "oral", Some(10), None, None, None, None, "With ORS", M),
    ("zinc sulfate", "Acute diarrhoea (≥6mo)", Some("A0"), None, Some(6), None, 0.0, 999.0, None, Some(20.0), 1, "OD", "oral", Some(10), None, None, None, None, "With ORS", M),
    // Penicillins
    ("penicillin V", "Streptococcal pharyngitis (adult)", Some("J02"), None, Some(144), None, 40.0, 999.0, None, Some(500.0), 4, "QDS", "oral", Some(5), None, Some(2000.0), None, None, "", A),
    ("ampicillin", "Bacterial infection (child)", None, None, None, Some(144), 3.0, 40.0, Some(25.0), None, 4, "QDS", "oral", Some(5), None, None, Some(500.0), None, "", A),
    // Symptomatic / chronic templates
    ("diclofenac", "Pain/inflammation (adult)", None, None, Some(216), None, 40.0, 999.0, None, Some(50.0), 3, "TDS", "oral", Some(7), None, Some(150.0), None, None, "With food", M),
    ("aspirin", "Pain/fever (adult)", None, None, Some(192), None, 40.0, 999.0, None, Some(300.0), 4, "q4-6h PRN", "oral", None, None, Some(2400.0), None, None, "With food", M),
    ("fluconazole", "Vaginal candidiasis (adult)", Some("B37"), None, Some(216), None, 40.0, 999.0, None, Some(150.0), 1, "OD", "oral", Some(1), None, None, None, None, "Single dose", M),
    ("omeprazole", "Acid reflux/dyspepsia (adult)", None, None, Some(216), None, 40.0, 999.0, None, Some(20.0), 1, "OD", "oral", Some(14), None, None, None, None, "Before food", M),
    ("amlodipine", "Hypertension (adult)", Some("I1"), None, Some(216), None, 40.0, 999.0, None, Some(5.0), 1, "OD", "oral", Some(30), None, None, None, None, "Daily, long-term", M),
    ("metformin", "Type 2 diabetes (adult)", Some("E11"), None, Some(216), None, 40.0, 999.0, None, Some(500.0), 2, "BD", "oral", Some(30), None, Some(1000.0), None, None, "With food; titrate", M),
    ("salbutamol", "Asthma/wheeze (reliever)", Some("J45"), None, None, None, 0.0, 999.0, None, Some(0.2), 4, "q4-6h PRN", "inhaled", None, None, None, None, None, "Inhaled reliever", M),
    ("chlorpheniramine", "Allergy symptoms (adult)", None, None, Some(144), None, 40.0, 999.0, None, Some(4.0), 3, "TDS PRN", "oral", Some(7), None, Some(12.0), None, None, "May cause drowsiness", M),
    ("cetirizine", "Allergy symptoms (adult)", None, None, Some(144), None, 40.0, 999.0, None, Some(10.0), 1, "OD", "oral", Some(7), None, None, None, None, "", M),
    ("ferrous sulfate", "Iron-deficiency anaemia (adult)", Some("D50"), None, Some(144), None, 40.0, 999.0, None, Some(200.0), 1, "OD", "oral", Some(30), None, None, None, None, "On empty stomach if tolerated", M),
    ("folic acid", "Anaemia/pregnancy (adult)", None, None, Some(144), None, 40.0, 999.0, None, Some(5.0), 1, "OD", "oral", Some(30), None, None, None, None, "", M),
];

pub fn seed_ingredients() -> Vec<DrugIngredient> {
    INGREDIENTS
        .iter()
        .map(|(inn, aliases, atc, aware)| DrugIngredient {
            inn: (*inn).to_string(),
            aliases: (*aliases).to_string(),
            atc: (*atc).to_string(),
            aware_class: (*aware).to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product(brand: &str) -> DrugProduct {
        PRODUCTS
            .iter()
            .find(|r| r.0 == brand)
            .map(|r| DrugProduct {
                id: brand.to_string(),
                brand: r.0.to_string(),
                dosage_form: r.1.to_string(),
                min_age_months: r.2,
                aliases: r.3.to_string(),
                composition: r.4.iter().map(|(i, a, u)| (i.to_string(), *a, u.to_string())).collect(),
            })
            .expect("seed product")
    }

    fn rules() -> Vec<DoseRule> {
        DOSE_RULES
            .iter()
            .map(|r| DoseRule {
                ingredient: r.0.to_string(),
                indication: r.1.to_string(),
                icd10_prefix: r.2.map(str::to_string),
                combo_with: r.3.map(str::to_string),
                age_min_months: r.4,
                age_max_months: r.5,
                weight_min_kg: r.6,
                weight_max_kg: r.7,
                mg_per_kg_per_dose: r.8,
                fixed_mg_per_dose: r.9,
                doses_per_day: r.10,
                frequency: r.11.to_string(),
                route: r.12.to_string(),
                duration_days: r.13,
                max_mg_per_kg_day: r.14,
                max_fixed_mg_day: r.15,
                max_fixed_mg_per_dose: r.16,
                min_age_warning_months: r.17,
                instructions: r.18.to_string(),
                source: r.19.to_string(),
            })
            .collect()
    }

    fn suggest(brand: &str, wt: Option<f64>, age_mo: Option<i64>, icd: &[&str]) -> DoseSuggestion {
        let codes: Vec<String> = icd.iter().map(|s| s.to_string()).collect();
        suggest_dose(&product(brand), &rules(), &seed_ingredients(), wt, age_mo, &codes)
            .unwrap_or_else(|| panic!("no suggestion for {brand}"))
    }

    #[test]
    fn seed_integrity() {
        let inns: Vec<&str> = INGREDIENTS.iter().map(|r| r.0).collect();
        for p in PRODUCTS {
            assert!(!p.4.is_empty(), "{} has no composition", p.0);
            for (inn, _, _) in p.4 {
                assert!(inns.contains(inn), "{} uses unknown ingredient {inn}", p.0);
            }
        }
        for r in DOSE_RULES {
            assert!(inns.contains(&r.0), "rule for unknown ingredient {}", r.0);
        }
        assert!(PRODUCTS.len() >= 30);
        assert!(DOSE_RULES.len() >= 40);
    }

    #[test]
    fn child_pneumonia_weight_based() {
        // 12 kg child, pneumonia: 40 mg/kg/dose BD capped 1000 → ~500mg/dose = 2×250 BD
        let s = suggest("Amoxicillin 250mg", Some(12.0), Some(36), &["J15.9"]);
        assert_eq!(s.frequency, "BD");
        assert!((s.dose_mg - 500.0).abs() < 1.0, "dose {}mg", s.dose_mg);
        assert_eq!(s.units_per_dose, Some(2.0));
        assert_eq!(s.quantity, Some(20)); // 2 × 2/day × 5d
    }

    #[test]
    fn adult_pneumonia_fixed_band() {
        let s = suggest("Amoxicillin 250mg", Some(40.0), Some(300), &["J18.9"]);
        assert_eq!(s.dose_mg, 1000.0);
        assert_eq!(s.units_per_dose, Some(4.0)); // 4×250 BD — not the mild-infection 2×2
    }

    #[test]
    fn mild_infection_is_two_by_two() {
        // The user's example: 40kg, amox 250mg, non-pneumonia → 500mg BD = 2×250 BD
        let s = suggest("Amoxicillin 250mg", Some(40.0), Some(120), &["N39.0"]);
        assert_eq!(s.dose_mg, 500.0);
        assert_eq!(s.units_per_dose, Some(2.0));
        assert_eq!(s.frequency, "BD");
    }

    #[test]
    fn panadol_extra_composition_and_age_warning() {
        let p = product("Panadol Extra");
        assert_eq!(p.composition_text(), "paracetamol 500mg + caffeine 65mg");
        let child = suggest("Panadol Extra", Some(40.0), Some(120), &["R50.9"]);
        assert!(
            child.warnings.iter().any(|w| w.contains("not recommended")),
            "warnings: {:?}",
            child.warnings
        );
        let adult = suggest("Panadol Extra", Some(70.0), Some(300), &["R51"]);
        assert_eq!(adult.dose_mg, 1000.0);
        assert_eq!(adult.units_per_dose, Some(2.0)); // 2 tabs, max 4g/day via cap
    }

    #[test]
    fn paracetamol_child_never_exceeds_daily_cap_by_design() {
        let s = suggest("Paracetamol 500mg", Some(20.0), Some(60), &["R50.9"]);
        // 15mg/kg = 300mg → rounded to 0.5 tab (250mg); 4 doses/day stays ≤60mg/kg/day
        assert!(s.dose_mg * 4.0 <= 60.0 * 20.0 + 0.001, "daily {}", s.dose_mg * 4.0);
    }

    #[test]
    fn coartem_weight_bands() {
        let s = suggest("Coartem 20/120mg", Some(18.0), Some(72), &["B54"]);
        assert_eq!(s.dose_mg, 40.0);
        assert_eq!(s.units_per_dose, Some(2.0)); // 2 tabs BD × 3d
        assert_eq!(s.quantity, Some(12));
        let adult = suggest("Coartem 20/120mg", Some(60.0), Some(300), &["B54"]);
        assert_eq!(adult.units_per_dose, Some(4.0));
    }

    #[test]
    fn combo_rule_does_not_leak_to_plain_amoxicillin() {
        // Plain amox must not get the co-amoxiclav TDS adult rule.
        let s = suggest("Amoxicillin 500mg", Some(70.0), Some(300), &["K04.7"]);
        assert_eq!(s.frequency, "BD");
        let combo = suggest("Augmentin 500/125mg", Some(70.0), Some(300), &["K04.7"]);
        assert_eq!(combo.frequency, "TDS");
        assert_eq!(combo.units_per_dose, Some(1.0));
    }
}
