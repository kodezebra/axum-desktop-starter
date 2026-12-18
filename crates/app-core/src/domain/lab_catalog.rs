//! Seeded catalogue transcribed from the clinic's paper laboratory
//! request form (sections and tube types as printed there).
//!
//! Prices are intentionally 0: each clinic sets its own charges.
//! LOINC is filled in only where well established; local codes are
//! the stable identity. Entries use one constructor per value type
//! so a field can never land in the wrong column.

pub struct SeedTest {
    pub code: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub specimen: &'static str,
    pub tube: Option<&'static str>,
    pub value_type: &'static str,
    pub unit: Option<&'static str>,
    pub ref_low: Option<f64>,
    pub ref_high: Option<f64>,
    pub ref_text: Option<&'static str>,
    pub critical_low: Option<f64>,
    pub critical_high: Option<f64>,
    pub loinc: Option<&'static str>,
    pub synonyms: Option<&'static str>,
    pub allowed: &'static [&'static str],
    pub normal: &'static [&'static str],
    pub explanation: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
const fn num(
    code: &'static str,
    name: &'static str,
    category: &'static str,
    specimen: &'static str,
    tube: &'static str,
    unit: &'static str,
    lo: Option<f64>,
    hi: Option<f64>,
    ref_text: Option<&'static str>,
    clo: Option<f64>,
    chi: Option<f64>,
    loinc: Option<&'static str>,
    synonyms: &'static str,
    explanation: &'static str,
) -> SeedTest {
    SeedTest {
        code,
        name,
        category,
        specimen,
        tube: Some(tube),
        value_type: "NUMERIC",
        unit: Some(unit),
        ref_low: lo,
        ref_high: hi,
        ref_text,
        critical_low: clo,
        critical_high: chi,
        loinc,
        synonyms: Some(synonyms),
        allowed: &[],
        normal: &[],
        explanation: Some(explanation),
    }
}

#[allow(clippy::too_many_arguments)]
const fn coded(
    code: &'static str,
    name: &'static str,
    category: &'static str,
    specimen: &'static str,
    tube: &'static str,
    synonyms: &'static str,
    allowed: &'static [&'static str],
    normal: &'static [&'static str],
    explanation: &'static str,
) -> SeedTest {
    SeedTest {
        code,
        name,
        category,
        specimen,
        tube: Some(tube),
        value_type: "CODED",
        unit: None,
        ref_low: None,
        ref_high: None,
        ref_text: None,
        critical_low: None,
        critical_high: None,
        loinc: None,
        synonyms: Some(synonyms),
        allowed,
        normal,
        explanation: Some(explanation),
    }
}

const fn text(
    code: &'static str,
    name: &'static str,
    category: &'static str,
    specimen: &'static str,
    tube: &'static str,
    synonyms: &'static str,
    explanation: &'static str,
) -> SeedTest {
    SeedTest {
        code,
        name,
        category,
        specimen,
        tube: Some(tube),
        value_type: "TEXT",
        unit: None,
        ref_low: None,
        ref_high: None,
        ref_text: None,
        critical_low: None,
        critical_high: None,
        loinc: None,
        synonyms: Some(synonyms),
        allowed: &[],
        normal: &[],
        explanation: Some(explanation),
    }
}

/// Imaging study: ordered like a lab test, performed in the imaging
/// room (no specimen/tube), reported as free TEXT. Category
/// "Imaging" is what the UI keys the study-step labels off.
const fn imaging(
    code: &'static str,
    name: &'static str,
    synonyms: &'static str,
    explanation: &'static str,
) -> SeedTest {
    SeedTest {
        code,
        name,
        category: "Imaging",
        specimen: "Imaging",
        tube: None,
        value_type: "TEXT",
        unit: None,
        ref_low: None,
        ref_high: None,
        ref_text: None,
        critical_low: None,
        critical_high: None,
        loinc: None,
        synonyms: Some(synonyms),
        allowed: &[],
        normal: &[],
        explanation: Some(explanation),
    }
}

const fn panel(
    code: &'static str,
    name: &'static str,
    category: &'static str,
    specimen: &'static str,
    tube: &'static str,
    synonyms: &'static str,
) -> SeedTest {
    SeedTest {
        code,
        name,
        category,
        specimen,
        tube: Some(tube),
        value_type: "PANEL",
        unit: None,
        ref_low: None,
        ref_high: None,
        ref_text: None,
        critical_low: None,
        critical_high: None,
        loinc: None,
        synonyms: Some(synonyms),
        allowed: &[],
        normal: &[],
        explanation: None,
    }
}

