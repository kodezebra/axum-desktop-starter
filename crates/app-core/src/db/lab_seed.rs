//! One-time catalogue seeding from `domain::lab_catalog`.
//! Deterministic UUIDs + `INSERT OR IGNORE` make re-runs (every
//! startup, every upgraded database) exact no-ops.

use crate::db::lab_repo;
use crate::domain::lab_catalog::{SEED_PANELS, SEED_QUICK_COMMENTS, SEED_TESTS};
use crate::domain::laboratory::LabTest;
use crate::error::Result;
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use uuid::Uuid;

fn seed_uuid(index: usize) -> Uuid {
    Uuid::parse_str(&format!("00000000-0000-4000-8000-{:012}", index + 1))
        .expect("seed uuid format")
}

fn seeded_test(seed: &crate::domain::lab_catalog::SeedTest, index: usize, now: DateTime<Utc>) -> LabTest {
    LabTest {
        id: seed_uuid(index),
        local_code: seed.code.to_string(),
        display_name: seed.name.to_string(),
        synonyms: seed.synonyms.map(str::to_string),
        category: seed.category.to_string(),
        specimen_type: seed.specimen.to_string(),
        tube_type: seed.tube.map(str::to_string),
        loinc_code: seed.loinc.map(str::to_string),
        value_type: seed.value_type.to_string(),
        unit: seed.unit.map(str::to_string),
        ref_low: seed.ref_low,
        ref_high: seed.ref_high,
        ref_text: seed.ref_text.map(str::to_string),
        critical_low: seed.critical_low,
        critical_high: seed.critical_high,
        allowed_values: seed.allowed.iter().map(|s| s.to_string()).collect(),
        normal_values: seed.normal.iter().map(|s| s.to_string()).collect(),
        plain_explanation: seed
            .explanation
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        quick_comments: SEED_QUICK_COMMENTS
            .iter()
            .find(|(code, _)| *code == seed.code)
            .map(|(_, phrases)| phrases.iter().map(|s| s.to_string()).collect())
            .unwrap_or_default(),
        price_ugx: 0,
        is_panel: seed.value_type == "PANEL",
        is_component_only: false,
        is_active: true,
        is_seeded: true,
        created_at: now,
    }
}

/// Databases seeded before imaging orderables existed never re-run
/// `seed_catalogue` (it no-ops once any seeded row exists), so add
/// any missing Imaging entries here. Prices stay 0 until the clinic
/// sets them in the price list; staff edits are never overwritten.
pub fn backfill_imaging_catalogue(conn: &Connection) -> Result<()> {
    let now = Utc::now();
    let tx = conn.unchecked_transaction()?;
    for (i, seed) in SEED_TESTS.iter().enumerate() {
        if seed.category != "Imaging" {
            continue;
        }
        if lab_repo::get_test_by_code(&tx, seed.code)?.is_none() {
            lab_repo::insert_test(&tx, &seeded_test(seed, i, now))?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn seed_catalogue(conn: &Connection) -> Result<()> {
    let existing: i64 = conn.query_row(
        "SELECT COUNT(*) FROM lab_tests WHERE is_seeded = 1",
        [],
        |row| row.get(0),
    )?;
    if existing > 0 {
        return Ok(());
    }
    let now = Utc::now();
    let tx = conn.unchecked_transaction()?;
    for (i, seed) in SEED_TESTS.iter().enumerate() {
        lab_repo::insert_test(&tx, &seeded_test(seed, i, now))?;
    }
    for (panel_code, component_codes) in SEED_PANELS {
        let Some(panel) = lab_repo::get_test_by_code(&tx, panel_code)? else {
            continue;
        };
        let mut components = Vec::new();
        for code in *component_codes {
            if let Some(comp) = lab_repo::get_test_by_code(&tx, code)? {
                components.push(comp);
            }
        }
        lab_repo::insert_panel_items(&tx, panel.id, &components)?;
    }
    tx.commit()?;
    Ok(())
}

/// Upgraded databases already hold seeded rows inserted before
/// quick comments existed: fill only still-empty ones (staff edits
/// that set phrases are never overwritten).
pub fn backfill_quick_comments(conn: &Connection) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    for (code, phrases) in SEED_QUICK_COMMENTS {
        let json = serde_json::to_string(&phrases).unwrap_or_else(|_| "[]".into());
        tx.execute(
            "UPDATE lab_tests SET quick_comments = ?2 WHERE local_code = ?1 \
             AND is_seeded = 1 AND (quick_comments IS NULL OR quick_comments IN ('', '[]'))",
            rusqlite::params![code, json],
        )?;
    }
    tx.commit()?;
    Ok(())
}
