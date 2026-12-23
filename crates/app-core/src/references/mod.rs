//! Standard clinical reference library (references.sqlite).
//!
//! Standard, reusable reference data lives here, apart from the
//! operational database. Facility configuration, facility custom
//! references and audit history stay in `app.sqlite`, so this file can
//! be rebuilt from a dataset without losing clinic decisions.

pub mod builtin;
pub mod store;

pub use store::{DatasetInfo, ReferenceStore, REFERENCE_SCHEMA_VERSION};
