//! Diagnosis catalogue: the seeded, DB-backed list of diagnoses a
//! clinician can pick from (plus entries clinics add themselves).
//!
//! Seeded rows live in per-category files under `diagnosis_catalog/`
//! as `(code, description, category, subcategory, keywords, tier)`
//! tuples — one row per line, like the laboratory catalogue. Codes
//! are WHO ICD-10; `tier` drives search ranking so specific
//! diagnoses surface before `FALLBACK` ("unspecified") ones. A
//! diagnosis may also have no code at all: custom entries created
//! by a clinician keep `icd10_code = None` until coded.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

mod blood;
mod cardiovascular;
mod endocrine;
mod eye_ent;
mod gastrointestinal;
mod genitourinary;
mod infectious;
mod injury;
mod maternal;
mod musculoskeletal;
mod neoplasm_rare;
mod neurology;
mod oral;
mod paediatric;
mod psychiatric;
mod respiratory;
mod skin;
mod symptoms;

/// `(code, description, category, subcategory, keywords, tier)`.
pub type SeedRow = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

pub const TIER_COMMON: &str = "COMMON";
pub const TIER_SPECIFIC: &str = "SPECIFIC";
pub const TIER_RARE: &str = "RARE";
pub const TIER_FALLBACK: &str = "FALLBACK";
pub const TIERS: [&str; 4] = [TIER_COMMON, TIER_SPECIFIC, TIER_RARE, TIER_FALLBACK];

