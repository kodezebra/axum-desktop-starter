//! Mirror of `app-core::identity` for the values the shell needs.
//! Keep SERVICE_TYPE and DEFAULT_PORT in sync with app-core.

pub const SERVICE_TYPE: &str = "_myapp._tcp.local.";
pub const DEFAULT_PORT: u16 = 8899;
