//! Standard clinical reference library (references.sqlite).
//!
//! Standard, reusable reference data lives here, apart from the
//! operational database. Facility configuration, facility custom
//! references and audit history stay in `app.sqlite`, so this file can
//! be rebuilt from a dataset without losing clinic decisions.

pub mod builtin;
pub mod import;
pub mod store;

pub use import::{ImportOutcome, ReferenceDataset, SUPPORTED_DATASET_FORMAT_VERSION};
pub use store::{DatasetInfo, ImportHistory, ReferenceStore, REFERENCE_SCHEMA_VERSION};