/// The fixed category vocabulary (UI dropdowns + validation).
pub const DIAGNOSIS_CATEGORIES: [&str; 18] = [
    "Cardiovascular",
    "Respiratory",
    "Skin",
    "Endocrine & metabolic",
    "Genitourinary & STI",
    "Gastrointestinal & liver",
    "Psychiatric",
    "Oral & dental",
    "Infectious & tropical",
    "Maternal & gynaecological",
    "Eye & ENT",
    "Neurology",
    "Musculoskeletal",
    "Blood & immune",
    "Paediatric & nutrition",
    "Injury & poisoning",
    "Symptoms & ill-defined",
    "Neoplasms & rare",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiagnosisCatalogueEntry {
    pub id: Uuid,
    /// WHO ICD-10 code, or `None` for a clinic-added uncoded entry.
    pub icd10_code: Option<String>,
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub subcategory: Option<String>,
    /// Lowercase everyday search terms (synonyms, abbreviations).
    pub keywords: String,
    pub tier: String,
    pub is_seeded: bool,
    pub is_active: bool,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiagnosisCatalogueInput {
    #[serde(default)]
    pub icd10_code: Option<String>,
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub subcategory: Option<String>,
    #[serde(default)]
    pub keywords: Option<String>,
    #[serde(default)]
    pub tier: Option<String>,
}

/// One seeded catalogue row (compile-time source for the DB seed).
#[derive(Clone, Copy, Debug)]
pub struct SeedDiagnosis {
    pub code: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub subcategory: &'static str,
    pub keywords: &'static str,
    pub tier: &'static str,
}

fn collect(rows: &'static [SeedRow], out: &mut Vec<SeedDiagnosis>) {
    out.extend(rows.iter().map(
        |(code, description, category, subcategory, keywords, tier)| SeedDiagnosis {
            code,
            description,
            category,
            subcategory,
            keywords,
            tier,
        },
    ));
}

/// Every seeded diagnosis, in file order.
pub fn seed_diagnoses() -> Vec<SeedDiagnosis> {
    let mut out = Vec::new();
    collect(cardiovascular::ROWS, &mut out);
    collect(respiratory::ROWS, &mut out);
    collect(skin::ROWS, &mut out);
    collect(endocrine::ROWS, &mut out);
    collect(genitourinary::ROWS, &mut out);
    collect(gastrointestinal::ROWS, &mut out);
    collect(psychiatric::ROWS, &mut out);
    collect(oral::ROWS, &mut out);
    collect(infectious::ROWS, &mut out);
    collect(maternal::ROWS, &mut out);
    collect(eye_ent::ROWS, &mut out);
    collect(neurology::ROWS, &mut out);
    collect(musculoskeletal::ROWS, &mut out);
    collect(blood::ROWS, &mut out);
    collect(paediatric::ROWS, &mut out);
    collect(injury::ROWS, &mut out);
    collect(symptoms::ROWS, &mut out);
    collect(neoplasm_rare::ROWS, &mut out);
    out
}

/// Normalise a clinician-typed ICD-10 code: trimmed + uppercase,
/// `None` when blank. Rejects anything longer than 20 chars or
/// containing characters outside `[A-Z0-9.]`, and codes not
/// starting with a letter.
pub fn normalize_code(raw: Option<&str>) -> Option<Result<String, String>> {
    let trimmed = raw.map(str::trim).filter(|s| !s.is_empty())?;
    let code = trimmed.to_uppercase();
    let valid = code.len() <= 20
        && code.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
    Some(if valid {
        Ok(code)
    } else {
        Err(format!("invalid ICD-10 code '{trimmed}'"))
    })
}

/// Collapse whitespace runs in a free-text diagnosis description.
pub fn normalize_description(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tier_base(tier: &str) -> i64 {
    match tier {
        TIER_COMMON => 40,
        TIER_SPECIFIC => 30,
        TIER_RARE => 15,
        _ => 0,
    }
}

/// Score one catalogue entry against a search query. `None` = no
/// match (every query token must appear somewhere in the entry).
/// Exact code matches dominate; specific entries outrank
/// `FALLBACK` ("unspecified") ones.
pub fn search_score(entry: &DiagnosisCatalogueEntry, query: &str) -> Option<i64> {
    let tier = tier_base(&entry.tier);
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(tier);
    }
    let code = entry.icd10_code.as_deref().unwrap_or("").to_lowercase();
    let desc = entry.description.to_lowercase();
    let keys = entry.keywords.to_lowercase();
    let cat = entry.category.to_lowercase();
    let sub = entry.subcategory.as_deref().unwrap_or("").to_lowercase();
    let haystacks = [&code, &desc, &keys, &cat, &sub];
    let tokens: Vec<&str> = q.split_whitespace().collect();
    if tokens
        .iter()
        .any(|t| !haystacks.iter().any(|h| h.contains(t)))
    {
        return None;
    }
    let mut score = tier;
    let q_code = q.replace(' ', "");
    if !code.is_empty() && code == q_code {
        score += 1000;
    } else if !code.is_empty() && code.starts_with(&q_code) {
        score += 600;
    } else if !code.is_empty() && code.contains(&q_code) {
        score += 300;
    }
    if desc == q {
        score += 400;
    } else if desc.starts_with(&q) {
        score += 200;
    } else if desc.contains(&q) {
        score += 120;
    }
    if keys.contains(&q) {
        score += 80;
    }
    for token in &tokens {
        if desc.contains(token) {
            score += 25;
        }
        if keys.contains(token) {
            score += 15;
        }
        if !code.is_empty() && code.contains(token) {
            score += 20;
        }
        if cat.contains(token) || sub.contains(token) {
            score += 5;
        }
    }
    if entry.tier == TIER_FALLBACK {
        score -= 100;
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn entry(code: &str, desc: &str, tier: &str, keys: &str) -> DiagnosisCatalogueEntry {
        DiagnosisCatalogueEntry {
            id: Uuid::nil(),
            icd10_code: Some(code.into()),
            description: desc.into(),
            category: "Cardiovascular".into(),
            subcategory: None,
            keywords: keys.into(),
            tier: tier.into(),
            is_seeded: true,
            is_active: true,
            created_by: None,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn seed_integrity() {
        let seeds = seed_diagnoses();
        assert!(
            (680..=760).contains(&seeds.len()),
            "seed count {} outside the 700 target band",
            seeds.len()
        );
        let mut codes = HashSet::new();
        let mut descriptions = HashSet::new();
        for s in &seeds {
            assert!(
                normalize_code(Some(s.code)).is_some_and(|r| r.is_ok()),
                "{}",
                s.code
            );
            assert!(codes.insert(s.code.to_uppercase()), "dup code {}", s.code);
            assert!(
                descriptions.insert((s.category, s.description.to_lowercase())),
                "dup description {} / {}",
                s.category,
                s.description
            );
            assert!(
                DIAGNOSIS_CATEGORIES.contains(&s.category),
                "bad category {}",
                s.category
            );
            assert!(TIERS.contains(&s.tier), "bad tier {}", s.tier);
            assert!(!s.keywords.trim().is_empty(), "no keywords for {}", s.code);
            assert!(!s.description.trim().is_empty());
            assert!(
                !s.subcategory.trim().is_empty(),
                "no subcategory for {}",
                s.code
            );
        }
    }

    #[test]
    fn search_ranks_code_and_specific_first() {
        let htn = entry(
            "I10",
            "Essential hypertension",
            TIER_COMMON,
            "high bp blood pressure",
        );
        assert_eq!(search_score(&htn, "I10"), Some(1000 + 20 + 40));
        assert!(search_score(&htn, "high bp").is_some());
        assert!(search_score(&htn, "zzzznomatch").is_none());
        let specific = entry("J45.0", "Allergic asthma", TIER_SPECIFIC, "wheeze");
        let fallback = entry("J45.9", "Asthma, unspecified", TIER_FALLBACK, "wheeze");
        let (s1, s2) = (
            search_score(&specific, "asthma").unwrap(),
            search_score(&fallback, "asthma").unwrap(),
        );
        assert!(s1 > s2, "specific {s1} must outrank fallback {s2}");
    }

    #[test]
    fn normalize_code_rules() {
        assert_eq!(normalize_code(None), None);
        assert_eq!(normalize_code(Some("  ")), None);
        assert_eq!(normalize_code(Some(" j06.9 ")), Some(Ok("J06.9".into())));
        assert!(normalize_code(Some("9LIVES")).unwrap().is_err());
        assert!(normalize_code(Some("toolongcode-123456789"))
            .unwrap()
            .is_err());
    }
}
