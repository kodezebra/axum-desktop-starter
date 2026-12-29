//! One connection to the reference library with its own schema version.
//! The library is read-mostly: normal operation only reads it, and a
//! dataset import is the only writer.

use crate::error::{AppError, Result};
use rusqlite::Connection;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Highest reference-library schema this build knows. Independent from
/// the clinic schema: the library is rebuildable and versioned on its
/// own.
pub const REFERENCE_SCHEMA_VERSION: i64 = 1;

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetInfo {
    pub dataset: String,
    pub source: String,
    pub version: String,
    pub release_date: Option<String>,
    pub license: String,
    pub record_count: i64,
    pub imported_at: String,
}

/// One row of import history for the update-status view.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHistory {
    pub id: String,
    pub dataset: String,
    pub version: String,
    pub status: String,
    pub error: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Clone)]
pub struct ReferenceStore {
    conn: Arc<Mutex<Connection>>,
}

impl ReferenceStore {
    /// Open (or create) the reference library and bring its schema up to
    /// date. A library written by a newer build is refused rather than
    /// silently downgraded; an administrator can move the file aside and
    /// let it be rebuilt from a dataset.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = crate::db::open(path)?;
        Self::from_connection(conn)
    }

    /// In-memory library for tests.
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self> {
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > REFERENCE_SCHEMA_VERSION {
            return Err(AppError::conflict(format!(
                "reference library version {version} is newer than this app supports \
                 ({REFERENCE_SCHEMA_VERSION}); move references.sqlite aside to rebuild it"
            )));
        }
        if version < REFERENCE_SCHEMA_VERSION {
            conn.execute_batch(include_str!("migrations/0001_reference_core.sql"))?;
            conn.pragma_update(None, "user_version", REFERENCE_SCHEMA_VERSION)?;
        }
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn conn(&self) -> Arc<Mutex<Connection>> {
        self.conn.clone()
    }

    /// Run `f` under the library lock. Callers must not hold the
    /// operational database lock at the same time (lock order would
    /// otherwise be ambiguous).
    pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let guard = self.conn.lock().expect("reference db lock poisoned");
        f(&guard)
    }

    pub fn integrity_check(&self) -> Result<String> {
        self.with_conn(crate::db::integrity_check)
    }

    pub fn datasets(&self) -> Result<Vec<DatasetInfo>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT dataset, source, version, release_date, license,
                        record_count, imported_at
                 FROM ref_datasets ORDER BY dataset",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(DatasetInfo {
                    dataset: row.get(0)?,
                    source: row.get(1)?,
                    version: row.get(2)?,
                    release_date: row.get(3)?,
                    license: row.get(4)?,
                    record_count: row.get(5)?,
                    imported_at: row.get(6)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    /// Curated standard datasets shipped with this build (generated
    /// from the LOINC 2.83 release and WHO ICD-11 MMS 2026-01 common
    /// diagnoses; see references/curated/). Embedded in the binary so
    /// clinic users never need Python, source files or API keys.
    const CURATED_LOINC: &str =
        include_str!("../../../../references/curated/loinc-2.83-curated.json");
    const CURATED_ICD11: &str =
        include_str!("../../../../references/curated/icd11-mms-2026-01-curated.json");
    const CURATED_UGANDA_MEDICINES: &str =
        include_str!("../../../../references/curated/uganda-medicines-2024-curated.json");

    /// Populate the library from the product's built-in seed data on
    /// first use. Returns whether an import ran.
    pub fn import_builtin_if_empty(&self, app: &Connection) -> Result<bool> {
        self.with_conn(|conn| super::builtin::import_if_empty(conn, app))
    }

    /// Import the shipped curated LOINC + ICD-11 + Uganda medicines
    /// datasets when they are not yet present. Idempotent: a facility
    /// that already imported a version of any dataset keeps its own data
    /// untouched.
    pub fn import_curated_if_missing(&self) -> Result<usize> {
        let mut imported = 0;
        for (dataset, bytes) in [
            ("loinc", Self::CURATED_LOINC.as_bytes()),
            ("icd11_mms", Self::CURATED_ICD11.as_bytes()),
            ("uganda_medicines", Self::CURATED_UGANDA_MEDICINES.as_bytes()),
        ] {
            let present = self.with_conn(|conn| {
                let count: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM ref_datasets WHERE dataset = ?1",
                    [dataset],
                    |row| row.get(0),
                )?;
                Ok(count > 0)
            })?;
            if !present {
                self.import_dataset_json(bytes)?;
                imported += 1;
            }
        }
        Ok(imported)
    }

    /// Import a versioned standard dataset (JSON manifest). Atomic:
    /// a failed import leaves the library unchanged and is recorded in
    /// the import history.
    pub fn import_dataset_json(&self, bytes: &[u8]) -> Result<super::import::ImportOutcome> {
        self.with_conn(|conn| super::import::import_dataset_json(conn, bytes))
    }

    /// Most recent import attempts, newest first.
    pub fn import_history(&self, limit: usize) -> Result<Vec<ImportHistory>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT id, dataset, version, status, error, started_at, finished_at
                 FROM ref_imports ORDER BY started_at DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map([limit.clamp(1, 200) as i64], |row| {
                Ok(ImportHistory {
                    id: row.get(0)?,
                    dataset: row.get(1)?,
                    version: row.get(2)?,
                    status: row.get(3)?,
                    error: row.get(4)?,
                    started_at: row.get(5)?,
                    finished_at: row.get(6)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }
}