/// One test per line by design (a printable data table matching
/// the paper form); rustfmt would explode each row to ~17 lines.
#[rustfmt::skip]
pub const SEED_TESTS: &[SeedTest] = &[
    // ---- Hematology ----
    panel("LAB-CBC", "Complete Blood Count", "Hematology", "Blood", "EDTA - Purple Top", "cbc;full blood count",),
    num("LAB-HB", "Haemoglobin", "Hematology", "Blood", "EDTA - Purple Top", "g/dL", Some(12.0), Some(16.0), Some("Adult guide: women 12.0-16.0, men 13.0-17.5"), Some(7.0), None, Some("718-7"), "haemoglobin;hemoglobin;hb", "checks the oxygen-carrying part of your blood",),
    num("LAB-WBC", "White Blood Cell Count", "Hematology", "Blood", "EDTA - Purple Top", "×10⁹/L", Some(4.0), Some(11.0), Some("Adult guide 4.0-11.0"), None, None, Some("6690-2"), "wbc;white cells", "checks infection-fighting white blood cells",),
    num("LAB-PLT", "Platelet Count", "Hematology", "Blood", "EDTA - Purple Top", "×10⁹/L", Some(150.0), Some(400.0), None, Some(50.0), None, Some("777-3"), "platelets;plt", "checks cells that help blood clot",),
    num("LAB-RBC", "Red Blood Cell Count", "Hematology", "Blood", "EDTA - Purple Top", "×10¹²/L", Some(4.0), Some(5.5), None, None, None, Some("26450-7"), "rbc;red cells", "",),
    num("LAB-PCV", "Packed Cell Volume (Haematocrit)", "Hematology", "Blood", "EDTA - Purple Top", "%", Some(36.0), Some(46.0), None, None, None, Some("4544-3"), "pcv;haematocrit;hematocrit", "",),
    num("LAB-MCV", "Mean Cell Volume", "Hematology", "Blood", "EDTA - Purple Top", "fL", Some(80.0), Some(100.0), None, None, None, Some("787-8"), "mcv", "",),
    num("LAB-MCH", "Mean Cell Haemoglobin", "Hematology", "Blood", "EDTA - Purple Top", "pg", Some(27.0), Some(32.0), None, None, None, Some("785-6"), "mch", "",),
    num("LAB-MCHC", "Mean Cell Haemoglobin Concentration", "Hematology", "Blood", "EDTA - Purple Top", "g/dL", Some(32.0), Some(36.0), None, None, None, Some("786-4"), "mchc", "",),
    num("LAB-ESR", "ESR (Erythrocyte Sedimentation Rate)", "Hematology", "Blood", "EDTA - Purple Top", "mm/hr", Some(0.0), Some(20.0), Some("Guide only: rises with age and inflammation"), None, None, Some("30341-2"), "esr;sed rate", "",),
    coded("LAB-SICKLE", "Sickle Cell Test", "Hematology", "Blood", "EDTA - Purple Top", "sickle cell screening", &["Negative", "Positive"], &["Negative"], "looks for sickle cell trait or disease in the blood",),
    coded("LAB-HBE", "Hb Electrophoresis", "Hematology", "Blood", "EDTA - Purple Top", "haemoglobin electrophoresis;hemoglobin electrophoresis", &[ "Normal (AA)", "Sickle trait (AS)", "Sickle cell disease (SS)", "AC", "SC", "Other abnormal", ], &["Normal (AA)"], "shows which haemoglobin types are in your blood",),
    coded("LAB-ABO", "ABO + Rh Blood Group", "Hematology", "Blood", "EDTA - Purple Top", "blood group", &["O+", "O-", "A+", "A-", "B+", "B-", "AB+", "AB-"], &[], "your blood group letter and Rh type",),
    coded("LAB-MALARIA", "Malaria Parasite (Thick Smear)", "Hematology", "Blood", "EDTA - Purple Top", "blood slide;malaria film;malaria test", &[ "Negative", "Positive 1+", "Positive 2+", "Positive 3+", "Positive 4+", ], &["Negative"], "looks for malaria parasites in your blood",),
    // ---- Serology & Immunology ----
    coded("LAB-WIDAL", "Widal Agglutination (Slide)", "Serology & Immunology", "Serum", "Plain - Red Top", "widal", &["Negative", "Positive"], &["Negative"], "",),
    coded("LAB-BRUC", "Brucella Agglutination", "Serology & Immunology", "Serum", "Plain - Red Top", "brucella", &["Negative", "Positive"], &["Negative"], "",),
    coded("LAB-RF", "Rheumatoid Factor", "Serology & Immunology", "Serum", "Plain - Red Top", "rheumatoid factor", &["Negative", "Positive"], &["Negative"], "",),
    coded("LAB-HIV-ELISA", "HIV ELISA", "Serology & Immunology", "Serum", "Plain - Red Top", "hiv elisa", &["Non-reactive", "Reactive", "Inconclusive"], &["Non-reactive"], "looks for signs of HIV infection in the blood",),
    coded("LAB-HIV-SCR", "HIV Antibody Screening", "Serology & Immunology", "Serum", "Plain - Red Top", "hiv test;hiv screening", &["Negative", "Positive", "Inconclusive"], &["Negative"], "",),
    num("LAB-CD4", "CD4/CD8 Count", "Serology & Immunology", "Blood", "EDTA - Purple Top", "cells/µL", Some(400.0), Some(1600.0), Some("Guide only: varies by lab method"), None, None, None, "cd4;cd8", "",),
    coded("LAB-RPR", "RPR (VDRL)", "Serology & Immunology", "Serum", "Plain - Red Top", "rpr;vdrl;syphilis", &["Non-reactive", "Reactive"], &["Non-reactive"], "",),
    coded("LAB-TPHA", "TPHA", "Serology & Immunology", "Serum", "Plain - Red Top", "tpha;syphilis", &["Negative", "Positive"], &["Negative"], "",),
    coded("LAB-HBSAG", "HBsAg (Hepatitis B Surface Antigen)", "Serology & Immunology", "Serum", "Plain - Red Top", "hepatitis b;hbsag", &["Negative", "Positive"], &["Negative"], "",),
    coded("LAB-HEPC", "Hepatitis C Antibody", "Serology & Immunology", "Serum", "Plain - Red Top", "hepatitis c", &["Negative", "Positive"], &["Negative"], "",),
    coded("LAB-PREG", "Pregnancy Test (Urine)", "Serology & Immunology", "Urine", "Other", "pregnancy test;pt", &["Negative", "Positive"], &["Negative"], "checks for the pregnancy hormone in urine",),
    coded("LAB-CHLAM", "Chlamydia (Discharge)", "Serology & Immunology", "Swab", "Other", "chlamydia", &["Negative", "Positive"], &["Negative"], "",),
    coded("LAB-HPYL", "Helicobacter Pylori Screen", "Serology & Immunology", "Serum", "Plain - Red Top", "h pylori;helicobacter", &["Negative", "Positive"], &["Negative"], "",),
    // ---- Clinical Chemistry ----
    num("LAB-RBS", "Blood Sugar (Random)", "Clinical Chemistry", "Blood", "Fluoride - Gray Top", "mmol/L", Some(3.9), Some(7.8), Some("Random guide: usually below 7.8"), Some(2.8), Some(20.0), None, "sugar;random blood sugar;rbs;glucose random", "checks the sugar level in your blood",),
    num("LAB-FBS", "Blood Sugar (Fasting)", "Clinical Chemistry", "Blood", "Fluoride - Gray Top", "mmol/L", Some(3.9), Some(5.5), Some("Fasting guide: 3.9-5.5"), Some(2.8), Some(20.0), None, "fasting sugar;fbs;glucose fasting", "",),
    num("LAB-PPBS", "Blood Sugar (Post Prandial)", "Clinical Chemistry", "Blood", "Fluoride - Gray Top", "mmol/L", Some(3.9), Some(7.8), Some("Post-meal guide: usually below 7.8"), Some(2.8), Some(20.0), None, "ppbs;post meal sugar", "",),
    text("LAB-GTT", "Glucose Tolerance Test (GTT)", "Clinical Chemistry", "Blood", "Fluoride - Gray Top", "gtt;glucose tolerance", "",),
    num("LAB-CA", "Se. Calcium", "Clinical Chemistry", "Serum", "Plain - Red Top", "mmol/L", Some(2.15), Some(2.55), None, None, None, None, "calcium;ca++", "",),
    num("LAB-URIC", "Se. Uric Acid", "Clinical Chemistry", "Serum", "Plain - Red Top", "µmol/L", Some(200.0), Some(430.0), Some("Guide only: varies by sex"), None, None, None, "uric acid", "",),
    num("LAB-TP", "Total Protein", "Clinical Chemistry", "Serum", "Plain - Red Top", "g/L", Some(60.0), Some(80.0), None, None, None, None, "total protein", "",),
    // ---- Renal Function Tests ----
    num("LAB-CREA", "Se. Creatinine", "Renal Function Tests", "Serum", "Plain - Red Top", "µmol/L", Some(45.0), Some(90.0), Some("Guide only: varies by sex and muscle mass"), None, None, None, "creatinine", "checks how well the kidneys are working",),
    num("LAB-UREA", "Se. Urea", "Renal Function Tests", "Serum", "Plain - Red Top", "mmol/L", Some(2.5), Some(7.1), None, None, None, None, "urea", "",),
    panel("LAB-ELEC", "Se. Electrolytes (Na+ K+ Cl-)", "Renal Function Tests", "Serum", "Plain - Red Top", "electrolytes",),
    num("LAB-NA", "Sodium (Na+)", "Renal Function Tests", "Serum", "Plain - Red Top", "mmol/L", Some(135.0), Some(145.0), None, Some(120.0), Some(160.0), Some("2951-2"), "sodium;na+", "",),
    num("LAB-K", "Potassium (K+)", "Renal Function Tests", "Serum", "Plain - Red Top", "mmol/L", Some(3.5), Some(5.1), None, Some(2.8), Some(6.0), Some("2823-3"), "potassium;k+", "checks the potassium salt level in your blood",),
    num("LAB-CL", "Chloride (Cl-)", "Renal Function Tests", "Serum", "Plain - Red Top", "mmol/L", Some(98.0), Some(107.0), None, None, None, Some("2075-0"), "chloride;cl-", "",),
    num("LAB-CRCL", "Creatinine Clearance", "Renal Function Tests", "Other", "Plain - Red Top", "mL/min", Some(90.0), Some(120.0), Some("Guide only: varies with age and body size"), None, None, None, "creatinine clearance", "",),
    // ---- Cardiac Enzymes ----
    num("LAB-AST", "AST (GOT)", "Cardiac Enzymes", "Serum", "Plain - Red Top", "U/L", Some(5.0), Some(40.0), None, None, None, Some("1920-8"), "ast;got;sgot", "",),
    num("LAB-CK", "CK-NAC (CPK)", "Cardiac Enzymes", "Serum", "Plain - Red Top", "U/L", Some(30.0), Some(200.0), Some("Guide only: varies by sex"), None, None, None, "ck;cpk;ck-nac", "",),
    num("LAB-LDH", "LDH", "Cardiac Enzymes", "Serum", "Plain - Red Top", "U/L", Some(135.0), Some(225.0), None, None, None, None, "ldh", "",),
    // ---- Other Cardiac Markers ----
    num("LAB-CKMB", "CK-MB", "Other Cardiac Markers", "Serum", "Plain - Red Top", "ng/mL", Some(0.0), Some(25.0), Some("Guide only: varies by method"), None, None, None, "ck-mb", "",),
    num("LAB-TROP", "Troponin (Quantitative)", "Other Cardiac Markers", "Serum", "Plain - Red Top", "ng/mL", Some(0.0), Some(0.04), Some("Guide: above the lab limit can mean heart muscle injury"), None, Some(0.04), None, "troponin", "",),
    // ---- Liver Function Tests (components also orderable alone) ----
    num("LAB-BILIT", "Bilirubin (Total)", "Liver Function Tests", "Serum", "Plain - Red Top", "µmol/L", Some(3.0), Some(17.0), None, None, None, None, "bilirubin total", "",),
    num("LAB-BILID", "Bilirubin (Direct)", "Liver Function Tests", "Serum", "Plain - Red Top", "µmol/L", Some(0.0), Some(5.0), None, None, None, None, "bilirubin direct", "",),
    num("LAB-ALP", "Alkaline Phosphatase", "Liver Function Tests", "Serum", "Plain - Red Top", "U/L", Some(40.0), Some(130.0), None, None, None, None, "alp;alkaline phosphatase", "",),
    num("LAB-ALT", "ALT (GPT)", "Liver Function Tests", "Serum", "Plain - Red Top", "U/L", Some(5.0), Some(40.0), None, None, None, None, "alt;sgpt", "",),
    num("LAB-GGT", "γ-GT (GGT)", "Liver Function Tests", "Serum", "Plain - Red Top", "U/L", Some(9.0), Some(48.0), None, None, None, None, "ggt;gamma gt", "",),
    num("LAB-ALB", "Albumin", "Liver Function Tests", "Serum", "Plain - Red Top", "g/L", Some(35.0), Some(55.0), None, None, None, None, "albumin", "",),
    panel("LAB-LFT", "Liver Function Tests", "Liver Function Tests", "Serum", "Plain - Red Top", "lft;liver function",),
    // ---- Pancreatic Function Tests ----
    num("LAB-AMYS", "Amylase (Serum)", "Pancreatic Function Tests", "Serum", "Plain - Red Top", "U/L", Some(25.0), Some(115.0), None, None, None, None, "amylase serum", "",),
    num("LAB-AMYU", "Amylase (Urine)", "Pancreatic Function Tests", "Urine", "Other", "U/L", None, None, Some("Guide only: varies by lab method"), None, None, None, "amylase urine", "",),
    // ---- Lipid Profile ----
    panel("LAB-LIPID", "Lipid Profile", "Lipid Profile", "Serum", "Plain - Red Top", "lipids",),
    num("LAB-TC", "Total Cholesterol", "Lipid Profile", "Serum", "Plain - Red Top", "mmol/L", None, Some(5.2), Some("Guide: ideally below 5.2"), None, None, None, "cholesterol total", "",),
    num("LAB-HDL", "HDL Cholesterol", "Lipid Profile", "Serum", "Plain - Red Top", "mmol/L", Some(1.0), None, Some("Guide: ideally above 1.0"), None, None, None, "hdl", "",),
    num("LAB-LDL", "LDL Cholesterol", "Lipid Profile", "Serum", "Plain - Red Top", "mmol/L", None, Some(3.0), Some("Guide: ideally below 3.0"), None, None, None, "ldl", "",),
    num("LAB-TG", "Triglycerides", "Lipid Profile", "Serum", "Plain - Red Top", "mmol/L", None, Some(1.7), Some("Guide: ideally below 1.7"), None, None, None, "triglycerides;tg", "",),
    // ---- Executive Check Up ----
    panel("LAB-ECKA", "Executive Check Up Package A", "Executive Check Up", "Serum", "Plain - Red Top", "executive package a",),
    panel("LAB-ECKB", "Executive Check Up Package B", "Executive Check Up", "Other", "Other", "executive package b",),
    num("LAB-PSA", "PSA", "Executive Check Up", "Serum", "Plain - Red Top", "ng/mL", Some(0.0), Some(4.0), Some("Guide only: varies with age"), None, None, None, "prostate specific antigen;psa", "checks the prostate gland marker in the blood",),
    // ---- Microbiology ----
    panel("LAB-URO", "Urinalysis", "Microbiology", "Urine", "Other", "urinalysis;urine analysis",),
    coded("LAB-UR-PROT", "Urine Protein", "Microbiology", "Urine", "Other", "urine protein", &["Negative", "Trace", "1+", "2+", "3+"], &["Negative"], "",),
    coded("LAB-UR-BLOOD", "Urine Blood", "Microbiology", "Urine", "Other", "urine blood", &["Negative", "Trace", "1+", "2+", "3+"], &["Negative"], "",),
    coded("LAB-UR-GLU", "Urine Glucose", "Microbiology", "Urine", "Other", "urine sugar", &["Negative", "Trace", "1+", "2+", "3+"], &["Negative"], "",),
    coded("LAB-UR-LEU", "Urine Leukocytes", "Microbiology", "Urine", "Other", "urine leukocytes;pus cells", &["Negative", "Positive"], &["Negative"], "",),
    coded("LAB-UR-NIT", "Urine Nitrites", "Microbiology", "Urine", "Other", "urine nitrites", &["Negative", "Positive"], &["Negative"], "",),
    num("LAB-UR-PH", "Urine pH", "Microbiology", "Urine", "Other", "pH units", Some(4.5), Some(8.0), None, None, None, None, "urine ph", "",),
    num("LAB-UR-SG", "Urine Specific Gravity", "Microbiology", "Urine", "Other", "SG", None, None, Some("Guide only: varies with fluid intake"), None, None, None, "specific gravity", "",),
    text("LAB-URMICRO", "Urine Analysis + Microscopy + Culture", "Microbiology", "Urine", "Other", "urine culture;urine micro cs", "checks urine for infection and germs, then finds which medicine kills them",),
    text("LAB-STOOLMIC", "Stool Microscopy (Direct & Concentration)", "Microbiology", "Stool", "Other", "stool microscopy;stool direct", "looks for germs and parasites in stool",),
    text("LAB-STOOLCS", "Stool Microscopy + Culture", "Microbiology", "Stool", "Other", "stool culture", "",),
    coded("LAB-CRYPTO", "Modified ZN for Cryptosporidium (Stool)", "Microbiology", "Stool", "Other", "cryptosporidium;crypto", &["Negative", "Positive"], &["Negative"], "",),
    coded("LAB-OCC", "Occult Blood (Stool)", "Microbiology", "Stool", "Other", "stool occult;hidden blood stool", &["Negative", "Positive"], &["Negative"], "",),
    text("LAB-SWABC", "Swab Culture (Pus / Urethral / HVS)", "Microbiology", "Swab", "Other", "swab culture;pus culture;hvs;high vaginal swab", "",),
    coded("LAB-SPUTZN", "Sputum ZN Stain", "Microbiology", "Sputum", "Other", "sputum zn;afb;tb sputum", &["Negative", "Positive"], &["Negative"], "looks for TB germs in sputum",),
    text("LAB-BCULT", "Blood Culture", "Microbiology", "Blood", "Other", "blood culture", "grows germs from the blood to find the infection",),
    // ---- Mycology ----
    text("LAB-MYCO", "Scrapings Microscopy & Culture (Skin, Nails, Hair)", "Mycology", "Other", "Other", "skin scraping;nails;mycology", "",),
    // ---- Cytology ----
    text("LAB-PAP", "PAP Smear", "Cytology", "Other", "Other", "pap smear;cervical smear", "",),
    text("LAB-CAV", "Cavity Fluids", "Cytology", "Other", "Other", "fluid cytology", "",),
    // ---- Histology (section cut off on the form photo) ----
    text("LAB-HIST", "Histology (specify on request)", "Histology", "Other", "Other", "histology;biopsy", "examines a small tissue sample under the microscope",),
    // ---- Additional / write-in ----
    text("LAB-OTHER", "Other / Write-in Test", "Additional Tests", "Other", "Other", "write-in;other test;additional test", "",),
    // ---- Imaging (orderable studies; report entered as TEXT) ----
    imaging("IMG-CXR", "Chest X-ray (PA)", "cxr;xray chest;x-ray;chest film", "a picture of the chest taken with X-rays",),
    imaging("IMG-ABD-US", "Abdominal Ultrasound", "abdomen scan;abdominal sonography;us abdomen", "a sound-wave picture of the abdomen",),
    imaging("IMG-PELV-US", "Pelvic Ultrasound", "pelvic scan;us pelvis;sonography pelvis", "a sound-wave picture of the pelvis",),
    imaging("IMG-OBS-US", "Obstetric Ultrasound", "pregnancy scan;antenatal scan;us pregnancy;obstetric sonography", "a sound-wave picture of the pregnancy",),
];

