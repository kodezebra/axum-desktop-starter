pub mod config;
pub mod db;
pub mod domain;
pub mod error;
pub mod identity;
pub mod references;
pub mod services;

pub use config::AppPaths;
pub use error::{AppError, CoreError, Result};
pub use services::{ClinicServices, Services};
