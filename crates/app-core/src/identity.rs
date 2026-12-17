//! Product identity. This plus the 2-line mirror in the future Tauri shell
//! (`src-tauri/src/identity.rs`) is the whole rebrand surface for a clone.

pub const APP_NAME: &str = "Notes";
pub const APP_SLUG: &str = "notes";
pub const QUALIFIER: &str = "com";
pub const ORGANIZATION: &str = "example";
/// Template protocol name; intentionally identical in every clone so one
/// desktop shell can discover hosts from any template-derived app.
pub const SERVICE_TYPE: &str = "_myapp._tcp.local.";
pub const DEFAULT_PORT: u16 = 8899;