/// Per-test quick-comment pills (Tier 1): inserted on click, never
/// auto-appended. Keyed by local code; tests not listed have none
/// until staff add their own in the catalogue form.
pub const SEED_QUICK_COMMENTS: &[(&str, &[&str])] = &[
    (
        "LAB-MALARIA",
        &[
            "Parasites seen — correlate with fever history.",
            "No parasites seen on thick film.",
            "Parasite density reported; severe malaria cannot be excluded clinically.",
        ],
    ),
    (
        "LAB-HB",
        &[
            "Sample haemolysed — interpret with caution.",
            "Repeat sample advised if clinical concern persists.",
        ],
    ),
    (
        "LAB-CBC",
        &[
            "Sample haemolysed — interpret with caution.",
            "Results reviewed against previous values.",
        ],
    ),
    (
        "LAB-RBS",
        &[
            "Fasting status not confirmed.",
            "Result confirmed on repeat testing.",
        ],
    ),
    (
        "LAB-FBS",
        &[
            "Fasting status not confirmed.",
            "Result confirmed on repeat testing.",
        ],
    ),
    (
        "LAB-PPBS",
        &[
            "Timing of meal not confirmed.",
            "Result confirmed on repeat testing.",
        ],
    ),
    (
        "LAB-PREG",
        &[
            "Weak positive — repeat with first morning urine.",
            "Result is for urine hCG only; correlate clinically.",
        ],
    ),
    (
        "LAB-HIV-ELISA",
        &[
            "Reactive result needs confirmatory testing per national algorithm.",
            "Non-reactive — window period cannot be excluded.",
        ],
    ),
    (
        "LAB-HIV-SCR",
        &["Positive screening needs confirmatory testing per national algorithm."],
    ),
    (
        "LAB-RPR",
        &["Reactive — correlate clinically and confirm as advised."],
    ),
    (
        "LAB-WIDAL",
        &["Slide agglutination only — correlate clinically before treatment."],
    ),
    (
        "LAB-UR-PROT",
        &["Possible contamination — repeat with clean-catch sample advised."],
    ),
    (
        "LAB-URMICRO",
        &[
            "No organisms seen.",
            "Mixed growth — contamination suspected, repeat advised.",
            "Significant growth reported; correlate clinically.",
        ],
    ),
    (
        "LAB-STOOLMIC",
        &[
            "No ova or parasites seen.",
            "Fat globules / undigested food noted.",
        ],
    ),
    (
        "LAB-STOOLCS",
        &[
            "No enteric pathogens isolated.",
            "Mixed growth — contamination suspected, repeat advised.",
        ],
    ),
    (
        "LAB-SPUTZN",
        &[
            "No acid-fast bacilli seen.",
            "AFB seen — graded by lab protocol.",
        ],
    ),
    (
        "LAB-BCULT",
        &[
            "No growth after incubation.",
            "Organism identified — see result text.",
        ],
    ),
    (
        "LAB-SWABC",
        &[
            "Mixed growth — correlate clinically.",
            "No significant growth.",
        ],
    ),
    (
        "LAB-K",
        &[
            "Result confirmed on repeat testing.",
            "Haemolysis can falsely raise potassium — repeat if suspected.",
        ],
    ),
    ("LAB-CREA", &["Results reviewed against previous values."]),
];

