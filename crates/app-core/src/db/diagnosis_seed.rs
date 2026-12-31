//! Seeding the diagnosis catalogue from `domain::diagnosis_catalog`.
//!
//! Seeded IDs are derived from the ICD-10 code (SHA-256 namespace),
//! never from row position, so growing/reordering the seed files in
//! a release can never re-point an encounter's `catalogue_id` at a
//! different diagnosis. Seeding is additive and correcting: new
//! codes are inserted, existing seeded rows have their descriptive
//! fields refreshed (a title/keyword fix ships in a release), and
//! clinic-added rows are never touched.

use crate::db::diagnosis_catalog_repo;
use crate::domain::diagnosis_catalog::{seed_diagnoses, DiagnosisCatalogueEntry};
use crate::error::Result;
use chrono::Utc;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn seed_uuid(code: &str) -> Uuid {
    let digest = Sha256::digest(format!("droryx-diagnosis:{code}").as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

pub fn seed_catalogue(conn: &Connection) -> Result<()> {
    let now = Utc::now();
    let tx = conn.unchecked_transaction()?;
    for seed in seed_diagnoses() {
        let entry = DiagnosisCatalogueEntry {
            id: seed_uuid(seed.code),
            icd10_code: Some(seed.code.to_string()),
            description: seed.description.to_string(),
            category: seed.category.to_string(),
            subcategory: Some(seed.subcategory.to_string()),
            keywords: seed.keywords.to_string(),
            tier: seed.tier.to_string(),
            is_seeded: true,
            is_active: true,
            created_by: None,
            created_at: now,
        };
        match diagnosis_catalog_repo::get_by_code(&tx, seed.code)? {
            None => diagnosis_catalog_repo::insert_entry(&tx, &entry)?,
            Some(existing) if existing.is_seeded => {
                diagnosis_catalog_repo::update_seeded_entry(&tx, &entry)?
            }
            // A clinic-added entry already owns this code; leave it.
            Some(_) => {}
        }
    }
    tx.commit()?;
    Ok(())
}
