use std::path::PathBuf;

use directories::ProjectDirs;

use crate::error::{CoreError, Result};
use crate::identity;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self> {
        let dirs = ProjectDirs::from(identity::QUALIFIER, identity::ORGANIZATION, identity::APP_SLUG)
            .ok_or_else(|| CoreError::Io("could not determine OS data directory".into()))?;
        let data_dir = dirs.data_dir().to_path_buf();
        std::fs::create_dir_all(&data_dir)?;
        Ok(Self { data_dir })
    }

    pub fn with_data_dir(data_dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        Ok(Self { data_dir })
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("app.db")
    }

    pub fn log_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.data_dir.join("app.lock")
    }

    pub fn runtime_path(&self) -> PathBuf {
        self.data_dir.join("runtime.json")
    }
}