/// (panel code, component codes in entry order). EXPKA expands the
/// form's "Lipid Profile, RFT, LFT, Uric Acid" flatly (no nested
/// panels); RFT = creatinine + urea + electrolytes.
pub const SEED_PANELS: &[(&str, &[&str])] = &[
    (
        "LAB-CBC",
        &[
            "LAB-HB", "LAB-WBC", "LAB-PLT", "LAB-RBC", "LAB-PCV", "LAB-MCV", "LAB-MCH", "LAB-MCHC",
        ],
    ),
    ("LAB-ELEC", &["LAB-NA", "LAB-K", "LAB-CL"]),
    (
        "LAB-LFT",
        &[
            "LAB-BILIT",
            "LAB-BILID",
            "LAB-ALP",
            "LAB-ALT",
            "LAB-AST",
            "LAB-GGT",
            "LAB-ALB",
            "LAB-TP",
        ],
    ),
    ("LAB-LIPID", &["LAB-TC", "LAB-HDL", "LAB-LDL", "LAB-TG"]),
    (
        "LAB-ECKA",
        &[
            "LAB-TC",
            "LAB-HDL",
            "LAB-LDL",
            "LAB-TG",
            "LAB-CREA",
            "LAB-UREA",
            "LAB-NA",
            "LAB-K",
            "LAB-CL",
            "LAB-BILIT",
            "LAB-BILID",
            "LAB-ALP",
            "LAB-ALT",
            "LAB-AST",
            "LAB-GGT",
            "LAB-ALB",
            "LAB-TP",
            "LAB-URIC",
        ],
    ),
    (
        "LAB-ECKB",
        &[
            "LAB-RBS",
            "LAB-UR-PROT",
            "LAB-UR-BLOOD",
            "LAB-UR-GLU",
            "LAB-UR-LEU",
            "LAB-UR-NIT",
            "LAB-UR-PH",
            "LAB-UR-SG",
        ],
    ),
    (
        "LAB-URO",
        &[
            "LAB-UR-PROT",
            "LAB-UR-BLOOD",
            "LAB-UR-GLU",
            "LAB-UR-LEU",
            "LAB-UR-NIT",
            "LAB-UR-PH",
            "LAB-UR-SG",
        ],
    ),
];
